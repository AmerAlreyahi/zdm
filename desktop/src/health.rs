//! How a server is doing, and its containers. Read only.
use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length, Padding, Task};
use zdm_servers::Problem;
use zdm_servers::health::{Container, Order, Reading, Space, Standing};
use zdm_terminal::{Input, Terminal};
use zdm_ui_kit::{Button, Head, Icon, Kind, Level, Line, Tone, dim, gap};

use crate::app::{App, Message as AppMessage, Page};
use crate::dialogs::Dialog;
use crate::servers::{Link, Part, Status, above, join};
use crate::{console, format, words};

const EVERY: Duration = Duration::from_secs(3);
/// Two readings closer together than this say nothing about a speed.
const APART: f64 = 0.5;
/// Readings in a line.
const REMEMBERED: usize = 40;
const LINE: f32 = 44.0;
/// The window with a log.
const LOG: f32 = 420.0;
/// What a dialog with the log needs around it, so that its button can be seen in a low window too.
const AROUND_LOG: f32 = 280.0;
const WIDE: f32 = 860.0;

/// What is known about a server while its page is open.
#[derive(Default)]
pub struct Health {
    /// Counts the times somebody came to look, so that only one round of questions goes on.
    round: u64,
    pub last: Option<Reading>,
    /// Shares of the whole, and bytes per second.
    pub processor: VecDeque<f32>,
    pub memory: VecDeque<f32>,
    pub down: VecDeque<f32>,
    pub up: f32,
    /// It isn't Linux.
    pub unknown: bool,
    pub trouble: Option<String>,
    /// None: not asked yet. An empty answer: there is no Docker.
    pub docker: Option<Result<Option<Vec<Container>>, String>>,
    /// Containers that are being started or stopped.
    pub busy: HashSet<String>,
    pub space: Counted,
}

/// What takes room in a folder.
#[derive(Default)]
pub struct Counted {
    pub folder: String,
    pub space: Option<Space>,
    /// The folder that is being counted now.
    pub counting: Option<String>,
    pub trouble: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Read(u32, u64, Result<Option<Reading>, Problem>),
    Again(u32, u64),
    AskDocker(u32),
    Docker(u32, Result<Option<Vec<Container>>, Problem>),
    AskStop(u32, String),
    Order(u32, String, Order),
    Ordered(u32, String, Result<(), Problem>),
    AskLog(u32, String),
    Log(u32, String, Result<String, Problem>),
    Scroll(Input),
    Count(u32, String),
    Counted(u32, String, Result<Space, Problem>),
}

fn say(message: Message) -> AppMessage {
    AppMessage::Health(message)
}

fn push(line: &mut VecDeque<f32>, value: f32) {
    line.push_back(value);
    if line.len() > REMEMBERED {
        line.pop_front();
    }
}

impl Health {
    /// Speeds and shares are what changed since the last reading.
    pub fn note(&mut self, now: Reading) {
        if now.memory > 0 {
            push(&mut self.memory, (now.memory_used as f64 / now.memory as f64) as f32);
        }
        let before = self.last.as_ref().filter(|b| now.up - b.up >= APART && now.ticks > b.ticks);
        if let Some(before) = before {
            let seconds = now.up - before.up;
            let speed = |now: u64, before: u64| (now.saturating_sub(before) as f64 / seconds) as f32;
            let busy = now.busy.saturating_sub(before.busy) as f64 / (now.ticks - before.ticks) as f64;
            push(&mut self.processor, busy.min(1.0) as f32);
            push(&mut self.down, speed(now.received, before.received));
            self.up = speed(now.sent, before.sent);
        }
        self.last = Some(now);
    }
}

impl App {
    fn shows(&self, id: u32, part: Part) -> bool {
        self.page == Page::Server(id) && self.servers.live.get(&id).is_some_and(|l| l.part == part)
    }

    fn health_link(&self, id: u32) -> Option<Link> {
        match &self.servers.live.get(&id)?.status {
            Status::Open(link) => Some(link.clone()),
            _ => None,
        }
    }

    /// Somebody looks at the status: a new round begins, and an older one ends.
    pub fn watch_health(&mut self, id: u32) -> Task<AppMessage> {
        let health = self.servers.health.entry(id).or_default();
        health.round += 1;
        let round = health.round;
        self.read_health(id, round)
    }

    fn read_health(&self, id: u32, round: u64) -> Task<AppMessage> {
        let Some(link) = self.health_link(id) else { return Task::none() };
        Task::perform(link.health(), move |answer| say(Message::Read(id, round, answer)))
    }

    pub fn ask_docker(&mut self, id: u32) -> Task<AppMessage> {
        let Some(link) = self.health_link(id) else { return Task::none() };
        Task::perform(link.containers(), move |answer| say(Message::Docker(id, answer)))
    }

    /// The folder of the files, unless another one was counted already.
    pub fn show_space(&mut self, id: u32) -> Task<AppMessage> {
        let folder = self.servers.live.get(&id).map(|l| l.folder.clone()).unwrap_or_default();
        let counted = &self.servers.health.entry(id).or_default().space;
        if counted.counting.is_some() || counted.space.is_some() || folder.is_empty() {
            return Task::none();
        }
        self.count_space(id, folder)
    }

    fn count_space(&mut self, id: u32, folder: String) -> Task<AppMessage> {
        let Some(link) = self.health_link(id) else { return Task::none() };
        let Some(health) = self.servers.health.get_mut(&id) else { return Task::none() };
        // One at a time: it is work for the disks of the server.
        if health.space.counting.is_some() {
            return Task::none();
        }
        health.space.counting = Some(folder.clone());
        let work = link.space(folder.clone());
        Task::perform(work, move |answer| say(Message::Counted(id, folder.clone(), answer)))
    }

    pub fn update_health(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Read(id, round, answer) => {
                let health = self.servers.health.get_mut(&id).filter(|h| h.round == round);
                let Some(health) = health else { return Task::none() };
                health.trouble = None;
                match answer {
                    Ok(Some(now)) => health.note(now),
                    Ok(None) => {
                        health.unknown = true;
                        return Task::none();
                    }
                    Err(problem) => health.trouble = Some(words::server_problem(&problem)),
                }
                let wait = async { tokio::time::sleep(EVERY).await };
                return Task::perform(wait, move |()| say(Message::Again(id, round)));
            }
            Message::Again(id, round) => {
                // Nobody asks a server for what nobody sees.
                let current = self.servers.health.get(&id).is_some_and(|h| h.round == round);
                if current && self.shows(id, Part::Status) && self.is_seen() {
                    return self.read_health(id, round);
                }
                if let Some(health) = self.servers.health.get_mut(&id).filter(|_| current) {
                    // Whoever comes back begins a new round.
                    health.round += 1;
                }
            }
            Message::AskDocker(id) => return self.ask_docker(id),
            Message::Docker(id, answer) => {
                let answer = answer.map_err(|problem| match problem {
                    Problem::NotAllowed => words::DOCKER_NOT_ALLOWED().into(),
                    problem => words::server_problem(&problem),
                });
                if let Some(health) = self.servers.health.get_mut(&id) {
                    health.docker = Some(answer);
                }
            }
            Message::AskStop(id, name) => self.open_dialog(Dialog::StopContainer { id, name }),
            Message::Order(id, name, order) => {
                if order == Order::Stop {
                    self.close_dialog();
                }
                let Some(link) = self.health_link(id) else { return Task::none() };
                let Some(health) = self.servers.health.get_mut(&id) else { return Task::none() };
                if !health.busy.insert(name.clone()) {
                    return Task::none();
                }
                let work = link.container(name.clone(), order);
                return Task::perform(work, move |done| say(Message::Ordered(id, name.clone(), done)));
            }
            Message::Ordered(id, name, done) => {
                if let Some(health) = self.servers.health.get_mut(&id) {
                    health.busy.remove(&name);
                }
                if let Err(problem) = done {
                    self.notice = Some(words::server_problem(&problem));
                }
                return self.ask_docker(id);
            }
            Message::AskLog(id, name) => {
                let Some(link) = self.health_link(id) else { return Task::none() };
                let work = link.log(name.clone());
                return Task::perform(work, move |log| say(Message::Log(id, name.clone(), log)));
            }
            Message::Log(id, name, Ok(log)) => {
                // Not over something else somebody has opened meanwhile.
                if self.dialog.is_none() && self.shows(id, Part::Docker) {
                    let mut term = Terminal::new(100, 24);
                    // Answers to questions in it go nowhere.
                    drop(term.feed(log.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes()));
                    self.open_dialog(Dialog::Log { name, term: Box::new(term) });
                }
            }
            Message::Log(_, _, Err(problem)) => self.notice = Some(words::server_problem(&problem)),
            Message::Scroll(input) => {
                let Some(Dialog::Log { term, .. }) = &mut self.dialog else { return Task::none() };
                match input {
                    Input::Size(columns, lines) => term.resize(columns, lines),
                    Input::Scroll(lines) => term.scroll(lines),
                    Input::Pick(spot) => term.pick(spot),
                    Input::Copy => return term.picked().map_or_else(Task::none, iced::clipboard::write),
                    Input::Write(bytes) if bytes == b"\x1b" => self.close_dialog(),
                    // There is nobody to write to.
                    Input::Write(_) | Input::Paste => {}
                }
            }
            Message::Count(id, folder) => return self.count_space(id, folder),
            Message::Counted(id, folder, answer) => {
                let counted = self.servers.health.get_mut(&id).map(|h| &mut h.space);
                let counted = counted.filter(|c| c.counting.as_ref() == Some(&folder));
                let Some(counted) = counted else { return Task::none() };
                counted.counting = None;
                match answer {
                    Ok(space) => {
                        (counted.folder, counted.space, counted.trouble) = (folder, Some(space), None);
                    }
                    // What was counted before stays.
                    Err(problem) => counted.trouble = Some(words::server_problem(&problem)),
                }
            }
        }
        Task::none()
    }
}

/// One figure, with its past and the value at the upper edge of that.
fn figure<'a>(
    app: &'a App,
    label: &'a str,
    (value, unit): (String, &'a str),
    below: String,
    line: Option<(&VecDeque<f32>, Option<f32>)>,
) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let line: Element<'_, AppMessage> = match line {
        Some((line, most)) => {
            let values = line.iter().copied().collect();
            ui.chart(Line { values, bands: 0, dot: !line.is_empty(), most }, LINE)
        }
        None => iced::widget::Space::new().height(LINE).into(),
    };
    let all = column![
        ui.text(label, Kind::Small, ui.t.fg_2),
        ui.kpi(&value, unit),
        line,
        ui.cut(below, Kind::Micro, ui.t.fg_3)
    ];
    ui.card(all.spacing(gap::S)).into()
}

fn percent(part: Option<&f32>) -> (String, &'static str) {
    (part.map_or_else(|| "–".into(), |p| format!("{:.0}", p * 100.0)), "%")
}

pub fn status<'a>(app: &'a App, id: u32) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let t = ui.t;
    let health = app.servers.health.get(&id);
    if health.is_some_and(|h| h.unknown) {
        return ui.empty(Icon::Info, words::NO_STATUS(), words::NO_STATUS_SUB(), Vec::new());
    }
    let Some((health, now)) = health.and_then(|h| h.last.as_ref().map(|now| (h, now))) else {
        let why = health.and_then(|h| h.trouble.as_deref()).unwrap_or_default();
        return ui.empty(Icon::Pulse, words::READING(), why, Vec::new());
    };
    let down = format::speed(health.down.back().copied().unwrap_or(0.0) as u64);
    let up = words::sent_speed(&format::speed_line(health.up as u64));
    let figures = Level::new(gap::PAGE)
        .card(
            Length::Fill,
            figure(
                app,
                words::PROCESSOR(),
                percent(health.processor.back()),
                words::cores(now.cores, now.load),
                Some((&health.processor, Some(1.0))),
            ),
        )
        .card(
            Length::Fill,
            figure(
                app,
                words::MEMORY(),
                percent(health.memory.back()),
                format::size_of(now.memory_used, now.memory),
                Some((&health.memory, Some(1.0))),
            ),
        )
        .card(Length::Fill, figure(app, words::NETWORK(), down, up, Some((&health.down, None))))
        .card(
            Length::Fill,
            figure(app, words::RUNNING_FOR(), format::left_short(now.up as u64), system_line(now), None),
        );
    let mut disks = Column::new().spacing(gap::XL).push(ui.text(words::DISKS(), Kind::Title, t.fg));
    for disk in &now.disks {
        let part = disk.used as f32 / disk.size.max(1) as f32;
        let tone = if part > 0.9 { Tone::Bad } else { Tone::Good };
        let size = ui.text(format::size_of(disk.used, disk.size), Kind::Small, t.fg_2);
        let names = ui.between(ui.cut(disk.place.as_str(), Kind::Small, t.fg), size);
        disks = disks.push(column![names, ui.bar(part, tone)].spacing(gap::S));
    }
    let mut tasks = Column::new().spacing(gap::M).push(ui.text(words::TASKS(), Kind::Title, t.fg));
    let cells = |all: [Element<'a, AppMessage>; 4]| {
        let shares = [42, 20, 20, 18].into_iter().zip(all);
        let cells = shares.map(|(s, c)| container(c).width(Length::FillPortion(s)).into());
        Row::with_children(cells).spacing(gap::S)
    };
    let label = |words| ui.column(words);
    tasks = tasks.push(cells([
        label(words::TASK()),
        label(words::USER()),
        label(words::PROCESSOR_AVERAGE()),
        label(words::MEMORY()),
    ]));
    for task in &now.tasks {
        tasks = tasks.push(cells([
            ui.cut(task.name.as_str(), Kind::Small, t.fg),
            ui.cut(task.user.as_str(), Kind::Small, t.fg_2),
            ui.text(format!("{:.1}%", task.processor), Kind::Small, t.fg_2),
            ui.text(format::size(task.memory), Kind::Small, t.fg_2),
        ]));
    }
    let below = Level::new(gap::PAGE).card(Length::Fill, ui.card(disks)).card(Length::Fill, ui.card(tasks));
    let trouble = health.trouble.clone().map(|why| ui.notice(why, Tone::Warn));
    let page = Column::new().push(trouble).push(figures).push(below).spacing(gap::PAGE);
    ui.scroll_clear(page).height(Length::Fill).into()
}

fn system_line(now: &Reading) -> String {
    [now.system.as_str(), now.kernel.as_str()]
        .into_iter()
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(words::COMMA())
}

pub fn docker<'a>(app: &'a App, id: u32) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let t = ui.t;
    let again =
        |look| ui.button(look, Some(Icon::Refresh), words::LOOK_AGAIN(), Some(say(Message::AskDocker(id))));
    let all = match app.servers.health.get(&id).and_then(|h| h.docker.as_ref()) {
        None => return ui.empty(Icon::Box, words::READING(), "", Vec::new()),
        Some(Err(why)) => {
            return ui.empty(Icon::Warn, words::DOCKER_CLOSED(), why.as_str(), vec![again(Button::Plain)]);
        }
        Some(Ok(None)) => return ui.empty(Icon::Box, words::NO_DOCKER(), words::NO_DOCKER_SUB(), Vec::new()),
        Some(Ok(Some(all))) if all.is_empty() => {
            return ui.empty(Icon::Box, words::NO_CONTAINERS(), "", vec![again(Button::Plain)]);
        }
        Some(Ok(Some(all))) => all,
    };
    // In a narrow window the ports make room for how it is and what can be done.
    let shares =
        if app.size.width < dim::NARROW { [16, 18, 18, 16, 0, 32] } else { [18, 19, 15, 16, 11, 21] };
    let cells = |all: [Element<'a, AppMessage>; 6]| {
        let cells = shares.into_iter().zip(all).filter(|(share, _)| *share > 0).map(|(share, cell)| {
            container(cell).padding([0.0, gap::M]).width(Length::FillPortion(share)).into()
        });
        Row::with_children(cells).align_y(Alignment::Center)
    };
    let label = |words| ui.column(words);
    let head = cells([
        label(words::NAME()),
        label(words::IMAGE()),
        label(words::STATE()),
        label(words::SINCE()),
        label(words::PORTS()),
        label(""),
    ]);
    let mut rows = Column::new();
    for one in all {
        let state = match one.state {
            Standing::Running => ui.state(Icon::Check, words::CONTAINER_RUNS(), Tone::Good),
            Standing::Restarting => ui.state(Icon::Warn, words::CONTAINER_RESTARTS(), Tone::Warn),
            Standing::Paused => ui.state(Icon::Pause, words::CONTAINER_PAUSED(), Tone::Quiet),
            Standing::Stopped => ui.state(Icon::Power, words::CONTAINER_STOPPED(), Tone::Quiet),
        };
        let busy = app.servers.health.get(&id).is_some_and(|h| h.busy.contains(&one.name));
        let name = || one.name.clone();
        let (words, press) = if one.state == Standing::Stopped {
            (words::START_IT(), Message::Order(id, name(), Order::Start))
        } else {
            (words::STOP(), Message::AskStop(id, name()))
        };
        let log = ui.button(Button::Quiet, None, words::LOG(), Some(say(Message::AskLog(id, name()))));
        let order = ui.button(Button::Plain, None, words, (!busy).then(|| say(press)));
        let orders = container(row![log, order].spacing(gap::XS)).align_right(Length::Fill);
        let line = cells([
            ui.cut(one.name.as_str(), Kind::Name, t.fg),
            ui.cut(one.image.as_str(), Kind::Small, t.fg_2),
            state,
            ui.cut(one.since.as_str(), Kind::Small, t.fg_2),
            ui.cut(one.ports.as_str(), Kind::Micro, t.fg_3),
            orders.into(),
        ]);
        rows = rows.push(ui.rule()).push(line.height(dim::ITEM));
    }
    let count = words::containers(all.len(), all.iter().filter(|c| c.state == Standing::Running).count());
    let above = ui.between(ui.text(count, Kind::Plain, t.fg_2), again(Button::Plain));
    // The bar stands beside the buttons, not on them; the words above keep to their columns.
    let beside =
        |content: Element<'a, AppMessage>| container(content).padding(Padding::ZERO.right(gap::PAGE));
    let rows = ui.scroll(beside(rows.into())).height(Length::Fill);
    column![above, beside(row![head].height(dim::TABLE_HEAD).into()), rows].spacing(gap::M).into()
}

pub fn space<'a>(app: &'a App, id: u32) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let t = ui.t;
    let Some(counted) = app.servers.health.get(&id).map(|h| &h.space) else { return Column::new().into() };
    let trouble = counted.trouble.clone().map(|why| ui.notice(why, Tone::Warn));
    let Some(space) = &counted.space else {
        let (title, folder) = (words::COUNTING(), counted.counting.as_deref().unwrap_or_default());
        let page = Column::new().push(trouble).spacing(gap::PAGE);
        return match counted.counting {
            Some(_) => ui.empty(Icon::Disk, title, folder, Vec::new()),
            None => page.into(),
        };
    };
    let free = counted.counting.is_none();
    let count = |folder: String| free.then(|| say(Message::Count(id, folder)));
    let up = above(&counted.folder).and_then(count);
    let up = ui.icon_button(Button::Plain, Icon::Up, words::FOLDER_ABOVE(), dim::CONTROL, up);
    // Where one is matters more than how one came there.
    let here = counted.folder.rsplit('/').find(|name| !name.is_empty()).unwrap_or("/");
    let names = column![
        ui.cut(here, Kind::Title, t.fg),
        ui.cut(words::space_of(&format::size(space.all), space.closed), Kind::Small, t.fg_2),
        ui.cut(counted.folder.as_str(), Kind::Micro, t.fg_3)
    ];
    let again = if free { words::COUNT_AGAIN() } else { words::COUNTING() };
    let again = ui.button(Button::Plain, Some(Icon::Refresh), again, count(counted.folder.clone()));
    let head = row![up, names.width(Length::Fill), again].spacing(gap::L).align_y(Alignment::Center);
    let mut rows = Column::new();
    // The largest first; what comes after these hardly matters.
    for (name, size) in space.parts.iter().take(200) {
        let part = *size as f32 / space.all.max(1) as f32;
        let folder = join(&counted.folder, name);
        let press = move |how| match (how, free) {
            (zdm_ui_kit::Press::Twice, true) => say(Message::Count(id, folder.clone())),
            _ => AppMessage::CloseMenu,
        };
        let line = row![
            container(ui.cut(name.as_str(), Kind::Name, t.fg)).width(Length::FillPortion(5)),
            container(ui.bar(part, Tone::Plain)).width(Length::FillPortion(6)),
            container(ui.text(format::size(*size), Kind::Small, t.fg)).width(Length::FillPortion(2)),
        ];
        let line = container(line.spacing(gap::PAGE).align_y(Alignment::Center)).padding([0.0, gap::M]);
        let line = line.center_y(Length::Fill);
        rows = rows.push(ui.choosable(line, false, true, press, |_| AppMessage::CloseMenu));
    }
    let hint = ui.text(words::SPACE_HINT(), Kind::Micro, t.fg_3);
    Column::new()
        .push(head)
        .push(trouble)
        .push(ui.scroll(rows).height(Length::Fill))
        .push(hint)
        .spacing(gap::PAGE)
        .into()
}

/// The last lines of a container.
pub fn log<'a>(app: &'a App, name: &'a str, term: &'a Terminal) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let close = Some(AppMessage::CloseDialog);
    let high = LOG.min(app.size.height - AROUND_LOG);
    let body = vec![
        container(console::screen(app, term, |input| say(Message::Scroll(input)))).height(high).into(),
        ui.answers(vec![ui.button(Button::Main, None, words::CLOSE(), close)]),
    ];
    let head = Head { icon: None, title: words::log_of(name), sub: None, close: words::CLOSE() };
    ui.dialog(head, WIDE, AppMessage::CloseDialog, body)
}

pub fn stop<'a>(app: &'a App, id: u32, name: &'a str) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let send = Some(say(Message::Order(id, name.to_string(), Order::Stop)));
    let body = vec![ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Danger, None, words::STOP(), send),
    ])];
    let head = Head {
        icon: Some((Icon::Warn, Tone::Warn)),
        title: words::stop_title(name),
        sub: Some(words::STOP_SUB().into()),
        close: words::CLOSE(),
    };
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z25_shares_and_speeds_come_from_two_readings() {
        let mut h = Health::default();
        let one =
            Reading { up: 10.0, busy: 100, ticks: 1000, memory: 8, memory_used: 2, ..Reading::default() };
        h.note(one.clone());
        assert!(h.processor.is_empty(), "one says nothing yet");
        h.note(Reading { up: 12.0, busy: 150, ticks: 1200, received: 4000, sent: 1000, ..one.clone() });
        assert_eq!((h.processor.back(), h.down.back(), h.up), (Some(&0.25), Some(&2000.0), 500.0));
        // Started again meanwhile: its counters begin anew.
        h.note(one);
        assert_eq!(h.processor.len(), 1);
        assert_eq!(h.memory.len(), 3);
    }

    #[test]
    fn z25_no_server_can_break_the_picture() {
        let of = |up, n| Reading {
            up,
            busy: n,
            ticks: n,
            memory: n,
            memory_used: n,
            received: n,
            sent: n,
            ..Reading::default()
        };
        let ends = [0.0, 1e-30, 0.4, 1.0, 1e12, f64::INFINITY, f64::NAN];
        for (a, b) in ends.iter().flat_map(|a| ends.map(|b| (*a, b))) {
            let mut h = Health::default();
            h.note(of(a, 0));
            h.note(of(b, u64::MAX));
            h.note(of(b, 1));
            let mut all = h.processor.iter().chain(&h.memory).chain(&h.down).chain([&h.up]);
            assert!(all.all(|v| v.is_finite()), "{a} {b}");
        }
    }
}
