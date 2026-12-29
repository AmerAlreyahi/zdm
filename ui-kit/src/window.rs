//! The window without a system frame: top bar, sidebar, and one raised sheet for the page.
use iced::widget::{Column, Space, button, column, container, mouse_area, row, stack};
use iced::window::Direction;
use iced::{Alignment, Border, Element, Length, Padding, mouse};

use crate::draw::Line;
use crate::icons::{Icon, icon, logo};
use crate::mirror::turned;
use crate::tokens::{RADIUS, dim, gap};
use crate::ui::{Kind, Ui, quad};

/// One line of the sidebar and what hangs below it.
pub struct Nav<'a, M> {
    pub icon: Icon,
    pub label: &'a str,
    pub count: Option<usize>,
    pub on: bool,
    pub press: M,
    /// Label, count, chosen, message.
    pub below: Vec<(&'a str, Option<usize>, bool, M)>,
}

pub struct Shell<'a, M> {
    pub name: &'a str,
    pub search: &'a str,
    pub search_hint: &'a str,
    pub on_search: Box<dyn Fn(String) -> M + 'a>,
    pub nav: Vec<Nav<'a, M>>,
    pub foot: Vec<Nav<'a, M>>,
    /// Speed of everything: value, unit, history and a line of words.
    pub speed: (String, &'a str, Line, String),
    /// A small question above the speed.
    pub ask: Option<Element<'a, M>>,
    pub drag: M,
    /// Label and message of the three buttons: minimise, maximise, close.
    pub buttons: [(&'a str, M); 3],
    pub on_resize: fn(Direction) -> M,
    /// The width of the window.
    pub width: f32,
}

impl Ui {
    fn caption<'a, M: Clone + 'a>(self, glyph: Icon, px: f32, label: &'a str, press: M) -> Element<'a, M> {
        let t = self.t;
        let face = button(container(icon(glyph, px, t.fg_2)).center(Length::Fill))
            .padding(0)
            .width(36)
            .height(36)
            .on_press(press)
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                    .then_some(t.hover.into()),
                border: Border::default().rounded(9),
                ..button::Style::default()
            });
        self.hint(face.into(), label)
    }

    fn top_bar<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        search: Element<'a, M>,
        drag: M,
        buttons: [(&'a str, M); 3],
        width: f32,
    ) -> Element<'a, M> {
        let [minimise, maximise, close] = buttons;
        let twice = maximise.1.clone();
        let brand = row![logo(20.0), self.text(name, Kind::Name, self.t.fg)].spacing(gap::M);
        let ends = row![
            self.caption(Icon::Minus, 15.0, minimise.0, minimise.1),
            self.caption(Icon::Maximise, 13.0, maximise.0, maximise.1),
            self.caption(Icon::Close, 15.0, close.0, close.1),
        ];
        // The same space on both sides, so the search is in the true centre.
        let room = (width - 2.0 * 140.0).clamp(260.0, 540.0);
        let line = row![
            container(brand.align_y(Alignment::Center)).width(Length::Fill),
            container(search).width(room),
            container(ends).align_right(Length::Fill),
        ];
        let line = container(line.align_y(Alignment::Center))
            .padding(Padding::ZERO.left(16).right(17))
            .width(Length::Fill)
            .center_y(dim::TOP_BAR);
        mouse_area(line).on_press(drag).on_double_click(twice).into()
    }

    fn nav_line<'a, M: Clone + 'a>(self, nav: Nav<'a, M>) -> Element<'a, M> {
        let t = self.t;
        let (ink, glyph) = if nav.on { (t.fg, t.accent) } else { (t.fg_2, t.fg_2) };
        let line = row![
            icon(nav.icon, 17.0, glyph),
            container(self.text(nav.label, Kind::Control, ink)).width(Length::Fill)
        ]
        .push(nav.count.map(|n| self.text(n.to_string(), Kind::Micro, t.fg_2)))
        .spacing(11);
        let line = self.nav_face(line, nav.on, dim::CONTROL, 12.0, RADIUS, nav.press);
        if nav.below.is_empty() {
            return line;
        }
        let twigs = nav.below.into_iter().map(|(label, count, on, press)| {
            let ink = if on { t.fg } else { t.fg_2 };
            let kind = if on { Kind::SmallMedium } else { Kind::Small };
            let twig = row![container(self.cut(label, kind, ink)).width(Length::Fill)]
                .push(count.map(|count| self.text(count.to_string(), Kind::Micro, t.fg_3)));
            self.nav_face(twig, on, 31.0, 10.0, 8.0, press)
        });
        let count = twigs.len() as f32;
        let tree = row![
            container(self.upright()).height(31.0 * count),
            container(Column::with_children(twigs)).padding(Padding::ZERO.left(12)),
        ];
        column![line, container(tree).padding(Padding::ZERO.left(20).top(4).bottom(8))].into()
    }

    fn nav_face<'a, M: Clone + 'a>(
        self,
        line: iced::widget::Row<'a, M>,
        on: bool,
        height: f32,
        side: f32,
        radius: f32,
        press: M,
    ) -> Element<'a, M> {
        let t = self.t;
        let face = button(container(line.align_y(Alignment::Center)).center_y(Length::Fill))
            .padding([0.0, side])
            .width(Length::Fill)
            .height(height)
            .on_press(press.clone())
            .style(move |_, status| button::Style {
                background: match (on, status) {
                    (true, _) => Some(t.soft.into()),
                    (false, button::Status::Hovered | button::Status::Pressed) => Some(t.hover.into()),
                    _ => None,
                },
                border: Border::default().rounded(radius),
                ..button::Style::default()
            });
        self.pressable(face, Some(press))
    }

    pub fn shell<'a, M: Clone + 'a>(self, s: Shell<'a, M>, page: Element<'a, M>) -> Element<'a, M> {
        let t = self.t;
        let search = self.search(s.search, s.search_hint, s.on_search);
        let bar = self.top_bar(s.name, search, s.drag, s.buttons, s.width);

        let (value, unit, line, words) = s.speed;
        let speed = column![
            self.kpi(&value, unit),
            container(self.chart(line, 32.0)).padding(Padding::ZERO.top(6).bottom(7)),
            self.text(words, Kind::Micro, t.fg_3),
        ];
        let boxed = |inside: Element<'a, M>| {
            let inside = container(inside).padding(Padding::from(13).bottom(11)).width(Length::Fill);
            container(inside.style(move |_| quad(t.panel, t.line, RADIUS))).padding(Padding::ZERO.top(8))
        };
        let mut side = Column::new().spacing(gap::HAIR);
        for nav in s.nav {
            side = side.push(self.nav_line(nav));
        }
        side = side.push(Space::new().height(Length::Fill));
        for nav in s.foot {
            side = side.push(self.nav_line(nav));
        }
        let side = container(side.push(s.ask.map(boxed)).push(boxed(speed.into())))
            .width(dim::SIDEBAR)
            .height(Length::Fill)
            .padding(Padding::from([0, 12]).bottom(8));

        let sheet = container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: 23.0, right: 0.0, bottom: 25.0, left: 27.0 })
            .style(move |_| quad(t.panel, t.line, 14.0));
        let body = container(row![side, sheet]).padding(Padding::ZERO.right(14).bottom(14));
        let window = container(column![bar, body.height(Length::Fill)])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::background(t.bg));
        // The edges stay where they are: each pulls its own side.
        resizable(turned(window), s.on_resize)
    }
}

/// Edges and corners that resize a window without a system frame.
fn resizable<'a, M: Clone + 'a>(inner: Element<'a, M>, on_resize: fn(Direction) -> M) -> Element<'a, M> {
    use mouse::Interaction as I;
    let (edge, corner, fill) = (Length::Fixed(5.0), Length::Fixed(10.0), Length::Fill);
    let strip = |w: Length, h: Length, to: Direction, look: I| -> Element<'a, M> {
        mouse_area(Space::new().width(w).height(h)).on_press(on_resize(to)).interaction(look).into()
    };
    let across = |[left, middle, right]: [Direction; 3], [first, last]: [I; 2]| {
        row![
            strip(corner, edge, left, first),
            strip(fill, edge, middle, I::ResizingVertically),
            strip(corner, edge, right, last),
        ]
    };
    let (down, up) = (I::ResizingDiagonallyDown, I::ResizingDiagonallyUp);
    let frame = column![
        across([Direction::NorthWest, Direction::North, Direction::NorthEast], [down, up]),
        row![
            strip(edge, fill, Direction::West, I::ResizingHorizontally),
            Space::new().width(fill),
            strip(edge, fill, Direction::East, I::ResizingHorizontally),
        ]
        .height(fill),
        across([Direction::SouthWest, Direction::South, Direction::SouthEast], [up, down]),
    ];
    stack![inner, frame].into()
}
