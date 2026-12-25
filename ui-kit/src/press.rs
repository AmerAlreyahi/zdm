//! A row that can be chosen: it tells how it was clicked and paints its own ground.
use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::{self, Modifiers};
use iced::{Border, Element, Event, Length, Point, Rectangle, Renderer, Shadow, Size, Theme, Vector};

use crate::tokens::{RADIUS, Tokens, gap};

/// How a row was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Plain,
    /// Ctrl, or Command on a Mac.
    Add,
    Shift,
    Double,
}

pub(crate) struct Row<'a, M> {
    pub content: Element<'a, M>,
    pub chosen: bool,
    /// A thin line above, unless a chosen row is beside it.
    pub line: bool,
    pub t: Tokens,
    pub on_press: Box<dyn Fn(Press) -> M + 'a>,
    /// Right click, with the place in the window.
    pub on_menu: Box<dyn Fn(Point) -> M + 'a>,
}

#[derive(Default)]
struct State {
    keys: Modifiers,
    last: Option<mouse::Click>,
    over: bool,
}

impl<M> Widget<M, Theme, Renderer> for Row<'_, M> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        Node::with_children(child.size(), vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(inner) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], inner, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Some(inner) = layout.children().next() {
            let content = self.content.as_widget_mut();
            content.update(&mut tree.children[0], event, inner, cursor, renderer, clipboard, shell, viewport);
        }
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(keys)) => state.keys = *keys,
            Event::Mouse(mouse::Event::ButtonPressed(button)) if over && !shell.is_event_captured() => {
                let Some(at) = cursor.position() else { return };
                match button {
                    mouse::Button::Left => {
                        let click = mouse::Click::new(at, *button, state.last);
                        state.last = Some(click);
                        let press = if state.keys.shift() {
                            Press::Shift
                        } else if state.keys.command() {
                            Press::Add
                        } else if click.kind() == mouse::click::Kind::Double {
                            Press::Double
                        } else {
                            Press::Plain
                        };
                        shell.publish((self.on_press)(press));
                    }
                    mouse::Button::Right => shell.publish((self.on_menu)(at)),
                    _ => return,
                }
                shell.capture_event();
            }
            _ => {}
        }
        if state.over != over {
            state.over = over;
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout.children().next().map_or_else(Default::default, |inner| {
            self.content.as_widget().mouse_interaction(&tree.children[0], inner, cursor, viewport, renderer)
        })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        let mut paint = |bounds, radius: f32, color: iced::Color| {
            let border = Border::default().rounded(radius);
            renderer
                .fill_quad(renderer::Quad { bounds, border, shadow: Shadow::default(), snap: true }, color);
        };
        if self.chosen {
            paint(bounds, RADIUS, self.t.soft);
        } else if over {
            paint(bounds, RADIUS, self.t.hover);
        } else if self.line {
            // In the middle of the space between two rows.
            let line = Rectangle { y: bounds.y - gap::HAIR / 2.0, height: 1.0, ..bounds };
            paint(line, 0.0, self.t.line);
        }
        if let Some(inner) = layout.children().next() {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, inner, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let inner = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], inner, renderer, viewport, translation)
    }
}

impl<'a, M: 'a> From<Row<'a, M>> for Element<'a, M> {
    fn from(row: Row<'a, M>) -> Self {
        Element::new(row)
    }
}
