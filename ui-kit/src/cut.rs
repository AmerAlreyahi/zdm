//! One line of text that ends in "…" when the place is too narrow.
use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::text::paragraph::Plain;
use iced::advanced::text::{Paragraph as _, Renderer as _, Shaping, Wrapping};
use iced::advanced::widget::{Operation, Tree, text, tree};
use iced::advanced::{Widget, mouse, renderer};
use iced::{Color, Element, Length, Rectangle, Renderer, Size, Theme};

use crate::ui::Kind;

type Paragraph = <Renderer as iced::advanced::text::Renderer>::Paragraph;

pub(crate) struct Cut {
    words: String,
    kind: Kind,
    /// None is the one of what it lies in.
    color: Option<Color>,
}

#[derive(Default)]
struct State {
    paragraph: Plain<Paragraph>,
    /// What the width was last worked out for, so that it happens once.
    asked: (String, f32),
    shown: String,
}

impl Cut {
    pub(crate) fn new(words: String, kind: Kind, color: impl Into<Option<Color>>) -> Self {
        Self { words, kind, color: color.into() }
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

    fn operate(&mut self, _: &mut Tree, layout: Layout<'_>, _: &Renderer, operation: &mut dyn Operation) {
        operation.text(None, layout.bounds(), &self.words);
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
