//! Servers and other PCs are one part of ZDM. It is turned on and off as a whole, in the settings and nowhere else.
use iced::widget::{Column, column, container, row};
use iced::{Alignment, Element, Length, Task};
use zdm_protocol::{Id, Problem, State};
use zdm_servers::shelf;
use zdm_ui_kit::{Button, Head, Icon, Kind, Level, Tone, dim, gap, icon};

use crate::app::{App, Message as AppMessage};
use crate::dialogs::Dialog;
use crate::look::section;
use crate::servers::{Message as Servers, Saved, Status};
use crate::{server_view, words};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    On,
    /// The button. It asks first when something would stop.
    Off,
    /// The answer to that: now, or when everything has arrived.
    Now(bool),
    Sure,
    /// Not at the end either.
    KeepOn,
}

/// What is on its way to or from the servers.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Moving {
    pub files: usize,
    /// The servers it moves with.
    with: Vec<u32>,
    downloads: Vec<Id>,
    sends: bool,
}

fn say(message: Message) -> AppMessage {
    AppMessage::Switch(message)
}

impl App {
    pub fn moving(&self) -> Moving {
        let mut moving = Moving::default();
        for server in &self.servers.all {
            let before = moving.files;
            if let Some(sending) = self.servers.sending.get(&server.id) {
                let (at, all) = sending.count();
                moving.files += all - at + 1;
                moving.sends = true;
            }
            let to = server.address();
            let here = self.list.iter().filter(|d| matches!(d.state, State::Running | State::Waiting));
            // One that waits for a sign-in nobody is at would keep the servers on for ever.
            let here = here.filter(|d| d.problem != Some(Problem::SignIn) || self.may_open(server));
            for d in here.filter(|d| shelf::is_on(&d.url, &to)) {
                // Two entries can be one address.
                if !moving.downloads.contains(&d.id) {
                    moving.downloads.push(d.id);
                    moving.files += 1;
                }
            }
            if moving.files > before {
                moving.with.push(server.id);
            }
        }
        moving
    }

    fn may_open(&self, server: &Saved) -> bool {
        match self.servers.live.get(&server.id).map(|live| &live.status) {
            None => server.is_known(),
            Some(Status::Opening | Status::Open(_)) => true,
            Some(Status::Closed | Status::Failed(_)) => false,
        }
    }

    /// What stopped a download, and what to do about it here.
    pub fn why(&self, problem: &Problem) -> String {
        match problem {
            Problem::SignIn if !self.prefs.servers => words::SERVERS_ARE_OFF().into(),
            problem => words::problem(problem),
        }
    }

    pub fn switch_servers(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::On => {
                self.prefs.servers = true;
                self.save_prefs();
                return self.connect_waiting();
            }
            Message::Off if self.moving().files == 0 && self.servers.consoles.is_empty() => {
                return self.turn_servers_off();
            }
            Message::Off => self.open_dialog(Dialog::ServersOff { now: false }),
            Message::Now(choice) => {
                if let Some(Dialog::ServersOff { now }) = &mut self.dialog {
                    *now = choice;
                }
            }
            Message::Sure => {
                let Some(Dialog::ServersOff { now }) = self.dialog else { return Task::none() };
                self.close_dialog();
                if now || self.moving().files == 0 {
                    return self.turn_servers_off();
                }
                self.prefs.servers_ending = true;
                self.save_prefs();
            }
            Message::KeepOn => {
                self.prefs.servers_ending = false;
                self.save_prefs();
            }
        }
        Task::none()
    }

    /// The last file has arrived, and that is what the servers were still on for.
    pub fn end_servers(&mut self) -> Task<AppMessage> {
        let over = self.prefs.servers && self.prefs.servers_ending && self.moving().files == 0;
        if over { self.turn_servers_off() } else { Task::none() }
    }

    /// Everything stays saved. Only the connections end, and what went through them.
    fn turn_servers_off(&mut self) -> Task<AppMessage> {
        self.moving().downloads.into_iter().for_each(|id| self.engine.pause(id));
        self.prefs.servers = false;
        self.prefs.servers_ending = false;
        self.save_prefs();
        if self.dialog.as_ref().is_some_and(Dialog::of_a_server) {
            self.close_dialog();
        }
        let uploads = self.stop_uploads();
        let hang_up = self.servers.close_all();
        self.look_again();
        // What is half on a server is taken away through the connection that ends here.
        Task::future(uploads).discard().chain(hang_up)
    }
}

/// The tab of the settings.
pub fn settings(app: &App) -> Element<'_, AppMessage> {
    if app.prefs.servers { on(app) } else { off(app) }
}

fn hero<'a>(app: &App, on: bool, says: String, press: Element<'a, AppMessage>) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let (word, tone) = if on { (words::ON(), Tone::Good) } else { (words::OFF(), Tone::Plain) };
    let title = row![ui.text(words::SERVERS_AND_PCS(), Kind::DialogTitle, ui.t.fg), ui.pill(word, tone)];
    let title = title.spacing(gap::M).align_y(Alignment::Center);
    let names = column![title, ui.note(says, Kind::Small, ui.t.fg_2)].spacing(gap::XS);
    ui.hero(Icon::Server, on, ui.between(names, press))
}

fn on(app: &App) -> Element<'_, AppMessage> {
    let ui = app.ui;
    let all = &app.servers.all;
    let (says, press) = if app.prefs.servers_ending {
        let keep = ui.button(Button::Plain, None, words::KEEP_ON(), Some(say(Message::KeepOn)));
        (words::servers_ending(app.moving().files), keep)
    } else {
        let open = all.iter().filter(|s| app.servers.is_open(s.id)).count();
        let off = ui.button(Button::Plain, None, words::TURN_OFF(), Some(say(Message::Off)));
        (words::servers_here(all.len(), open), off)
    };
    let mut list = Column::new().spacing(gap::PAGE);
    for server in all {
        list = list.push(one(app, server)).push(ui.rule());
    }
    if all.is_empty() {
        list = list.push(ui.note(words::NO_SERVERS(), Kind::Small, ui.t.fg_3));
    }
    let add = Some(AppMessage::Servers(Servers::Ask(None)));
    let list = list.push(ui.button(Button::Plain, Some(Icon::Plus), words::ADD_SERVER(), add));
    column![
        hero(app, true, says, press),
        section(app, words::YOUR_SERVERS(), words::YOUR_SERVERS_SUB(), ui.card(list).into()),
    ]
    .spacing(gap::PAGE)
    .into()
}

fn one<'a>(app: &'a App, server: &'a Saved) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let live = app.servers.live.get(&server.id);
    let (says, tone) = match live.map(|l| &l.status) {
        Some(Status::Open(_)) => (words::CONNECTED(), Tone::Plain),
        Some(Status::Opening) => (words::CONNECTING(), Tone::Quiet),
        Some(Status::Failed(why)) => (why.as_str(), Tone::Warn),
        Some(Status::Closed) | None => (words::NOT_CONNECTED(), Tone::Quiet),
    };
    let (dot, _) = server_view::dot(live);
    let names = column![
        ui.cut(server.name.as_str(), Kind::Body, ui.t.fg),
        ui.text(words::kind_of(server.kind), Kind::Micro, ui.t.fg_3)
    ];
    let edit = Some(AppMessage::Servers(Servers::Ask(Some(server.id))));
    row![
        container(ui.dot(dot)).center_x(dim::ICON),
        names.width(Length::Fill),
        container(ui.cut(says, Kind::Small, ui.tone(tone))).max_width(dim::SETTING),
        ui.icon_button(Button::Quiet, Icon::Edit, words::EDIT_SERVER(), dim::CONTROL, edit),
    ]
    .spacing(gap::L)
    .align_y(Alignment::Center)
    .into()
}

/// This page is the way back, so it says what there is to come back to.
fn off(app: &App) -> Element<'_, AppMessage> {
    let ui = app.ui;
    let press = ui.button(Button::Main, None, words::TURN_ON(), Some(say(Message::On)));
    let part = |glyph, title, says: &'static str| {
        let words = column![ui.text(title, Kind::Body, ui.t.fg), ui.note(says, Kind::Small, ui.t.fg_2)];
        ui.card(column![icon(glyph, 20.0, ui.t.accent), words.spacing(gap::XS)].spacing(gap::L))
    };
    let parts = Level::new(gap::L)
        .card(Length::Fill, part(Icon::Folder, words::ON_OPEN(), words::ON_OPEN_SUB()))
        .card(Length::Fill, part(Icon::Sync, words::ON_SYNC(), words::ON_SYNC_SUB()))
        .card(Length::Fill, part(Icon::Download, words::ON_FAR(), words::ON_FAR_SUB()));
    let count = app.servers.all.len();
    let saved = (count > 0).then(|| {
        let says = column![
            ui.text(words::servers_still(count), Kind::Body, ui.t.fg),
            ui.note(words::SERVERS_STILL_SUB(), Kind::Micro, ui.t.fg_3)
        ];
        let lock = ui.icon(Icon::Lock, dim::ICON, Tone::Plain);
        ui.card(row![lock, says].spacing(gap::L).align_y(Alignment::Center))
    });
    column![
        hero(app, false, words::SERVERS_OFF_SUB().into(), press),
        ui.text(words::WHEN_ON(), Kind::SmallMedium, ui.t.fg_2),
        parts,
        saved,
    ]
    .spacing(gap::PAGE)
    .into()
}

/// The question before something stops.
pub fn ask(app: &App, now: bool) -> Element<'_, AppMessage> {
    let ui = app.ui;
    let moving = app.moving();
    let sub = match moving.with.as_slice() {
        [] => words::TERMINAL_ENDS().to_string(),
        [one] => {
            let name = app.servers.get(*one).map_or("", |s| s.name.as_str());
            words::still_moving(moving.files, name)
        }
        several => words::still_moving_many(moving.files, several.len()),
    };
    let stops = match (moving.downloads.is_empty(), moving.sends) {
        (false, true) => words::STOPS_BOTH(),
        (false, false) => words::STOPS_DOWNLOADS(),
        (true, _) => words::STOPS_UPLOADS(),
    };
    let choices = (moving.files > 0).then(|| {
        let first = ui.answer(
            words::FINISH_FIRST(),
            words::FINISH_FIRST_SUB().into(),
            !now,
            say(Message::Now(false)),
        );
        column![first, ui.answer(words::STOP_NOW(), stops.into(), now, say(Message::Now(true)))]
            .spacing(gap::M)
    });
    let sure = [
        words::servers_stay(app.servers.all.len()),
        words::NOTHING_CHANGED_THERE().into(),
        words::SITES_GO_ON().into(),
    ];
    let sure = sure.map(|says| {
        let tick = container(ui.icon(Icon::Check, dim::ICON_S, Tone::Good));
        row![tick, ui.note(says, Kind::Small, ui.t.fg_2)].spacing(gap::M).align_y(Alignment::Center).into()
    });
    let yes = if now || moving.files == 0 { words::TURN_OFF() } else { words::OFF_WHEN_DONE() };
    let mut body = Vec::new();
    body.extend(choices.map(Into::into));
    body.push(Column::with_children(sure).spacing(gap::M).into());
    body.push(ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, yes, Some(say(Message::Sure))),
    ]));
    let head =
        Head { icon: None, title: words::SERVERS_OFF_TITLE().into(), sub: Some(sub), close: words::CLOSE() };
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}
