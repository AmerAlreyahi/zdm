//! One line of text that ends in "…" when the place is too narrow. All of it shows when the pointer rests on it.
use std::time::{Duration, Instant};

use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::text::paragraph::Plain;
use iced::advanced::text::{Paragraph as _, Renderer as _, Shaping, Wrapping};
use iced::advanced::widget::{Operation, Tree, text, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse, overlay, renderer};
use iced::{
    Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Shadow, Size, Theme, Vector, window,
};

use crate::tokens::{RADIUS, Tokens};
use crate::ui::Kind;

type Paragraph = <Renderer as iced::advanced::text::Renderer>::Paragraph;

/// How long the pointer rests before something more shows.
pub(crate) const REST: Duration = Duration::from_millis(500);

/// What the window tells an operation that asks: these words had to be shortened, though they should be read as a whole.
#[derive(Debug)]
pub struct Shortened(pub String);

pub(crate) struct Cut {
    words: String,
    kind: Kind,
    /// None is the one of what it lies in.
    color: Option<Color>,
    t: Tokens,
    /// Words of ZDM itself. They must have room; a name that somebody gave may be cut.
    whole: bool,
    /// Something around it shows all of it.
    told: bool,
}

#[derive(Default)]
struct State {
    paragraph: Plain<Paragraph>,
    /// What the width was last worked out for, so that it happens once.
    asked: (String, f32),
    shown: String,
    /// The pointer has been on it since then.
    over: Option<Instant>,
    tells: bool,
    all: Plain<Paragraph>,
}

impl Cut {
    pub(crate) fn new(words: String, kind: Kind, color: impl Into<Option<Color>>, t: Tokens) -> Self {
        Self { words, kind, color: color.into(), t, whole: false, told: false }
    }

    pub(crate) fn whole(self) -> Self {
        Self { whole: true, ..self }
    }

    pub(crate) fn told(self) -> Self {
        Self { told: true, ..self }
    }

    fn lay(&self, paragraph: &mut Plain<Paragraph>, renderer: &Renderer, words: &str) -> f32 {
        let (font, size, line) = self.kind.face();
        let format = text::Format {
            size: Some(size.into()),
            font: Some(font),
            line_height: iced::widget::text::LineHeight::Absolute(line.into()),
            wrapping: Wrapping::None,
            shaping: Shaping::Auto,
            ..text::Format::default()
        };
        let free = Limits::new(Size::ZERO, Size::INFINITE);
        text::layout(paragraph, renderer, &free, words, format);
        paragraph.min_bounds().width
    }
}

/// The longest start of `words` for which `fits` says yes, with an ellipsis behind it.
fn shorten(words: &str, mut fits: impl FnMut(&str) -> bool) -> String {
    let ends: Vec<usize> = words.char_indices().map(|(i, _)| i).collect();
    let with = |n: usize| format!("{}…", words[..ends[n]].trim_end());
    let (mut low, mut high) = (0, ends.len());
    while low + 1 < high {
        let middle = usize::midpoint(low, high);
        if fits(&with(middle)) { low = middle } else { high = middle }
    }
    if ends.is_empty() { String::new() } else { with(low) }
}

impl<M> Widget<M, Theme, Renderer> for Cut {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &Limits) -> Node {
        let state = tree.state.downcast_mut::<State>();
        let room = limits.max().width;
        if state.asked.0 != self.words || state.asked.1.to_bits() != room.to_bits() {
            let mut trial = Plain::default();
            state.shown = if self.lay(&mut trial, renderer, &self.words) <= room + 0.5 {
                self.words.clone()
            } else {
                shorten(&self.words, |part| self.lay(&mut trial, renderer, part) <= room)
            };
            state.asked = (self.words.clone(), room);
        }
        let shown = std::mem::take(&mut state.shown);
        let width = self.lay(&mut state.paragraph, renderer, &shown);
        state.shown = shown;
        let (_, _, line) = self.kind.face();
        Node::new(limits.resolve(Length::Shrink, Length::Shrink, Size::new(width.min(room), line)))
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, _: &Renderer, operation: &mut dyn Operation) {
        operation.text(None, layout.bounds(), &self.words);
        if self.whole && tree.state.downcast_ref::<State>().shown != self.words {
            operation.custom(None, layout.bounds(), &mut Shortened(self.words.clone()));
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let now = match event {
            Event::Window(window::Event::RedrawRequested(now)) => *now,
            Event::Mouse(_) => Instant::now(),
            _ => return,
        };
        let state = tree.state.downcast_mut::<State>();
        let seen = layout.bounds().intersection(viewport);
        let over = !self.told && state.shown != self.words && seen.is_some_and(|seen| cursor.is_over(seen));
        let pressed = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));
        if !over || pressed {
            state.over = None;
        } else if state.over.is_none() {
            state.over = Some(now);
            shell.request_redraw_at(now + REST);
        }
        let tells = state.over.is_some_and(|since| now.saturating_duration_since(since) >= REST);
        if tells != state.tells {
            state.tells = tells;
            shell.invalidate_layout();
            shell.request_redraw();
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _: &Renderer,
        _: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        let place = layout.bounds() + translation;
        let all = All { words: &self.words, paragraph: &mut state.all, place, t: self.t };
        state.tells.then(|| overlay::Element::new(Box::new(all)))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let paragraph = tree.state.downcast_ref::<State>().paragraph.raw();
        let bounds = layout.bounds();
        renderer.fill_paragraph(
            paragraph,
            bounds.anchor(paragraph.min_bounds(), paragraph.align_x(), paragraph.align_y()),
            self.color.unwrap_or(style.text_color),
            *viewport,
        );
    }
}

/// All of the words, in as many lines as they need.
struct All<'a> {
    words: &'a str,
    paragraph: &'a mut Plain<Paragraph>,
    /// The line that was too short for them.
    place: Rectangle,
    t: Tokens,
}

impl<M> overlay::Overlay<M, Theme, Renderer> for All<'_> {
    fn layout(&mut self, renderer: &Renderer, window: Size) -> Node {
        const SIDE: Size = Size::new(9.0, 5.0);
        const MOST: f32 = 460.0;
        const APART: f32 = 6.0;
        let (font, size, line) = Kind::Micro.face();
        let format = text::Format {
            size: Some(size.into()),
            font: Some(font),
            line_height: iced::widget::text::LineHeight::Absolute(line.into()),
            wrapping: Wrapping::WordOrGlyph,
            shaping: Shaping::Auto,
            ..text::Format::default()
        };
        let room = Limits::new(Size::ZERO, Size::new(MOST.min(window.width - 40.0), f32::INFINITY));
        text::layout(self.paragraph, renderer, &room, self.words, format);
        let words = self.paragraph.min_bounds();
        let words = Node::new(words).move_to(Point::new(SIDE.width, SIDE.height));
        let size = words.size() + SIDE * 2.0;
        let under = self.place.y + self.place.height + APART;
        let fits = under + size.height <= window.height;
        let y = if fits { under } else { (self.place.y - APART - size.height).max(0.0) };
        let x = self.place.x.min(window.width - size.width - APART).max(APART);
        Node::with_children(size, vec![words]).move_to(Point::new(x, y))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        let border = Border { color: self.t.edge, width: 1.0, radius: RADIUS.into() };
        let ground = renderer::Quad { bounds, border, shadow: Shadow::default(), snap: false };
        renderer.fill_quad(ground, self.t.raised);
        let Some(words) = layout.children().next() else { return };
        renderer.fill_paragraph(self.paragraph.raw(), words.bounds().position(), self.t.fg, bounds);
    }
}

impl<'a, M: 'a> From<Cut> for Element<'a, M> {
    fn from(cut: Cut) -> Self {
        Element::new(cut)
    }
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn keeps_as_much_as_fits() {
        let six = |s: &str| s.chars().count() <= 6;
        assert_eq!(shorten("ubuntu-26.04.iso", six), "ubunt…");
        assert_eq!(shorten("ab cd ef", |s| s.chars().count() <= 4), "ab…", "no space before the dots");
        assert_eq!(shorten("abc", |_| false), "…");
        assert_eq!(shorten("", |_| false), "");
    }
}
