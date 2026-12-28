//! A theme as a small picture of the window.
use iced::widget::text::LineHeight;
use iced::widget::{Column, Space, button, column, container, row, text};
use iced::{Alignment, Border, Color, Element, Font, Length, Padding, font::Weight};

use crate::icons::{Icon, icon, logo};
use crate::themes::Theme;
use crate::tokens::{RADIUS, Tokens, gap};
use crate::ui::{Kind, Tone, Ui, quad};
use crate::{SANS, SERIF, sans};

fn small<'a, M: 'a>(words: &'a str, font: Font, px: f32, color: Color) -> Element<'a, M> {
    text(words).font(font).size(px).line_height(LineHeight::Relative(1.2)).color(color).into()
}

fn block<'a, M: 'a>(width: f32, height: f32, color: Color) -> Element<'a, M> {
    container(Space::new().width(width).height(height))
        .style(move |_| container::background(color).border(Border::default().rounded(height / 2.0)))
        .into()
}

/// The window in the colours of `t`.
fn picture<'a, M: 'a>(t: Tokens, name: &'a str, page: &'a str) -> Element<'a, M> {
    let inner = Ui { t };
    let bar = row![logo(10.0), small(name, sans(Weight::Semibold), 9.0, t.fg)].spacing(4);
    let here = container(small(page, sans(Weight::Medium), 7.5, t.fg)).padding([0, 8]).center_y(15);
    let here = here
        .width(Length::Fill)
        .style(move |_| container::background(t.soft).border(Border::default().rounded(4)));
    let grey = t.fg_3.scale_alpha(0.45);
    let others = [24.0, 29.0, 18.0, 26.0].map(|w| container(block(w, 3.0, grey)).padding([0, 4]).into());
    let side =
        column![here, Column::with_children(others).spacing(7)].spacing(7).width(Length::FillPortion(23));
    let line = |name: &'a str, part: f32, tone: Tone| -> Element<'a, M> {
        let inside = column![
            small(name, SANS, 9.0, t.fg),
            Space::new().height(Length::Fill),
            inner.progress(part, 3.0, tone)
        ];
        container(inside)
            .padding([5, 9])
            .height(Length::Fill)
            .width(Length::Fill)
            .style(move |_| quad(t.card, t.edge, 4.0))
            .into()
    };
    let figure = row![
        small("48.2", SERIF, 27.0, t.fg),
        container(small("MB/s", SANS, 9.0, t.fg_3)).padding(Padding::ZERO.bottom(5))
    ];
    let sheet = column![
        figure.spacing(3).align_y(Alignment::End),
        line("ubuntu-26.04", 0.79, Tone::Plain),
        line("blender-5.0", 0.41, Tone::Plain),
        line("krita-6.0", 1.0, Tone::Good),
    ];
    let sheet = container(sheet.spacing(6))
        .padding(Padding::from([8, 11]))
        .width(Length::FillPortion(77))
        .height(Length::Fill)
        .style(move |_| container::background(t.panel).border(Border::default().rounded(6)));
    let body = row![side, sheet].spacing(4).height(Length::Fill);
    let window = column![container(bar.align_y(Alignment::Center)).padding([0, 8]).center_y(16), body];
    container(window)
        .padding(Padding { top: 1.0, right: 4.0, bottom: 4.0, left: 4.0 })
        .width(Length::Fill)
        .height(172)
        .style(move |_| quad(t.bg, t.edge, RADIUS))
        .into()
}

impl Ui {
    /// One theme to choose, with its picture, name and a mark.
    pub fn swatch<'a, M: Clone + 'a>(
        self,
        theme: &'static Theme,
        about: String,
        name: &'a str,
        page: &'a str,
        on: bool,
        press: M,
    ) -> Element<'a, M> {
        let t = self.t;
        let mark: Element<'a, M> = if on { icon(Icon::Check, 11.0, t.bg) } else { Space::new().into() };
        let mark = container(mark).center(18).style(move |_| {
            let (ground, line) = if on { (t.accent, t.accent) } else { (Color::TRANSPARENT, t.edge) };
            quad(ground, line, 9.0)
        });
        let words = row![
            self.text(theme.name, Kind::Name, t.fg),
            container(self.text(about, Kind::Micro, t.fg_3)).width(Length::Fill),
            mark,
        ];
        let words = container(words.spacing(9).align_y(Alignment::Center)).padding([0, 4]);
        // The ring of the chosen one stands a little outside of the picture.
        let ring = move |status| match (on, status) {
            (true, _) => t.accent,
            (false, button::Status::Hovered) => t.edge,
            _ => Color::TRANSPARENT,
        };
        let face = button(picture(Tokens::from(theme), name, page)).padding(4).on_press(press.clone()).style(
            move |_, status| button::Style {
                border: Border { color: ring(status), width: 2.0, radius: (RADIUS + 4.0).into() },
                ..button::Style::default()
            },
        );
        column![self.pressable(face, Some(press)), words].spacing(gap::S).width(Length::Fill).into()
    }
}
