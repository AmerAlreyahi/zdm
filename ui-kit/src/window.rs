//! The window without a system frame: top bar, sidebar, and one raised sheet for the page.
use iced::gradient::Linear;
use iced::widget::{Column, Space, column, container, mouse_area, row, stack};
use iced::window::Direction;
use iced::{Alignment, Background, Border, Degrees, Element, Length, Padding, mouse};

use crate::cut::Cut;
use crate::draw::Line;
use crate::glow::{Fold, Glow, Look};
use crate::icons::{Icon, icon, logo};
use crate::mirror::{is_rtl, turned};
use crate::tokens::{RADIUS, Tokens, dim, gap, inside, mix};
use crate::ui::{Kind, Tone, Ui, quad};

/// What stands before the name of a line below.
pub enum Mark<'a> {
    Icon(Icon),
    /// A dot in this tone. The words say the same when the pointer rests on the line.
    Dot(Tone, &'a str),
}

/// A line below a line.
pub struct Twig<'a, M> {
    pub mark: Mark<'a>,
    pub label: &'a str,
    /// A number or a time at the end.
    pub end: Option<String>,
    pub on: bool,
    pub press: M,
}

/// What opens and closes the lines below.
pub struct Folds<'a, M> {
    pub open: bool,
    pub label: &'a str,
    pub press: M,
}

/// One line of the sidebar and what hangs below it.
pub struct Nav<'a, M> {
    pub icon: Icon,
    pub label: &'a str,
    /// How many are open.
    pub badge: Option<usize>,
    pub on: bool,
    pub press: M,
    /// A plus at the end, for one more of them.
    pub add: Option<(&'a str, M)>,
    pub folds: Option<Folds<'a, M>>,
    pub below: Vec<Twig<'a, M>>,
}

impl<'a, M> Nav<'a, M> {
    /// A line with nothing but its name.
    pub fn new(icon: Icon, label: &'a str, on: bool, press: M) -> Self {
        Self { icon, label, badge: None, on, press, add: None, folds: None, below: Vec::new() }
    }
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
    /// The colour of the theme runs softly around the page.
    pub gradient: bool,
}

impl Ui {
    fn caption<'a, M: Clone + 'a>(self, glyph: Icon, px: f32, label: &'a str, press: M) -> Element<'a, M> {
        let t = self.t;
        let look = Look { down: t.edge, ..Look::quiet(t.hover, [t.fg_2, t.fg]) };
        let face = Glow::new(container(icon(glyph, px, None)).center(36), look, Some(press));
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
        let brand = row![logo(20.0), self.line(name, Kind::Name, self.t.fg)].spacing(gap::M);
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

    /// A small button inside of a line of the sidebar.
    fn nav_button<'a, M: Clone + 'a>(self, glyph: Icon, label: &'a str, press: M) -> Element<'a, M> {
        const SIDE: f32 = 26.0;
        let t = self.t;
        let look = Look { down: t.edge, radius: inside(4.0), ..Look::quiet(t.hover, [t.fg_3, t.fg]) };
        let face =
            Glow::new(container(icon(glyph, dim::ICON_S, None)).center(SIDE), look, Some(press.clone()));
        self.hint(self.pressable(face, Some(press)), label)
    }

    fn nav_line<'a, M: Clone + 'a>(self, nav: Nav<'a, M>) -> Element<'a, M> {
        let t = self.t;
        let glyph = nav.on.then_some(t.accent);
        let badge = nav.badge.map(|n| {
            let count = container(self.line(n.to_string(), Kind::MicroStrong, t.bg)).padding([1, 7]);
            count.style(move |_| container::background(t.accent).border(Border::default().rounded(9)))
        });
        let closed = if is_rtl() { Icon::ArrowLeft } else { Icon::Arrow };
        let open = nav.folds.as_ref().is_none_or(|f| f.open);
        let ends = row![]
            .push(badge)
            .push(nav.add.map(|(label, press)| self.nav_button(Icon::Plus, label, press)))
            .push(
                nav.folds
                    .map(|f| self.nav_button(if f.open { Icon::Down } else { closed }, f.label, f.press)),
            );
        let line = row![
            icon(nav.icon, 17.0, glyph),
            container(self.line(nav.label, Kind::Control, None)).width(Length::Fill),
            ends.spacing(gap::HAIR).align_y(Alignment::Center),
        ]
        .spacing(11);
        let line = self.nav_face(line, nav.on, dim::CONTROL, Padding::ZERO.left(12).right(5), nav.press);
        if nav.below.is_empty() {
            return line;
        }
        let twigs = nav.below.into_iter().map(|twig| self.nav_twig(twig));
        let twigs = Column::with_children(twigs).width(Length::Fill);
        let twigs = container(twigs).padding(Padding::ZERO.top(3).bottom(5)).into();
        column![line, Fold { content: twigs, open }].into()
    }

    fn nav_twig<'a, M: Clone + 'a>(self, twig: Twig<'a, M>) -> Element<'a, M> {
        const MARK: f32 = 15.0;
        let t = self.t;
        let (mark, about) = match twig.mark {
            Mark::Icon(glyph) => (icon(glyph, MARK, twig.on.then_some(t.accent)), None),
            Mark::Dot(tone, about) => (container(self.dot(tone)).center(MARK).into(), Some(about)),
        };
        let kind = if twig.on { Kind::SmallMedium } else { Kind::Small };
        let label = Cut::new(twig.label.into(), kind, None, t);
        let label = if about.is_some() { label.told() } else { label };
        let line = row![mark, container(label).width(Length::Fill)]
            .push(twig.end.map(|end| self.line(end, Kind::Micro, t.fg_3)))
            .spacing(gap::NAME);
        let line = self.nav_face(line, twig.on, 31.0, Padding::ZERO.left(23).right(12), twig.press);
        match about {
            // The name too, for there may be too little room for it.
            Some(about) => self.hint(line, format!("{}\n{about}", twig.label)),
            None => line,
        }
    }

    fn nav_face<'a, M: Clone + 'a>(
        self,
        line: iced::widget::Row<'a, M>,
        on: bool,
        height: f32,
        side: Padding,
        press: M,
    ) -> Element<'a, M> {
        let t = self.t;
        let face = container(line.align_y(Alignment::Center)).padding(side).width(Length::Fill);
        let look = if on {
            Look { rest: t.soft, ..Look::quiet(t.soft, [t.fg; 2]) }
        } else {
            Look { down: t.edge, ..Look::quiet(t.hover, [t.fg_2, t.fg]) }
        };
        self.pressable(Glow::new(face.center_y(height), look, Some(press.clone())), Some(press))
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
        const SIDE: f32 = 12.0;
        let parts = s.nav.into_iter().map(|nav| self.nav_line(nav));
        // The ring of the keyboard needs the space beside the lines, and so does the bar. In a window for people who
        // read from right to left the bar reaches out by itself.
        let start = if is_rtl() { SIDE } else { 0.0 };
        let parts = container(Column::with_children(parts).spacing(gap::XS));
        let parts = parts.padding(Padding::from([4.0, SIDE]).left(SIDE - start));
        let parts = container(self.scroll(parts).height(Length::Fill)).padding(Padding::ZERO.left(start));
        let foot = Column::with_children(s.foot.into_iter().map(|nav| self.nav_line(nav)));
        let foot = container(foot.push(s.ask.map(boxed)).push(boxed(speed.into())));
        let side = column![parts.height(Length::Fill), foot.padding(Padding::from([4.0, SIDE]).bottom(8))]
            .width(dim::SIDEBAR)
            .height(Length::Fill);

        let sheet = container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: 23.0, right: 0.0, bottom: 25.0, left: 27.0 })
            .style(move |_| quad(t.panel, t.line, RADIUS));
        let body = container(row![side, sheet]).padding(Padding::ZERO.right(14).bottom(14));
        let window = container(column![bar, body.height(Length::Fill)])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::background(ground(t, s.gradient)));
        // The edges stay where they are: each pulls its own side.
        resizable(turned(window), s.on_resize)
    }
}

/// How much of the accent lies on the ground where the gradient begins, in the middle and where it ends. Words in the
/// sidebar are read on it, so it is never much, and less by day.
pub(crate) fn run(light: bool) -> [f32; 3] {
    if light { [0.10, 0.02, 0.06] } else { [0.14, 0.02, 0.08] }
}

/// What lies behind the sidebar and around the sheet.
fn ground(t: Tokens, gradient: bool) -> Background {
    if !gradient {
        return t.bg.into();
    }
    // From the corner where reading begins to the one across.
    let line = Linear::new(Degrees(if is_rtl() { 225.0 } else { 135.0 }));
    let [first, middle, last] = run(t.light).map(|part| mix(t.accent, part, t.bg));
    line.add_stop(0.0, first).add_stop(0.5, middle).add_stop(1.0, last).into()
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
