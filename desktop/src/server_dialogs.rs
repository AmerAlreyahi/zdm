//! What is asked about a server: where it is, whether it is the right one, and the password.
use iced::widget::operation::focus;
use iced::widget::{Row, column, row};
use iced::{Element, Task};
use zdm_protocol::door::Hidden;
use zdm_ui_kit::{Button, Field, Head, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::dialogs::{Dialog, FIRST, Message, Say};
use crate::servers::{SSH_PORT, Saved, Status, Way};
use crate::uploads::Plan;
use crate::words;
use percent_encoding::percent_decode_str;
use url::Url;
use zdm_servers::invite::{self, Invitation};
use zdm_servers::{Problem, Protocol, is_a_name};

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
    /// Over SSH, or one with a single address for everything.
    kind: Protocol,
    /// A ZDM Server: all it takes is its invitation.
    zdm: bool,
    name: String,
    host: String,
    port: String,
    user: String,
    with: With,
    file: String,
    password: String,
    remember: bool,
    /// ZDM is showing an invitation to a server.
    busy: bool,
    /// Why that didn't work.
    error: Option<String>,
}

/// A link a ZDM Server is to download by itself.
pub struct Far {
    id: u32,
    /// None until somebody has chosen one, or the server has said where it begins.
    folder: Option<String>,
    links: String,
    tonight: bool,
    busy: bool,
    error: Option<String>,
}

impl Far {
    pub fn new(id: u32, folder: Option<String>, links: String) -> Self {
        Self { id, folder, links, tonight: false, busy: false, error: None }
    }

    /// Where it goes, once the server is there.
    fn goes(&self, app: &App) -> Option<String> {
        let (_, shown) = app.open_place(self.id)?;
        // Only one: nothing to choose.
        let one = || match self.folders(app).as_slice() {
            [one] => Some(format!("/{one}")),
            _ => None,
        };
        self.folder.clone().or_else(|| if shown == "/" { one() } else { Some(shown) })
    }

    /// Those in the folder that is shown. At the top of a ZDM Server they are the ones somebody may use.
    fn folders(&self, app: &App) -> Vec<String> {
        let all = app.servers.live.get(&self.id).map_or(&[][..], |l| &l.entries);
        all.iter().filter(|e| e.kind == zdm_servers::Kind::Folder).map(|e| e.name.clone()).collect()
    }

    fn is_ready(&self) -> bool {
        !self.busy && crate::kinds::link(&self.links).is_some()
    }
}

/// This computer, or a ZDM Server.
#[derive(Clone)]
struct Target {
    id: Option<u32>,
    name: String,
}

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

/// Where a link is downloaded to. Nothing to choose without a ZDM Server.
pub fn place<'a>(app: &'a App, to: Say, on: Option<u32>) -> Option<Element<'a, AppMessage>> {
    let mut all = vec![Target { id: None, name: words::THIS_COMPUTER().into() }];
    let own = app.servers.all.iter().filter(|s| s.is_zdm());
    all.extend(own.map(|s| Target { id: Some(s.id), name: s.name.clone() }));
    let now = all.iter().find(|p| p.id == on).cloned();
    let pick = move |p: Target| to.say(Message::On(p.id));
    (all.len() > 1).then(|| app.ui.labelled(words::DOWNLOAD_TO(), app.ui.select(all, now, pick), None))
}

impl App {
    pub fn open_far(&mut self, id: u32, links: String) -> Task<AppMessage> {
        self.open_dialog(Dialog::Far(Box::new(Far::new(id, None, links))));
        Task::batch([self.connect_quietly(id), focus(FIRST)])
    }
}

#[derive(Debug, Clone)]
pub enum Change {
    Zdm,
    Kind(Protocol),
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
            // With and without https is one kind here: the address says which.
            kind: old
                .map_or(Protocol::Sftp, |s| if s.kind == Protocol::OpenDav { Protocol::Dav } else { s.kind }),
            zdm: old.is_none(),
            name: text(|s| &s.name),
            host: old.map(address_of).unwrap_or_default(),
            port: old.map_or(SSH_PORT, |s| s.port).to_string(),
            user: text(|s| &s.user),
            with,
            file,
            password: String::new(),
            remember: old.is_none_or(|s| s.remember),
            busy: false,
            error: None,
        }
    }

    /// The invitation, once all of it is there. Somebody may also paste it where the address of another server goes.
    pub fn invitation(&self) -> Option<Invitation> {
        invite::read(&self.host).filter(|_| self.new)
    }

    /// It didn't work.
    pub fn refuse(&mut self, why: String) {
        (self.busy, self.error) = (false, Some(why));
    }

    /// One address says it all, and there is only a password.
    fn has_address(&self) -> bool {
        self.kind != Protocol::Sftp
    }

    /// The server, once enough is written to reach it.
    pub fn ready(&self) -> Option<Saved> {
        if self.zdm {
            return None;
        }
        let Place { kind, host, port, start } = if self.has_address() {
            dav_of(self.kind, &self.host)?
        } else {
            let port = self.port.trim().parse().ok().filter(|p| *p > 0)?;
            Place { kind: Protocol::Sftp, host: host_of(&self.host)?, port, start: String::new() }
        };
        let user = self.user.trim();
        let way = match self.with {
            _ if self.has_address() => Way::Password,
            With::Password => Way::Password,
            With::Key => Way::Key { file: Some(self.file.trim()).filter(|f| !f.is_empty()).map(Into::into)? },
            With::Agent => Way::Agent,
        };
        let name = Some(self.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&host).to_string();
        let (id, user, remember) = (self.id, user.to_string(), self.remember);
        let saved = Saved {
            id,
            name,
            kind,
            host,
            port,
            user,
            start,
            way,
            remember,
            key: None,
            pair: None,
            only_files: false,
        };
        (!saved.user.is_empty()).then_some(saved)
    }

    fn typed(&self) -> Option<Hidden> {
        ((self.has_address() || self.with != With::Agent) && !self.password.is_empty())
            .then(|| Hidden(self.password.clone()))
    }
}

pub struct Place {
    pub kind: Protocol,
    pub host: String,
    pub port: u16,
    pub start: String,
}

/// What another program has written down, by the same rules as what somebody writes here.
pub fn place_of(kind: Protocol, host: &str, port: Option<u16>, start: &str) -> Option<Place> {
    if kind == Protocol::Sftp {
        return Some(Place {
            kind,
            host: host_of(host)?,
            port: port.unwrap_or(SSH_PORT),
            start: start.into(),
        });
    }
    let place = dav_of(kind, host)?;
    let start = if start.is_empty() { place.start } else { start.into() };
    Some(Place { port: port.unwrap_or(place.port), start, ..place })
}

/// `https://nas.example/dav`, or the same without its first word. `http` only if somebody writes it.
/// S3 is never without, and FTP begins with `ftps`.
fn dav_of(kind: Protocol, words: &str) -> Option<Place> {
    let words = words.trim();
    if words.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let usual = if kind == Protocol::Ftps { "ftps" } else { "https" };
    let whole = if words.contains("://") { words.to_string() } else { format!("{usual}://{words}") };
    let url = Url::parse(&whole).ok()?;
    let kind = match url.scheme() {
        scheme if scheme == usual => kind,
        "http" if kind == Protocol::Dav => Protocol::OpenDav,
        _ => return None,
    };
    // A password in the address would stay in the list of servers.
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() {
        return None;
    }
    let mut start = percent_decode_str(url.path()).decode_utf8().ok()?.into_owned();
    if kind == Protocol::Ftps && start == "/" {
        // Without a folder the server says where one begins.
        start.clear();
    }
    let host = url.host_str().filter(|h| !h.is_empty())?.to_string();
    let port = url.port_or_known_default().or((kind == Protocol::Ftps).then_some(21))?;
    Some(Place { kind, host, port, start })
}

/// The address as somebody would write it.
fn address_of(server: &Saved) -> String {
    let (scheme, usual) = match server.kind {
        Protocol::Sftp => return server.host.clone(),
        Protocol::Dav | Protocol::S3 => ("https", 443),
        Protocol::OpenDav => ("http", 80),
        Protocol::Ftps => ("ftps", 21),
    };
    let port = if server.port == usual { String::new() } else { format!(":{}", server.port) };
    // Written out again by the same rules when it is read.
    let start = server.start.replace('%', "%25").replace('?', "%3F").replace('#', "%23").replace(' ', "%20");
    format!("{scheme}://{}{port}{start}", server.host)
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
        let goes = match &self.dialog {
            Some(Dialog::Far(far)) => far.goes(self),
            _ => None,
        };
        match (&mut self.dialog, message) {
            (Some(Dialog::Server(draft)), Message::Server(change)) => match change {
                Change::Zdm => (draft.zdm, draft.error) = (true, None),
                Change::Kind(kind) => {
                    if draft.invitation().is_some() {
                        // It is no address.
                        draft.host.clear();
                    }
                    (draft.kind, draft.zdm, draft.error) = (kind, false, None);
                }
                Change::Name(name) => draft.name = name,
                Change::Host(host) => {
                    (draft.host, draft.error) = (host, None);
                    if draft.invitation().is_some() && !draft.zdm {
                        draft.zdm = true;
                        // The dialog has another shape now, and the keys would go nowhere.
                        return focus(FIRST);
                    }
                }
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
                    let mut ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_KEY());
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
            (Some(Dialog::Server(draft)), Message::Send) if draft.busy => {}
            (Some(Dialog::Server(draft)), Message::Send) if draft.invitation().is_some() => {
                let Some(with) = draft.invitation() else { return Task::none() };
                (draft.busy, draft.error) = (true, None);
                let name = draft.name.trim().to_string();
                return self.take_invitation(with, name);
            }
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
            (Some(Dialog::Sync(id)), Message::Replace(delete)) => {
                let id = *id;
                self.close_dialog();
                return self.begin_sync(id, delete);
            }
            (Some(Dialog::Far(far)), Message::Link(link)) => (far.links, far.error) = (link, None),
            (Some(Dialog::Far(far)), Message::Tonight(on)) => far.tonight = on,
            (Some(Dialog::Far(far)), Message::Folder(name)) => far.folder = Some(format!("/{name}")),
            (Some(Dialog::Far(far)), Message::On(to)) if !far.busy => {
                let links = far.links.clone();
                return match to {
                    Some(id) => self.open_far(id, links),
                    None => self.open_add(links),
                };
            }
            (Some(Dialog::Far(far)), Message::Linked(Err(why))) => (far.busy, far.error) = (false, Some(why)),
            (Some(Dialog::Far(_)), Message::Linked(Ok(()))) => {
                self.close_dialog();
                self.notice = Some(words::SENT_FAR().into());
            }
            (Some(Dialog::Far(far)), Message::Send) if far.is_ready() => {
                let Some(folder) = goes else { return Task::none() };
                far.busy = true;
                let (id, links, tonight) = (far.id, far.links.trim().to_string(), far.tonight);
                let link = self.open_place(id).map(|(link, _)| link);
                let work = async move {
                    let link = link.ok_or_else(|| words::DISCONNECTED().to_string())?;
                    match link.send_links(links, folder, tonight).await {
                        // What the server says is said to a person already.
                        Err(Problem::Other(why)) => Err(why),
                        done => done.map_err(|why| words::server_problem(&why)),
                    }
                };
                return Task::perform(work, move |done| AppMessage::Dialog(number, Message::Linked(done)));
            }
            (Some(Dialog::Import(_)), Message::Browse) => return self.choose_sites(number),
            (Some(Dialog::Import(import)), Message::Sites(Some(file))) => {
                **import = crate::import::Import::read(file, &self.servers.all);
            }
            (Some(Dialog::Import(import)), Message::Send) => {
                let all = import.take();
                self.close_dialog();
                return self.add_servers(all);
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
        ui.text(words::REMEMBER(), Kind::Body, ui.t.fg),
        ui.text(words::REMEMBER_SUB(), Kind::Micro, ui.t.fg_3)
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
    if draft.zdm {
        return join(app, to, draft);
    }
    let example = match draft.kind {
        Protocol::Sftp => "files.example.org",
        Protocol::S3 => "https://s3.example.org/bucket",
        Protocol::Ftps => "ftps://ftp.example.org",
        Protocol::Dav | Protocol::OpenDav => "https://nas.example.org/dav",
    };
    let (single, s3) = (draft.has_address(), draft.kind == Protocol::S3);
    let mut host = field(&draft.host, example, Some(Icon::Server), Change::Host);
    host.id = Some(FIRST);
    let place = dav_of(draft.kind, &draft.host).filter(|_| single);
    let good = if single { place.is_some() } else { host_of(&draft.host).is_some() };
    let bad = !draft.host.trim().is_empty() && !good;
    let bad_says = match draft.kind {
        Protocol::Sftp => words::ADDRESS_BAD(),
        Protocol::S3 => words::ADDRESS_BAD_S3(),
        Protocol::Ftps => words::ADDRESS_BAD_FTP(),
        Protocol::Dav | Protocol::OpenDav => words::ADDRESS_BAD_DAV(),
    };
    let port = ui.field(field(&draft.port, "22", None, Change::Port));
    let with = |words: &str, with| (words.to_string(), draft.with == with, say(Change::With(with)));
    let mut body = vec![
        ui.labelled(words::NAME(), ui.field(field(&draft.name, words::OPTIONAL(), None, Change::Name)), None),
        kinds(app, to, draft),
        row![ui.labelled(words::ADDRESS(), ui.field(host), bad.then(|| bad_says.into()))]
            .push((!single).then(|| {
                iced::widget::container(ui.labelled(words::PORT(), port, None)).width(dim::SHORT_FIELD)
            }))
            .spacing(gap::L)
            .into(),
    ];
    if draft.new && !single && (is_page(&draft.host) || draft.port.trim() == PAGE_PORT) {
        body.push(ui.notice(words::PAGE_NOT_SFTP().into(), Tone::Warn));
    }
    if place.is_some_and(|p| p.kind == Protocol::OpenDav) {
        body.push(ui.notice(words::NOT_ENCRYPTED().into(), Tone::Warn));
    }
    if !single {
        body.push(ui.labelled(
            words::SIGN_IN_WITH(),
            ui.choice(vec![
                with(words::PASSWORD(), With::Password),
                with(words::KEY_FILE(), With::Key),
                with(words::KEY_AGENT(), With::Agent),
            ]),
            None,
        ));
    }
    let (user_name, secret) =
        if s3 { (words::ACCESS_KEY(), words::SECRET_KEY()) } else { (words::USER_NAME(), words::PASSWORD()) };
    body.push(ui.labelled(
        user_name,
        ui.field(field(&draft.user, user_name, Some(Icon::User), Change::User)),
        None,
    ));
    let way = if single { With::Password } else { draft.with };
    let kept = if draft.new { "" } else { words::AS_BEFORE() };
    match way {
        With::Password => body.push(password(app, to, secret, kept, &draft.password)),
        With::Key => {
            let file = ui.field(field(&draft.file, "~/.ssh/id_ed25519", Some(Icon::Key), Change::File));
            let browse = Some(say(Change::Browse));
            let browse =
                ui.icon_button(Button::Plain, Icon::Folder, words::CHOOSE_KEY(), dim::CONTROL, browse);
            body.push(ui.labelled(words::KEY_FILE(), row![file, browse].spacing(gap::S), None));
            body.push(password(app, to, words::KEY_WORDS(), words::ONLY_IF_LOCKED(), &draft.password));
        }
        With::Agent => body.push(ui.note(words::KEY_AGENT_SUB(), Kind::Small, ui.t.fg_3)),
    }
    if way != With::Agent {
        body.push(remember(app, to, draft.remember));
    }
    let mut left = Row::new();
    if !draft.new {
        left = left.push(ui.button(Button::Danger, None, words::REMOVE_SERVER(), Some(say(Change::Remove))));
    }
    let yes = row![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::CONNECT(), draft.ready().map(|_| to.say(Message::Send))),
    ];
    body.push(ui.between(left, yes.spacing(gap::M)));
    let title = if draft.new { words::ADD_SERVER() } else { words::EDIT_SERVER() };
    let sub = match draft.kind {
        Protocol::Sftp => words::SERVER_SUB(),
        Protocol::S3 => words::SERVER_SUB_S3(),
        Protocol::Ftps => words::SERVER_SUB_FTP(),
        Protocol::Dav | Protocol::OpenDav => words::SERVER_SUB_DAV(),
    };
    let head = Head { icon: None, title: title.into(), sub: Some(sub.into()), close: words::CLOSE() };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

pub fn far<'a>(app: &'a App, to: Say, far: &'a Far) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let mut link = Field::new(&far.links, words::LINK_HINT(), move |s| to.say(Message::Link(s)));
    (link.id, link.icon, link.on_submit) = (Some(FIRST), Some(Icon::Link), Some(to.say(Message::Send)));
    let when = ui.choice(vec![
        (words::NOW().into(), !far.tonight, to.say(Message::Tonight(false))),
        (words::TONIGHT().into(), far.tonight, to.say(Message::Tonight(true))),
    ]);
    let goes = far.goes(app);
    let live = app.servers.live.get(&far.id);
    let folders = || far.folders(app);
    let begins = live.filter(|l| matches!(l.status, Status::Open(_)) && !l.folder.is_empty());
    let into: Element<'a, AppMessage> = match (live.map(|l| &l.status), begins) {
        (Some(Status::Failed(why)), _) => ui.notice(why.clone(), Tone::Warn),
        (_, None) => ui.note(words::CONNECTING(), Kind::Small, ui.t.fg_2),
        (_, Some(l)) if l.folder == "/" && folders().is_empty() => {
            ui.notice(words::NO_FOLDERS().into(), Tone::Warn)
        }
        (_, Some(l)) if l.folder == "/" => {
            let chosen = goes.as_deref().map(|f| f.trim_start_matches('/').to_string());
            let hint = chosen.is_none().then(|| words::CHOOSE_ONE().into());
            let pick = ui.select(folders(), chosen, move |name| to.say(Message::Folder(name)));
            ui.labelled(words::FOLDER(), pick, hint)
        }
        _ => ui.note(words::goes_to(goes.as_deref().unwrap_or_default()), Kind::Small, ui.t.fg_2),
    };
    let body = iced::widget::Column::new()
        .push(ui.labelled(words::LINK(), ui.field(link), None))
        .push(place(app, to, Some(far.id)))
        .push(into)
        .push(ui.labelled(words::START_WHEN(), when, None))
        .push(far.error.clone().map(|why| ui.notice(why, Tone::Warn)))
        .spacing(gap::XL);
    let press = if far.busy { words::SENDING() } else { words::DOWNLOAD() };
    let answers = ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(
            Button::Main,
            None,
            press,
            (far.is_ready() && goes.is_some()).then(|| to.say(Message::Send)),
        ),
    ]);
    let name = app.servers.get(far.id).map_or("", |s| s.name.as_str());
    let head = Head {
        icon: None,
        title: words::far_title(name),
        sub: Some(words::FAR_SUB().into()),
        close: words::CLOSE(),
    };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, vec![body.into(), answers])
}

/// What kind of server it is. Only a new one can be a ZDM Server: one that is here already has its key.
fn kinds<'a>(app: &'a App, to: Say, draft: &Draft) -> Element<'a, AppMessage> {
    let say = move |change| to.say(Message::Server(change));
    let kind =
        |words: &str, kind| (words.to_string(), !draft.zdm && draft.kind == kind, say(Change::Kind(kind)));
    let mut all = vec![
        kind("SFTP (SSH)", Protocol::Sftp),
        kind("WebDAV", Protocol::Dav),
        kind("S3", Protocol::S3),
        kind("FTPS", Protocol::Ftps),
    ];
    if draft.new {
        all.insert(0, ("ZDM Server".into(), draft.zdm, say(Change::Zdm)));
    }
    app.ui.labelled(words::KIND(), app.ui.choice(all), None)
}

/// A ZDM Server: nothing is written but its invitation.
fn join<'a>(app: &'a App, to: Say, draft: &'a Draft) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let with = draft.invitation();
    let mut field =
        Field::new(&draft.host, words::INVITATION_HINT(), move |s| to.say(Message::Server(Change::Host(s))));
    (field.id, field.icon, field.on_submit) = (Some(FIRST), Some(Icon::Key), Some(to.say(Message::Send)));
    let written = draft.host.trim();
    let below = match &with {
        Some(with) => ui.found(
            row![
                ui.icon(Icon::Check, 18.0, Tone::Good),
                column![
                    ui.note(words::invited_to(&with.to.host, &with.to.user), Kind::Strong, ui.t.fg),
                    ui.note(words::INVITATION_SUB(), Kind::Small, ui.t.fg_2),
                ]
                .spacing(gap::XS),
            ]
            .spacing(gap::L),
        ),
        None if is_page(written) => ui.notice(words::PAGE_NOT_INVITATION().into(), Tone::Warn),
        None if !written.is_empty() => ui.notice(words::INVITATION_BAD().into(), Tone::Warn),
        None => ui.note(words::INVITATION_WHERE(), Kind::Small, ui.t.fg_3),
    };
    let body = iced::widget::Column::new()
        .push(kinds(app, to, draft))
        .push(ui.labelled(words::INVITATION(), ui.field(field), None))
        .push(below)
        .push(draft.error.clone().map(|why| ui.notice(why, Tone::Warn)))
        .spacing(gap::XL);
    let connect = if draft.busy { words::CONNECTING() } else { words::CONNECT() };
    let go = (with.is_some() && !draft.busy).then(|| to.say(Message::Send));
    let answers = ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, connect, go),
    ]);
    let sub = Some(words::JOIN_SUB().into());
    let head = Head { icon: None, title: words::ADD_SERVER().into(), sub, close: words::CLOSE() };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, vec![body.into(), answers])
}

/// Where the page of a ZDM Server is, for a browser. ZDM itself connects to another port.
const PAGE_PORT: &str = "7420";

/// Whether somebody has written the address of that page. An invitation never has this port.
fn is_page(words: &str) -> bool {
    let place = words.trim().split_once("://").map_or(words.trim(), |(_, place)| place);
    let host = place.split(['/', '#', '?']).next().unwrap_or_default();
    host.rsplit_once(':').is_some_and(|(_, port)| port == PAGE_PORT)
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
    let label = if for_key { words::KEY_WORDS() } else { words::PASSWORD() };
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
            ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
            ui.button(Button::Main, None, words::SIGN_IN(), send),
        ]),
    ];
    let head = Head {
        icon: Some((Icon::Key, if wrong { Tone::Warn } else { Tone::Plain })),
        title: words::sign_in_to(name),
        sub: wrong.then(|| words::NOT_ACCEPTED().into()),
        close: words::CLOSE(),
    };
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

/// The fingerprint of a certificate is too long for one line, and all of it has to be compared.
fn in_lines(fingerprint: &str) -> String {
    let pairs: Vec<&str> = fingerprint.split(':').collect();
    // That of an SSH key is one short word after its kind.
    if pairs.len() < 20 {
        return fingerprint.into();
    }
    pairs.chunks(16).map(|line| line.join(":")).collect::<Vec<_>>().join("\n")
}

pub fn trust<'a>(
    app: &'a App,
    to: Say,
    id: u32,
    fingerprint: &'a str,
    before: Option<&'a str>,
) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let server = app.servers.get(id);
    let host = server.map_or("", |s| s.host.as_str());
    // A certificate nobody vouches for is usual at home, and a bad sign anywhere else.
    let certificate = server.is_some_and(|s| s.kind != Protocol::Sftp);
    let print = |words: &str, color| ui.found(ui.note(in_lines(words), Kind::Body, color));
    let cancel = Some(AppMessage::CloseDialog);
    let send = Some(to.say(Message::Send));
    if let Some(before) = before {
        let body = vec![
            ui.labelled(words::KEY_BEFORE(), print(before, ui.t.fg), None),
            ui.labelled(words::KEY_NOW(), print(fingerprint, ui.tone(Tone::Bad)), None),
            ui.answers(vec![
                ui.button(Button::Danger, None, words::TRUST_NEW(), send),
                ui.button(Button::Main, None, words::DONT_CONNECT(), cancel),
            ]),
        ];
        let head = Head {
            icon: Some((Icon::Warn, Tone::Bad)),
            title: if certificate { words::CERT_CHANGED() } else { words::KEY_CHANGED() }.into(),
            sub: Some(words::KEY_CHANGED_SUB().into()),
            close: words::CLOSE(),
        };
        return ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body);
    }
    if certificate {
        let body = vec![
            print(fingerprint, ui.t.fg),
            ui.note(words::CERT_WHERE(), Kind::Small, ui.t.fg_3),
            ui.answers(vec![
                ui.button(Button::Plain, None, words::CERT_YES(), send),
                ui.button(Button::Main, None, words::DONT_CONNECT(), cancel),
            ]),
        ];
        let head = Head {
            icon: Some((Icon::Warn, Tone::Warn)),
            title: words::CERT_NEW().into(),
            sub: Some(words::cert_sub(host)),
            close: words::CLOSE(),
        };
        return ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body);
    }
    let body = vec![
        print(fingerprint, ui.t.fg),
        ui.note(words::TRUST_WHERE(), Kind::Small, ui.t.fg_3),
        ui.answers(vec![
            ui.button(Button::Plain, None, words::CANCEL(), cancel),
            ui.button(Button::Main, None, words::IT_MATCHES(), send),
        ]),
    ];
    let head = Head {
        icon: Some((Icon::Shield, Tone::Plain)),
        title: words::TRUST().into(),
        sub: Some(words::trust_sub(host)),
        close: words::CLOSE(),
    };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

pub fn remove<'a>(app: &'a App, to: Say, id: u32) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let name = app.servers.get(id).map_or("", |s| s.name.as_str());
    let head = Head {
        icon: Some((Icon::Trash, Tone::Bad)),
        title: words::remove_title(name),
        sub: Some(words::REMOVE_SERVER_SUB().into()),
        close: words::CLOSE(),
    };
    let body = vec![ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Danger, None, words::REMOVE_SERVER(), Some(to.say(Message::Send))),
    ])];
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

pub fn name<'a>(app: &'a App, to: Say, from: Option<&'a str>, name: &'a str) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let mut field = Field::new(name, words::NAME(), move |s| to.say(Message::Name(s)));
    field.id = Some(FIRST);
    field.on_submit = Some(to.say(Message::Send));
    let good = is_a_name(name.trim());
    let bad = (!good && !name.trim().is_empty()).then(|| words::NAME_BAD().into());
    let (title, press) = if from.is_some() {
        (words::RENAME(), words::RENAME())
    } else {
        (words::NEW_FOLDER(), words::MAKE_FOLDER())
    };
    let body = vec![
        ui.labelled(words::NAME(), ui.field(field), bad),
        ui.answers(vec![
            ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
            ui.button(Button::Main, None, press, good.then(|| to.say(Message::Send))),
        ]),
    ];
    let sub = from.map(|path| path.rsplit('/').next().unwrap_or_default().to_string());
    let head = Head { icon: None, title: title.into(), sub, close: words::CLOSE() };
    ui.dialog(head, dim::SMALL_DIALOG, AppMessage::CloseDialog, body)
}

pub fn delete<'a>(app: &'a App, to: Say, id: u32, paths: &'a [String]) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let ftp = app.servers.get(id).is_some_and(|s| s.kind == Protocol::Ftps);
    let title = match paths {
        [one] => words::delete_title(one.rsplit('/').next().unwrap_or_default()),
        many => words::delete_title(&words::things(many.len())),
    };
    let head = Head {
        icon: Some((Icon::Trash, Tone::Bad)),
        title,
        sub: Some(if ftp { words::DELETE_SUB_FTP() } else { words::DELETE_SUB() }.into()),
        close: words::CLOSE(),
    };
    let body = vec![ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Danger, None, words::DELETE_THERE(), Some(to.say(Message::Send))),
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
            ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
            ui.button(Button::Danger, None, words::REPLACE(), say(true)),
            ui.button(Button::Main, None, words::LEAVE_THEM(), say(false)),
        ]),
    ];
    let head = Head {
        icon: Some((Icon::Warn, Tone::Warn)),
        title: words::already_there(there.len()),
        sub: Some(words::ALREADY_SUB().into()),
        close: words::CLOSE(),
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
        assert!(draft.ready().is_none(), "a ZDM Server takes only an invitation");
        draft.zdm = false;
        assert_eq!(draft.ready().map(|s| (s.id, s.name, s.port)), Some((1, "h".into(), 22)));
        for port in ["", "0", "70000", "x"] {
            draft.port = port.into();
            assert!(draft.ready().is_none(), "{port}");
        }
        (draft.port, draft.with) = ("2222".into(), With::Key);
        assert!(draft.ready().is_none(), "no key file");
    }

    #[test]
    fn z37_the_page_of_a_server_is_no_invitation() {
        for page in ["192.168.1.5:7420", " http://nas.local:7420/ ", "https://nas:7420/#key", "[::1]:7420"] {
            assert!(is_page(page), "{page}");
        }
        for other in ["nas.local", "nas.local:7422", "http://nas/7420", "7420", "", "zdm1-ab@nas:7422#x:7420"]
        {
            assert!(!is_page(other), "{other}");
        }
    }

    #[test]
    fn z27_all_of_a_fingerprint_can_be_seen() {
        let print = vec!["4F"; 32].join(":");
        let lines = in_lines(&print);
        assert_eq!(lines.lines().map(str::len).collect::<Vec<_>>(), [47, 47]);
        assert_eq!(lines.lines().collect::<Vec<_>>().join(":"), print);
        assert_eq!(in_lines("SHA256:abc"), "SHA256:abc");
    }

    #[test]
    fn z27_addresses_of_webdav() {
        let table = [
            (
                "https://nas.example/remote.php/dav/files/me/",
                Some((Protocol::Dav, 443, "/remote.php/dav/files/me/")),
            ),
            ("nas.example:8443/my%20files%3F", Some((Protocol::Dav, 8443, "/my files?"))),
            ("http://nas.example", Some((Protocol::OpenDav, 80, "/"))),
            ("https://me:secret@nas.example/", None),
            ("ftp://nas.example/", None),
            ("https://nas.example/?a=b", None),
            ("", None),
            ("two words", None),
        ];
        for (words, is) in table {
            let place = dav_of(Protocol::Dav, words);
            assert_eq!(place.as_ref().map(|p| (p.kind, p.port, p.start.as_str())), is, "{words}");
            // Shown again in the dialog it means the same.
            let mut draft = Draft::of(&[], None);
            (draft.zdm, draft.kind, draft.host, draft.user) =
                (false, Protocol::Dav, words.into(), "me".into());
            let Some(saved) = draft.ready() else { continue };
            let again = dav_of(Protocol::Dav, &address_of(&saved)).unwrap();
            assert_eq!((again.kind, again.port, again.start), (saved.kind, saved.port, saved.start));
            assert_eq!(saved.way, Way::Password);
        }
        let s3 = |words| dav_of(Protocol::S3, words).map(|p| (p.kind, p.start));
        assert_eq!(s3("https://s3.example.org/photos"), Some((Protocol::S3, "/photos".into())));
        assert_eq!(s3("http://s3.example.org/photos"), None);
        let ftp = |words| dav_of(Protocol::Ftps, words).map(|p| (p.port, p.start));
        assert_eq!(ftp("ftp.example.org"), Some((21, String::new())));
        assert_eq!(ftp("ftps://ftp.example.org:2121/web%20site"), Some((2121, "/web site".into())));
        assert_eq!(ftp("ftp://ftp.example.org"), None, "never without encryption");
        assert_eq!(ftp("https://ftp.example.org"), None);
    }
}
