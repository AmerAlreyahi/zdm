//! Cards beside each other. Every card is as tall as the tallest one, so they always start and end level.

use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

pub struct Level<'a, M, T = iced::Theme, R = iced::Renderer> {
    gap: f32,
    cards: Vec<(Length, Element<'a, M, T, R>)>,
}

impl<'a, M, T, R> Level<'a, M, T, R> {
    pub fn new(gap: f32) -> Self {
        Self { gap, cards: Vec::new() }
    }

    /// Add a card. Its width is fixed, or a portion of what the fixed ones leave.
    #[must_use]
    pub fn card(mut self, width: impl Into<Length>, card: impl Into<Element<'a, M, T, R>>) -> Self {
        self.cards.push((width.into(), card.into()));
        self
    }
}

/// Start and width of each card, from the left edge.
fn places(width: f32, gap: f32, cards: &[Length]) -> Vec<(f32, f32)> {
    let fixed = |l: &Length| if let Length::Fixed(w) = l { *w } else { 0.0 };
    let taken = cards.iter().map(fixed).sum::<f32>() + gap * cards.len().saturating_sub(1) as f32;
    let portions: u16 = cards.iter().map(Length::fill_factor).sum();
    let portion = (width - taken).max(0.0) / f32::from(portions.max(1));
    let mut start = 0.0;
    let place = |l: &Length| {
        let w = fixed(l) + portion * f32::from(l.fill_factor());
        let x = start;
        start += w + gap;
        (x, w)
    };
    cards.iter().map(place).collect()
}

impl<M, T, R: iced::advanced::Renderer> Widget<M, T, R> for Level<'_, M, T, R> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn children(&self) -> Vec<Tree> {
        self.cards.iter().map(|(_, c)| Tree::new(c)).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let cards: Vec<_> = self.cards.iter().map(|(_, c)| c).collect();
        tree.diff_children(&cards);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &Limits) -> Node {
        let width = limits.max().width;
        let widths: Vec<Length> = self.cards.iter().map(|(w, _)| *w).collect();
        let places = places(width, self.gap, &widths);

        // First every card at its own height. "Fill" inside a card counts as nothing here.
        let mut tallest: f32 = 0.0;
        for (((_, card), state), (_, w)) in self.cards.iter_mut().zip(&mut tree.children).zip(&places) {
            let own = Limits::with_compression(
                Size::new(*w, 0.0),
                Size::new(*w, f32::INFINITY),
                Size::new(false, true),
            );
            let node = card.as_widget_mut().layout(state, renderer, &own);
            tallest = tallest.max(node.size().height);
        }

        // Then all of them at the height of the tallest.
        let nodes = self
            .cards
            .iter_mut()
            .zip(&mut tree.children)
            .zip(&places)
            .map(|(((_, card), state), (x, w))| {
                let size = Size::new(*w, tallest);
                card.as_widget_mut()
                    .layout(state, renderer, &Limits::new(size, size))
                    .move_to(Point::new(*x, 0.0))
            })
            .collect();
        Node::with_children(Size::new(width, tallest), nodes)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        operation.traverse(&mut |operation| {
            for (((_, card), state), layout) in
                self.cards.iter_mut().zip(&mut tree.children).zip(layout.children())
            {
                card.as_widget_mut().operate(state, layout, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &R,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        for (((_, card), state), layout) in
            self.cards.iter_mut().zip(&mut tree.children).zip(layout.children())
        {
            card.as_widget_mut().update(state, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        self.cards
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|(((_, card), state), layout)| {
                card.as_widget().mouse_interaction(state, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &T,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for (((_, card), state), layout) in self.cards.iter().zip(&tree.children).zip(layout.children()) {
            card.as_widget().draw(state, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, T, R>> {
        let layers: Vec<_> = self
            .cards
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
            .filter_map(|(((_, card), state), layout)| {
                card.as_widget_mut().overlay(state, layout, renderer, viewport, translation)
            })
            .collect();
        (!layers.is_empty()).then(|| overlay::Group::with_children(layers).overlay())
    }
}

impl<'a, M: 'a, T: 'a, R: iced::advanced::Renderer + 'a> From<Level<'a, M, T, R>> for Element<'a, M, T, R> {
    fn from(level: Level<'a, M, T, R>) -> Self {
        Element::new(level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_are_equal_and_the_middle_keeps_its_width() {
        let fill = Length::FillPortion;
        let three = places(1000.0, 40.0, &[fill(1), Length::Fixed(200.0), fill(1)]);
        assert_eq!(three, [(0.0, 360.0), (400.0, 200.0), (640.0, 360.0)]);
        assert_eq!(places(100.0, 0.0, &[fill(3), fill(1)]), [(0.0, 75.0), (75.0, 25.0)]);
    }
}
