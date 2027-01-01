//! The dialogs: add a link, a new link for an old download, remove.
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Task};
use zdm_protocol::door::Hidden;
use zdm_protocol::{Download, Id, New, Probe, Rule, Settings, State};
use zdm_ui_kit::{Button, Field, Head, Icon, Kind, Tone, Ui, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::import::Import;
use crate::kinds::{Category, last_word, link};
use crate::many::{self, Many};
use crate::queues::{self, Change, Draft};
use crate::server_dialogs::Far;
use crate::servers::Saved;
use crate::uploads::Plan;
use crate::{format, health, rules, server_dialogs, server_switch, words};
use zdm_terminal::Terminal;

/// The field that gets the cursor when a dialog opens.
pub const FIRST: &str = "first";
const MOST_CONNECTIONS: u8 = 16;

pub enum Dialog {
    Add(Box<Add>),
    Remove {
        ids: Vec<Id>,
        /// Those that were finished when it opened. Only their files may be deleted: one that arrives while
        /// somebody reads the question keeps its file.
        finished: Vec<Id>,
        delete: bool,
    },
    Queue(Draft),
    Many(Box<Many>),
    Rule(rules::Draft),
    Server(Box<server_dialogs::Draft>),
    RemoveServer(u32),
    /// Servers are to be turned off while something still moves: now, or when it has arrived?
    ServersOff {
        now: bool,
    },
    /// A name for a new folder on a server, or a new one for what is at `from`.
    Name {
        id: u32,
        from: Option<String>,
        name: String,
    },
    DeleteFiles {
        id: u32,
        paths: Vec<String>,
    },
    StopContainer {
        id: u32,
        name: String,
    },
    /// What a container has written.
    Log {
        name: String,
        term: Box<Terminal>,
    },
    /// Some files of an upload are there already.
    Replace {
        id: u32,
        plan: Plan,
    },
    /// A link for a ZDM Server to download by itself, into the folder that is shown.
    Far(Box<Far>),
    /// The sites of another program.
    Import(Box<Import>),
    /// Something will be deleted on a server.
    Sync(u32),
    /// Is this the right server? With `before` it had another key.
    Trust {
        id: u32,
        key: String,
        fingerprint: String,
        before: Option<String>,
    },
    /// The password of a server, or the words that open the key.
    SignIn {
        id: u32,
        wrong: bool,
        words: Hidden,
        remember: bool,
    },
    NewLink {
        id: Id,
        link: String,
        busy: bool,
        error: Option<String>,
    },
}

/// What the site said about the link.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Nothing,
    Asking,
    Found(Probe),
    Failed(String),
}

pub struct Add {
    pub link: String,
    pub answer: Answer,
    /// Counts the questions, so that a late answer to an older one is dropped.
    asked: u64,
    home: String,
    settings: Settings,
    /// The one of the site of this link.
    rule: Option<Rule>,
    /// Each kind has a folder of its own.
    sort: bool,
    pub folder: String,
    pub category: Category,
    pub connections: u8,
    /// Waits for the hours of this one.
    pub queue: Option<u32>,
    pub checksum: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Link(String),
    AskAgain,
    Answered(u64, Result<Probe, String>),
    Category(Category),
    Folder(String),
    Browse,
    Browsed(Option<String>),
    Connections(u8),
    In(Option<u32>),
    Queue(Change),
    Many(many::Change),
    Rule(rules::Change),
    Server(server_dialogs::Change),
    Name(String),
    /// The file with the sites of another program.
    Sites(Option<PathBuf>),
    /// At night instead of now.
    Tonight(bool),
    /// To a ZDM Server. None is this computer.
    On(Option<u32>),
    /// Write over what is there, or leave it.
    Replace(bool),
    Checksum(String),
    Send,
    Added(Result<Id, String>),
    Linked(Result<(), String>),
    Delete(bool),
}

/// None leaves all kinds together.
pub fn inside(home: &str, category: Option<Category>) -> String {
    let Some(category) = category else { return home.into() };
    if home.is_empty() {
        return String::new();
    }
    Path::new(home).join(category.folder()).display().to_string()
}

fn is_sha256(words: &str) -> bool {
    words.len() == 64 && words.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Add {
    /// The download as it would begin now, or nothing while something is missing.
    pub fn ready(&self) -> Option<New> {
        let (name, splits) = match &self.answer {
            Answer::Found(probe) => (probe.name.clone(), probe.resumable),
            // The site may answer later. Without a name the engine finds one.
            Answer::Failed(_) => (String::new(), true),
            Answer::Nothing | Answer::Asking => return None,
        };
        let sum = self.checksum.trim().to_lowercase();
        let folder = self.folder.trim();
        if self.busy || folder.is_empty() || !(sum.is_empty() || is_sha256(&sum)) {
            return None;
        }
        Some(New {
            url: self.link.trim().into(),
            name,
            folder: folder.into(),
            connections: if splits { self.connections } else { 1 },
            start_at: None,
            queue: self.queue,
            sha256: (!sum.is_empty()).then_some(sum),
            visit: Default::default(),
        })
    }
}

impl Add {
    /// The link may belong to a site with a rule. What the rule of another link set goes back to usual.
    fn follow_rule(&mut self) {
        let rule = rules::rule_for(&self.settings.rules, &self.link).cloned();
        if rule == self.rule {
            return;
        }
        let old = std::mem::replace(&mut self.rule, rule);
        if old.and_then(|r| rules::folder_of(&r, &self.settings)).is_some_and(|folder| folder == self.folder)
        {
            self.folder.clone_from(&self.home);
        }
        let of = |f: fn(&Rule) -> Option<u32>| self.rule.as_ref().and_then(f);
        self.queue = of(|r| r.queue).filter(|id| self.settings.queues.iter().any(|q| q.id == *id));
        let usual = self.settings.connections;
        self.connections =
            self.rule.as_ref().and_then(|r| r.connections).unwrap_or(usual).clamp(1, MOST_CONNECTIONS);
        if let Some(folder) = self.rule.as_ref().and_then(|r| rules::folder_of(r, &self.settings)) {
            self.folder = folder;
        }
    }

    /// Put the file with others of its kind, unless somebody wrote a folder.
    fn sort_in(&mut self, name: &str) {
        if self.folder == self.home || self.folder == inside(&self.home, self.sort.then_some(self.category)) {
            self.category = Category::of(name);
            self.folder = inside(&self.home, self.sort.then_some(self.category));
        }
    }
}

impl Dialog {
    pub fn add(settings: &Settings, sort: bool) -> Self {
        Self::Add(Box::new(Add {
            link: String::new(),
            answer: Answer::Nothing,
            asked: 0,
            home: settings.folder.clone(),
            settings: settings.clone(),
            rule: None,
            sort,
            folder: settings.folder.clone(),
            category: Category::Documents,
            connections: settings.connections.clamp(1, MOST_CONNECTIONS),
            queue: None,
            checksum: String::new(),
            busy: false,
            error: None,
        }))
    }

    pub fn remove(ids: Vec<Id>, list: &[Download]) -> Self {
        let done = |id: &Id| list.iter().any(|d| d.id == *id && d.state == State::Done);
        let finished = ids.iter().copied().filter(done).collect();
        Self::Remove { ids, finished, delete: false }
    }

    pub fn server(all: &[Saved], id: Option<u32>) -> Self {
        Self::Server(Box::new(server_dialogs::Draft::of(all, id)))
    }

    pub fn sign_in(id: u32, wrong: bool, remember: bool) -> Self {
        Self::SignIn { id, wrong, words: Hidden(String::new()), remember }
    }

    /// It is about a server.
    pub fn of_a_server(&self) -> bool {
        matches!(
            self,
            Self::Server(_)
                | Self::RemoveServer(_)
                | Self::Trust { .. }
                | Self::SignIn { .. }
                | Self::Name { .. }
                | Self::DeleteFiles { .. }
                | Self::Replace { .. }
                | Self::Sync(_)
                | Self::Import(_)
                | Self::Far(_)
        )
    }

    pub fn new_link(id: Id) -> Self {
        Self::NewLink { id, link: String::new(), busy: false, error: None }
    }
}

impl App {
    /// An answer for a dialog that is no longer there. Good news is in the list, bad news is said.
    fn late(&mut self, message: Message) {
        match message {
            Message::Added(Err(why)) | Message::Linked(Err(why)) => self.notice = Some(why),
            Message::Added(Ok(_)) | Message::Linked(Ok(())) => {}
            // What a site said about a link nobody wants any more.
            _ => return,
        }
        self.look_again();
    }

    pub fn answer(&mut self, number: u64, message: Message) -> Task<AppMessage> {
        if number == self.dialog_number && matches!(self.dialog, Some(Dialog::Many(_))) {
            return match message {
                Message::Many(change) => self.change_many(number, change),
                Message::Send => self.add_many(),
                _ => Task::none(),
            };
        }
        if number == self.dialog_number && matches!(self.dialog, Some(Dialog::Rule(_))) {
            match message {
                Message::Rule(change) => return self.change_rule(number, change),
                Message::Send => self.save_rule(),
                _ => {}
            }
            return Task::none();
        }
        if number == self.dialog_number && self.dialog.as_ref().is_some_and(Dialog::of_a_server) {
            return self.change_server(number, message);
        }
        let dialog = self.dialog.as_mut().filter(|_| number == self.dialog_number);
        match dialog {
            Some(Dialog::Add(add)) => match message {
                Message::On(Some(id)) => {
                    let link = add.link.clone();
                    return self.open_far(id, link);
                }
                Message::Link(_) | Message::AskAgain => {
                    if let Message::Link(link) = message {
                        add.link = link;
                    }
                    add.asked += 1;
                    add.error = None;
                    if link(&add.link).is_none() {
                        add.answer = Answer::Nothing;
                        self.question = None;
                        return Task::none();
                    }
                    add.follow_rule();
                    add.answer = Answer::Asking;
                    let url = add.link.trim().to_string();
                    let (engine, asked) = (self.engine.clone(), add.asked);
                    let ask = async move {
                        // Not one question for every letter that is typed.
                        tokio::time::sleep(Duration::from_millis(350)).await;
                        engine.probe(url).await
                    };
                    let (task, handle) = Task::perform(ask, move |answer| {
                        AppMessage::Dialog(number, Message::Answered(asked, answer))
                    })
                    .abortable();
                    // The next question ends this one.
                    self.question = Some(handle.abort_on_drop());
                    return task;
                }
                Message::Answered(asked, answer) if asked == add.asked => {
                    add.answer = match answer {
                        Ok(probe) => {
                            add.sort_in(&probe.name);
                            Answer::Found(probe)
                        }
                        Err(why) => {
                            let name = last_word(&add.link);
                            add.sort_in(&name);
                            Answer::Failed(why)
                        }
                    };
                }
                Message::Category(category) => {
                    add.category = category;
                    add.folder = inside(&add.home, Some(category));
                }
                Message::Folder(folder) => add.folder = folder,
                Message::Browse => {
                    let start =
                        Path::new(&add.folder).ancestors().find(|p| p.is_dir()).map(Path::to_path_buf);
                    let mut ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_FOLDER());
                    if let Some(start) = start {
                        ask = ask.set_directory(start);
                    }
                    return Task::perform(ask.pick_folder(), move |picked| {
                        let picked = picked.map(|f| f.path().display().to_string());
                        AppMessage::Dialog(number, Message::Browsed(picked))
                    });
                }
                Message::Browsed(Some(folder)) => add.folder = folder,
                Message::Connections(count) => add.connections = count,
                Message::In(queue) => add.queue = queue,
                Message::Checksum(sum) => add.checksum = sum,
                Message::Send => {
                    if let Some(new) = add.ready() {
                        add.busy = true;
                        add.error = None;
                        return Task::perform(self.engine.clone().add(new), move |answer| {
                            AppMessage::Dialog(number, Message::Added(answer))
                        });
                    }
                }
                Message::Added(Ok(id)) => self.finish_dialog(Some(id)),
                Message::Added(Err(why)) => {
                    add.busy = false;
                    add.error = Some(why);
                }
                _ => {}
            },
            Some(Dialog::NewLink { id, link, busy, error }) => match message {
                Message::Link(words) => *link = words,
                Message::Send if !*busy && crate::kinds::link(link).is_some() => {
                    *busy = true;
                    *error = None;
                    let ask = self.engine.clone().new_link(*id, link.trim().to_string());
                    return Task::perform(ask, move |answer| {
                        AppMessage::Dialog(number, Message::Linked(answer))
                    });
                }
                Message::Linked(Ok(())) => self.finish_dialog(None),
                Message::Linked(Err(why)) => {
                    *busy = false;
                    *error = Some(why);
                }
                _ => {}
            },
            Some(Dialog::Remove { ids, finished, delete }) => match message {
                Message::Delete(on) => *delete = on,
                Message::Send => {
                    ids.iter().for_each(|id| self.engine.remove(*id, *delete && finished.contains(id)));
                    self.finish_dialog(None);
                }
                _ => {}
            },
            Some(Dialog::Queue(draft)) => match message {
                Message::Queue(Change::Delete) => {
                    let id = draft.id();
                    self.delete_queue(id);
                    self.finish_dialog(None);
                }
                Message::Queue(change) => draft.change(change),
                Message::Send => {
                    if let Some(queue) = draft.ready() {
                        self.save_queue(queue);
                        self.finish_dialog(None);
                    }
                }
                _ => {}
            },
            // Answered above.
            Some(_) => {}
            None => self.late(message),
        }
        Task::none()
    }
}

/// The messages of the dialog that is shown, with its number.
#[derive(Clone, Copy)]
pub struct Say(u64);

impl Say {
    pub fn say(self, message: Message) -> AppMessage {
        AppMessage::Dialog(self.0, message)
    }
}

fn link_field<'a>(ui: Ui, to: Say, label: &'a str, link: &'a str) -> Element<'a, AppMessage> {
    let mut field = Field::new(link, words::LINK_HINT(), move |s| to.say(Message::Link(s)));
    field.id = Some(FIRST);
    field.icon = Some(Icon::Link);
    field.on_submit = Some(to.say(Message::Send));
    ui.labelled(label, ui.field(field), None)
}

pub fn view<'a>(app: &'a App, dialog: &'a Dialog) -> Element<'a, AppMessage> {
    let to = Say(app.dialog_number);
    match dialog {
        Dialog::Add(add) => add_view(app, to, add),
        Dialog::Queue(draft) => queues::view(app, to, draft),
        Dialog::Many(many) => many::view(app, to, many),
        Dialog::Rule(draft) => rules::view(app, to, draft),
        Dialog::Server(draft) => server_dialogs::edit(app, to, draft),
        Dialog::RemoveServer(id) => server_dialogs::remove(app, to, *id),
        Dialog::ServersOff { now } => server_switch::ask(app, *now),
        Dialog::Name { from, name, .. } => server_dialogs::name(app, to, from.as_deref(), name),
        Dialog::DeleteFiles { id, paths } => server_dialogs::delete(app, to, *id, paths),
        Dialog::StopContainer { id, name } => health::stop(app, *id, name),
        Dialog::Log { name, term } => health::log(app, name, term),
        Dialog::Replace { plan, .. } => server_dialogs::replace(app, to, plan),
        Dialog::Far(far) => server_dialogs::far(app, to, far),
        Dialog::Import(import) => crate::import::view(app, to, import),
        Dialog::Sync(id) => crate::sync::confirm(app, to, *id),
        Dialog::Trust { id, fingerprint, before, .. } => {
            server_dialogs::trust(app, to, *id, fingerprint, before.as_deref())
        }
        Dialog::SignIn { id, wrong, words, remember } => {
            server_dialogs::sign_in(app, to, *id, *wrong, words, *remember)
        }
        Dialog::Remove { ids, finished, delete } => remove_view(app, to, ids, finished, *delete),
        Dialog::NewLink { id, link, busy, error } => {
            let ui = app.ui;
            let mut body = Vec::new();
            if let Some(d) = app.get(*id) {
                let part = format::percent(d.done, d.size).map_or(String::new(), |p| format!("{p}%"));
                let here = d.size.map_or_else(|| format::size(d.done), |all| format::size_of(d.done, all));
                body.push(file_line(ui, &d.name, here, ui.status(Icon::Warn, part, Tone::Warn)));
            }
            body.push(link_field(ui, to, words::NEW_LINK(), link));
            body.extend(error.clone().map(|why| ui.notice(why, Tone::Bad)));
            let send = (!busy && crate::kinds::link(link).is_some()).then(|| to.say(Message::Send));
            body.push(ui.answers(vec![
                ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
                ui.button(Button::Main, None, words::GO_ON(), send),
            ]));
            ui.dialog(
                Head {
                    icon: None,
                    title: words::NEW_LINK_TITLE().into(),
                    sub: Some(words::NEW_LINK_SUB().into()),
                    close: words::CLOSE(),
                },
                dim::DIALOG,
                AppMessage::CloseDialog,
                body,
            )
        }
    }
}

/// The file a dialog is about.
fn file_line<'a>(ui: Ui, name: &str, below: String, end: Element<'a, AppMessage>) -> Element<'a, AppMessage> {
    let lines = column![ui.cut(name, Kind::Body, ui.t.fg), ui.text(below, Kind::Micro, ui.t.fg_3)]
        .width(Length::Fill);
    ui.found(
        row![ui.tile(tile_icon(name), false, true), lines, end].spacing(gap::L).align_y(Alignment::Center),
    )
}

pub fn tile_icon(name: &str) -> Icon {
    match Category::of(name) {
        Category::Programs if crate::kinds::kind(name) == words::DISK_IMAGE() => Icon::Disk,
        Category::Programs => Icon::Box,
        Category::Archives => Icon::Archive,
        Category::Video => Icon::Film,
        Category::Music => Icon::Music,
        Category::Documents => Icon::File,
    }
}

fn add_view<'a>(app: &'a App, to: Say, add: &'a Add) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let mut splits = true;
    let mut size = None;
    let answer = match &add.answer {
        Answer::Nothing => None,
        Answer::Asking => Some(ui.found(ui.text(words::LOOKING(), Kind::Body, ui.t.fg_2))),
        Answer::Failed(why) => {
            let again = Some(to.say(Message::AskAgain));
            let again = ui.button(Button::Plain, Some(Icon::Refresh), words::TRY_AGAIN(), again);
            let line = row![ui.notice(format!("{why} {}", words::ANYWAY()), Tone::Warn), again];
            Some(line.spacing(gap::M).align_y(Alignment::Center).into())
        }
        Answer::Found(probe) => {
            (splits, size) = (probe.resumable, probe.size);
            let large = probe.size.map_or_else(|| words::UNKNOWN_SIZE().to_string(), format::size);
            let how = if probe.resumable { words::RESUMABLE() } else { words::NOT_RESUMABLE() };
            let good = ui.status(Icon::Check, words::FOUND(), Tone::Good);
            Some(file_line(ui, &probe.name, words::both(&large, how), good))
        }
    };
    // Together in one place, so that the fields below don't move to another one while somebody writes in them.
    let mut link = column![link_field(ui, to, words::LINK(), &add.link)].spacing(gap::PAGE);
    if let Some(answer) = answer {
        link = link.push(answer);
    }
    let mut body = vec![link.into()];
    body.extend(server_dialogs::place(app, to, None));
    let mut folder = Field::new(&add.folder, words::FOLDER(), move |s| to.say(Message::Folder(s)));
    folder.icon = Some(Icon::Folder);
    let browse = ui.icon_button(
        Button::Plain,
        Icon::Folder,
        words::CHOOSE_FOLDER(),
        dim::CONTROL,
        Some(to.say(Message::Browse)),
    );
    let category =
        ui.select(Category::ALL.to_vec(), Some(add.category), move |c| to.say(Message::Category(c)));
    body.push(
        row![
            ui.labelled(words::CATEGORY(), category, None),
            ui.labelled(words::SAVE_TO(), row![ui.field(folder), browse].spacing(gap::S), None),
        ]
        .spacing(gap::L)
        .into(),
    );
    let label = ui.text(words::CONNECTIONS(), Kind::Small, ui.t.fg_2);
    body.push(if splits {
        let count = add.connections;
        let each = size.map(|s| format::part_of(s / u64::from(count), s));
        column![
            ui.between(label, ui.text(count.to_string(), Kind::Strong, ui.t.fg)),
            ui.slider(1, MOST_CONNECTIONS, count, move |n| to.say(Message::Connections(n))),
            ui.blocks(count),
            ui.text(words::arrive_together(count, each), Kind::Micro, ui.t.fg_3),
        ]
        .spacing(gap::M)
        .into()
    } else {
        ui.labelled(words::CONNECTIONS(), ui.note(words::NOT_SPLIT(), Kind::Micro, ui.t.fg_3), None)
    });
    let mut sum = Field::new(&add.checksum, words::CHECKSUM_HINT(), move |s| to.say(Message::Checksum(s)));
    sum.icon = Some(Icon::Shield);
    let written = add.checksum.trim();
    let wrong = !written.is_empty() && !is_sha256(written);
    // ponytail: two fit beside each other; a list to pick from when somebody wants more here.
    let queues = app.settings.queues.iter().take(2);
    let mut when = vec![(words::NOW().to_string(), add.queue.is_none(), to.say(Message::In(None)))];
    when.extend(queues.map(|q| (q.name.clone(), add.queue == Some(q.id), to.say(Message::In(Some(q.id))))));
    let when = ui.choice(when);
    let begins = app.settings.queues.iter().find(|q| add.queue == Some(q.id));
    let begins =
        begins.map(|q| words::hours(&format::hour_and_minute(q.from), &format::hour_and_minute(q.until)));
    body.push(
        row![
            ui.labelled(words::START(), when, begins),
            ui.labelled(words::CHECKSUM(), ui.field(sum), wrong.then(|| words::CHECKSUM_BAD().into())),
        ]
        .spacing(gap::L)
        .into(),
    );
    body.extend(add.error.clone().map(|why| ui.notice(why, Tone::Bad)));
    let send = add.ready().map(|_| to.say(Message::Send));
    body.push(ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::DOWNLOAD(), send),
    ]));
    ui.dialog(
        Head { icon: None, title: words::ADD_LINK().into(), sub: None, close: words::CLOSE() },
        dim::DIALOG,
        AppMessage::CloseDialog,
        body,
    )
}

fn remove_view<'a>(
    app: &'a App,
    to: Say,
    ids: &[Id],
    finished: &[Id],
    delete: bool,
) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let all: Vec<&Download> = ids.iter().filter_map(|id| app.get(*id)).collect();
    let name = match all.as_slice() {
        [one] => one.name.clone(),
        many => words::remove_many(many.len()),
    };
    let unfinished = || all.iter().filter(|d| d.state != State::Done);
    let files: Vec<_> = all.iter().filter(|d| finished.contains(&d.id)).collect();
    let here = Some(format::total(unfinished().map(|d| d.done))).filter(|here| *here > 0).map(format::size);
    let sub = if unfinished().count() + files.len() == 0 {
        words::REMOVE_ARRIVED().to_string()
    } else {
        words::remove_sub(unfinished().count(), here.as_deref(), files.len())
    };
    let mut body = Vec::new();
    if !files.is_empty() {
        let size = format::size(format::total(files.iter().map(|d| d.size.unwrap_or(d.done))));
        let also = ui.note(words::also_delete(files.len(), &size), Kind::Body, ui.t.fg);
        body.push(ui.between(container(also), ui.switch(delete, to.say(Message::Delete(!delete)))));
    }
    body.push(ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Danger, None, words::remove_button(all.len()), Some(to.say(Message::Send))),
    ]));
    let icon = Some((Icon::Trash, Tone::Bad));
    let head = Head { icon, title: words::remove_title(&name), sub: Some(sub), close: words::CLOSE() };
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}
