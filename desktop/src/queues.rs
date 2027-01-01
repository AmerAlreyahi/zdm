//! Queues: their groups in the list, and the dialog that changes one.
use iced::widget::{Row, container, row};
use iced::{Alignment, Element, Length};
use zdm_protocol::{Queue, State};
use zdm_ui_kit::{Button, Field, Head, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Filter, Message as AppMessage, Page};
use crate::dialogs::{FIRST, Message, Say};
use crate::{format, words};

const MOST_AT_ONCE: u8 = 8;

/// A queue as somebody writes it. The hours stay words until they are right.
pub struct Draft {
    /// 0 for a new one.
    id: u32,
    name: String,
    from: String,
    until: String,
    days: u8,
    at_once: u8,
}

#[derive(Debug, Clone)]
pub enum Change {
    Name(String),
    From(String),
    Until(String),
    Day(u8),
    AtOnce(u8),
    Delete,
}

impl Draft {
    pub fn of(queue: Option<&Queue>) -> Self {
        let new = Queue { id: 0, name: String::new(), from: 120, until: 420, days: 0b111_1111, at_once: 2 };
        let q = queue.unwrap_or(&new);
        let (from, until) = (format::hour_and_minute(q.from), format::hour_and_minute(q.until));
        Self { id: q.id, name: q.name.clone(), from, until, days: q.days, at_once: q.at_once }
    }

    /// The queue, once everything is there.
    pub fn ready(&self) -> Option<Queue> {
        let name = self.name.trim().to_string();
        let (from, until) = (format::minutes(&self.from)?, format::minutes(&self.until)?);
        let whole = !name.is_empty() && self.days != 0;
        whole.then_some(Queue { id: self.id, name, from, until, days: self.days, at_once: self.at_once })
    }

    pub fn change(&mut self, change: Change) {
        match change {
            Change::Name(name) => self.name = name.chars().take(30).collect(),
            Change::From(from) => self.from = from,
            Change::Until(until) => self.until = until,
            Change::Day(day) => self.days ^= 1 << day,
            Change::AtOnce(count) => self.at_once = count,
            Change::Delete => {}
        }
    }
}

impl App {
    pub fn save_queue(&mut self, mut queue: Queue) {
        let queues = &mut self.settings.queues;
        if queue.id == 0 {
            queue.id = queues.iter().map(|q| q.id).max().unwrap_or(0) + 1;
            queues.push(queue);
        } else if let Some(old) = queues.iter_mut().find(|q| q.id == queue.id) {
            *old = queue;
        }
        self.engine.set_settings(self.settings.clone());
    }

    /// Its downloads stay, and run at any hour from now on.
    pub fn delete_queue(&mut self, draft_of: u32) {
        self.settings.queues.retain(|q| q.id != draft_of);
        self.engine.set_settings(self.settings.clone());
    }

    pub fn queue(&self, id: u32) -> Option<&Queue> {
        self.settings.queues.iter().find(|q| q.id == id)
    }

    /// Queues are groups of the list only where everything is shown.
    pub fn shows_queues(&self) -> bool {
        matches!(self.page, Page::List(None)) && self.filter != Filter::Finished
    }
}

impl Draft {
    pub fn id(&self) -> u32 {
        self.id
    }
}

/// When it runs: "from 02:00 to 07:00, Sat Sun".
pub fn hours(queue: &Queue) -> String {
    let hours = words::hours(&format::hour_and_minute(queue.from), &format::hour_and_minute(queue.until));
    match days(queue.days) {
        Some(days) => words::both(&hours, &days),
        None => hours,
    }
}

/// Starts what waits in it. Without a download that waits there is nothing to press.
pub fn start(app: &App, id: u32) -> Option<AppMessage> {
    let waits = app.list.iter().any(|d| d.queue == Some(id) && d.state == State::Scheduled);
    waits.then_some(AppMessage::StartQueue(id))
}

/// The line above the downloads of a queue.
/// A longer name ends in dots, so that the hours have room beside it.
const NAME: f32 = 300.0;

pub fn group<'a>(app: &App, queue: &Queue) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let id = queue.id;
    let hours = hours(queue);
    let name = container(ui.cut(queue.name.as_str(), Kind::Title, ui.t.fg)).max_width(NAME);
    let title = row![name, ui.cut(hours, Kind::Plain, ui.t.fg_3)];
    let edit = ui.icon_button(
        Button::Quiet,
        Icon::Edit,
        words::EDIT_QUEUE(),
        dim::CONTROL,
        Some(AppMessage::AskQueue(Some(id))),
    );
    let start = ui.button(Button::Quiet, Some(Icon::Play), words::START_NOW(), start(app, id));
    let line =
        ui.between(title.spacing(gap::M).align_y(Alignment::Center), row![edit, start].spacing(gap::S));
    container(line).height(dim::ROW).align_y(Alignment::Center).padding([0.0, gap::M]).into()
}

/// Only said when it isn't every day.
fn days(days: u8) -> Option<String> {
    let on = |day: &usize| days & (1 << day) != 0;
    match days {
        0b111_1111 => None,
        0b001_1111 => Some(words::WEEKDAYS().into()),
        0b110_0000 => Some(words::WEEKENDS().into()),
        _ => Some((0..7).filter(on).map(words::weekday).collect::<Vec<_>>().join(" ")),
    }
}

pub fn view<'a>(app: &'a App, to: Say, draft: &'a Draft) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let say = move |change| to.say(Message::Queue(change));
    let mut name = Field::new(&draft.name, words::QUEUE_NAME(), move |s| say(Change::Name(s)));
    name.id = Some(FIRST);
    name.on_submit = Some(to.say(Message::Send));
    let clock = |words: &'a str, change: fn(String) -> Change| {
        let mut field = Field::new(words, "02:00", move |s| say(change(s)));
        field.icon = Some(Icon::Timer);
        field.on_submit = Some(to.say(Message::Send));
        let wrong = format::minutes(words).is_none().then(|| words::HOUR_BAD().to_string());
        (ui.field(field), wrong)
    };
    let (from, from_wrong) = clock(&draft.from, Change::From);
    let (until, until_wrong) = clock(&draft.until, Change::Until);
    let counts: Vec<Count> = (1..=MOST_AT_ONCE).map(Count).collect();
    let at_once = ui.select(counts, Some(Count(draft.at_once)), move |c| say(Change::AtOnce(c.0)));
    let days = (0..7).map(|i| (i, words::weekday(i))).map(|(i, day)| {
        let look = if draft.days & (1 << i) != 0 { Button::Chosen } else { Button::Plain };
        ui.button_wide(look, day, Some(say(Change::Day(i as u8))))
    });
    let mut answers = Row::new().spacing(gap::M);
    if draft.id != 0 {
        answers =
            answers.push(ui.button(Button::Danger, None, words::DELETE_QUEUE(), Some(say(Change::Delete))));
    }
    let yes = row![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::SAVE(), draft.ready().map(|_| to.say(Message::Send))),
    ];
    let no_day = (draft.days == 0).then(|| ui.notice(words::NO_DAY().into(), Tone::Warn));
    let mut body = vec![
        ui.labelled(words::NAME(), ui.field(name), None),
        row![
            ui.labelled(words::STARTS(), from, from_wrong),
            ui.labelled(words::STOPS(), until, until_wrong),
            ui.labelled(words::AT_ONCE(), at_once, None),
        ]
        .spacing(gap::L)
        .into(),
        ui.labelled(words::DAYS_TITLE(), Row::with_children(days).spacing(gap::S).width(Length::Fill), None),
    ];
    body.extend(no_day);
    body.push(ui.between(answers, yes.spacing(gap::M)));
    let title = if draft.id == 0 { words::NEW_QUEUE() } else { words::EDIT_QUEUE() };
    let head = Head { icon: None, title: title.into(), sub: None, close: words::CLOSE() };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Count(u8);

impl std::fmt::Display for Count {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&words::downloads(self.0.into()))
    }
}
