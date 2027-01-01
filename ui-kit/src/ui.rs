//! Text and layout. The other files of the kit add the controls to [`Ui`].
use iced::font::Weight;
use iced::widget::text::{IntoFragment, LineHeight, Text, Wrapping};
use iced::widget::{Column, Row, Space, container, keyed, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding};

use crate::cut::Cut;
use crate::icons::{Icon, icon};
use crate::mirror::{is_rtl, longer, turned, wider};
use crate::tokens::{RADIUS, Tokens, dim, gap};
use crate::{SANS, SERIF, sans};

/// The theme of everything that is built with it.
#[derive(Debug, Clone, Copy)]
pub struct Ui {
    pub t: Tokens,
}

/// Text styles of the design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    PageTitle,
    DialogTitle,
    Title,
    /// The name of a file as a title in a narrow place.
    SmallTitle,
    Body,
    Strong,
    Control,
    Plain,
    Name,
    Small,
    SmallMedium,
    SmallStrong,
    Micro,
    MicroStrong,
    Column,
}

/// What a status means. Never shown by colour alone: there is always an icon and a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Quiet,
    Good,
    Warn,
    Bad,
}

/// Space at the right of a page.
pub(crate) const PAGE_SIDE: f32 = 27.0;

pub(crate) fn quad(ground: impl Into<Background>, line: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(ground.into()),
        border: Border { color: line, width: 1.0, radius: radius.into() },
        ..container::Style::default()
    }
}

impl Kind {
    /// Font, size and line height.
    pub(crate) fn face(self) -> (Font, f32, f32) {
        let (normal, medium, strong) = (SANS, sans(Weight::Medium), sans(Weight::Semibold));
        match self {
            Self::PageTitle => (strong, 23.0, 30.0),
            Self::DialogTitle => (strong, 19.0, 26.0),
            Self::Title => (strong, 15.5, 22.0),
            Self::SmallTitle => (strong, 14.5, 19.0),
            Self::Body => (normal, 14.0, 21.0),
            Self::Strong => (strong, 14.0, 21.0),
            Self::Control => (medium, 13.0, 20.0),
            Self::Plain => (normal, 13.0, 20.0),
            Self::Name => (strong, 13.0, 18.0),
            Self::Small => (normal, 12.5, 18.0),
            Self::SmallMedium => (medium, 12.5, 18.0),
            Self::SmallStrong => (strong, 12.5, 18.0),
            Self::Micro => (normal, 11.5, 16.0),
            Self::MicroStrong => (strong, 11.5, 16.0),
            Self::Column => (medium, 12.0, 16.0),
        }
    }
}

/// The bar with the space around it.
const BAR: f32 = 14.0;

/// Something that scrolls. The bar can only stand at the right. Where writing begins there, it stands outside of the content.
pub struct Scroll<'a, M>(scrollable::Scrollable<'a, M>, bool);

impl<M> Scroll<'_, M> {
    pub fn id(self, id: impl Into<iced::widget::Id>) -> Self {
        Self(self.0.id(id), self.1)
    }

    pub fn height(self, height: impl Into<Length>) -> Self {
        Self(self.0.height(height), self.1)
    }
}

impl<'a, M: 'a> From<Scroll<'a, M>> for Element<'a, M> {
    fn from(scroll: Scroll<'a, M>) -> Self {
        if is_rtl() {
            wider(scroll.0, BAR)
        } else if scroll.1 {
            longer(scroll.0, BAR)
        } else {
            scroll.0.into()
        }
    }
}

impl Ui {
    pub fn tone(self, tone: Tone) -> Color {
        match tone {
            Tone::Plain => self.t.fg_2,
            Tone::Quiet => self.t.fg_3,
            Tone::Good => self.t.good,
            Tone::Warn => self.t.warn,
            Tone::Bad => self.t.bad,
        }
    }

    // ---- text ----

    // Nothing reaches out of its box: words either go on in the next line or end in dots.

    /// As wide as its words, and more than one line where that is too wide. Without a colour it takes the one of what
    /// it lies in.
    pub fn text<'a, M: 'a>(
        self,
        words: impl IntoFragment<'a>,
        kind: Kind,
        color: impl Into<Option<Color>>,
    ) -> Element<'a, M> {
        self.words(words, kind, color).into()
    }

    /// Words of ZDM in a place that is one line high, like a button. The place must be wide enough for them in every
    /// language: a test says where it isn't.
    pub fn line<'a, M: 'a>(
        self,
        words: impl IntoFragment<'a>,
        kind: Kind,
        color: impl Into<Option<Color>>,
    ) -> Element<'a, M> {
        Cut::new(words.into_fragment().into_owned(), kind, color, self.t).whole().into()
    }

    /// Words that take the whole width, in as many lines as they need.
    pub fn note<'a, M: 'a>(self, words: impl IntoFragment<'a>, kind: Kind, color: Color) -> Element<'a, M> {
        // Not aligned here: Iced moves a line from right to left twice then. The box is turned with everything else.
        container(self.words(words, kind, color)).width(Length::Fill).into()
    }

    pub fn words<'a>(
        self,
        words: impl IntoFragment<'a>,
        kind: Kind,
        color: impl Into<Option<Color>>,
    ) -> Text<'a> {
        let (font, px, line) = kind.face();
        text(words)
            .font(font)
            .size(px)
            .line_height(LineHeight::Absolute(line.into()))
            .wrapping(Wrapping::WordOrGlyph)
            .color_maybe(color.into())
    }

    /// A name, a path or another thing that somebody else has written. One line that ends in dots when there is too
    /// little room, and shows all of it when the pointer rests there.
    pub fn cut<'a, M: 'a>(
        self,
        words: impl Into<String>,
        kind: Kind,
        color: impl Into<Option<Color>>,
    ) -> Element<'a, M> {
        Cut::new(words.into(), kind, color, self.t).into()
    }

    /// A figure with its unit on the same line of writing.
    fn figure<'a, M: 'a>(
        self,
        value: &str,
        px: f32,
        line: f32,
        tight: f32,
        unit: Element<'a, M>,
    ) -> Element<'a, M> {
        let letters = value.chars().map(|c| {
            let letter =
                text(c.to_string()).font(SERIF).size(px).line_height(LineHeight::Absolute(line.into()));
            letter.color(self.t.fg).wrapping(Wrapping::None).into()
        });
        // Numbers go from left to right in every language.
        turned(row![Row::with_children(letters).spacing(-tight), unit])
    }

    fn unit<'a, M: 'a>(self, unit: &str, px: f32, line: f32, padding: Padding) -> Element<'a, M> {
        let unit = text(unit.to_string()).font(SANS).size(px).line_height(LineHeight::Absolute(line.into()));
        container(unit.color(self.t.fg_3).wrapping(Wrapping::None)).padding(padding).into()
    }

    /// A speed or another number that stands for itself.
    pub fn kpi<'a, M: 'a>(self, value: &str, unit: &str) -> Element<'a, M> {
        let unit = self.unit(unit, 13.0, 17.0, Padding::default().top(12.5).left(4.0));
        self.figure(value, 30.0, 32.0, 0.0, unit)
    }

    /// The percentage of the summary. `None` when the size of the file isn't known.
    pub fn percent<'a, M: 'a>(self, value: Option<u8>) -> Element<'a, M> {
        let sign = self.unit("%", 26.0, 34.0, Padding::default().top(27.0).left(0.6));
        self.hundred(value, 68.0, 62.0, sign)
    }

    pub(crate) fn percent_in_ring<'a, M: 'a>(self, value: Option<u8>) -> Element<'a, M> {
        let sign = self.unit("%", 24.0, 32.0, Padding::default().top(30.0).left(0.6));
        self.hundred(value, 70.0, 64.0, sign)
    }

    fn hundred<'a, M: 'a>(
        self,
        value: Option<u8>,
        px: f32,
        line: f32,
        sign: Element<'a, M>,
    ) -> Element<'a, M> {
        match value {
            Some(value) => self.figure(&value.to_string(), px, line, px * 0.02, sign),
            None => self.figure("–", px, line, 0.0, Space::new().into()),
        }
    }

    /// A value with a quiet unit behind it: "31.4 MB/s".
    pub fn value<'a, M: 'a>(
        self,
        value: impl IntoFragment<'a>,
        unit: impl IntoFragment<'a>,
    ) -> Element<'a, M> {
        let value = self.line(value, Kind::Body, self.t.fg);
        row![value, self.line(unit, Kind::Plain, self.t.fg_3)]
            .spacing(gap::XS)
            .align_y(Alignment::Center)
            .into()
    }

    /// The same in a row of the list, with the value in front.
    pub fn strong_value<'a, M: 'a>(
        self,
        value: impl IntoFragment<'a>,
        unit: impl IntoFragment<'a>,
    ) -> Element<'a, M> {
        let value = self.line(value, Kind::Name, self.t.fg);
        row![value, self.line(unit, Kind::Micro, self.t.fg_3)].spacing(3.0).align_y(Alignment::Center).into()
    }

    pub fn icon<'a, M: 'a>(self, glyph: Icon, px: f32, tone: Tone) -> Element<'a, M> {
        icon(glyph, px, self.tone(tone))
    }

    /// Icon and word that say how something is.
    pub fn status<'a, M: 'a>(self, glyph: Icon, words: impl IntoFragment<'a>, tone: Tone) -> Element<'a, M> {
        let ink = self.tone(tone);
        let (_, _, line) = Kind::Small.face();
        // Beside the first line when there are more.
        let glyph = container(icon(glyph, dim::ICON_S, ink)).center_y(line);
        row![glyph, self.text(words, Kind::Small, ink)].spacing(gap::S).into()
    }

    /// The same in the row of a table, which is one line high.
    pub fn state<'a, M: 'a>(self, glyph: Icon, words: impl Into<String>, tone: Tone) -> Element<'a, M> {
        let ink = self.tone(tone);
        row![icon(glyph, dim::ICON_S, ink), self.cut(words, Kind::Small, ink)]
            .spacing(gap::S)
            .align_y(Alignment::Center)
            .into()
    }

    /// What stands in the column below.
    pub fn column<'a, M: 'a>(self, words: &str) -> Element<'a, M> {
        self.cut(words, Kind::Column, self.t.fg_3)
    }

    /// How something is, where its name stands beside. What it means stands there in words too.
    pub fn dot<'a, M: 'a>(self, tone: Tone) -> Element<'a, M> {
        const SIDE: f32 = 6.0;
        let ink = self.tone(tone);
        container(Space::new().width(SIDE).height(SIDE))
            .style(move |_| container::background(ink).border(Border::default().rounded(SIDE / 2.0)))
            .into()
    }

    // ---- layout ----

    /// The rows of a list. Each belongs to what it shows, not to its place: when one leaves, a finger that is
    /// still on another one doesn't press its neighbour.
    pub fn rows<'a, K: Copy + PartialEq + 'static, M: 'a>(
        self,
        rows: impl IntoIterator<Item = (K, Element<'a, M>)>,
    ) -> Element<'a, M> {
        // Each in the same shell: the keyed column mixes up what lines of different kinds remember, and crashes.
        let rows = rows.into_iter().map(|(key, row)| (key, Column::new().push(row).into()));
        keyed::Column::with_children(rows).spacing(gap::HAIR).width(Length::Fill).into()
    }

    /// The first at the start of the line, the second at its end.
    pub fn between<'a, M: 'a>(
        self,
        start: impl Into<Element<'a, M>>,
        end: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        row![container(start).width(Length::Fill), end.into()]
            .spacing(gap::M)
            .align_y(Alignment::Center)
            .into()
    }

    /// What something is called, and what it is, at both ends of a line.
    pub fn fact<'a, M: 'a>(self, label: &'a str, value: impl Into<String>) -> Element<'a, M> {
        let value = container(self.cut(value, Kind::Small, self.t.fg_2)).align_right(Length::Fill);
        row![self.line(label, Kind::Small, self.t.fg_3), value].spacing(gap::M).into()
    }

    pub fn rule<'a, M: 'a>(self) -> Element<'a, M> {
        let line = self.t.line;
        container(Space::new())
            .width(Length::Fill)
            .height(1.0)
            .style(move |_| container::background(line))
            .into()
    }

    /// Fill what is left between two things.
    pub fn spring<'a, M: 'a>(self) -> Element<'a, M> {
        Space::new().width(Length::Fill).height(Length::Fill).into()
    }

    /// Scrolls with the bar outside of the content, in the space that a card or the sheet leaves at its edge.
    pub fn scroll_clear<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Scroll<'a, M> {
        let aside = if is_rtl() { 0.0 } else { BAR };
        Scroll(self.scroll(container(content).padding(Padding::ZERO.right(aside))).0, true)
    }

    pub fn scroll<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Scroll<'a, M> {
        let t = self.t;
        let aside = if is_rtl() { BAR } else { 0.0 };
        let content = container(content).padding(Padding::ZERO.left(aside));
        let bar = scrollable::Scrollbar::new().width(6.0).scroller_width(6.0).margin(4.0);
        let list =
            scrollable(content).direction(scrollable::Direction::Vertical(bar)).style(move |_, status| {
                let held = matches!(
                    status,
                    scrollable::Status::Hovered { is_vertical_scrollbar_hovered: true, .. }
                        | scrollable::Status::Dragged { .. }
                );
                let rail = scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller {
                        background: if held { t.fg_3 } else { t.edge }.into(),
                        border: Border::default().rounded(3.0),
                    },
                };
                scrollable::Style {
                    container: container::Style::default(),
                    vertical_rail: rail,
                    horizontal_rail: rail,
                    gap: None,
                    auto_scroll: scrollable::AutoScroll {
                        background: t.raised.into(),
                        border: Border::default().rounded(RADIUS),
                        shadow: iced::Shadow::default(),
                        icon: t.fg,
                    },
                }
            });
        Scroll(list, false)
    }

    /// A page that scrolls as a whole. The bar stands in the space at the right of the sheet.
    pub fn page<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        self.scroll(container(content).padding(Padding::ZERO.right(PAGE_SIDE))).height(Length::Fill).into()
    }

    /// Lines of a list with a thin line above each but the first.
    pub fn lines<'a, M: 'a>(self, items: Vec<Element<'a, M>>) -> Element<'a, M> {
        let mut all = Column::new().width(Length::Fill);
        for (i, item) in items.into_iter().enumerate() {
            if i > 0 {
                all = all.push(self.rule());
            }
            all = all.push(item);
        }
        all.into()
    }
}
