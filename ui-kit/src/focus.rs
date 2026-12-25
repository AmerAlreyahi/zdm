//! Keyboard use for any control: it can be reached with Tab, shows a ring, and answers keys.

use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::{self, Key, key::Named};
use iced::{Background, Border, Color, Element, Event, Length, Rectangle, Shadow, Size, Vector};

type OnKey<'a, M> = Box<dyn Fn(&Key) -> Option<M> + 'a>;

pub struct Focus<'a, M, T = iced::Theme, R = iced::Renderer> {
    content: Element<'a, M, T, R>,
    on_key: OnKey<'a, M>,
    ring: Color,
    radius: f32,
    menu_gap: f32,
}

#[derive(Default)]
struct State {
    focused: bool,
    /// Only the keyboard shows the ring, like in a browser.
    by_keyboard: bool,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
        self.by_keyboard = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
        self.by_keyboard = false;
    }
}

impl<'a, M, T, R> Focus<'a, M, T, R> {
    pub fn new(
        content: impl Into<Element<'a, M, T, R>>,
        ring: Color,
        radius: f32,
        on_key: impl Fn(&Key) -> Option<M> + 'a,
    ) -> Self {
        Self { content: content.into(), on_key: Box::new(on_key), ring, radius, menu_gap: 0.0 }
    }

    /// Space between the control and the list it opens.
    #[must_use]
    pub fn menu_gap(mut self, gap: f32) -> Self {
        self.menu_gap = gap;
        self
    }
}

/// Enter and Space press a button.
pub fn is_press(key: &Key) -> bool {
    matches!(key, Key::Named(Named::Enter | Named::Space))
}

impl<M, T, R: iced::advanced::Renderer> Widget<M, T, R> for Focus<'_, M, T, R> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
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

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &Limits) -> Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        Node::with_children(child.size(), vec![child])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        let state = tree.state.downcast_mut::<State>();
        operation.focusable(None, layout.bounds(), state);
        if let Some(inner) = layout.children().next() {
            operation.traverse(&mut |operation| {
                self.content.as_widget_mut().operate(&mut tree.children[0], inner, renderer, operation);
            });
        }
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
        if let Some(inner) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                inner,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let had_ring = state.by_keyboard;
                state.focused = cursor.is_over(layout.bounds());
                state.by_keyboard = false;
                if had_ring {
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if state.focused
                    && !shell.is_event_captured()
                    && !modifiers.control()
                    && !modifiers.alt() =>
            {
                if let Some(message) = (self.on_key)(key) {
                    state.by_keyboard = true;
                    shell.publish(message);
                    shell.capture_event();
                }
            }
            _ => {}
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
        layout.children().next().map_or_else(Default::default, |l| {
            self.content.as_widget().mouse_interaction(&tree.children[0], l, cursor, viewport, renderer)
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
        if let Some(inner) = layout.children().next() {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, inner, cursor, viewport);
        }
        let state = tree.state.downcast_ref::<State>();
        if state.focused && state.by_keyboard {
            // 2 px ring, 2 px outside the control.
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds().expand(4.0),
                    border: Border { color: self.ring, width: 2.0, radius: (self.radius + 4.0).into() },
                    shadow: Shadow::default(),
                    snap: true,
                },
                Background::Color(Color::TRANSPARENT),
            );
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
        // The list opens on the side with more room, so the gap goes to the same side.
        let at = layout.bounds() + translation;
        let below = viewport.height - (at.y + at.height) > at.y;
        let gap = if below { self.menu_gap } else { -self.menu_gap };
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout.children().next()?,
            renderer,
            viewport,
            translation + Vector::new(0.0, gap),
        )
    }
}

impl<'a, M: 'a, T: 'a, R: iced::advanced::Renderer + 'a> From<Focus<'a, M, T, R>> for Element<'a, M, T, R> {
    fn from(focus: Focus<'a, M, T, R>) -> Self {
        Element::new(focus)
    }
}

/// Keys that a list takes when nobody is writing.
fn is_for_lists(event: &Event) -> bool {
    let Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(key), .. }) = event else {
        return false;
    };
    matches!(key, Named::Enter | Named::ArrowUp | Named::ArrowDown)
}

/// A text field that is being written in keeps Enter and the arrow keys to itself.
pub(crate) struct Writing<'a, M>(pub Element<'a, M>);

type Paragraph = <iced::Renderer as iced::advanced::text::Renderer>::Paragraph;

impl<M> Widget<M, iced::Theme, iced::Renderer> for Writing<'_, M> {
    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        self.0.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.0.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &Limits) -> Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.0.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.0.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        let state = tree.state.downcast_ref::<iced::widget::text_input::State<Paragraph>>();
        if state.is_focused() && is_for_lists(event) {
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.0.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
}

impl<'a, M: 'a> From<Writing<'a, M>> for Element<'a, M> {
    fn from(writing: Writing<'a, M>) -> Self {
        Element::new(writing)
    }
}

/// The page behind a dialog: while `still`, it is shown but nothing reaches it.
/// It stays the same widget all the time, so that lists don't lose their place.
pub struct Inert<'a, M> {
    pub content: Element<'a, M>,
    pub still: bool,
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Inert<'_, M> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &Limits) -> Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        Node::with_children(child.size(), vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        if let (false, Some(inner)) = (self.still, layout.children().next()) {
            self.content.as_widget_mut().operate(&mut tree.children[0], inner, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        // A new size must still arrive, and the redraw events that belong to it.
        if let (false, Some(inner)) =
            (self.still && !matches!(event, Event::Window(_)), layout.children().next())
        {
            let cursor = if self.still { mouse::Cursor::Unavailable } else { cursor };
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                inner,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        match layout.children().next() {
            Some(inner) if !self.still => self.content.as_widget().mouse_interaction(
                &tree.children[0],
                inner,
                cursor,
                viewport,
                renderer,
            ),
            _ => mouse::Interaction::default(),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(inner) = layout.children().next() {
            let cursor = if self.still { mouse::Cursor::Unavailable } else { cursor };
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, inner, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        let inner = layout.children().next().filter(|_| !self.still)?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], inner, renderer, viewport, translation)
    }
}

impl<'a, M: 'a> From<Inert<'a, M>> for Element<'a, M> {
    fn from(inert: Inert<'a, M>) -> Self {
        Element::new(inert)
    }
}
