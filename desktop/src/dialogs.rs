//! The dialogs: add a link, a new link for an old download, remove.
use std::path::Path;
use std::time::Duration;

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Task};
use zdm_protocol::{Download, Id, New, Probe, Settings};
use zdm_ui_kit::{Button, Field, Head, Icon, Kind, Tone, Ui, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::kinds::{Category, is_link};
use crate::{format, words};

/// The field that gets the cursor when a dialog opens.
pub const FIRST: &str = "first";
const MOST_CONNECTIONS: u8 = 16;
const TONIGHT_HOUR: u32 = 2;

pub enum Dialog {
    Add(Box<Add>),
    Remove { ids: Vec<Id>, delete: bool },
    NewLink { id: Id, link: String, busy: bool, error: Option<String> },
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
    pub folder: String,
    pub category: Category,
    pub connections: u8,
    pub tonight: bool,
    pub checksum: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Link(String),
    Answered(u64, Result<Probe, String>),
    Category(Category),
    Folder(String),
    Browse,
    Browsed(Option<String>),
    Connections(u8),
    Tonight(bool),
    Checksum(String),
    Send,
    Added(Result<Id, String>),
    Linked(Result<(), String>),
    Delete(bool),
}

fn inside(home: &str, category: Category) -> String {
    Path::new(home).join(category.name()).display().to_string()
}

fn is_sha256(words: &str) -> bool {
    words.len() == 64 && words.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Add {
    /// The download as it would begin now, or nothing while something is missing.
    pub fn ready(&self, now: i64) -> Option<New> {
        let Answer::Found(probe) = &self.answer else { return None };
        let sum = self.checksum.trim().to_lowercase();
        let folder = self.folder.trim();
        if self.busy || folder.is_empty() || !(sum.is_empty() || is_sha256(&sum)) {
            return None;
        }
        Some(New {
            url: self.link.trim().into(),
            name: probe.name.clone(),
            folder: folder.into(),
            connections: if probe.resumable { self.connections } else { 1 },
            start_at: if self.tonight { format::next_hour(TONIGHT_HOUR, now) } else { None },
            sha256: (!sum.is_empty()).then_some(sum),
        })
    }
}

impl Dialog {
    pub fn add(settings: &Settings) -> Self {
        Self::Add(Box::new(Add {
            link: String::new(),
            answer: Answer::Nothing,
            asked: 0,
            home: settings.folder.clone(),
            folder: settings.folder.clone(),
            category: Category::Documents,
            connections: settings.connections.clamp(1, MOST_CONNECTIONS),
            tonight: false,
            checksum: String::new(),
            busy: false,
            error: None,
        }))
    }

    pub fn new_link(id: Id) -> Self {
        Self::NewLink { id, link: String::new(), busy: false, error: None }
    }
}

impl App {
    pub fn answer(&mut self, message: Message) -> Task<AppMessage> {
        let now = self.now();
        match self.dialog.as_mut() {
            Some(Dialog::Add(add)) => match message {
                Message::Link(link) => {
                    add.link = link;
                    add.asked += 1;
                    add.error = None;
                    let url = add.link.trim().to_string();
                    if !is_link(&url) {
                        add.answer = Answer::Nothing;
                        return Task::none();
                    }
                    add.answer = Answer::Asking;
                    let (engine, asked) = (self.engine.clone(), add.asked);
                    let ask = async move {
                        // Not one question for every letter that is typed.
                        tokio::time::sleep(Duration::from_millis(350)).await;
                        engine.probe(url).await
                    };
                    let (task, handle) = Task::perform(ask, move |answer| {
                        AppMessage::Dialog(Message::Answered(asked, answer))
                    })
                    .abortable();
                    // The next question ends this one.
                    self.question = Some(handle.abort_on_drop());
                    return task;
                }
                Message::Answered(asked, answer) if asked == add.asked => {
                    add.answer = match answer {
                        Ok(probe) => {
                            // A folder somebody wrote stays.
                            if add.folder == add.home || add.folder == inside(&add.home, add.category) {
                                add.category = Category::of(&probe.name);
                                add.folder = inside(&add.home, add.category);
                            }
                            Answer::Found(probe)
                        }
                        Err(why) => Answer::Failed(why),
                    };
                }
                Message::Category(category) => {
                    add.category = category;
                    add.folder = inside(&add.home, category);
                }
                Message::Folder(folder) => add.folder = folder,
                Message::Browse => {
                    let start =
                        Path::new(&add.folder).ancestors().find(|p| p.is_dir()).map(Path::to_path_buf);
                    let mut ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_FOLDER);
                    if let Some(start) = start {
                        ask = ask.set_directory(start);
                    }
                    return Task::perform(ask.pick_folder(), |picked| {
                        let picked = picked.map(|f| f.path().display().to_string());
                        AppMessage::Dialog(Message::Browsed(picked))
                    });
                }
                Message::Browsed(Some(folder)) => add.folder = folder,
                Message::Connections(count) => add.connections = count,
                Message::Tonight(tonight) => add.tonight = tonight,
                Message::Checksum(sum) => add.checksum = sum,
                Message::Send => {
                    if let Some(new) = add.ready(now) {
                        add.busy = true;
                        add.error = None;
                        return Task::perform(self.engine.clone().add(new), |answer| {
                            AppMessage::Dialog(Message::Added(answer))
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
                Message::Send if !*busy && is_link(link.trim()) => {
                    *busy = true;
                    *error = None;
                    let ask = self.engine.clone().new_link(*id, link.trim().to_string());
                    return Task::perform(ask, |answer| AppMessage::Dialog(Message::Linked(answer)));
                }
                Message::Linked(Ok(())) => self.finish_dialog(None),
                Message::Linked(Err(why)) => {
                    *busy = false;
                    *error = Some(why);
                }
                _ => {}
            },
            Some(Dialog::Remove { ids, delete }) => match message {
                Message::Delete(on) => *delete = on,
                Message::Send => {
                    ids.iter().for_each(|id| self.engine.remove(*id, *delete));
                    self.finish_dialog(None);
                }
                _ => {}
            },
            // An answer after the dialog was closed: the list may have changed.
            None => {
                if matches!(message, Message::Added(_) | Message::Linked(_)) {
                    self.finish_dialog(None);
                }
            }
        }
        Task::none()
    }
}

fn say(message: Message) -> AppMessage {
    AppMessage::Dialog(message)
}

fn link_field<'a>(ui: Ui, label: &'a str, link: &'a str) -> Element<'a, AppMessage> {
    let mut field = Field::new(link, words::LINK_HINT, |s| say(Message::Link(s)));
    field.id = Some(FIRST);
    field.icon = Some(Icon::Link);
    field.on_submit = Some(say(Message::Send));
    ui.labelled(label, ui.field(field), None)
}

pub fn view<'a>(app: &'a App, dialog: &'a Dialog) -> Element<'a, AppMessage> {
    match dialog {
        Dialog::Add(add) => add_view(app, add),
        Dialog::Remove { ids, delete } => remove_view(app, ids, *delete),
        Dialog::NewLink { id, link, busy, error } => {
            let ui = app.ui;
            let mut body = Vec::new();
            if let Some(d) = app.get(*id) {
                let part = format::percent(d.done, d.size).map_or(String::new(), |p| format!("{p}%"));
                let here = d.size.map_or_else(|| format::size(d.done), |all| format::size_of(d.done, all));
                body.push(file_line(ui, &d.name, here, ui.status(Icon::Warn, part, Tone::Warn)));
            }
            body.push(link_field(ui, words::NEW_LINK, link));
            body.extend(error.clone().map(|why| ui.notice(why, Tone::Bad)));
            let send = (!busy && is_link(link.trim())).then(|| say(Message::Send));
            body.push(ui.answers(vec![
                ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
                ui.button(Button::Main, None, words::GO_ON, send),
            ]));
            ui.dialog(
                Head {
                    icon: None,
                    title: words::NEW_LINK_TITLE.into(),
                    sub: Some(words::NEW_LINK_SUB),
                    close: words::CLOSE,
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

fn tile_icon(name: &str) -> Icon {
    match Category::of(name) {
        Category::Programs if crate::kinds::kind(name) == words::DISK_IMAGE => Icon::Disk,
        Category::Programs => Icon::Box,
        Category::Archives => Icon::Archive,
        Category::Video => Icon::Film,
        Category::Music => Icon::Music,
        Category::Documents => Icon::File,
    }
}

fn add_view<'a>(app: &'a App, add: &'a Add) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let mut body = vec![link_field(ui, words::LINK, &add.link)];
    let mut splits = true;
    let mut size = None;
    match &add.answer {
        Answer::Nothing => {}
        Answer::Asking => body.push(ui.found(ui.text(words::LOOKING, Kind::Body, ui.t.fg_2))),
        Answer::Failed(why) => body.push(ui.notice(why.clone(), Tone::Warn)),
        Answer::Found(probe) => {
            (splits, size) = (probe.resumable, probe.size);
            let large = probe.size.map_or_else(|| words::UNKNOWN_SIZE.to_string(), format::size);
            let how = if probe.resumable { words::RESUMABLE } else { words::NOT_RESUMABLE };
            let good = ui.status(Icon::Check, words::FOUND, Tone::Good);
            body.push(file_line(ui, &probe.name, format!("{large}, {how}"), good));
        }
    }
    let mut folder = Field::new(&add.folder, words::FOLDER, |s| say(Message::Folder(s)));
    folder.icon = Some(Icon::Folder);
    let browse = ui.icon_button(
        Button::Plain,
        Icon::Folder,
        words::CHOOSE_FOLDER,
        dim::CONTROL,
        Some(say(Message::Browse)),
    );
    let category = ui.select(Category::ALL.to_vec(), Some(add.category), |c| say(Message::Category(c)));
    body.push(
        row![
            ui.labelled(words::CATEGORY, category, None),
            ui.labelled(words::SAVE_TO, row![ui.field(folder), browse].spacing(gap::S), None),
        ]
        .spacing(gap::L)
        .into(),
    );
    let label = ui.text(words::CONNECTIONS, Kind::Small, ui.t.fg_2);
    body.push(if splits {
        let count = add.connections;
        let each = size.map(|s| format::part_of(s / u64::from(count), s));
        column![
            ui.between(label, ui.text(count.to_string(), Kind::Strong, ui.t.fg)),
            ui.slider(1, MOST_CONNECTIONS, count, |n| say(Message::Connections(n))),
            ui.blocks(count),
            ui.text(words::arrive_together(count, each), Kind::Micro, ui.t.fg_3),
        ]
        .spacing(gap::M)
        .into()
    } else {
        ui.labelled(words::CONNECTIONS, ui.note(words::NOT_SPLIT, Kind::Micro, ui.t.fg_3), None)
    });
    let mut sum = Field::new(&add.checksum, words::CHECKSUM_HINT, |s| say(Message::Checksum(s)));
    sum.icon = Some(Icon::Shield);
    let written = add.checksum.trim();
    let wrong = !written.is_empty() && !is_sha256(written);
    let when = ui.choice(vec![
        (words::NOW.into(), !add.tonight, say(Message::Tonight(false))),
        (words::TONIGHT.into(), add.tonight, say(Message::Tonight(true))),
    ]);
    let begins = add
        .tonight
        .then(|| format::next_hour(TONIGHT_HOUR, app.now()))
        .flatten()
        .map(|at| format!("{}, {}", format::day(at, app.now()), format::clock(at)));
    body.push(
        row![
            ui.labelled(words::START, when, begins),
            ui.labelled(words::CHECKSUM, ui.field(sum), wrong.then(|| words::CHECKSUM_BAD.into())),
        ]
        .spacing(gap::L)
        .into(),
    );
    body.extend(add.error.clone().map(|why| ui.notice(why, Tone::Bad)));
    let send = add.ready(app.now()).map(|_| say(Message::Send));
    body.push(ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::DOWNLOAD, send),
    ]));
    ui.dialog(
        Head { icon: None, title: words::ADD_LINK.into(), sub: None, close: words::CLOSE },
        dim::DIALOG,
        AppMessage::CloseDialog,
        body,
    )
}

fn remove_view<'a>(app: &'a App, ids: &'a [Id], delete: bool) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let all: Vec<&Download> = ids.iter().filter_map(|id| app.get(*id)).collect();
    let here: u64 = all.iter().map(|d| d.done).sum();
    let name = match all.as_slice() {
        [one] => one.name.clone(),
        many => words::remove_many(many.len()),
    };
    let unfinished = all.iter().any(|d| d.state != zdm_protocol::State::Done);
    let sub = if unfinished { words::REMOVE_UNFINISHED } else { words::REMOVE_FINISHED };
    let mut body = Vec::new();
    if here > 0 {
        let also = ui.note(words::also_delete(&format::size(here)), Kind::Body, ui.t.fg);
        body.push(ui.between(container(also), ui.switch(delete, say(Message::Delete(!delete)))));
    }
    body.push(ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
        ui.button(Button::Danger, None, words::remove_button(all.len()), Some(say(Message::Send))),
    ]));
    ui.dialog(
        Head {
            icon: Some((Icon::Trash, Tone::Bad)),
            title: words::remove_title(&name),
            sub: Some(sub),
            close: words::CLOSE,
        },
        dim::SMALL_DIALOG,
        AppMessage::CloseDialog,
        body,
    )
}
