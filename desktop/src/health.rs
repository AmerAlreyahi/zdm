//! How a server is doing, and its containers. Read only.
use std::collections::VecDeque;
use std::time::Duration;

use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length, Task};
use zdm_servers::Problem;
use zdm_servers::health::{Container, Reading};
use zdm_ui_kit::{Button, Icon, Kind, Level, Line, Tone, dim, gap};

use crate::app::{App, Message as AppMessage, Page};
use crate::servers::{Link, Part, Status};
use crate::{format, words};

const EVERY: Duration = Duration::from_secs(3);
/// Two readings closer together than this say nothing about a speed.
const APART: f64 = 0.5;
/// Readings in a line.
const REMEMBERED: usize = 40;
const LINE: f32 = 44.0;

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
}

#[derive(Debug, Clone)]
pub enum Message {
    Read(u32, u64, Result<Option<Reading>, Problem>),
    Again(u32, u64),
    AskDocker(u32),
    Docker(u32, Result<Option<Vec<Container>>, Problem>),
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
                    Problem::NotAllowed => words::DOCKER_NOT_ALLOWED.into(),
                    problem => words::server_problem(&problem),
                });
                if let Some(health) = self.servers.health.get_mut(&id) {
                    health.docker = Some(answer);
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
        return ui.empty(Icon::Info, words::NO_STATUS, words::NO_STATUS_SUB, Vec::new());
    }
    let Some((health, now)) = health.and_then(|h| h.last.as_ref().map(|now| (h, now))) else {
        let why = health.and_then(|h| h.trouble.as_deref()).unwrap_or_default();
        return ui.empty(Icon::Pulse, words::READING, why, Vec::new());
    };
    let down = format::speed(health.down.back().copied().unwrap_or(0.0) as u64);
    let up = words::sent_speed(&format::speed_line(health.up as u64));
    let figures = Level::new(gap::PAGE)
        .card(
            Length::Fill,
            figure(
                app,
                words::PROCESSOR,
                percent(health.processor.back()),
                words::cores(now.cores, now.load),
                Some((&health.processor, Some(1.0))),
            ),
        )
        .card(
            Length::Fill,
            figure(
                app,
                words::MEMORY,
                percent(health.memory.back()),
                format::size_of(now.memory_used, now.memory),
                Some((&health.memory, Some(1.0))),
            ),
        )
        .card(Length::Fill, figure(app, words::NETWORK, down, up, Some((&health.down, None))))
        .card(
            Length::Fill,
            figure(app, words::RUNNING_FOR, format::left(now.up as u64), system_line(now), None),
        );
    let mut disks = Column::new().spacing(gap::XL).push(ui.text(words::DISKS, Kind::Title, t.fg));
    for disk in &now.disks {
        let part = disk.used as f32 / disk.size.max(1) as f32;
        let tone = if part > 0.9 { Tone::Bad } else { Tone::Good };
        let size = ui.text(format::size_of(disk.used, disk.size), Kind::Small, t.fg_2);
        let names = ui.between(ui.cut(disk.place.as_str(), Kind::Small, t.fg), size);
        disks = disks.push(column![names, ui.bar(part, tone)].spacing(gap::S));
    }
    let mut tasks = Column::new().spacing(gap::M).push(ui.text(words::TASKS, Kind::Title, t.fg));
    let cells = |all: [Element<'a, AppMessage>; 4]| {
        let shares = [46, 22, 16, 16].into_iter().zip(all);
        Row::with_children(shares.map(|(s, c)| container(c).width(Length::FillPortion(s)).into()))
    };
    let label = |words: &'static str| ui.text(words, Kind::Column, t.fg_3);
    tasks = tasks.push(cells([
        label(words::TASK),
        label(words::USER),
        label(words::PROCESSOR_AVERAGE),
        label(words::MEMORY),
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
    ui.scroll(page).height(Length::Fill).into()
}

fn system_line(now: &Reading) -> String {
    [now.system.as_str(), now.kernel.as_str()]
        .into_iter()
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn docker<'a>(app: &'a App, id: u32) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let t = ui.t;
    let again =
        |look| ui.button(look, Some(Icon::Refresh), words::LOOK_AGAIN, Some(say(Message::AskDocker(id))));
    let all = match app.servers.health.get(&id).and_then(|h| h.docker.as_ref()) {
        None => return ui.empty(Icon::Box, words::READING, "", Vec::new()),
        Some(Err(why)) => {
            return ui.empty(Icon::Warn, words::DOCKER_CLOSED, why.as_str(), vec![again(Button::Plain)]);
        }
        Some(Ok(None)) => return ui.empty(Icon::Box, words::NO_DOCKER, words::NO_DOCKER_SUB, Vec::new()),
        Some(Ok(Some(all))) if all.is_empty() => {
            return ui.empty(Icon::Box, words::NO_CONTAINERS, "", vec![again(Button::Plain)]);
        }
        Some(Ok(Some(all))) => all,
    };
    let cells = |all: [Element<'a, AppMessage>; 5]| {
        let cells = [20, 26, 14, 24, 16].into_iter().zip(all).map(|(share, cell)| {
            container(cell).padding([0.0, gap::M]).width(Length::FillPortion(share)).into()
        });
        Row::with_children(cells).align_y(Alignment::Center)
    };
    let label = |words: &'static str| ui.text(words, Kind::Column, t.fg_3);
    let head = cells([
        label(words::NAME),
        label(words::IMAGE),
        label(words::STATE),
        label(words::SINCE),
        label(words::PORTS),
    ]);
    let mut rows = Column::new();
    for one in all {
        let state = if one.running {
            ui.status(Icon::Check, words::CONTAINER_RUNS, Tone::Good)
        } else {
            ui.status(Icon::Pause, words::CONTAINER_STOPPED, Tone::Quiet)
        };
        let line = cells([
            ui.cut(one.name.as_str(), Kind::Name, t.fg),
            ui.cut(one.image.as_str(), Kind::Small, t.fg_2),
            state,
            ui.cut(one.since.as_str(), Kind::Small, t.fg_2),
            ui.cut(one.ports.as_str(), Kind::Micro, t.fg_3),
        ]);
        rows = rows.push(ui.rule()).push(line.height(dim::ITEM));
    }
    let count = words::containers(all.len(), all.iter().filter(|c| c.running).count());
    let above = ui.between(ui.text(count, Kind::Plain, t.fg_2), again(Button::Plain));
    column![above, row![head].height(dim::TABLE_HEAD), ui.scroll(rows).height(Length::Fill)]
        .spacing(gap::M)
        .into()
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
