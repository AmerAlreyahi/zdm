//! Fields to write in and lists to choose from.
use iced::keyboard::{Key, key::Named};
use iced::widget::text::LineHeight;
use iced::widget::{Space, container, pick_list, row, stack, text_editor, text_input};
use iced::{Alignment, Border, Color, Element, Length, Padding, widget};

use crate::SANS;
use crate::focus::{Focus, Writing};
use crate::icons::{Icon, icon};
use crate::mirror::is_rtl;
use crate::tokens::{RADIUS, dim, gap};
use crate::ui::{Kind, Ui};

/// What a text field needs.
pub struct Field<'a, M> {
    pub id: Option<&'static str>,
    pub icon: Option<Icon>,
    pub empty: &'a str,
    pub value: &'a str,
    pub on_input: Box<dyn Fn(String) -> M + 'a>,
    pub on_submit: Option<M>,
    /// Shows dots, for a password.
    pub hidden: bool,
}

impl<'a, M> Field<'a, M> {
    pub fn new(value: &'a str, empty: &'a str, on_input: impl Fn(String) -> M + 'a) -> Self {
        Self {
            id: None,
            icon: None,
            empty,
            value,
            on_input: Box::new(on_input),
            on_submit: None,
            hidden: false,
        }
    }
}

impl Ui {
    fn input_style(
        self,
        ground: Color,
        line: Color,
        radius: f32,
    ) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
        let t = self.t;
        move |_, status| text_input::Style {
            background: ground.into(),
            border: Border {
                color: if matches!(status, text_input::Status::Focused { .. }) { t.accent } else { line },
                width: 1.0,
                radius: radius.into(),
            },
            icon: t.fg_3,
            placeholder: t.fg_3,
            value: t.fg,
            selection: t.accent.scale_alpha(0.35),
        }
    }

    pub fn field<'a, M: Clone + 'a>(self, field: Field<'a, M>) -> Element<'a, M> {
        let t = self.t;
        let left = if field.icon.is_some() { 35.0 } else { 12.0 };
        let mut input = text_input(field.empty, field.value)
            .on_input(field.on_input)
            .on_submit_maybe(field.on_submit)
            .secure(field.hidden)
            .font(SANS)
            .size(13)
            .line_height(LineHeight::Absolute(20.0.into()))
            .padding(Padding::from([7, 12]).left(left))
            .style(self.input_style(t.sunk, t.edge, RADIUS));
        if is_rtl() {
            input = input.align_x(iced::alignment::Horizontal::Right);
        }
        if let Some(id) = field.id {
            input = input.id(widget::Id::new(id));
        }
        let glyph = field.icon.map(|g| {
            container(icon(g, dim::ICON, t.fg_3)).padding(Padding::ZERO.left(12)).center_y(dim::CONTROL)
        });
        stack![Writing(input.into())].push(glyph).into()
    }

    /// The search in the middle of the top bar: no frame, and centred until something is written.
    pub(crate) fn search<'a, M: Clone + 'a>(
        self,
        value: &'a str,
        empty: &'a str,
        on_input: impl Fn(String) -> M + 'a,
    ) -> Element<'a, M> {
        const HEIGHT: f32 = 40.0;
        let t = self.t;
        let input = text_input("", value)
            .on_input(on_input)
            .id(widget::Id::new(SEARCH))
            .font(SANS)
            .size(13.5)
            .line_height(LineHeight::Absolute(20.0.into()))
            .padding([10, 38])
            .align_x(Alignment::Center)
            .style(self.input_style(t.panel, t.panel, 12.0));
        let words = value.is_empty().then(|| {
            let words = iced::widget::text(empty).font(SANS).size(13.5).color(t.fg_3);
            let hint =
                row![icon(Icon::Search, 16.0, t.fg_3), words].spacing(gap::M).align_y(Alignment::Center);
            container(hint).center_x(Length::Fill).center_y(HEIGHT)
        });
        stack![Writing(input.into())].push(words).into()
    }

    /// A field for several lines, in letters of one width.
    pub fn editor<'a, M: Clone + 'a>(
        self,
        content: &'a text_editor::Content,
        empty: &'a str,
        height: f32,
        on_action: impl Fn(text_editor::Action) -> M + 'a,
    ) -> Element<'a, M> {
        let t = self.t;
        text_editor(content)
            .placeholder(empty)
            .on_action(on_action)
            .id(widget::Id::new(EDITOR))
            .font(iced::Font::with_name("IBM Plex Mono"))
            .size(12)
            .line_height(LineHeight::Absolute(20.0.into()))
            .padding([10, 14])
            .height(height)
            .style(move |_, status| {
                let on = matches!(status, text_editor::Status::Focused { .. });
                text_editor::Style {
                    background: t.sunk.into(),
                    border: Border {
                        color: if on { t.accent } else { t.edge },
                        width: 1.0,
                        radius: RADIUS.into(),
                    },
                    placeholder: t.fg_3,
                    value: t.fg,
                    selection: t.accent.scale_alpha(0.35),
                }
            })
            .into()
    }

    /// Words above a control, and quiet ones below it.
    pub fn labelled<'a, M: 'a>(
        self,
        label: &'a str,
        control: impl Into<Element<'a, M>>,
        below: Option<String>,
    ) -> Element<'a, M> {
        iced::widget::Column::new()
            .push(self.text(label, Kind::Small, self.t.fg_2))
            .push(control.into())
            .push(below.map(|words| self.note(words, Kind::Micro, self.t.fg_3)))
            .spacing(gap::S)
            .width(Length::Fill)
            .into()
    }

    /// A closed list with one choice. Arrow keys change it.
    pub fn select<'a, O, M>(
        self,
        options: Vec<O>,
        chosen: Option<O>,
        on_pick: impl Fn(O) -> M + Clone + 'a,
    ) -> Element<'a, M>
    where
        O: ToString + PartialEq + Clone + 'a,
        M: Clone + 'a,
    {
        let t = self.t;
        let at = chosen.as_ref().and_then(|c| options.iter().position(|o| o == c));
        let label = chosen.as_ref().map(ToString::to_string).unwrap_or_default();
        let ink = if is_rtl() { Color::TRANSPARENT } else { t.fg };
        let list = pick_list(options.clone(), chosen, on_pick.clone())
            .width(Length::Fill)
            .padding(Padding::from([7, 12]).right(32))
            .font(SANS)
            .text_size(13)
            .text_line_height(LineHeight::Absolute(20.0.into()))
            .handle(pick_list::Handle::None)
            .style(move |_, status| pick_list::Style {
                text_color: ink,
                placeholder_color: t.fg_3,
                handle_color: t.fg_2,
                background: t.sunk.into(),
                border: Border {
                    color: if matches!(status, pick_list::Status::Opened { .. }) { t.accent } else { t.edge },
                    width: 1.0,
                    radius: RADIUS.into(),
                },
            })
            .menu_style(move |_| iced::overlay::menu::Style {
                background: t.raised.into(),
                border: Border { color: t.edge, width: 1.0, radius: RADIUS.into() },
                text_color: t.fg,
                selected_text_color: t.fg,
                selected_background: t.soft.into(),
                shadow: iced::Shadow::default(),
            });
        // The list can only write its choice from the left. From right to left it stands beside it, and that one isn't seen.
        let says = is_rtl().then(|| self.text(label, Kind::Plain, t.fg));
        let arrow = row![].push(says).push(Space::new().width(Length::Fill)).push(icon(
            Icon::Down,
            dim::ICON_S,
            t.fg,
        ));
        let face = stack![list, container(arrow).padding([0, 12]).center_y(dim::CONTROL)];
        let on_key = move |key: &Key| {
            let next = match (key, at) {
                (Key::Named(Named::ArrowDown), Some(i)) => i + 1,
                (Key::Named(Named::ArrowDown), None) => 0,
                (Key::Named(Named::ArrowUp), Some(i)) => i.checked_sub(1)?,
                _ => return None,
            };
            options.get(next).cloned().map(&on_pick)
        };
        Focus::new(face, t.accent, RADIUS, on_key).menu_gap(gap::S).into()
    }
}

/// Name of the search, to put the cursor in it.
pub const SEARCH: &str = "search";
/// The name of a field for several lines.
pub const EDITOR: &str = "editor";
