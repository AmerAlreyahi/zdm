//! The page of all downloads: head, choice of what to see, the list, and the summary beside or below it.
use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length};
use zdm_protocol::{Download, Id, Problem, Queue, State};
use zdm_ui_kit::{Button, Field, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Filter, LIST, Message, Page};
use crate::kinds::{Category, host};
use crate::prefs::Dock;
use crate::{format, queues, summary, words};

/// Seconds until it is here, when that can be known.
pub fn seconds_left(d: &Download) -> Option<u64> {
    let rest = d.size?.saturating_sub(d.done);
    (d.state == State::Running && d.speed > 0).then(|| rest.saturating_add(d.speed / 2) / d.speed)
}

pub fn part_of(d: &Download) -> f32 {
    match d.size {
        _ if d.state == State::Done => 1.0,
        Some(size) if size > 0 => (d.done as f64 / size as f64).min(1.0) as f32,
        _ => 0.0,
    }
}

pub fn percent_of(d: &Download) -> Option<u8> {
    if d.state == State::Done { Some(100) } else { format::percent(d.done, d.size) }
}

pub fn tone_of(d: &Download) -> Tone {
    match d.state {
        State::Running | State::Waiting => Tone::Plain,
        State::Paused | State::Scheduled => Tone::Quiet,
        State::NeedsYou => Tone::Bad,
        State::Done => Tone::Good,
    }
}

pub fn can_go_on(d: &Download) -> bool {
    matches!(d.state, State::Paused | State::Scheduled) || (d.state == State::NeedsYou && !link_expired(d))
}

pub fn link_expired(d: &Download) -> bool {
    d.problem == Some(Problem::LinkExpired)
}

/// The name a picture is chosen by. A folder ends with a slash.
pub fn picture_name(d: &Download) -> &str {
    if d.path.ends_with('/') { "/" } else { &d.name }
}

/// The real icon of a finished file, else a picture of its type.
pub fn picture<'a>(app: &App, d: &Download, px: f32) -> Element<'a, Message> {
    app.icons.of(d.id).map_or_else(|| app.ui.file(picture_name(d), px), |icon| app.ui.real_icon(icon, px))
}

pub fn size_words(d: &Download) -> String {
    d.size.map_or_else(|| words::UNKNOWN_SIZE().into(), format::size)
}

/// How a download that doesn't run is doing.
fn standing<'a>(app: &App, d: &Download) -> Element<'a, Message> {
    let (icon, says, tone) = match d.state {
        State::Running | State::Waiting => (Icon::Timer, words::WAITING().to_string(), Tone::Plain),
        State::Scheduled => {
            (Icon::Timer, d.start_at.map_or(words::WAITING().into(), format::clock), Tone::Plain)
        }
        State::Paused => (Icon::Pause, words::PAUSED().into(), Tone::Plain),
        State::NeedsYou => (Icon::Warn, words::problem_short(d.problem.as_ref()).into(), Tone::Warn),
        State::Done if app.missing.contains(&d.id) => (Icon::Close, words::NOT_THERE().into(), Tone::Quiet),
        State::Done if d.sha256.is_some() => (Icon::Check, words::CHECKED().into(), Tone::Good),
        State::Done => (Icon::Check, words::HERE().into(), Tone::Good),
    };
    app.ui.state(icon, says, tone)
}

/// The one thing most people want to do with this row.
fn row_button<'a>(app: &App, d: &Download) -> Element<'a, Message> {
    let ids = vec![d.id];
    let (icon, label, press) = match d.state {
        State::Running | State::Waiting => (Icon::Pause, words::PAUSE(), Message::Pause(ids)),
        State::Paused | State::Scheduled => (Icon::Play, words::RESUME(), Message::Resume(ids)),
        State::NeedsYou if link_expired(d) => (Icon::Link, words::PASTE_LINK(), Message::AskNewLink(d.id)),
        State::NeedsYou => (Icon::Refresh, words::TRY_AGAIN(), Message::Resume(ids)),
        State::Done => (Icon::Folder, words::SHOW_FOLDER(), Message::ShowFolder(d.id)),
    };
    app.ui.icon_button(Button::Quiet, icon, label, dim::SMALL_CONTROL, Some(press))
}

/// Shares of the width: name, progress, speed, left, button. And: name, size, state, day, button.
const RUNNING: [u16; 5] = [42, 23, 15, 11, 9];
const FILES: [u16; 5] = [42, 12, 20, 17, 9];

fn cells<'a>(shares: [u16; 5], cells: [Element<'a, Message>; 5]) -> Row<'a, Message> {
    let last = cells.len() - 1;
    let cells = shares.into_iter().zip(cells).enumerate().map(|(i, (share, cell))| {
        let cell = container(cell).padding([0.0, gap::M]).width(Length::FillPortion(share));
        if i == last { cell.align_right(Length::FillPortion(share)) } else { cell }.into()
    });
    Row::with_children(cells).align_y(Alignment::Center).height(Length::Fill)
}

fn progress_words(d: &Download) -> String {
    percent_of(d).map_or_else(|| format::size(d.done), |p| format!("{p}%"))
}

fn line<'a>(app: &App, d: &'a Download, files: bool, above: bool) -> Element<'a, Message> {
    let ui = app.ui;
    let t = ui.t;
    let id = d.id;
    let names = column![
        ui.cut(d.name.as_str(), Kind::Name, t.fg),
        ui.cut(words::from(&size_words(d), &host(&d.url)), Kind::Micro, t.fg_3)
    ];
    let name = row![
        ui.checkbox(app.chosen.has(id), Message::Check(id)),
        row![picture(app, d, dim::FILE), names].spacing(gap::NAME).align_y(Alignment::Center),
    ];
    let name = name.spacing(gap::L).align_y(Alignment::Center).into();
    let button = row_button(app, d);
    let row = if files {
        let day = format::day(d.finished.unwrap_or(d.added), app.now());
        let state = if d.state == State::Running {
            ui.text(progress_words(d), Kind::Small, t.fg_2)
        } else {
            standing(app, d)
        };
        let size = ui.text(size_words(d), Kind::Plain, t.fg);
        cells(FILES, [name, size, state, ui.text(day, Kind::Plain, t.fg_2), button])
    } else {
        let share = ui.text(progress_words(d), Kind::Small, t.fg_2);
        let share = container(share).align_right(Length::Fixed(dim::PERCENT));
        let progress = row![ui.bar(part_of(d), tone_of(d)), share].spacing(gap::M).align_y(Alignment::Center);
        let speed = if d.state == State::Running {
            let (value, unit) = format::speed(d.speed);
            ui.strong_value(value, unit)
        } else {
            standing(app, d)
        };
        let left = seconds_left(d).map_or(String::new(), format::left_line);
        cells(RUNNING, [name, progress.into(), speed, ui.text(left, Kind::Plain, t.fg_2), button])
    };
    ui.choosable(
        row,
        app.chosen.has(id),
        above,
        move |how| Message::Press(id, how),
        move |at| Message::Menu(id, at),
    )
}

/// What a line of the list belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Key {
    Row(Id),
    Queue(u32),
    AddQueue,
}

fn table(app: &App, files: bool) -> Element<'_, Message> {
    let ui = app.ui;
    let shown = app.shown();
    if shown.is_empty() {
        if app.all_here() {
            let show = ui.button(
                Button::Plain,
                None,
                words::SHOW_FINISHED(),
                Some(Message::Filter(Filter::Finished)),
            );
            return ui.empty(Icon::Check, words::ALL_HERE(), words::ALL_HERE_SUB(), vec![show]);
        }
        if matches!(app.page, Page::Queue(_)) {
            return ui.empty(Icon::Moon, words::QUEUE_EMPTY(), words::QUEUE_EMPTY_SUB(), Vec::new());
        }
        return ui.empty(Icon::Search, words::NONE_FOUND(), words::NONE_FOUND_SUB(), Vec::new());
    }
    let label = |words| ui.column(words);
    let all = shown.iter().all(|d| app.chosen.has(d.id));
    let name = row![ui.checkbox(all, Message::CheckAll), label(words::NAME())].spacing(gap::L);
    let name = name.align_y(Alignment::Center).into();
    let head = if files {
        let day = if app.page == Page::List(None) { words::FINISHED() } else { words::ADDED() };
        cells(FILES, [name, label(words::SIZE()), label(words::STATE()), label(day), label("")])
    } else {
        cells(
            RUNNING,
            [name, label(words::PROGRESS()), label(words::SPEED()), label(words::LEFT()), label("")],
        )
    };
    // ponytail: every row is built each time, fine for thousands; build only the visible ones if lists get longer.
    let queues = if app.shows_queues() { app.settings.queues.as_slice() } else { &[] };
    let group = |d: &Download| d.queue.and_then(|id| queues.iter().position(|q| q.id == id));
    let mut rows = Vec::new();
    let mut opened = 0;
    let everything = app.filter == Filter::All && !queues.is_empty();
    for (i, d) in shown.iter().enumerate() {
        let of = group(d).map_or(0, |place| place + 1);
        while opened < of {
            rows.push((Key::Queue(queues[opened].id), queues::group(app, &queues[opened])));
            opened += 1;
        }
        let first = i == 0 || group(shown[i - 1]) != group(d);
        let beside = first || app.chosen.has(d.id) || app.chosen.has(shown[i - 1].id);
        rows.push((Key::Row(d.id), line(app, d, files, !beside)));
    }
    if everything {
        rows.extend(queues[opened..].iter().map(|q| (Key::Queue(q.id), queues::group(app, q))));
    }
    if app.shows_queues() && app.filter == Filter::All {
        let add =
            ui.button(Button::Quiet, Some(Icon::Plus), words::ADD_QUEUE(), Some(Message::AskQueue(None)));
        rows.push((Key::AddQueue, add));
    }
    let rows = ui.scroll(ui.rows(rows)).id(LIST).height(Length::Fill);
    column![container(head).height(dim::TABLE_HEAD), rows].spacing(gap::M).into()
}

fn head<'a>(
    app: &'a App,
    title: &'a str,
    below: String,
    buttons: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let ui = app.ui;
    let words = column![ui.text(title, Kind::PageTitle, ui.t.fg), ui.cut(below, Kind::Plain, ui.t.fg_2)];
    ui.between(words.spacing(gap::HAIR), Row::with_children(buttons).spacing(gap::M))
}

/// Pause or go on with everything, or with the chosen ones when there are several.
fn main_order<'a>(app: &App) -> Option<Element<'a, Message>> {
    let chosen = app.chosen_downloads();
    let several = chosen.len() > 1;
    let from: Vec<&Download> = if several { chosen } else { app.list.iter().collect() };
    let run: Vec<_> = from.iter().filter(|d| App::runs(d)).map(|d| d.id).collect();
    let rest: Vec<_> = from.iter().filter(|d| d.state == State::Paused).map(|d| d.id).collect();
    let (icon, says, press) = match (run.len(), rest.len(), several) {
        (0, 0, _) => return None,
        (0, _, false) => (Icon::Play, words::RESUME_ALL().to_string(), Message::ResumeAll),
        (_, _, false) => (Icon::Pause, words::PAUSE_ALL().to_string(), Message::PauseAll),
        (0, n, true) => (Icon::Play, words::several(words::RESUME(), n), Message::Resume(rest)),
        (n, _, true) => (Icon::Pause, words::several(words::PAUSE(), n), Message::Pause(run)),
    };
    Some(app.ui.button(Button::Plain, Some(icon), says, Some(press)))
}

fn overview(app: &App) -> String {
    let running: Vec<&Download> = app.list.iter().filter(|d| d.state == State::Running).collect();
    // Only when it is known for all of them.
    let times: Option<Vec<u64>> = running.iter().map(|d| seconds_left(d)).collect();
    let needs = app.list.iter().filter(|d| d.state == State::NeedsYou).count();
    words::overview(running.len(), times.and_then(|t| t.into_iter().max()), needs)
}

fn filters(app: &App) -> Element<'_, Message> {
    let ui = app.ui;
    let parts = Filter::ALL.map(|f| {
        let name = match f {
            Filter::All => words::ALL(),
            Filter::Running => words::RUNNING(),
            Filter::Waiting => words::WAITING(),
            Filter::NeedsYou => words::NEEDS_YOU(),
            Filter::Finished => words::FINISHED(),
        };
        let count = app.count(f);
        (words::counted(name, count), app.filter == f, Message::Filter(f))
    });
    let mut find = Field::new(&app.find, words::FIND(), Message::Find);
    find.icon = Some(Icon::Search);
    // The field stays first: the button must not take its place, or the cursor would be lost.
    let show = (app.prefs.dock == Dock::Off).then(|| {
        let press = Some(Message::Dock(Dock::Side));
        ui.icon_button(Button::Plain, Icon::DockSide, words::SHOW_SUMMARY(), dim::CONTROL, press)
    });
    let find_wide = if app.size.width < dim::NARROW { dim::FIND_SMALL } else { dim::FIND };
    let end = Row::new().push(container(ui.field(find)).width(find_wide)).push(show).spacing(gap::M);
    ui.between(ui.choice(parts.into()), end)
}

/// The hours of a queue and what can be done with it.
fn queue_head<'a>(app: &'a App, queue: &'a Queue) -> Element<'a, Message> {
    let ui = app.ui;
    let edit = Some(Message::AskQueue(Some(queue.id)));
    let buttons = vec![
        ui.button(Button::Plain, Some(Icon::Edit), words::EDIT_QUEUE(), edit),
        ui.button(Button::Main, Some(Icon::Play), words::START_NOW(), queues::start(app, queue.id)),
    ];
    let waits = app.list.iter().filter(|d| d.queue == Some(queue.id) && d.state != State::Done).count();
    let below = words::both(&queues::hours(queue), &words::downloads(waits));
    head(app, &queue.name, below, buttons)
}

pub fn view(app: &App, category: Option<Category>) -> Element<'_, Message> {
    let ui = app.ui;
    if let Some(why) = &app.broken {
        let words = format!("{} {why}", words::NO_ENGINE_SUB());
        return ui.still_page(ui.empty(Icon::Info, words::NO_ENGINE(), words, Vec::new()));
    }
    let add = ui.button(Button::Main, Some(Icon::Plus), words::ADD_LINK(), Some(Message::AskAdd));
    let queue = if let Page::Queue(id) = app.page { app.queue(id) } else { None };
    if app.list.is_empty() && queue.is_none() {
        return ui.still_page(ui.empty(Icon::Download, words::EMPTY_TITLE(), words::EMPTY(), vec![add]));
    }
    let mut buttons: Vec<_> = main_order(app).into_iter().collect();
    buttons.push(ui.button(Button::Plain, Some(Icon::List), words::ADD_MANY_SHORT(), Some(Message::AskMany)));
    buttons.push(add);
    let mut page = Column::new().spacing(gap::PAGE);
    if let Some(queue) = queue {
        page = page.push(queue_head(app, queue));
    } else if let Some(category) = category {
        let files = app.shown();
        let size = format::total(files.iter().filter_map(|d| d.size));
        page = page.push(head(app, category.name(), words::files(files.len(), &format::size(size)), buttons));
    } else {
        page = page.push(head(app, words::DOWNLOADS(), overview(app), buttons)).push(filters(app));
    }
    let files = category.is_some() || (queue.is_none() && app.filter == Filter::Finished);
    let table = container(table(app, files)).width(Length::Fill).height(Length::Fill);
    let chosen = app.chosen_downloads();
    // Without room beside the list the summary goes below it.
    let narrow = app.size.width < dim::NARROW && app.prefs.dock == Dock::Side;
    let dock = if narrow { Dock::Bottom } else { app.prefs.dock };
    let (mut side, mut below) = (None, None);
    if !chosen.is_empty() {
        match dock {
            Dock::Side => side = Some(container(summary::side(app, &chosen)).width(dim::SUMMARY)),
            Dock::Bottom => below = Some(summary::bottom(app, &chosen)),
            Dock::Off => {}
        }
    }
    // The list has the same place with and without a summary, so it never jumps to its top.
    let body = column![row![table].push(side).spacing(gap::PAGE)].push(below).spacing(gap::PAGE);
    ui.still_page(page.push(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;

    #[test]
    fn figures_of_the_sample() {
        let list = Sample::new().list();
        let first = &list[0];
        assert_eq!(percent_of(first), Some(68));
        assert_eq!(first.speed, 31_400_000);
        assert_eq!(seconds_left(first).map(format::left_line).as_deref(), Some("1 min"));
        assert_eq!(seconds_left(&list[4]), None, "paused");
        let unknown = Download { size: None, ..first.clone() };
        assert_eq!((percent_of(&unknown), seconds_left(&unknown)), (None, None));
        assert!(part_of(&unknown).abs() < f32::EPSILON);
        let count = |c| list.iter().filter(|d| Category::of(&d.name) == c).count();
        assert_eq!(Category::ALL.map(count), [14, 9, 6, 4, 12]);
    }
}
