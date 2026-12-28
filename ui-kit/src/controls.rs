//! Checkbox, switch, progress and the slider.
use iced::keyboard::{Key, key::Named};
use iced::widget::{Space, button, canvas, container, progress_bar, row, slider, stack};
use iced::{Border, Color, Element, Length, Padding};

use crate::draw::Track;
use crate::focus::Focus;
use crate::icons::{Icon, icon};
use crate::mirror::is_rtl;
use crate::tokens::{RADIUS, gap};
use crate::ui::{Kind, Tone, Ui};

/// A share of the width. A share of nothing would take all the room, so it is left out.
fn portion(share: f32) -> Option<Length> {
    let share = (share * 1000.0) as u16;
    (share > 0).then_some(Length::FillPortion(share))
}

impl Ui {
    pub fn checkbox<'a, M: Clone + 'a>(self, on: bool, press: M) -> Element<'a, M> {
        let t = self.t;
        let mark: Element<'a, M> = if on { icon(Icon::Check, 14.0, t.bg) } else { Space::new().into() };
        let face = button(container(mark).center(Length::Fill))
            .padding(0)
            .width(17)
            .height(17)
            .on_press(press.clone())
            .style(move |_, status| button::Style {
                background: on.then_some(t.accent.into()),
                border: Border {
                    color: match (on, status) {
                        (true, _) => t.accent,
                        (false, button::Status::Hovered) => t.fg_3,
                        _ => t.edge,
                    },
                    width: 1.5,
                    radius: 5.0.into(),
                },
                ..button::Style::default()
            });
        self.pressable(face, Some(press))
    }

    pub fn switch<'a, M: Clone + 'a>(self, on: bool, press: M) -> Element<'a, M> {
        let t = self.t;
        let knob = container(Space::new()).width(14).height(14).style(move |_| container::Style {
            background: Some(if on { t.accent } else { t.fg_3 }.into()),
            border: Border::default().rounded(7),
            ..container::Style::default()
        });
        let place = container(knob)
            .padding(Padding::from(3).left(if on { 19 } else { 3 }))
            .width(Length::Fill)
            .height(Length::Fill);
        let face =
            button(place).padding(0).width(36).height(20).on_press(press.clone()).style(move |_, _| {
                button::Style {
                    background: Some(if on { t.soft } else { t.sunk }.into()),
                    border: Border {
                        color: if on { t.accent } else { t.edge },
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..button::Style::default()
                }
            });
        self.pressable(face, Some(press))
    }

    /// How far something is. `Tone::Plain` runs, `Tone::Quiet` stands still, the others say how it went.
    pub(crate) fn progress<'a, M: 'a>(self, part: f32, height: f32, tone: Tone) -> Element<'a, M> {
        let t = self.t;
        let bar = if tone == Tone::Plain { t.accent } else { self.tone(tone) };
        // A bar that stands still is paler, like everything that is off.
        let fade = if tone == Tone::Quiet { 0.45 } else { 1.0 };
        if is_rtl() {
            let (ground, bar) = (t.edge.scale_alpha(fade), bar.scale_alpha(fade));
            let round = move |color: Color| {
                move |_: &iced::Theme| container::Style {
                    background: Some(color.into()),
                    border: Border::default().rounded(height / 2.0),
                    ..container::Style::default()
                }
            };
            let part = part.clamp(0.0, 1.0);
            let full =
                portion(part).map(|w| container(Space::new()).width(w).height(height).style(round(bar)));
            let left = portion(1.0 - part).map(|w| Space::new().width(w));
            let ground = container(Space::new()).width(Length::Fill).height(height).style(round(ground));
            return stack![ground, row![].push(full).push(left)].into();
        }
        progress_bar(0.0..=1.0, part)
            .girth(height)
            .style(move |_| progress_bar::Style {
                background: t.edge.scale_alpha(fade).into(),
                bar: bar.scale_alpha(fade).into(),
                border: Border::default().rounded(height / 2.0),
            })
            .into()
    }

    /// The bar of a row, of the summary, and the thin one of a connection.
    pub fn bar<'a, M: 'a>(self, part: f32, tone: Tone) -> Element<'a, M> {
        self.progress(part, 6.0, tone)
    }

    pub fn row_bar<'a, M: 'a>(self, part: f32, tone: Tone) -> Element<'a, M> {
        self.progress(part, 5.0, tone)
    }

    pub fn thick_bar<'a, M: 'a>(self, part: f32, tone: Tone) -> Element<'a, M> {
        self.progress(part, 12.0, tone)
    }

    pub fn thin_bar<'a, M: 'a>(self, part: f32) -> Element<'a, M> {
        self.progress(part, 4.0, Tone::Plain)
    }

    /// A connection at work: a bar with a head where the bytes arrive.
    pub fn lane<'a, M: 'a>(self, part: f32, running: bool) -> Element<'a, M> {
        let t = self.t;
        let part = part.clamp(0.0, 1.0);
        let bar = container(self.progress(part, 7.0, if running { Tone::Plain } else { Tone::Quiet }));
        let bar = bar.center_y(13);
        if !running || part >= 1.0 {
            return bar.into();
        }
        let head = container(Space::new().width(13).height(13)).style(move |_| container::Style {
            background: Some(t.fg.into()),
            border: Border { color: t.accent, width: 3.5, radius: 6.5.into() },
            ..container::Style::default()
        });
        let space = |x: f32| portion(x).map(|width| Space::new().width(width));
        stack![bar, row![].push(space(part)).push(head).push(space(1.0 - part))].into()
    }

    /// The scale below a thick bar.
    pub fn scale<'a, M: 'a>(self) -> Element<'a, M> {
        let mut marks = row![];
        for (i, words) in ["0%", "25%", "50%", "75%", "100%"].into_iter().enumerate() {
            marks = marks.push((i > 0).then(|| Space::new().width(Length::Fill)));
            marks = marks.push(self.text(words, Kind::Micro, self.t.fg_3));
        }
        marks.into()
    }

    /// Whole numbers from `low` to `high`.
    pub fn slider<'a, M: Clone + 'a>(
        self,
        low: u8,
        high: u8,
        value: u8,
        on_change: impl Fn(u8) -> M + 'a,
    ) -> Element<'a, M> {
        let part = f32::from(value - low) / f32::from(high - low);
        let track = canvas(Track { part, t: self.t }).width(Length::Fill).height(20);
        let clear = |_: &iced::Theme, _| slider::Style {
            rail: slider::Rail {
                backgrounds: (Color::TRANSPARENT.into(), Color::TRANSPARENT.into()),
                width: 4.0,
                border: Border::default(),
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 8.0 },
                background: Color::TRANSPARENT.into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        };
        let on_change = std::rc::Rc::new(on_change);
        let by_key = on_change.clone();
        let face = stack![track, slider(low..=high, value, move |n| on_change(n)).height(20).style(clear)];
        let on_key = move |key: &Key| {
            let next = match key {
                Key::Named(Named::ArrowRight | Named::ArrowUp) => value.checked_add(1),
                Key::Named(Named::ArrowLeft | Named::ArrowDown) => value.checked_sub(1),
                Key::Named(Named::Home) => Some(low),
                Key::Named(Named::End) => Some(high),
                _ => None,
            };
            next.filter(|n| (low..=high).contains(n)).map(|n| by_key(n))
        };
        Focus::new(face, self.t.accent, RADIUS, on_key).into()
    }

    /// As many blocks as there are parts.
    pub fn blocks<'a, M: 'a>(self, count: u8) -> Element<'a, M> {
        let ink = self.t.accent;
        let block = move |_| {
            container(Space::new())
                .width(Length::Fill)
                .height(8)
                .style(move |_: &iced::Theme| container::Style {
                    background: Some(ink.into()),
                    border: Border::default().rounded(2),
                    ..container::Style::default()
                })
                .into()
        };
        iced::widget::Row::with_children((0..count).map(block)).spacing(gap::HAIR).into()
    }

    /// A square with an icon in it.
    pub fn tile<'a, M: 'a>(self, glyph: Icon, large: bool, on_raised: bool) -> Element<'a, M> {
        let t = self.t;
        let (side, px) = if large { (56, 24.0) } else { (32, 16.0) };
        let ground = if on_raised { t.sunk } else { t.raised };
        container(icon(glyph, px, t.fg_2))
            .center(side)
            .style(move |_| container::Style {
                background: Some(ground.into()),
                border: Border::default().rounded(RADIUS),
                ..container::Style::default()
            })
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_of_a_lane_stays_at_the_ends() {
        assert_eq!(portion(0.0), None, "at the very start");
        assert_eq!(portion(1.0 - 0.9995), None, "just before the end");
        assert_eq!(portion(0.25), Some(Length::FillPortion(250)));
    }
}
