//! The window for languages that are written from right to left. Everything is laid out as always, and then each part is
//! moved to the other side of what it lies in. What is turned twice stands as before: numbers, paths and the like.
use std::sync::atomic::{AtomicBool, Ordering};

use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

static RTL: AtomicBool = AtomicBool::new(false);

/// The next time the window is built it goes from right to left, or from left to right.
pub fn set_rtl(on: bool) {
    RTL.store(on, Ordering::Relaxed);
}

pub(crate) fn is_rtl() -> bool {
    RTL.load(Ordering::Relaxed)
}

/// Turned around while the language goes from right to left. Around something that is turned already, it keeps that as it was.
pub fn turned<'a, M: 'a, T: 'a, R: iced::advanced::Renderer + 'a>(
    content: impl Into<Element<'a, M, T, R>>,
) -> Element<'a, M, T, R> {
    Element::new(Mirror { content: content.into(), turns: true, out: 0.0, shift: 0.0 })
}

/// Reaches this far out of its place, on the side where writing begins.
pub(crate) fn wider<'a, M: 'a, T: 'a, R: iced::advanced::Renderer + 'a>(
    content: impl Into<Element<'a, M, T, R>>,
    out: f32,
) -> Element<'a, M, T, R> {
    Element::new(Mirror { content: content.into(), turns: false, out, shift: out })
}

/// Reaches this far out of its place at the right.
pub(crate) fn longer<'a, M: 'a, T: 'a, R: iced::advanced::Renderer + 'a>(
    content: impl Into<Element<'a, M, T, R>>,
    out: f32,
) -> Element<'a, M, T, R> {
    Element::new(Mirror { content: content.into(), turns: false, out, shift: 0.0 })
}

struct Mirror<'a, M, T, R> {
    content: Element<'a, M, T, R>,
    turns: bool,
    out: f32,
    shift: f32,
}

fn flip(node: &Node) -> Node {
    let size = node.size();
    let children = node.children().iter().map(|child| {
        let at = child.bounds();
        flip(child).move_to(Point::new(size.width - at.x - at.width, at.y))
    });
    Node::with_children(size, children.collect())
}

impl<M, T, R: iced::advanced::Renderer> Widget<M, T, R> for Mirror<'_, M, T, R> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &Limits) -> Node {
        let out = Size::new(self.out, 0.0);
        let limits = Limits::with_compression(limits.min(), limits.max() + out, limits.compression());
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &limits);
        let child = if self.turns && is_rtl() { flip(&child) } else { child };
        Node::with_children(child.size() - out, vec![child.move_to(Point::new(-self.shift, 0.0))])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        let Some(inner) = layout.children().next() else { return };
        self.content.as_widget_mut().operate(&mut tree.children[0], inner, renderer, operation);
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
        let Some(inner) = layout.children().next() else { return };
        let content = self.content.as_widget_mut();
        content.update(&mut tree.children[0], event, inner, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        layout.children().next().map_or_else(Default::default, |inner| {
            self.content.as_widget().mouse_interaction(&tree.children[0], inner, cursor, viewport, renderer)
        })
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
        let Some(inner) = layout.children().next() else { return };
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, inner, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &R,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, T, R>> {
        let inner = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], inner, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_twice_is_as_before() {
        let leaf = |x, w| Node::new(Size::new(w, 5.0)).move_to(Point::new(x, 1.0));
        let row = Node::with_children(Size::new(100.0, 10.0), vec![leaf(0.0, 20.0), leaf(30.0, 10.0)]);
        let once = flip(&row);
        let at = |n: &Node| n.children().iter().map(|c| c.bounds().x).collect::<Vec<_>>();
        assert_eq!(at(&once), [80.0, 60.0]);
        assert_eq!(at(&flip(&once)), at(&row));
    }
}
