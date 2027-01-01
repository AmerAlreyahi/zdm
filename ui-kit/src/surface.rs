//! What things stand on: cards, dialogs, menus, and the grid of numbers.
use iced::widget::{Column, Row, Space, column, container, mouse_area, opaque, pin, row, stack};
use iced::{Alignment, Border, Color, Element, Length, Padding, Point, Shadow, Size, Vector};

use crate::buttons::Button;
use crate::glow::{Glow, Look};
use crate::icons::{Icon, icon, logo};
use crate::mirror::{is_rtl, turned};
use crate::press::{Press, Row as Line};
use crate::tokens::{RADIUS, Tokens, dim, gap, inside, mix};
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
                let cell = column![self.line(label, Kind::Micro, t.fg_3), value];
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

    /// A dialog over a page that is out of reach until it closes.
    pub fn dialog<'a, M: Clone + 'a>(
        self,
        head: Head<'a>,
        width: f32,
        close: M,
        content: Vec<Element<'a, M>>,
    ) -> Element<'a, M> {
        let t = self.t;
        let Head { icon, title, sub, close: close_label } = head;
        let words = Column::new()
            .push(self.note(title, Kind::DialogTitle, t.fg))
            .push(sub.map(|sub| self.note(sub, Kind::Body, t.fg_2)))
            .spacing(gap::S);
        let glyph = icon.map(|(g, tone)| container(self.icon(g, 20.0, tone)).padding(Padding::ZERO.top(4)));
        let shut = self.icon_button(
            Button::Quiet,
            Icon::Close,
            close_label,
            dim::SMALL_CONTROL,
            Some(close.clone()),
        );
        let head = Row::new().push(glyph).push(words).push(shut).spacing(gap::XL);
        let body = Column::with_children(content).spacing(gap::PAGE);
        // In a low window the sheet scrolls, so that the answers can be reached.
        let sheet = container(self.scroll(container(column![head, body].spacing(gap::PAGE)).padding(25)))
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
        let buttons = Row::with_children(buttons).spacing(gap::M).wrap().align_x(Alignment::End);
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
        const GAP: f32 = 6.0;
        let t = self.t;
        let apart = entries.iter().filter(|e| e.apart).count() as f32;
        let height = entries.len() as f32 * dim::CONTROL + apart * 13.0 + 2.0 * GAP;
        let mut lines = Column::new();
        for (i, entry) in entries.into_iter().enumerate() {
            if entry.apart {
                lines = lines.push(container(self.rule()).padding([6, 0]));
            }
            let (ink, glyph) = if entry.danger { (t.bad, t.bad) } else { (t.fg, t.fg_3) };
            let words = row![icon(entry.icon, dim::ICON, glyph), self.cut(entry.words, Kind::Plain, ink)];
            let face = container(words.spacing(11).align_y(Alignment::Center)).padding([0, 10]);
            let rest = if marked == Some(i) { t.hover } else { Color::TRANSPARENT };
            let look = Look { rest, radius: inside(GAP), ..Look::quiet(t.hover, [ink; 2]) };
            let face = face.width(Length::Fill).center_y(dim::CONTROL);
            let face = Glow::new(face, look, Some(entry.press.clone()));
            lines = lines.push(self.pressable(face, Some(entry.press)));
        }
        let sheet = container(turned(lines))
            .padding(GAP)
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

/// What matters most on a page: one thing that is on or off.
impl Ui {
    pub fn hero<'a, M: 'a>(self, glyph: Icon, on: bool, content: Element<'a, M>) -> Element<'a, M> {
        const SIDE: f32 = 52.0;
        let t = self.t;
        let (ground, ink) = if on { (t.accent, t.bg) } else { (t.raised, t.fg_2) };
        let tile = container(icon(glyph, 24.0, ink))
            .center(SIDE)
            .style(move |_| container::background(ground).border(Border::default().rounded(RADIUS)));
        let (card, line) =
            if on { (mix(t.accent, 0.11, t.card), t.accent.scale_alpha(0.34)) } else { (t.card, t.line) };
        container(row![tile, content].spacing(18).align_y(Alignment::Center))
            .padding([20, 22])
            .width(Length::Fill)
            .style(move |_| quad(card, line, RADIUS))
            .into()
    }

    /// The mark of ZDM, as large as a picture beside two lines.
    pub fn brand<'a, M: 'a>(self) -> Element<'a, M> {
        logo(30.0)
    }

    /// One word about how something is.
    pub fn pill<'a, M: 'a>(self, words: &'a str, tone: Tone) -> Element<'a, M> {
        let ink = self.tone(tone);
        container(self.line(words, Kind::MicroStrong, ink))
            .padding([2, 9])
            .style(move |_| {
                container::background(ink.scale_alpha(0.13)).border(Border::default().rounded(10))
            })
            .into()
    }

    /// One of several answers, each with a line about what it does.
    pub fn answer<'a, M: Clone + 'a>(
        self,
        title: &'a str,
        sub: String,
        on: bool,
        press: M,
    ) -> Element<'a, M> {
        const MARK: f32 = 18.0;
        let t = self.t;
        let (line, width) = if on { (t.accent, 5.5) } else { (t.fg_3, 1.5) };
        let mark = container(Space::new()).width(MARK).height(MARK).style(move |_| container::Style {
            border: Border { color: line, width, radius: (MARK / 2.0).into() },
            ..container::Style::default()
        });
        let words = column![self.text(title, Kind::Control, t.fg), self.note(sub, Kind::Small, t.fg_2)];
        let face = container(row![mark, words].spacing(13).align_y(Alignment::Center))
            .padding([12, 15])
            .width(Length::Fill);
        let look = if on {
            Look { rest: t.soft, line: t.accent, ..Look::quiet(t.soft, [t.fg; 2]) }
        } else {
            Look { line: t.line, ..Look::quiet(t.hover, [t.fg; 2]) }
        };
        self.pressable(Glow::new(face, look, Some(press.clone())), Some(press))
    }
}
