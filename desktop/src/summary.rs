//! What is known about the chosen downloads, beside the list or below it.
use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length, Padding};
use zdm_protocol::{Download, State};
use zdm_ui_kit::{Button, Icon, Kind, Level, Tone, Ui, dim, gap};

use crate::app::{App, Message, Tab};
use crate::kinds::kind;
use crate::list::{
    can_go_on, link_expired, part_of, percent_of, picture, picture_name, seconds_left, size_words, tone_of,
};
use crate::parts::{connections, pieces_tab, working};
use crate::prefs::Dock;
use crate::{format, words};

/// One line of the details. `copy` puts a button at the end.
fn fact<'a>(ui: Ui, label: &'a str, value: Element<'a, Message>, copy: Option<&str>) -> Element<'a, Message> {
    let mut line = row![
        container(ui.text(label, Kind::Small, ui.t.fg_3)).width(dim::LABEL),
        container(value).width(Length::Fill)
    ];
    if let Some(copy) = copy {
        let press = Message::Copy(copy.to_string());
        line = line.push(ui.icon_button(
            Button::Quiet,
            Icon::Copy,
            words::COPY(),
            dim::SMALL_CONTROL,
            Some(press),
        ));
    }
    container(line.spacing(gap::M).align_y(Alignment::Center)).center_y(dim::FACT).into()
}

/// Where it is, and how it came. Two columns below the list, one everywhere else.
pub fn facts<'a>(ui: Ui, d: &Download) -> [Vec<Element<'a, Message>>; 2] {
    let t = ui.t;
    let plain = |words: String| ui.cut(words, Kind::Small, t.fg);
    let path = d.path.trim_end_matches(['/', '\\']);
    let folder = path.rfind(['/', '\\']).map_or(path, |at| &path[..at.max(1)]);
    // Written the way it is read, so that what stands there is where it goes.
    let address = crate::kinds::link(&d.url).map_or_else(|| d.url.clone(), String::from);
    let short = address.split_once("://").map_or(address.as_str(), |(_, rest)| rest);
    // Only pages open in the browser. The address of a file on a server is only shown.
    let link = match crate::kinds::link(&d.url) {
        Some(_) => ui.link(short.to_string(), Message::OpenPage(address.clone())),
        None => plain(short.to_string()),
    };
    let resume = if d.resumable {
        ui.status(Icon::Check, words::YES(), Tone::Good)
    } else {
        ui.status(Icon::Warn, words::NO(), Tone::Warn)
    };
    let sum = match (&d.sha256, d.state) {
        (None, _) => words::CHECK_NONE(),
        (Some(_), State::Done) => words::CHECK_GOOD(),
        (Some(_), _) => words::CHECK_LATER(),
    };
    let mut when = vec![fact(ui, words::ADDED(), plain(format::date_and_time(d.added)), None)];
    if let Some(at) = d.finished {
        when.push(fact(ui, words::FINISHED(), plain(format::date_and_time(at)), None));
    }
    when.push(fact(ui, words::CAN_RESUME(), resume, None));
    when.push(fact(ui, words::CHECKSUM(), plain(sum.into()), None));
    let place = vec![
        fact(ui, words::FOLDER(), plain(folder.to_string()), Some(folder)),
        fact(ui, words::FILE_LINK(), link, Some(&d.url)),
    ];
    [place, when]
}

fn numbers<'a>(ui: Ui, all: &[&Download], columns: usize) -> Element<'a, Message> {
    let value = |(value, unit): (String, &'static str)| ui.value(value, unit);
    let none = || ("–".to_string(), "");
    let left = all.iter().filter_map(|d| seconds_left(d)).max().map_or_else(none, format::left_short);
    let speed = format::speed(format::total(all.iter().map(|d| d.speed)));
    let mut cells = vec![(words::SPEED(), value(speed)), (words::TIME_LEFT(), value(left))];
    if let [one] = all {
        cells.push((words::AVERAGE(), value(format::speed(one.average))));
        cells.push((words::CONNECTIONS(), value((working(one).to_string(), ""))));
    }
    ui.numbers(columns, cells)
}

fn title<'a>(app: &App, d: &Download, style: Kind) -> Element<'a, Message> {
    let ui = app.ui;
    let below = words::both(kind(picture_name(d)), &size_words(d));
    let names = column![ui.cut(d.name.as_str(), style, ui.t.fg), ui.text(below, Kind::Micro, ui.t.fg_3)];
    row![picture(app, d, dim::FILE_L), names].spacing(gap::L).align_y(Alignment::Center).into()
}

/// The large percentage, what is here, and when the rest comes.
fn progress<'a>(app: &App, all: &[&Download], space: f32) -> Element<'a, Message> {
    let ui = app.ui;
    let done = format::total(
        all.iter().map(|d| if d.state == State::Done { d.size.unwrap_or(d.done) } else { d.done }),
    );
    let size: Option<u64> = all.iter().try_fold(0_u64, |all, d| Some(all.saturating_add(d.size?)));
    let (percent, part, tone) = match all {
        [one] => (percent_of(one), part_of(one), tone_of(one)),
        _ => {
            let percent = format::percent(done, size);
            let runs = all.iter().any(|d| App::runs(d));
            (percent, f32::from(percent.unwrap_or(0)) / 100.0, if runs { Tone::Plain } else { Tone::Quiet })
        }
    };
    let here = size.map_or_else(|| format::size(done), |size| format::size_of(done, size));
    let last = all.iter().filter_map(|d| seconds_left(d)).max();
    let below = match (all, last) {
        (_, Some(seconds)) => format::ready(seconds, app.now()),
        ([one], None) => match one.state {
            State::Done => one.finished.map_or(words::HERE().into(), |at| format::day(at, app.now())),
            State::Paused => words::PAUSED().into(),
            State::NeedsYou => words::problem_short(one.problem.as_ref()).into(),
            State::Scheduled => one.start_at.map_or(String::new(), format::date_and_time),
            State::Running | State::Waiting => words::WAITING().into(),
        },
        _ => String::new(),
    };
    let beside = column![ui.text(here, Kind::SmallStrong, ui.t.fg), ui.text(below, Kind::Small, ui.t.fg_2)]
        .align_x(Alignment::End);
    let figure = row![container(ui.percent(percent)).width(Length::Fill), beside].align_y(Alignment::End);
    column![figure, column![ui.thick_bar(part, tone), ui.scale()].spacing(gap::S)].spacing(space).into()
}

fn tabs<'a>(app: &App) -> Element<'a, Message> {
    let tab = |words, tab| (words, app.tab == tab, Message::Tab(tab));
    app.ui.tabs(vec![
        tab(words::GENERAL(), Tab::General),
        tab(words::PIECES(), Tab::Pieces),
        tab(words::CONNECTIONS(), Tab::Connections),
    ])
}

fn docks<'a>(ui: Ui, space: f32) -> Element<'a, Message> {
    let button = |icon, label, dock| {
        ui.icon_button(Button::Quiet, icon, label, dim::SMALL_CONTROL, Some(Message::Dock(dock)))
    };
    row![
        button(Icon::DockSide, words::DOCK_SIDE(), Dock::Side),
        button(Icon::DockBottom, words::DOCK_BOTTOM(), Dock::Bottom),
        button(Icon::Close, words::DOCK_OFF(), Dock::Off),
    ]
    .spacing(space)
    .into()
}

fn warning<'a>(app: &App, d: &Download) -> Option<Element<'a, Message>> {
    d.problem.as_ref().map(|p| app.ui.notice(app.why(p), Tone::Warn))
}

/// The main button for one download.
pub fn order<'a>(d: &Download) -> (Icon, &'a str, Message) {
    match d.state {
        State::Running | State::Waiting => (Icon::Pause, words::PAUSE(), Message::Pause(vec![d.id])),
        State::Paused | State::Scheduled => (Icon::Play, words::RESUME(), Message::Resume(vec![d.id])),
        State::NeedsYou if link_expired(d) => (Icon::Link, words::NEW_LINK(), Message::AskNewLink(d.id)),
        State::NeedsYou => (Icon::Refresh, words::TRY_AGAIN(), Message::Resume(vec![d.id])),
        State::Done => (Icon::Folder, words::SHOW_FOLDER(), Message::ShowFolder(d.id)),
    }
}

pub fn side<'a>(app: &App, chosen: &[&'a Download]) -> Element<'a, Message> {
    let ui = app.ui;
    let [one] = chosen else { return several(app, chosen, true) };
    let says = container(ui.text(words::SUMMARY(), Kind::Small, ui.t.fg_3)).width(Length::Fill);
    let head = row![says, docks(ui, gap::NONE)].align_y(Alignment::Center);
    let tab: Element<'a, Message> = match app.tab {
        Tab::General => Column::new()
            .push(warning(app, one))
            .push(Column::with_children(facts(ui, one).into_iter().flatten()))
            .spacing(gap::M)
            .into(),
        Tab::Pieces => pieces_tab(ui, one, 20, 200),
        Tab::Connections => connections(ui, one, 1),
    };
    let (icon, says, press) = order(one);
    let mut buttons = Row::new().spacing(gap::M).align_y(Alignment::Center);
    buttons = buttons.push(ui.button_grow(Button::Main, icon, says.into(), Some(press)));
    if one.state != State::Done {
        let show = Message::ShowFolder(one.id);
        buttons = buttons.push(ui.button_grow(
            Button::Plain,
            Icon::Folder,
            words::SHOW_FOLDER().into(),
            Some(show),
        ));
    }
    buttons = buttons.push(ui.icon_button(
        Button::Plain,
        Icon::More,
        words::MORE(),
        dim::SMALL_CONTROL,
        Some(Message::MenuHere),
    ));
    let above = column![
        title(app, one, Kind::SmallTitle),
        progress(app, &[one], gap::L),
        numbers(ui, &[one], 2),
        tabs(app),
    ];
    let above = column![head, above.spacing(gap::XL)].spacing(gap::M);
    // The first line holds small buttons, so it may start a little higher.
    ui.tall_card(above, tab, buttons)
        .padding(Padding::from(gap::CARD).right(gap::NONE).top(gap::CARD_HIGH).bottom(gap::CARD_LOW))
        .into()
}

pub fn bottom<'a>(app: &App, chosen: &[&'a Download]) -> Element<'a, Message> {
    let ui = app.ui;
    let [one] = chosen else { return several(app, chosen, false) };
    let left = column![title(app, one, Kind::Title), progress(app, &[one], gap::XL)].spacing(gap::XL);
    let small = app.size.width < dim::NARROW;
    let tab: Element<'a, Message> = match app.tab {
        // The page of the download has the rest.
        Tab::General if small => {
            Column::new().push(numbers(ui, &[one], 2)).push(warning(app, one)).spacing(gap::L).into()
        }
        Tab::General => {
            let [place, when] = facts(ui, one).map(|side| Column::with_children(side).width(Length::Fill));
            Column::new()
                .push(numbers(ui, &[one], 4))
                .push(warning(app, one))
                .push(row![place, when].spacing(gap::WIDE))
                .spacing(gap::L)
                .into()
        }
        Tab::Pieces if small => pieces_tab(ui, one, 20, 200),
        Tab::Pieces => pieces_tab(ui, one, 64, 512),
        Tab::Connections if small => connections(ui, one, 1),
        Tab::Connections => connections(ui, one, 2),
    };
    let tab = if small { ui.scroll_clear(tab).height(dim::LOW_TAB).into() } else { tab };
    let head = ui.between(tabs(app), docks(ui, gap::M));
    let left = container(left).width(dim::SUMMARY_HEAD);
    let body = row![left, container(tab).width(Length::Fill)].spacing(gap::WIDE);
    ui.card(column![head, body].spacing(gap::XL)).into()
}

/// Several at once: what they are together, and each of them in one line.
fn several<'a>(app: &App, all: &[&'a Download], side: bool) -> Element<'a, Message> {
    let ui = app.ui;
    let size = format::total(all.iter().filter_map(|d| d.size));
    let count = column![
        ui.text(words::chosen(all.len()), Kind::Title, ui.t.fg),
        ui.text(words::together(&format::size(size)), Kind::Micro, ui.t.fg_3)
    ];
    let pile = ui.files(all.iter().take(3).map(|d| picture_name(d)), dim::FILE_M);
    let head = row![pile, container(count).width(Length::Fill)].spacing(gap::L).align_y(Alignment::Center);
    let each = all.iter().map(|d| {
        let percent = percent_of(d).map_or_else(|| format::size(d.done), |p| format!("{p}%"));
        let line = row![
            container(ui.cut(d.name.as_str(), Kind::SmallMedium, ui.t.fg)).width(Length::Fill),
            ui.text(percent, Kind::SmallStrong, ui.t.fg)
        ];
        let line = column![line.spacing(gap::M), ui.row_bar(part_of(d), tone_of(d))].spacing(gap::S);
        container(line).padding([gap::M, gap::NONE]).into()
    });
    let each = column![ui.rule(), ui.lines(each.collect())];
    let runs: Vec<_> = all.iter().filter(|d| App::runs(d)).map(|d| d.id).collect();
    let rest: Vec<_> = all.iter().filter(|d| can_go_on(d)).map(|d| d.id).collect();
    let mut buttons = Row::new().spacing(gap::M);
    if !runs.is_empty() {
        let says = words::several(words::PAUSE(), runs.len());
        buttons = buttons.push(ui.button_grow(Button::Main, Icon::Pause, says, Some(Message::Pause(runs))));
    } else if !rest.is_empty() {
        let says = words::several(words::RESUME(), rest.len());
        buttons = buttons.push(ui.button_grow(Button::Main, Icon::Play, says, Some(Message::Resume(rest))));
    }
    let away = Message::AskRemove(all.iter().map(|d| d.id).collect());
    let says = words::several(words::REMOVE(), all.len());
    buttons = buttons.push(ui.button_grow(Button::Danger, Icon::Trash, says, Some(away)));
    if side {
        let above = column![head, progress(app, all, gap::L), numbers(ui, all, 2)].spacing(gap::XL);
        return ui.tall_card(above, each, buttons).into();
    }
    let left = column![head, progress(app, all, gap::XL)].spacing(gap::XL);
    let right =
        column![numbers(ui, all, 2), ui.scroll_clear(each).height(Length::Fill), buttons].spacing(gap::L);
    ui.card(Level::new(gap::WIDE).card(dim::SUMMARY_HEAD, left).card(Length::Fill, right)).into()
}
