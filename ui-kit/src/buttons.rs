//! Everything that is pressed: buttons, one of several, tabs.
use iced::widget::text::IntoFragment;
use iced::widget::{Row, button, column, container, row, tooltip};
use iced::{Alignment, Color, Element, Length, Padding};

use crate::cut::REST;
use crate::focus::{Focus, is_press};
use crate::glow::{Glow, Look};
use crate::icons::{Icon, icon};
use crate::mirror::is_rtl;
use crate::tokens::{RADIUS, dim, gap, inside};
use crate::ui::{Kind, PAGE_SIDE, Ui, quad};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// The one thing most people came for.
    Main,
    Plain,
    Quiet,
    Danger,
    /// One of several that may be on together.
    Chosen,
}

const OFF: f32 = 0.45;

impl Ui {
    /// Reached with Tab, pressed with Enter and Space.
    pub(crate) fn pressable<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        press: Option<M>,
    ) -> Element<'a, M> {
        match press {
            Some(message) => {
                let on_key = move |key: &_| is_press(key).then(|| message.clone());
                Focus::new(content, self.t.accent, RADIUS, on_key).into()
            }
            None => content.into(),
        }
    }

    fn button_ink(self, look: Button, on: bool) -> Color {
        let ink = match look {
            Button::Main => self.t.on_primary,
            Button::Plain | Button::Chosen => self.t.fg,
            Button::Quiet => self.t.fg_2,
            Button::Danger => self.t.bad,
        };
        if on { ink } else { ink.scale_alpha(OFF) }
    }

    fn button_look(self, look: Button, on: bool) -> Look {
        let t = self.t;
        let fade = if on { 1.0 } else { OFF };
        let line = match look {
            Button::Main => t.primary,
            Button::Plain => t.edge,
            Button::Quiet => Color::TRANSPARENT,
            Button::Chosen => t.accent,
            Button::Danger => t.bad.scale_alpha(0.38),
        };
        let (rest, over, down) = match look {
            Button::Main => (t.primary, t.primary.scale_alpha(0.9), t.primary.scale_alpha(0.8)),
            Button::Chosen => (t.soft, t.soft, t.soft),
            Button::Danger => (Color::TRANSPARENT, t.bad.scale_alpha(0.12), t.bad.scale_alpha(0.2)),
            Button::Plain | Button::Quiet => (Color::TRANSPARENT, t.hover, t.edge),
        };
        // Quiet ones get louder under the pointer.
        let ink = self.button_ink(look, on);
        let loud = if look == Button::Quiet && on { t.fg } else { ink };
        Look {
            rest: rest.scale_alpha(fade),
            over,
            down,
            line: line.scale_alpha(fade),
            width: 1.0,
            ink: [ink, loud],
            radius: RADIUS,
        }
    }

    /// One of several that stand side by side. The one that is on has its own ground.
    fn part<'a, M: Clone + 'a>(
        self,
        words: impl IntoFragment<'a>,
        on: bool,
        (height, radius): (f32, f32),
        press: M,
    ) -> Element<'a, M> {
        let t = self.t;
        let face = container(self.line(words, Kind::SmallMedium, None)).padding([0, 12]).center_y(height);
        let look = if on {
            Look { rest: t.raised, line: t.edge, radius, ..Look::quiet(t.raised, [t.fg, t.fg]) }
        } else {
            Look { radius, ..Look::quiet(t.hover, [t.fg_2, t.fg]) }
        };
        self.pressable(Glow::new(face, look, Some(press.clone())), Some(press))
    }

    fn sized<'a, M: Clone + 'a>(
        self,
        look: Button,
        glyph: Option<Icon>,
        words: impl IntoFragment<'a>,
        press: Option<M>,
        (width, height, side): (Length, f32, f32),
    ) -> Element<'a, M> {
        let inside = Row::new()
            .push(glyph.map(|g| icon(g, dim::ICON, None)))
            .push(self.line(words, Kind::Control, None))
            .spacing(8)
            .align_y(Alignment::Center);
        let face = container(inside).padding([0.0, side + 1.0]).center_x(width).center_y(height);
        let look = self.button_look(look, press.is_some());
        self.pressable(Glow::new(face, look, press.clone()), press)
    }

    /// As wide as its share of the line, and lower than the others.
    pub fn button_wide<'a, M: Clone + 'a>(
        self,
        look: Button,
        words: impl IntoFragment<'a>,
        press: Option<M>,
    ) -> Element<'a, M> {
        self.sized(look, None, words, press, (Length::Fill, 30.0, 0.0))
    }

    pub fn button<'a, M: Clone + 'a>(
        self,
        look: Button,
        glyph: Option<Icon>,
        words: impl IntoFragment<'a>,
        press: Option<M>,
    ) -> Element<'a, M> {
        self.sized(look, glyph, words, press, (Length::Shrink, dim::CONTROL, 14.0))
    }

    /// Buttons that share the whole width. Longer words get more of it.
    pub fn button_grow<'a, M: Clone + 'a>(
        self,
        look: Button,
        glyph: Icon,
        words: String,
        press: Option<M>,
    ) -> Element<'a, M> {
        let portion = Length::FillPortion(words.chars().count() as u16 + 13);
        self.sized(look, Some(glyph), words, press, (portion, dim::CONTROL, 0.0))
    }

    /// A square button without words. `label` is shown when the pointer rests on it.
    pub fn icon_button<'a, M: Clone + 'a>(
        self,
        look: Button,
        glyph: Icon,
        label: &'a str,
        side: f32,
        press: Option<M>,
    ) -> Element<'a, M> {
        let look = self.button_look(look, press.is_some());
        let face = Glow::new(container(icon(glyph, dim::ICON, None)).center(side), look, press.clone());
        self.hint(self.pressable(face, press), label)
    }

    pub(crate) fn hint<'a, M: 'a>(
        self,
        content: Element<'a, M>,
        label: impl IntoFragment<'a>,
    ) -> Element<'a, M> {
        let t = self.t;
        let words = container(self.text(label, Kind::Micro, t.fg)).padding([5, 9]).max_width(460);
        tooltip(content, words.style(move |_| quad(t.raised, t.edge, RADIUS)), tooltip::Position::Bottom)
            .gap(6)
            .delay(REST)
            .into()
    }

    /// One of several, side by side.
    pub fn choice<'a, M: Clone + 'a>(self, parts: Vec<(String, bool, M)>) -> Element<'a, M> {
        let t = self.t;
        let parts =
            parts.into_iter().map(|(words, on, press)| self.part(words, on, (28.0, inside(3.0)), press));
        container(Row::with_children(parts).spacing(gap::HAIR).wrap())
            .padding(3)
            .style(move |_| quad(t.sunk, t.line, RADIUS))
            .into()
    }

    /// The parts of a page, with a line under the one that is shown.
    pub fn page_tabs<'a, M: Clone + 'a>(self, parts: Vec<(&'a str, bool, M)>) -> Element<'a, M> {
        let t = self.t;
        let parts = parts.into_iter().map(|(words, on, press)| {
            let words = container(self.line(words, Kind::SmallMedium, None))
                .padding(Padding::from([0, 13]).bottom(4));
            let look = Look::quiet(t.hover, [t.fg_2, t.fg]);
            let tab = Glow::new(words.center_y(38), look, Some(press.clone())).tab(t.accent, on);
            self.pressable(tab, Some(press))
        });
        let all = column![Row::with_children(parts).spacing(gap::HAIR), self.rule()];
        // The space at the right of a page belongs to its bar.
        container(all).padding(Padding::ZERO.right(PAGE_SIDE)).into()
    }

    /// Small tabs inside a card.
    pub fn tabs<'a, M: Clone + 'a>(self, parts: Vec<(&'a str, bool, M)>) -> Element<'a, M> {
        let parts = parts
            .into_iter()
            .map(|(words, on, press)| self.part(words, on, (dim::SMALL_CONTROL, RADIUS), press));
        Row::with_children(parts).spacing(gap::XS).into()
    }

    /// The way back: pages before this one, and this one.
    pub fn crumbs<'a, M: Clone + 'a>(self, before: &'a str, press: M, here: String) -> Element<'a, M> {
        let t = self.t;
        let back = button(self.line(before, Kind::Small, t.fg_2))
            .padding(0)
            .on_press(press.clone())
            .style(|_, _| button::Style::default());
        row![
            self.pressable(back, Some(press)),
            icon(if is_rtl() { Icon::ArrowLeft } else { Icon::Arrow }, 12.0, t.fg_3),
            self.cut(here, Kind::SmallStrong, t.fg)
        ]
        .spacing(gap::S)
        .align_y(Alignment::Center)
        .into()
    }

    /// Words that open something.
    pub fn link<'a, M: Clone + 'a>(self, words: String, press: M) -> Element<'a, M> {
        let face = button(self.cut(words, Kind::Small, self.t.accent))
            .padding(Padding::ZERO)
            .on_press(press.clone())
            .style(|_, _| button::Style::default());
        self.pressable(face, Some(press))
    }
}
