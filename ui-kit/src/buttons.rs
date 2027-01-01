//! Everything that is pressed: buttons, one of several, tabs.
use std::time::Duration;

use iced::widget::text::IntoFragment;
use iced::widget::{Row, button, container, row, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

use crate::focus::{Focus, is_press};
use crate::icons::{Icon, icon};
use crate::mirror::is_rtl;
use crate::tokens::{RADIUS, Tokens, dim, gap};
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

fn tick_box(t: Tokens, on: bool, marked: bool) -> container::Style {
    let line = if on || marked { t.accent } else { t.fg_3 };
    container::Style {
        background: on.then_some(t.accent.into()),
        border: Border { color: line, width: 1.5, radius: 5.0.into() },
        ..container::Style::default()
    }
}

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

    fn button_style(
        self,
        look: Button,
        radius: f32,
    ) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
        let t = self.t;
        move |_, status| {
            let fade = if status == button::Status::Disabled { OFF } else { 1.0 };
            let line = match look {
                Button::Main => t.primary,
                Button::Plain => t.edge,
                Button::Quiet => Color::TRANSPARENT,
                Button::Chosen => t.accent,
                Button::Danger => t.bad.scale_alpha(0.38),
            };
            let ground = match (look, status) {
                (Button::Main, button::Status::Hovered) => Some(t.primary.scale_alpha(0.92)),
                (Button::Main, button::Status::Pressed) => Some(t.primary.scale_alpha(0.82)),
                (Button::Main, _) => Some(t.primary),
                (Button::Chosen, _) => Some(t.soft),
                (_, button::Status::Hovered) => Some(t.hover),
                (_, button::Status::Pressed) => Some(t.edge),
                _ => None,
            };
            button::Style {
                background: ground.map(|c| Background::Color(c.scale_alpha(fade))),
                border: Border { color: line.scale_alpha(fade), width: 1.0, radius: radius.into() },
                ..button::Style::default()
            }
        }
    }

    fn sized<'a, M: Clone + 'a>(
        self,
        look: Button,
        glyph: Option<Icon>,
        words: impl IntoFragment<'a>,
        press: Option<M>,
        (width, height, side): (Length, f32, f32),
    ) -> Element<'a, M> {
        let ink = self.button_ink(look, press.is_some());
        let inside = Row::new()
            .push(glyph.map(|g| icon(g, dim::ICON, ink)))
            .push(self.text(words, Kind::Control, ink))
            .spacing(8)
            .align_y(Alignment::Center);
        let face = button(container(inside).center_x(width).center_y(Length::Fill))
            .padding([0.0, side + 1.0])
            .width(width)
            .height(height)
            .on_press_maybe(press.clone())
            .style(self.button_style(look, RADIUS));
        self.pressable(face, press)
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
        let ink = self.button_ink(look, press.is_some());
        let face = button(container(icon(glyph, dim::ICON, ink)).center(Length::Fill))
            .padding(0)
            .width(side)
            .height(side)
            .on_press_maybe(press.clone())
            .style(self.button_style(look, RADIUS));
        self.hint(self.pressable(face, press), label)
    }

    pub(crate) fn hint<'a, M: 'a>(self, content: Element<'a, M>, label: &'a str) -> Element<'a, M> {
        let t = self.t;
        let words = container(self.text(label, Kind::Micro, t.fg)).padding([5, 9]);
        tooltip(content, words.style(move |_| quad(t.raised, t.edge, 8.0)), tooltip::Position::Bottom)
            .gap(6)
            .delay(Duration::from_millis(500))
            .into()
    }

    /// One of a few answers that share the line. Enter takes the filled one, and the window moves that with the arrow
    /// keys, so they aren't reached with Tab like other buttons.
    pub fn answer<'a, M: Clone + 'a>(self, words: &'a str, filled: bool, press: M) -> Element<'a, M> {
        let t = self.t;
        let look = if filled { Button::Main } else { Button::Plain };
        let style = self.button_style(look, RADIUS);
        let words = container(self.text(words, Kind::Control, self.button_ink(look, true)));
        button(words.center(Length::Fill))
            .padding(0)
            .width(Length::Fill)
            .height(dim::ANSWER)
            .on_press(press)
            .style(move |theme, status| {
                let style = style(theme, status);
                let ground = match status {
                    _ if filled => return style,
                    button::Status::Hovered => t.line,
                    button::Status::Pressed => t.edge,
                    _ => t.hover,
                };
                button::Style { background: Some(ground.into()), ..style }
            })
            .into()
    }

    /// A box to tick, and its words. The arrow keys of the window come here too, and it says so when they do.
    pub fn also<'a, M: Clone + 'a>(
        self,
        words: impl Into<String>,
        on: bool,
        marked: bool,
        press: M,
    ) -> Element<'a, M> {
        let t = self.t;
        let words = self.cut(words, Kind::Small, if marked { t.fg } else { t.fg_2 });
        let mark = on.then(|| icon(Icon::Check, 14.0, t.bg));
        let tick = container(Row::new().push(mark)).center(17).style(move |_| tick_box(t, on, marked));
        let inside = row![tick, words].spacing(gap::M).align_y(Alignment::Center);
        button(inside).padding(0).on_press(press).style(|_, _| button::Style::default()).into()
    }

    /// One of several, side by side.
    pub fn choice<'a, M: Clone + 'a>(self, parts: Vec<(String, bool, M)>) -> Element<'a, M> {
        let t = self.t;
        let parts = parts.into_iter().map(|(words, on, press)| {
            let ink = if on { t.fg } else { t.fg_2 };
            let face = button(container(self.text(words, Kind::SmallMedium, ink)).center_y(Length::Fill))
                .padding([0, 12])
                .height(28)
                .on_press(press.clone())
                .style(move |_, status| button::Style {
                    background: match (on, status) {
                        (true, _) => Some(t.raised.into()),
                        (false, button::Status::Hovered | button::Status::Pressed) => Some(t.hover.into()),
                        _ => None,
                    },
                    border: Border {
                        color: if on { t.edge } else { Color::TRANSPARENT },
                        width: 1.0,
                        radius: RADIUS.into(),
                    },
                    ..button::Style::default()
                });
            self.pressable(face, Some(press))
        });
        container(Row::with_children(parts).spacing(gap::HAIR))
            .padding(3)
            .style(move |_| quad(t.sunk, t.line, RADIUS))
            .into()
    }

    /// The parts of a page, with a line under the one that is shown.
    pub fn page_tabs<'a, M: Clone + 'a>(self, parts: Vec<(&'a str, bool, M)>) -> Element<'a, M> {
        let t = self.t;
        let parts = parts.into_iter().map(|(words, on, press)| {
            let ink = if on { t.fg } else { t.fg_2 };
            let line = container(iced::widget::Space::new()).width(Length::Fill).height(2);
            let line =
                line.style(move |_| container::background(if on { t.accent } else { Color::TRANSPARENT }));
            let words = container(self.text(words, Kind::SmallMedium, ink)).padding([0, 13]).center_y(34);
            let face = button(iced::widget::column![words, line].width(Length::Shrink)).padding(0);
            let face = face.on_press(press.clone()).style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                    .then_some(t.hover.into()),
                ..button::Style::default()
            });
            self.pressable(face, Some(press))
        });
        let all = iced::widget::column![Row::with_children(parts).spacing(gap::HAIR), self.rule()];
        // The space at the right of a page belongs to its bar.
        container(all).padding(iced::Padding::ZERO.right(PAGE_SIDE)).into()
    }

    /// Small tabs inside a card.
    pub fn tabs<'a, M: Clone + 'a>(self, parts: Vec<(&'a str, bool, M)>) -> Element<'a, M> {
        let t = self.t;
        let parts = parts.into_iter().map(|(words, on, press)| {
            let ink = if on { t.fg } else { t.fg_2 };
            let face = button(container(self.text(words, Kind::SmallMedium, ink)).center_y(Length::Fill))
                .padding([0, 12])
                .height(dim::SMALL_CONTROL)
                .on_press(press.clone())
                .style(move |_, status| button::Style {
                    background: match (on, status) {
                        (true, _) => Some(t.raised.into()),
                        (false, button::Status::Hovered | button::Status::Pressed) => Some(t.hover.into()),
                        _ => None,
                    },
                    border: Border::default().rounded(8),
                    ..button::Style::default()
                });
            self.pressable(face, Some(press))
        });
        Row::with_children(parts).spacing(gap::XS).into()
    }

    /// The way back: pages before this one, and this one.
    pub fn crumbs<'a, M: Clone + 'a>(self, before: &'a str, press: M, here: String) -> Element<'a, M> {
        let t = self.t;
        let back = button(self.text(before, Kind::Small, t.fg_2))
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
