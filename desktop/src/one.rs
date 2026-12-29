//! The page of one download.
use iced::widget::{Column, column, container, row};
use iced::{Alignment, Element, Length, Padding};
use zdm_protocol::{Download, State};
use zdm_ui_kit::{Button, Icon, Kind, Level, Line, Piece, Tone, Ui, dim, gap, turned};

use crate::app::{App, Message, Page};
use crate::kinds::{host, kind};
use crate::list::{percent_of, picture, picture_name, seconds_left, size_words};
use crate::parts::{complete, legend, main_parts, pieces, share, working};
use crate::summary::{facts, order};
use crate::{format, words};

const COLUMNS: u16 = 32;
const PIECES: u64 = 512;

/// A title and a quiet line below it.
fn caption<'a>(ui: Ui, title: String, below: String) -> Element<'a, Message> {
    let lines = column![ui.text(title, Kind::Title, ui.t.fg), ui.cut(below, Kind::Micro, ui.t.fg_3)];
    container(lines).padding(Padding::ZERO.bottom(gap::XL)).into()
}

/// The last line of a side, equally high on both.
fn foot<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content).align_bottom(dim::SMALL_CONTROL).into()
}

fn parts<'a>(ui: Ui, d: &Download) -> Element<'a, Message> {
    let t = ui.t;
    let shown = main_parts(d);
    let mut lines = Column::new().height(Length::Fill);
    for (n, (_, part)) in shown.iter().enumerate() {
        lines = lines.push((n > 0).then(|| ui.spring()));
        let range = match d.size {
            Some(size) => {
                words::range(&format::in_unit_of(part.start, size), &format::part_of(part.end, size))
            }
            None => format::size(part.done),
        };
        let (value, unit) = format::speed(part.speed);
        let speed = row![ui.text(value, Kind::SmallStrong, t.fg), ui.text(unit, Kind::MicroStrong, t.fg_3)];
        let speed = container(speed.spacing(gap::XS).align_y(Alignment::Center));
        let line = row![
            container(ui.text(range, Kind::Micro, t.fg_3)).width(dim::RANGE),
            ui.lane(share(d, part).unwrap_or(0.0), d.state == State::Running),
            speed.align_right(Length::Fixed(dim::LANE_SPEED)),
        ];
        lines = lines.push(line.spacing(gap::L).align_y(Alignment::Center));
    }
    let speeds: Vec<u64> = shown.iter().map(|(_, p)| p.speed).filter(|s| *s > 0).collect();
    let below = match (speeds.iter().max(), speeds.iter().min()) {
        (Some(fast), Some(slow)) if speeds.len() > 1 => {
            words::fastest(&format::speed_line(*fast), &format::speed_line(*slow))
        }
        _ => String::new(),
    };
    // Splitting makes more parts than there are lines.
    let above = if d.parts.len() > shown.len() {
        let done = d.parts.iter().filter(|p| complete(d, p)).count();
        words::at_work(working(d), done)
    } else {
        words::each_over(d.parts.len(), &host(&d.url))
    };
    column![
        caption(ui, words::parts(d.parts.len()), above),
        lines,
        foot(ui.text(below, Kind::Micro, t.fg_3)),
    ]
    .into()
}

fn whole<'a>(ui: Ui, d: &Download) -> Element<'a, Message> {
    let title = words::WHOLE_FILE().to_string();
    if d.size.is_none() {
        let why = ui.note(words::NO_PIECES(), Kind::Micro, ui.t.fg_3);
        return column![caption(ui, title, words::UNKNOWN_SIZE().into()), why].into();
    }
    let map = pieces(d, PIECES);
    let here = map.iter().filter(|p| **p == Piece::Here).count();
    let sizes = || d.parts.iter().map(|p| p.end.saturating_sub(p.start));
    let even = d.parts.len() == 8 && sizes().max().unwrap_or(0) - sizes().min().unwrap_or(0) <= 8;
    column![
        caption(ui, title, words::squares(here, map.len(), even)),
        ui.pieces(COLUMNS, map),
        foot(legend(ui, None)),
    ]
    .into()
}

/// The parts, the percentage and the whole file in one card. Both sides are equally wide.
fn three_in_one<'a>(ui: Ui, d: &Download) -> Element<'a, Message> {
    let here = d.size.map_or_else(|| format::size(d.done), |size| format::size_of(d.done, size));
    let below = match seconds_left(d) {
        Some(seconds) => words::time_left(seconds),
        None => match d.state {
            State::Done => words::HERE().into(),
            State::Paused => words::PAUSED().into(),
            State::NeedsYou => words::problem_short(d.problem.as_ref()).into(),
            State::Running | State::Waiting | State::Scheduled => words::WAITING().into(),
        },
    };
    let ring = container(ui.ring(percent_of(d), [here, below])).center_y(Length::Fill);
    let side = Length::FillPortion(1);
    let body = Level::new(gap::TRIO).card(side, parts(ui, d)).card(dim::RING, ring).card(side, whole(ui, d));
    ui.card(body).padding(Padding::from([gap::CARD_WIDE, gap::CARD_WIDE]).bottom(gap::CARD)).into()
}

fn speed<'a>(app: &App, d: &Download) -> Element<'a, Message> {
    let ui = app.ui;
    let (value, unit) = format::speed(d.speed);
    let average = ui.text(words::on_average(&format::speed_line(d.average)), Kind::Small, ui.t.fg_3);
    let values = app.history.each.get(&d.id).map(|v| v.iter().copied().collect()).unwrap_or_default();
    let line = Line { values, bands: 3, dot: d.state == State::Running, most: None };
    let end = |words| ui.text(words, Kind::Micro, ui.t.fg_3);
    let figure = row![ui.kpi(&value, unit), container(average).padding(Padding::ZERO.bottom(gap::XS))];
    let body = column![
        ui.text(words::SPEED(), Kind::Title, ui.t.fg),
        figure.spacing(gap::XL).align_y(Alignment::End),
        ui.chart(line, dim::CHART),
        // As the curve, which goes from left to right.
        turned(ui.between(end(words::TWO_MINUTES_AGO()), end(words::NOW()))),
    ];
    ui.card(body.spacing(gap::L)).height(Length::Fill).into()
}

fn arrival<'a>(app: &App, d: &Download) -> Element<'a, Message> {
    let ui = app.ui;
    let given = d.sha256.is_some();
    let check = if given {
        ui.status(Icon::Check, words::ON(), Tone::Good)
    } else {
        ui.text(words::OFF(), Kind::Small, ui.t.fg_3)
    };
    let item = |name, below: Option<&'a str>, end| {
        let lines = Column::new()
            .push(ui.text(name, Kind::Body, ui.t.fg))
            .push(below.map(|words| ui.text(words, Kind::Micro, ui.t.fg_3)));
        Element::from(container(ui.between(lines, end)).center_y(dim::ITEM))
    };
    let why = if given { words::CHECK_ON() } else { words::CHECK_OFF() };
    let mut items = vec![item(words::CHECK_FILE(), Some(why), check)];
    if d.state != State::Done {
        let on = app.prefs.open_folder.contains(&d.id.0);
        items.push(item(words::OPEN_FOLDER(), None, ui.switch(on, Message::OpenWhenDone(d.id, !on))));
    }
    let body =
        column![ui.text(words::WHEN_IT_ARRIVES(), Kind::Title, ui.t.fg), column![ui.rule(), ui.lines(items)]];
    ui.card(body.spacing(gap::L)).height(Length::Fill).into()
}

pub fn view<'a>(app: &'a App, d: &'a Download) -> Element<'a, Message> {
    let ui = app.ui;
    let below = words::both(kind(picture_name(d)), &words::from(&size_words(d), &host(&d.url)));
    let names =
        column![ui.cut(d.name.as_str(), Kind::PageTitle, ui.t.fg), ui.cut(below, Kind::Plain, ui.t.fg_2)];
    let show = Message::ShowFolder(d.id);
    let copy = Message::Copy(d.url.clone());
    let (icon, says, press) = order(d);
    let mut buttons = row![ui.button(Button::Quiet, Some(Icon::Copy), words::COPY_LINK(), Some(copy))];
    if d.state != State::Done {
        buttons =
            buttons.push(ui.button(Button::Plain, Some(Icon::Folder), words::SHOW_FOLDER(), Some(show)));
    }
    buttons = buttons.push(ui.button(Button::Main, Some(icon), says, Some(press)));
    let head = row![
        picture(app, d, dim::FILE_XL),
        container(names.spacing(gap::HAIR)).width(Length::Fill),
        buttons.spacing(gap::PAGE)
    ];
    let details = column![
        ui.text(words::DETAILS(), Kind::Title, ui.t.fg),
        Column::with_children(facts(ui, d).into_iter().flatten())
    ];
    let cards = Level::new(gap::PAGE)
        .card(Length::FillPortion(12), speed(app, d))
        .card(Length::FillPortion(11), ui.card(details.spacing(gap::L)).height(Length::Fill))
        .card(Length::FillPortion(9), arrival(app, d));
    let page = Column::new()
        .push(ui.crumbs(words::DOWNLOADS(), Message::Go(Page::List(None)), d.name.clone()))
        .push(head.spacing(gap::PAGE).align_y(Alignment::Center))
        .push(d.problem.as_ref().map(|p| ui.notice(words::problem(p), Tone::Warn)))
        .push(three_in_one(ui, d))
        .push(cards)
        .spacing(gap::PAGE);
    ui.page(page)
}
