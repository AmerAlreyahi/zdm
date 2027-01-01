//! Everything that is pressed, with soft motion: the ground fades in under the pointer, and the line of a tab grows.
//! Nothing moves while nobody does anything: a new picture is only asked for until the last one is right.
use std::sync::atomic::{AtomicBool, Ordering};

use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse, overlay, renderer};
use iced::time::{Duration, Instant};
use iced::{Border, Color, Element, Event, Length, Rectangle, Renderer, Shadow, Size, Theme, Vector};
use iced::{touch, window};

use crate::mirror::is_rtl;
use crate::tokens::RADIUS;

static STILL: AtomicBool = AtomicBool::new(false);

/// For people who want less movement: everything jumps to where it would end.
pub fn set_still(on: bool) {
    STILL.store(on, Ordering::Relaxed);
}

/// One way between two looks, from 0 to 1 and back.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Way {
    at: f32,
    last: Option<Instant>,
}

impl Way {
    /// It begins where it belongs. Only what changes afterwards is seen to move.
    pub(crate) fn new(on: bool) -> Self {
        Self { at: f32::from(u8::from(on)), last: None }
    }

    /// Goes on for the time since the last picture. Whether there is more to come.
    pub(crate) fn step(&mut self, on: bool, now: Instant, whole: Duration) -> bool {
        let end = f32::from(u8::from(on));
        if STILL.load(Ordering::Relaxed) {
            self.at = end;
        }
        if (self.at - end).abs() < f32::EPSILON {
            self.last = None;
            return false;
        }
        // The first picture after a rest only starts the clock.
        let part = self.last.map_or(0.0, |last| (now - last).as_secs_f32() / whole.as_secs_f32());
        self.last = Some(now);
        self.at = if on { (self.at + part).min(1.0) } else { (self.at - part).max(0.0) };
        true
    }

    pub(crate) fn is_at(self, on: bool) -> bool {
        (self.at - f32::from(u8::from(on))).abs() < f32::EPSILON
    }

    /// Slow at both ends.
    pub(crate) fn eased(self) -> f32 {
        self.at * self.at * (3.0 - 2.0 * self.at)
    }
}

/// How something that is pressed looks, and how it looks under the pointer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Look {
    pub rest: Color,
    pub over: Color,
    pub down: Color,
    pub line: Color,
    /// How thick the line is.
    pub width: f32,
    /// For words and icons without a colour of their own, without and with the pointer.
    pub ink: [Color; 2],
    pub radius: f32,
}

impl Look {
    /// Nothing at first, and this ground under the pointer.
    pub(crate) fn quiet(over: Color, ink: [Color; 2]) -> Self {
        let none = Color::TRANSPARENT;
        Self { rest: none, over, down: over, line: none, width: 1.0, ink, radius: RADIUS }
    }
}

/// Between two colours, each with its own strength.
fn between(from: Color, to: Color, part: f32) -> Color {
    // What can't be seen has no colour of its own.
    let from = if from.a == 0.0 { Color { a: 0.0, ..to } } else { from };
    let to = if to.a == 0.0 { Color { a: 0.0, ..from } } else { to };
    let one = |a: f32, b: f32| a + (b - a) * part;
    Color::from_rgba(one(from.r, to.r), one(from.g, to.g), one(from.b, to.b), one(from.a, to.a))
}

/// Short, so that the window never feels slow.
const FADE: Duration = Duration::from_millis(140);
const SPREAD: Duration = Duration::from_millis(200);
/// Above and below the ground of a tab, and how much of its width the line takes under the pointer.
const TAB_ABOVE: f32 = 1.0;
const TAB_BELOW: f32 = 5.0;
const TAB_LINE: f32 = 2.0;
const TAB_PART: f32 = 0.28;
const SWITCH: Size = Size::new(36.0, 20.0);
/// The space around the knob.
const KNOB: f32 = 3.0;

pub(crate) struct Glow<'a, M> {
    content: Element<'a, M>,
    look: Look,
    press: Option<M>,
    shape: Shape,
}

/// What it does besides.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Plain,
    /// A line of this colour below the tab that is shown.
    Tab(Color, bool),
    /// A knob that goes to the other side: ground, edge and knob, when it is off and when it is on.
    Switch([[Color; 3]; 2], bool),
}

struct State {
    pressed: bool,
    over: bool,
    fade: Way,
    spread: Way,
}

impl<'a, M: 'a> Glow<'a, M> {
    pub(crate) fn new(content: impl Into<Element<'a, M>>, look: Look, press: Option<M>) -> Self {
        Self { content: content.into(), look, press, shape: Shape::Plain }
    }

    pub(crate) fn tab(mut self, line: Color, on: bool) -> Self {
        self.shape = Shape::Tab(line, on);
        self
    }

    /// Off and on: ground, edge, knob.
    pub(crate) fn switch(colors: [[Color; 3]; 2], on: bool, press: M) -> Self {
        let content = iced::widget::Space::new().width(SWITCH.width).height(SWITCH.height).into();
        let look = Look::quiet(Color::TRANSPARENT, [Color::TRANSPARENT; 2]);
        Self { content, look, press: Some(press), shape: Shape::Switch(colors, on) }
    }

    fn is_on(&self) -> bool {
        matches!(self.shape, Shape::Tab(_, true) | Shape::Switch(_, true))
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Glow<'_, M> {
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
        let (fade, spread) = (Way::new(false), Way::new(self.is_on()));
        tree::State::new(State { pressed: false, over: false, fade, spread })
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
        let Some(inner) = layout.children().next() else { return };
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(&mut tree.children[0], inner, renderer, operation);
        });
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
        let on = self.is_on();
        let over = self.press.is_some() && cursor.is_over(layout.bounds());
        let state = tree.state.downcast_mut::<State>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            state.over = over;
            // Both go on, so no short cut between them.
            let more = state.fade.step(over, *now, FADE) | state.spread.step(on, *now, SPREAD);
            if more {
                shell.request_redraw();
            }
            return;
        }
        if state.over != over {
            state.over = over;
            shell.request_redraw();
        }
        let Some(press) = &self.press else { return };
        // Something inside of it took the click.
        if shell.is_event_captured() {
            return;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if over =>
            {
                state.pressed = true;
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. })
                if state.pressed =>
            {
                state.pressed = false;
                if over {
                    shell.publish(press.clone());
                }
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.pressed = false,
            _ => {}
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
        if self.press.is_some() && cursor.is_over(layout.bounds()) {
            return mouse::Interaction::Pointer;
        }
        layout.children().next().map_or_else(Default::default, |inner| {
            self.content.as_widget().mouse_interaction(&tree.children[0], inner, cursor, viewport, renderer)
        })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let (bounds, look) = (layout.bounds(), &self.look);
        let (fade, spread) = (state.fade.eased(), state.spread.eased());
        let mut paint = |bounds: Rectangle, radius: f32, line: Color, color: Color| {
            if color.a == 0.0 && line.a == 0.0 {
                return;
            }
            let border = Border {
                color: line,
                width: if line.a > 0.0 { look.width } else { 0.0 },
                radius: radius.into(),
            };
            renderer
                .fill_quad(renderer::Quad { bounds, border, shadow: Shadow::default(), snap: true }, color);
        };
        let held = state.pressed && state.over;
        let ground = if held { look.down } else { between(look.rest, look.over, fade) };
        match self.shape {
            Shape::Plain => paint(bounds, look.radius, look.line, ground),
            Shape::Tab(line, _) => {
                let height = bounds.height - TAB_ABOVE - TAB_BELOW;
                // The tab that is shown has its line, and needs no ground.
                let ground = ground.scale_alpha(1.0 - spread);
                paint(
                    Rectangle { y: bounds.y + TAB_ABOVE, height, ..bounds },
                    look.radius,
                    look.line,
                    ground,
                );
                let width = bounds.width * (TAB_PART * fade).max(spread);
                if width >= 1.0 {
                    let x = bounds.center_x() - width / 2.0;
                    let y = bounds.y + bounds.height - TAB_LINE;
                    let strong = line.scale_alpha((0.75 * fade).max(spread));
                    let place = Rectangle { x, y, width, height: TAB_LINE };
                    paint(place, TAB_LINE / 2.0, Color::TRANSPARENT, strong);
                }
            }
            Shape::Switch([off, on], _) => {
                let color = |i: usize| between(off[i], on[i], spread);
                paint(bounds, bounds.height / 2.0, color(1), color(0));
                let side = bounds.height - 2.0 * KNOB;
                let way = (bounds.width - bounds.height) * if is_rtl() { 1.0 - spread } else { spread };
                let place =
                    Rectangle::new(bounds.position() + Vector::new(KNOB + way, KNOB), Size::new(side, side));
                paint(place, side / 2.0, Color::TRANSPARENT, color(2));
            }
        }
        let Some(inner) = layout.children().next() else { return };
        let text_color = between(look.ink[0], look.ink[1], fade.max(spread));
        let style = renderer::Style { text_color };
        self.content.as_widget().draw(&tree.children[0], renderer, theme, &style, inner, cursor, viewport);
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

impl<'a, M: Clone + 'a> From<Glow<'a, M>> for Element<'a, M> {
    fn from(glow: Glow<'a, M>) -> Self {
        Element::new(glow)
    }
}

/// Something that opens and closes. Closed, it takes no room and nothing reaches it.
pub(crate) struct Fold<'a, M> {
    pub content: Element<'a, M>,
    pub open: bool,
}

const OPENS: Duration = Duration::from_millis(180);

impl<M> Widget<M, Theme, Renderer> for Fold<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(self.content.as_widget().size().width, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Way>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Way::new(self.open))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> Node {
        let part = tree.state.downcast_ref::<Way>().eased();
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let size = Size::new(child.size().width, (child.size().height * part).round());
        Node::with_children(size, vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let (true, Some(inner)) = (self.open, layout.children().next()) {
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
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && tree.state.downcast_mut::<Way>().step(self.open, *now, OPENS)
        {
            shell.invalidate_layout();
            shell.request_redraw();
        }
        // Windows events must still arrive, or something that fades would stop half way.
        if let (true, Some(inner)) =
            (self.open || matches!(event, Event::Window(_)), layout.children().next())
        {
            let cursor = if self.open && cursor.is_over(layout.bounds()) {
                cursor
            } else {
                mouse::Cursor::Unavailable
            };
            let content = self.content.as_widget_mut();
            content.update(&mut tree.children[0], event, inner, cursor, renderer, clipboard, shell, viewport);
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
        match layout.children().next() {
            Some(inner) if self.open && cursor.is_over(layout.bounds()) => {
                let content = self.content.as_widget();
                content.mouse_interaction(&tree.children[0], inner, cursor, viewport, renderer)
            }
            _ => mouse::Interaction::default(),
        }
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
        let Some(inner) = layout.children().next() else { return };
        let content = self.content.as_widget();
        // Whole, it needs no layer of its own, and the ring of the keyboard may reach over its edge.
        if tree.state.downcast_ref::<Way>().is_at(true) {
            content.draw(&tree.children[0], renderer, theme, style, inner, cursor, viewport);
        } else if let Some(seen) = layout.bounds().intersection(viewport) {
            renderer.with_layer(seen, |renderer| {
                content.draw(&tree.children[0], renderer, theme, style, inner, cursor, &seen);
            });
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
        let inner = layout.children().next().filter(|_| self.open)?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], inner, renderer, viewport, translation)
    }
}

impl<'a, M: 'a> From<Fold<'a, M>> for Element<'a, M> {
    fn from(fold: Fold<'a, M>) -> Self {
        Element::new(fold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_moves_and_then_rests() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut way = Way::new(false);
        assert!(!way.step(false, at(0), FADE), "nothing happens, so nothing is painted");
        assert!(way.step(true, at(1_000), FADE), "the first picture starts the clock");
        assert!(way.eased() == 0.0, "a long rest before doesn't count");
        assert!(way.step(true, at(1_070), FADE));
        assert!((way.eased() - 0.5).abs() < 0.01);
        assert!(way.step(false, at(1_105), FADE), "the pointer left, it goes back from here");
        assert!((way.at - 0.25).abs() < 0.01);
        assert!(way.step(false, at(1_500), FADE));
        assert!(!way.step(false, at(1_516), FADE) && way.is_at(false), "then it rests");
    }

    #[test]
    fn what_is_not_there_has_no_colour() {
        let half = between(Color::TRANSPARENT, Color::WHITE.scale_alpha(0.1), 0.5);
        assert!(half.r == 1.0 && (half.a - 0.05).abs() < 0.001, "it fades in white, not grey");
    }
}
