//! What is asked about a server: where it is, whether it is the right one, and the password.
use iced::widget::{Row, column, row};
use iced::{Element, Task};
use zdm_protocol::door::Hidden;
use zdm_ui_kit::{Button, Field, Head, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::dialogs::{Dialog, FIRST, Message, Say};
use crate::servers::{SSH_PORT, Saved, Way};
use crate::uploads::Plan;
use crate::words;
use zdm_servers::is_a_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum With {
    Password,
    Key,
    Agent,
}

/// What is written in the dialog for one server.
pub struct Draft {
    id: u32,
    new: bool,
    name: String,
    host: String,
    port: String,
    user: String,
    with: With,
    file: String,
    password: String,
    remember: bool,
}

#[derive(Debug, Clone)]
pub enum Change {
    Name(String),
    Host(String),
    Port(String),
    User(String),
    With(With),
    File(String),
    Browse,
    Browsed(Option<String>),
    Password(Hidden),
    Remember(bool),
    Remove,
}

impl Draft {
    pub fn of(all: &[Saved], id: Option<u32>) -> Self {
        let old = id.and_then(|id| all.iter().find(|s| s.id == id));
        let text = |f: fn(&Saved) -> &String| old.map(f).cloned().unwrap_or_default();
        let (with, file) = match old.map(|s| &s.way) {
            Some(Way::Key { file }) => (With::Key, file.clone()),
            Some(Way::Agent) => (With::Agent, String::new()),
            _ => (With::Password, String::new()),
        };
        Self {
            id: old.map_or_else(|| all.iter().map(|s| s.id).max().unwrap_or(0) + 1, |s| s.id),
            new: old.is_none(),
            name: text(|s| &s.name),
            host: text(|s| &s.host),
            port: old.map_or(SSH_PORT, |s| s.port).to_string(),
            user: text(|s| &s.user),
            with,
            file,
            password: String::new(),
            remember: old.is_none_or(|s| s.remember),
        }
    }

    /// The server, once enough is written to reach it.
    pub fn ready(&self) -> Option<Saved> {
        let host = host_of(&self.host)?;
        let port = self.port.trim().parse().ok().filter(|p| *p > 0)?;
        let user = self.user.trim();
        let way = match self.with {
            With::Password => Way::Password,
            With::Key => Way::Key { file: Some(self.file.trim()).filter(|f| !f.is_empty()).map(Into::into)? },
            With::Agent => Way::Agent,
        };
        let name = Some(self.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&host).to_string();
        let (id, user, remember) = (self.id, user.to_string(), self.remember);
        (!user.is_empty()).then_some(Saved { id, name, host, port, user, way, remember, key: None })
    }

    fn typed(&self) -> Option<Hidden> {
        (self.with != With::Agent && !self.password.is_empty()).then(|| Hidden(self.password.clone()))
    }
}

/// A name or an address, also out of `sftp://name/`.
fn host_of(words: &str) -> Option<String> {
    let words = words.trim();
    let words = words.strip_prefix("sftp://").or_else(|| words.strip_prefix("ssh://")).unwrap_or(words);
    let words = words.trim_end_matches('/');
    let bad = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '/' | '@' | '\\' | '?' | '#');
    (!words.is_empty() && !words.contains(bad)).then(|| words.to_string())
}

impl App {
    pub fn change_server(&mut self, number: u64, message: Message) -> Task<AppMessage> {
        match (&mut self.dialog, message) {
            (Some(Dialog::Server(draft)), Message::Server(change)) => match change {
                Change::Name(name) => draft.name = name,
                Change::Host(host) => draft.host = host,
                Change::Port(port) => draft.port = port,
                Change::User(user) => draft.user = user,
                Change::With(with) => draft.with = with,
                Change::File(file) | Change::Browsed(Some(file)) => draft.file = file,
                Change::Browsed(None) => {}
                Change::Password(words) => draft.password = words.0,
                Change::Remember(on) => draft.remember = on,
                Change::Remove => {
                    let id = draft.id;
                    self.open_dialog(Dialog::RemoveServer(id));
                }
                Change::Browse => {
                    let mut ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_KEY);
                    // Where such keys usually are.
                    if let Some(home) = dirs::home_dir().map(|h| h.join(".ssh")).filter(|h| h.is_dir()) {
                        ask = ask.set_directory(home);
                    }
                    return Task::perform(ask.pick_file(), move |picked| {
                        let picked = picked.map(|f| f.path().display().to_string());
                        AppMessage::Dialog(number, Message::Server(Change::Browsed(picked)))
                    });
                }
            },
            (Some(Dialog::Server(draft)), Message::Send) => {
                if let Some(server) = draft.ready() {
                    let typed = draft.typed();
                    return self.save_server(server, typed);
                }
            }
            (Some(Dialog::SignIn { words, .. }), Message::Server(Change::Password(typed))) => *words = typed,
            (Some(Dialog::SignIn { remember, .. }), Message::Server(Change::Remember(on))) => *remember = on,
            (Some(Dialog::SignIn { id, words, remember, .. }), Message::Send) if !words.0.is_empty() => {
                let (id, words, remember) = (*id, words.clone(), *remember);
                self.close_dialog();
                return self.sign_in_with(id, Some(words), remember);
            }
            (Some(Dialog::Trust { id, key, .. }), Message::Send) => {
                let (id, key) = (*id, key.clone());
                return self.trust_server(id, key);
            }
            (Some(Dialog::Name { name, .. }), Message::Name(typed)) => *name = typed,
            (Some(Dialog::Name { id, from, name }), Message::Send) if is_a_name(name.trim()) => {
                let (id, from, name) = (*id, from.clone(), name.trim().to_string());
                return self.name_file(id, from, &name);
            }
            (Some(Dialog::DeleteFiles { id, paths }), Message::Send) => {
                let (id, paths) = (*id, std::mem::take(paths));
                return self.delete_files(id, paths);
            }
            (Some(Dialog::Replace { id, plan }), Message::Replace(replace)) => {
                let (id, plan) = (*id, std::mem::take(plan));
                self.close_dialog();
                return self.send_files(id, plan, replace);
            }
            (Some(Dialog::RemoveServer(id)), Message::Send) => {
                let id = *id;
                return self.remove_server(id);
            }
            _ => {}
        }
        Task::none()
    }
}

fn password<'a>(
    app: &'a App,
    to: Say,
    label: &'a str,
    empty: &'a str,
    value: &'a str,
) -> Element<'a, AppMessage> {
    let typed = move |s| to.say(Message::Server(Change::Password(Hidden(s))));
    let mut field = Field::new(value, empty, typed);
    field.icon = Some(Icon::Lock);
    field.hidden = true;
    field.on_submit = Some(to.say(Message::Send));
    app.ui.labelled(label, app.ui.field(field), None)
}

fn remember<'a>(app: &App, to: Say, on: bool) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let says = column![
        ui.text(words::REMEMBER, Kind::Body, ui.t.fg),
        ui.text(words::REMEMBER_SUB, Kind::Micro, ui.t.fg_3)
    ];
    ui.between(says, ui.switch(on, to.say(Message::Server(Change::Remember(!on)))))
}

pub fn edit<'a>(app: &'a App, to: Say, draft: &'a Draft) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let say = move |change| to.say(Message::Server(change));
    let field = |value, empty, icon, change: fn(String) -> Change| {
        let mut field = Field::new(value, empty, move |s| say(change(s)));
        field.icon = icon;
        field.on_submit = Some(to.say(Message::Send));
        field
    };
    let mut host = field(&draft.host, "files.example.org", Some(Icon::Server), Change::Host);
    host.id = Some(FIRST);
    let bad = !draft.host.trim().is_empty() && host_of(&draft.host).is_none();
    let port = ui.field(field(&draft.port, "22", None, Change::Port));
    let with = |words: &str, with| (words.to_string(), draft.with == with, say(Change::With(with)));
    let mut body = vec![
        ui.labelled(words::NAME, ui.field(field(&draft.name, words::OPTIONAL, None, Change::Name)), None),
        row![
            ui.labelled(words::ADDRESS, ui.field(host), bad.then(|| words::ADDRESS_BAD.into())),
            iced::widget::container(ui.labelled(words::PORT, port, None)).width(dim::SHORT_FIELD),
        ]
        .spacing(gap::L)
        .into(),
        ui.labelled(
            words::SIGN_IN_WITH,
            ui.choice(vec![
                with(words::PASSWORD, With::Password),
                with(words::KEY_FILE, With::Key),
                with(words::KEY_AGENT, With::Agent),
            ]),
            None,
        ),
        ui.labelled(
            words::USER_NAME,
            ui.field(field(&draft.user, words::USER_NAME, Some(Icon::User), Change::User)),
            None,
        ),
    ];
    let kept = if draft.new { "" } else { words::AS_BEFORE };
    match draft.with {
        With::Password => body.push(password(app, to, words::PASSWORD, kept, &draft.password)),
        With::Key => {
            let file = ui.field(field(&draft.file, "~/.ssh/id_ed25519", Some(Icon::Key), Change::File));
            let browse = Some(say(Change::Browse));
            let browse = ui.icon_button(Button::Plain, Icon::Folder, words::CHOOSE_KEY, dim::CONTROL, browse);
            body.push(ui.labelled(words::KEY_FILE, row![file, browse].spacing(gap::S), None));
            body.push(password(app, to, words::KEY_WORDS, words::ONLY_IF_LOCKED, &draft.password));
        }
        With::Agent => body.push(ui.note(words::KEY_AGENT_SUB, Kind::Small, ui.t.fg_3)),
    }
    if draft.with != With::Agent {
        body.push(remember(app, to, draft.remember));
    }
    let mut left = Row::new();
    if !draft.new {
        left = left.push(ui.button(Button::Danger, None, words::REMOVE_SERVER, Some(say(Change::Remove))));
    }
    let yes = row![
        ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::CONNECT, draft.ready().map(|_| to.say(Message::Send))),
    ];
    body.push(ui.between(left, yes.spacing(gap::M)));
    let title = if draft.new { words::ADD_SERVER } else { words::EDIT_SERVER };
    let head =
        Head { icon: None, title: title.into(), sub: Some(words::SERVER_SUB.into()), close: words::CLOSE };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

pub fn sign_in<'a>(
    app: &'a App,
    to: Say,
    id: u32,
    wrong: bool,
    typed: &'a Hidden,
    keep: bool,
) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let server = app.servers.get(id);
    let for_key = matches!(server.map(|s| &s.way), Some(Way::Key { .. }));
    let name = server.map_or("", |s| s.name.as_str());
    let label = if for_key { words::KEY_WORDS } else { words::PASSWORD };
    let mut field =
        Field::new(&typed.0, label, move |s| to.say(Message::Server(Change::Password(Hidden(s)))));
    field.id = Some(FIRST);
    field.icon = Some(Icon::Lock);
    field.hidden = true;
    field.on_submit = Some(to.say(Message::Send));
    let send = (!typed.0.is_empty()).then(|| to.say(Message::Send));
    let body = vec![
        ui.labelled(label, ui.field(field), None),
        remember(app, to, keep),
        ui.answers(vec![
            ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
            ui.button(Button::Main, None, words::SIGN_IN, send),
        ]),
    ];
    let head = Head {
        icon: Some((Icon::Key, if wrong { Tone::Warn } else { Tone::Plain })),
        title: words::sign_in_to(name),
        sub: wrong.then(|| words::NOT_ACCEPTED.into()),
        close: words::CLOSE,
    };
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

pub fn trust<'a>(
    app: &'a App,
    to: Say,
    id: u32,
    fingerprint: &'a str,
    before: Option<&'a str>,
) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let host = app.servers.get(id).map_or("", |s| s.host.as_str());
    let print = |words: &'a str, color| ui.found(ui.note(words, Kind::Body, color));
    let cancel = Some(AppMessage::CloseDialog);
    let send = Some(to.say(Message::Send));
    if let Some(before) = before {
        let body = vec![
            ui.labelled(words::KEY_BEFORE, print(before, ui.t.fg), None),
            ui.labelled(words::KEY_NOW, print(fingerprint, ui.tone(Tone::Bad)), None),
            ui.answers(vec![
                ui.button(Button::Danger, None, words::TRUST_NEW, send),
                ui.button(Button::Main, None, words::DONT_CONNECT, cancel),
            ]),
        ];
        let head = Head {
            icon: Some((Icon::Warn, Tone::Bad)),
            title: words::KEY_CHANGED.into(),
            sub: Some(words::KEY_CHANGED_SUB.into()),
            close: words::CLOSE,
        };
        return ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body);
    }
    let body = vec![
        print(fingerprint, ui.t.fg),
        ui.note(words::TRUST_WHERE, Kind::Small, ui.t.fg_3),
        ui.answers(vec![
            ui.button(Button::Plain, None, words::CANCEL, cancel),
            ui.button(Button::Main, None, words::IT_MATCHES, send),
        ]),
    ];
    let head = Head {
        icon: Some((Icon::Shield, Tone::Plain)),
        title: words::TRUST.into(),
        sub: Some(words::trust_sub(host)),
        close: words::CLOSE,
    };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

pub fn remove<'a>(app: &'a App, to: Say, id: u32) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let name = app.servers.get(id).map_or("", |s| s.name.as_str());
    let head = Head {
        icon: Some((Icon::Trash, Tone::Bad)),
        title: words::remove_title(name),
        sub: Some(words::REMOVE_SERVER_SUB.into()),
        close: words::CLOSE,
    };
    let body = vec![ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
        ui.button(Button::Danger, None, words::REMOVE_SERVER, Some(to.say(Message::Send))),
    ])];
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

pub fn name<'a>(app: &'a App, to: Say, from: Option<&'a str>, name: &'a str) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let mut field = Field::new(name, words::NAME, move |s| to.say(Message::Name(s)));
    field.id = Some(FIRST);
    field.on_submit = Some(to.say(Message::Send));
    let good = is_a_name(name.trim());
    let bad = (!good && !name.trim().is_empty()).then(|| words::NAME_BAD.into());
    let (title, press) =
        if from.is_some() { (words::RENAME, words::RENAME) } else { (words::NEW_FOLDER, words::MAKE_FOLDER) };
    let body = vec![
        ui.labelled(words::NAME, ui.field(field), bad),
        ui.answers(vec![
            ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
            ui.button(Button::Main, None, press, good.then(|| to.say(Message::Send))),
        ]),
    ];
    let sub = from.map(|path| path.rsplit('/').next().unwrap_or_default().to_string());
    let head = Head { icon: None, title: title.into(), sub, close: words::CLOSE };
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

pub fn delete<'a>(app: &'a App, to: Say, paths: &'a [String]) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let title = match paths {
        [one] => words::delete_title(one.rsplit('/').next().unwrap_or_default()),
        many => words::delete_title(&words::things(many.len())),
    };
    let head = Head {
        icon: Some((Icon::Trash, Tone::Bad)),
        title,
        sub: Some(words::DELETE_SUB.into()),
        close: words::CLOSE,
    };
    let body = vec![ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
        ui.button(Button::Danger, None, words::DELETE_THERE, Some(to.say(Message::Send))),
    ])];
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

pub fn replace<'a>(app: &'a App, to: Say, plan: &'a Plan) -> Element<'a, AppMessage> {
    const NAMED: usize = 4;
    let ui = app.ui;
    let there: Vec<_> = plan.steps.iter().filter(|s| s.is_there()).collect();
    let mut names = iced::widget::Column::new().spacing(gap::XS);
    for step in there.iter().take(NAMED) {
        names = names.push(ui.cut(step.name(), Kind::Body, ui.t.fg));
    }
    if there.len() > NAMED {
        names = names.push(ui.text(words::and_more(there.len() - NAMED), Kind::Small, ui.t.fg_3));
    }
    let say = |on| Some(to.say(Message::Replace(on)));
    let body = vec![
        ui.found(names),
        ui.answers(vec![
            ui.button(Button::Plain, None, words::CANCEL, Some(AppMessage::CloseDialog)),
            ui.button(Button::Danger, None, words::REPLACE, say(true)),
            ui.button(Button::Main, None, words::LEAVE_THEM, say(false)),
        ]),
    ];
    let head = Head {
        icon: Some((Icon::Warn, Tone::Warn)),
        title: words::already_there(there.len()),
        sub: Some(words::ALREADY_SUB.into()),
        close: words::CLOSE,
    };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z22_addresses() {
        for (words, is) in [
            (" files.example.org ", Some("files.example.org")),
            ("sftp://files.example.org/", Some("files.example.org")),
            ("192.168.1.4", Some("192.168.1.4")),
            ("::1", Some("::1")),
            ("", None),
            ("two words", None),
            ("me@host", None),
            ("host/folder", None),
        ] {
            assert_eq!(host_of(words).as_deref(), is, "{words:?}");
        }
        let mut draft = Draft::of(&[], None);
        (draft.host, draft.user) = ("h".into(), "me".into());
        assert_eq!(draft.ready().map(|s| (s.id, s.name, s.port)), Some((1, "h".into(), 22)));
        for port in ["", "0", "70000", "x"] {
            draft.port = port.into();
            assert!(draft.ready().is_none(), "{port}");
        }
        (draft.port, draft.with) = ("2222".into(), With::Key);
        assert!(draft.ready().is_none(), "no key file");
    }
}
