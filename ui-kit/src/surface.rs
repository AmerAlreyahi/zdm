//! What things stand on: cards, dialogs, menus, and the grid of numbers.
use iced::widget::{Column, Row, Space, button, column, container, mouse_area, opaque, pin, row, stack};
use iced::{Alignment, Border, Color, Element, Length, Padding, Point, Shadow, Size, Vector};

use crate::buttons::Button;
use crate::icons::{Icon, icon};
use crate::mirror::{is_rtl, turned};
use crate::press::{Press, Row as Line};
use crate::tokens::{RADIUS, Tokens, dim, gap, mix};
use crate::ui::{Kind, PAGE_SIDE, Tone, Ui, quad};

/// One line of a menu.
pub struct MenuEntry<M> {
    pub icon: Icon,
    pub words: String,
    pub press: M,
    /// It takes something away.
    pub danger: bool,
    /// A thin line above.
    pub apart: bool,
}

/// The first lines of a dialog.
pub struct Head<'a> {
    pub icon: Option<(Icon, Tone)>,
    pub title: String,
    pub sub: Option<String>,
    /// What the button that closes it is called.
    pub close: &'a str,
}

/// The shadow of what lies above the page. White needs less of it.
fn float(t: Tokens) -> Shadow {
    let color = Color::BLACK.scale_alpha(if t.light { 0.16 } else { 0.45 });
    Shadow { color, offset: Vector::new(0.0, 14.0), blur_radius: 40.0 }
}

impl Ui {
    pub fn card<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> container::Container<'a, M> {
        let t = self.t;
        container(content).padding([19, 21]).width(Length::Fill).style(move |_| quad(t.card, t.line, RADIUS))
    }

    /// A card as high as its place: something above, something that scrolls, something below.
    /// The bar of the middle part stands in the space at the right of the card.
    pub fn tall_card<'a, M: 'a>(
        self,
        above: impl Into<Element<'a, M>>,
        middle: impl Into<Element<'a, M>>,
        below: impl Into<Element<'a, M>>,
    ) -> container::Container<'a, M> {
        const SIDE: f32 = 21.0;
        let inside = |content: Element<'a, M>| container(content).padding(Padding::ZERO.right(SIDE));
        let middle = self.scroll(inside(middle.into())).height(Length::Fill);
        let all = column![inside(above.into()), middle, inside(below.into())].spacing(gap::XL);
        self.card(all).padding(Padding::from(19).left(SIDE).right(0)).height(Length::Fill)
    }

    /// A list in a frame, that scrolls when it gets higher than this.
    pub fn box_of<'a, M: 'a>(self, content: Element<'a, M>, most: f32) -> Element<'a, M> {
        let t = self.t;
        // The bar stands in the space at the right, not on the content.
        let content = self.scroll(container(content).padding(Padding::from([4, 15]).right(17)));
        container(content)
            .width(Length::Fill)
            .max_height(most)
            .style(move |_| quad(t.card, t.line, RADIUS))
            .into()
    }

    /// A frame around something that was found or belongs together.
    pub fn found<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let t = self.t;
        container(content)
            .padding([13, 15])
            .width(Length::Fill)
            .style(move |_| quad(t.raised, t.edge, RADIUS))
            .into()
    }

    /// Icon and words in a frame of their colour.
    pub fn notice<'a, M: 'a>(self, words: String, tone: Tone) -> Element<'a, M> {
        let ink = self.tone(tone);
        container(
            row![icon(Icon::Warn, 16.0, ink), self.note(words, Kind::Small, self.t.fg_2)].spacing(gap::M),
        )
        .padding([11, 13])
        .width(Length::Fill)
        .style(move |_| quad(Color::TRANSPARENT, ink.scale_alpha(0.38), RADIUS))
        .into()
    }

    /// Label and value, side by side in equal boxes with thin lines between them.
    pub fn numbers<'a, M: 'a>(self, columns: usize, cells: Vec<(&'a str, Element<'a, M>)>) -> Element<'a, M> {
        let t = self.t;
        let mut rows = Column::new();
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            let mut line = Row::new().height(55);
            for (i, (label, value)) in cells.by_ref().take(columns).enumerate() {
                line = line.push((i > 0).then(|| self.upright()));
                let cell = column![self.text(label, Kind::Micro, t.fg_3), value];
                line = line.push(container(cell).padding([9, 12]).width(Length::Fill));
            }
            rows = rows.push(line).push(cells.peek().map(|_| self.rule()));
        }
        container(rows).padding(1).style(move |_| quad(Color::TRANSPARENT, t.edge, RADIUS)).into()
    }

    pub(crate) fn upright<'a, M: 'a>(self) -> Element<'a, M> {
        let line = self.t.line;
        container(Space::new())
            .width(1)
            .height(Length::Fill)
            .style(move |_| container::background(line))
            .into()
    }

    /// A line of the list that can be chosen.
    pub fn choosable<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        chosen: bool,
        line: bool,
        on_press: impl Fn(Press) -> M + 'a,
        on_menu: impl Fn(Point) -> M + 'a,
    ) -> Element<'a, M> {
        let content = container(content).height(dim::ROW).width(Length::Fill).into();
        Line { content, chosen, line, t: self.t, on_press: Box::new(on_press), on_menu: Box::new(on_menu) }
            .into()
    }

    fn head<'a, M: Clone + 'a>(self, head: Head<'a>, close: M) -> Row<'a, M> {
        let t = self.t;
        let Head { icon, title, sub, close: close_label } = head;
        let words = Column::new()
            .push(self.note(title, Kind::DialogTitle, t.fg))
            .push(sub.map(|sub| self.note(sub, Kind::Body, t.fg_2)))
            .spacing(gap::S);
        let glyph = icon.map(|(g, tone)| container(self.icon(g, 20.0, tone)).padding(Padding::ZERO.top(4)));
        let shut = self.icon_button(Button::Quiet, Icon::Close, close_label, dim::SMALL_CONTROL, Some(close));
        Row::new().push(glyph).push(words).push(shut).spacing(gap::XL)
    }

    /// A small window that only asks something. It is held by its first lines, and has a darker foot for what may be
    /// left as it is.
    pub fn sheet<'a, M: Clone + 'a>(
        self,
        head: Row<'a, M>,
        (close_label, close): (&'a str, M),
        drag: M,
        body: impl Into<Element<'a, M>>,
        foot: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        const SIDE: f32 = gap::CARD_WIDE;
        let t = self.t;
        let shut = self.icon_button(Button::Quiet, Icon::Close, close_label, dim::SMALL_CONTROL, Some(close));
        let head = container(head.push(shut)).padding(Padding::from(SIDE).right(gap::XL));
        let low = mix(t.sunk, 0.5, t.panel);
        let foot = container(foot).padding([gap::PAGE, SIDE]).width(Length::Fill);
        let all = column![
            mouse_area(head).on_press(drag),
            container(body).padding([0.0, SIDE]).height(Length::Fill),
            self.rule(),
            foot.style(move |_| container::background(low)),
        ];
        // Windows draws the edge and the round corners of a window itself.
        let edge = if cfg!(windows) { 0.0 } else { 1.0 };
        container(all)
            .padding(edge)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                border: Border { color: t.edge, width: edge, radius: 0.0.into() },
                ..container::background(t.panel)
            })
            .into()
    }

    /// What is, and what would come in its place.
    pub fn instead<'a, M: 'a>(
        self,
        is: impl Into<Element<'a, M>>,
        comes: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        let t = self.t;
        let arrow = icon(if is_rtl() { Icon::ArrowLeft } else { Icon::Arrow }, 16.0, t.fg_3);
        let line = row![
            container(is).width(Length::FillPortion(7)),
            arrow,
            container(comes).width(Length::FillPortion(6))
        ];
        container(line.spacing(gap::XL).align_y(Alignment::Center))
            .padding([0.0, gap::PAGE])
            .center_y(dim::INSTEAD)
            .style(move |_| quad(t.card, Color::TRANSPARENT, RADIUS))
            .into()
    }

    /// A dialog over a page that is out of reach until it closes.
    pub fn dialog<'a, M: Clone + 'a>(
        self,
        head: Head<'a>,
        width: f32,
        close: M,
        content: Vec<Element<'a, M>>,
    ) -> Element<'a, M> {
        let t = self.t;
        let head = self.head(head, close);
        let body = Column::with_children(content).spacing(gap::PAGE);
        let sheet = container(column![head, body].spacing(gap::PAGE))
            .padding(25)
            .max_width(width)
            .style(move |_| container::Style { shadow: float(t), ..quad(t.panel, t.edge, RADIUS) });
        let veil = t.sunk.scale_alpha(0.72);
        opaque(
            container(opaque(sheet))
                .padding(gap::WIDE)
                .center(Length::Fill)
                .style(move |_| container::background(veil)),
        )
    }

    /// The last line of a dialog.
    pub fn answers<'a, M: 'a>(self, buttons: Vec<Element<'a, M>>) -> Element<'a, M> {
        let buttons = Row::with_children(buttons).spacing(gap::M);
        container(buttons).padding(Padding::ZERO.top(4)).align_right(Length::Fill).into()
    }

    /// A menu at the pointer, or above the last button of the page. It is moved so that all of it is
    /// inside the window. `marked` is the entry the arrow keys stand on.
    pub fn menu<'a, M: Clone + 'a>(
        self,
        at: Option<Point>,
        window: Size,
        close: M,
        marked: Option<usize>,
        entries: Vec<MenuEntry<M>>,
    ) -> Element<'a, M> {
        const WIDTH: f32 = 236.0;
        let t = self.t;
        let apart = entries.iter().filter(|e| e.apart).count() as f32;
        let height = entries.len() as f32 * dim::CONTROL + apart * 13.0 + 14.0;
        let mut lines = Column::new();
        for (i, entry) in entries.into_iter().enumerate() {
            if entry.apart {
                lines = lines.push(container(self.rule()).padding([6, 0]));
            }
            let (ink, glyph) = if entry.danger { (t.bad, t.bad) } else { (t.fg, t.fg_3) };
            let words = row![icon(entry.icon, dim::ICON, glyph), self.text(entry.words, Kind::Plain, ink)];
            let face = button(container(words.spacing(11).align_y(Alignment::Center)).center_y(Length::Fill))
                .padding([0, 10])
                .width(Length::Fill)
                .height(dim::CONTROL)
                .on_press(entry.press.clone())
                .style(move |_, status| button::Style {
                    background: (marked == Some(i)
                        || matches!(status, button::Status::Hovered | button::Status::Pressed))
                    .then_some(t.hover.into()),
                    border: Border::default().rounded(6),
                    ..button::Style::default()
                });
            lines = lines.push(self.pressable(face, Some(entry.press)));
        }
        let sheet = container(turned(lines))
            .padding(7)
            .width(WIDTH)
            .style(move |_| container::Style { shadow: float(t), ..quad(t.raised, t.edge, RADIUS) });
        let beside = if is_rtl() { 62.0 } else { window.width - WIDTH - 62.0 };
        let at = at.unwrap_or(Point::new(beside, window.height - height - 104.0));
        let inside = |at: f32, size: f32, room: f32| at.min(room - size - 8.0).max(8.0);
        let place = Point::new(inside(at.x, WIDTH, window.width), inside(at.y, height, window.height));
        let away = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
            .on_press(close.clone())
            .on_right_press(close);
        stack![opaque(away), pin(opaque(sheet)).position(place)].into()
    }

    /// Something short at the bottom of the window.
    pub fn toast<'a, M: Clone + 'a>(self, words: String, close_label: &'a str, close: M) -> Element<'a, M> {
        let t = self.t;
        let shut = self.icon_button(Button::Quiet, Icon::Close, close_label, dim::SMALL_CONTROL, Some(close));
        let line = row![self.icon(Icon::Warn, 16.0, Tone::Warn), self.words(words, Kind::Plain, t.fg), shut];
        let sheet = container(line.spacing(gap::L).align_y(Alignment::Center))
            .padding([8, 14])
            .max_width(560)
            .style(move |_| container::Style { shadow: float(t), ..quad(t.raised, t.edge, RADIUS) });
        container(opaque(sheet)).padding(gap::WIDE).center_x(Length::Fill).align_bottom(Length::Fill).into()
    }

    /// A page that stays inside of the sheet, with its own lists that scroll.
    pub fn still_page<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        container(content).padding(Padding::ZERO.right(PAGE_SIDE)).height(Length::Fill).into()
    }

    /// Nothing here yet.
    pub fn empty<'a, M: 'a>(
        self,
        glyph: Icon,
        title: &'a str,
        words: impl iced::widget::text::IntoFragment<'a>,
        buttons: Vec<Element<'a, M>>,
    ) -> Element<'a, M> {
        let t = self.t;
        let words = self.words(words, Kind::Body, t.fg_3);
        // Iced moves a line from right to left twice when it is aligned. The box stands in the middle anyway.
        let words = if is_rtl() { words } else { words.align_x(Alignment::Center) };
        let inside = column![
            self.tile(glyph, true, false),
            self.text(title, Kind::DialogTitle, t.fg),
            container(words).max_width(440),
            container(Row::with_children(buttons).spacing(gap::M)).padding(Padding::ZERO.top(6)),
        ];
        container(inside.spacing(gap::XL).align_x(Alignment::Center)).center(Length::Fill).into()
    }
}
