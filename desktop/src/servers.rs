//! The servers somebody has saved: signing in, and walking through their folders.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use iced::widget::operation::{RelativeOffset, focus, snap_to};
use serde::{Deserialize, Serialize};
use zdm_protocol::Id;
use zdm_protocol::door::Hidden;
use zdm_servers::{Address, Entry, Kind, Problem, Sftp, SignIn, secret};
use zdm_ui_kit::Press;

use crate::app::{App, Message as AppMessage, Page};
use crate::choose::{Chosen, How};
use crate::dialogs::{Dialog, FIRST};
use crate::{prefs, words};

/// The name of the list of files, to scroll in it.
pub const FILES: &str = "files";
pub const SSH_PORT: u16 = 22;

/// How somebody signs in. The password itself is never here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "with")]
pub enum Way {
    Password,
    Key { file: String },
    Agent,
}

/// What is written down about a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub id: u32,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub way: Way,
    /// Its secret may stay in the store of the system.
    pub remember: bool,
    /// The key of the server, once a person has said that it is the right one.
    pub key: Option<String>,
}

impl Saved {
    /// What its secret is called in the store of the system. It belongs to the address, so that a password never goes
    /// to another server when the address changes.
    fn secret(&self) -> Option<String> {
        match &self.way {
            Way::Password => Some(format!("{}@{}:{}", self.user, self.host, self.port)),
            Way::Key { file } => Some(format!("key {file}")),
            Way::Agent => None,
        }
    }

    fn address(&self) -> Address {
        Address { host: self.host.clone(), port: self.port, user: self.user.clone() }
    }
}

/// Who does the work: the real thing, or a sample for tests.
#[derive(Clone)]
pub enum Reach {
    Real,
    #[cfg(test)]
    Sample(Arc<crate::sample::Server>),
}

/// An open connection.
#[derive(Clone)]
pub enum Link {
    Real(Arc<Sftp>),
    #[cfg(test)]
    Sample(Arc<crate::sample::Server>),
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Link")
    }
}

impl Reach {
    async fn connect(self, to: Address, known: Option<String>, with: SignIn) -> Result<Link, Problem> {
        match self {
            Self::Real => {
                Sftp::connect(&to, known.as_deref(), &with).await.map(|on| Link::Real(Arc::new(on)))
            }
            #[cfg(test)]
            Self::Sample(server) => server.connect(known.as_deref(), &with).map(|()| Link::Sample(server)),
        }
    }

    async fn find(self, name: String) -> Option<Hidden> {
        match self {
            Self::Real => secret::find(name).await,
            #[cfg(test)]
            Self::Sample(server) => server.kept.lock().unwrap().get(&name).cloned(),
        }
    }

    async fn keep(self, name: String, words: Hidden) -> bool {
        match self {
            Self::Real => secret::keep(name, words).await,
            #[cfg(test)]
            Self::Sample(server) => {
                server.kept.lock().unwrap().insert(name, words);
                true
            }
        }
    }

    async fn forget(self, name: String) -> bool {
        match self {
            Self::Real => secret::forget(name).await,
            #[cfg(test)]
            Self::Sample(server) => {
                server.kept.lock().unwrap().remove(&name);
                true
            }
        }
    }
}

impl Link {
    /// A folder and what is in it. None is the one a person starts in.
    async fn look(self, folder: Option<String>) -> Result<(String, Vec<Entry>), Problem> {
        match self {
            Self::Real(on) => {
                let folder = match folder {
                    Some(folder) => folder,
                    None => on.home().await?,
                };
                let all = on.list(&folder).await?;
                Ok((folder, all))
            }
            #[cfg(test)]
            Self::Sample(server) => server.look(folder),
        }
    }
}

#[derive(Default)]
pub enum Status {
    #[default]
    Closed,
    Opening,
    Open(Link),
    /// Why it isn't open.
    Failed(String),
}

/// A server as it is now.
#[derive(Default)]
pub struct Live {
    pub status: Status,
    /// The last thing that was asked. A late answer to something older is dropped.
    pub turn: u64,
    pub folder: String,
    pub entries: Vec<Entry>,
    /// Places in `entries`.
    pub chosen: Chosen,
    pub looking: bool,
    /// Why the folder can't be shown.
    pub trouble: Option<String>,
}

pub struct Servers {
    pub all: Vec<Saved>,
    pub live: HashMap<u32, Live>,
    pub reach: Reach,
    /// None keeps nothing, for tests.
    file: Option<PathBuf>,
    /// Counts what was asked of all servers. It never goes back, so that an answer for one that was removed can't reach a
    /// new one with the same number.
    turns: u64,
    /// Secrets of this run, by their name in the store, and whether they still have to be put there.
    typed: HashMap<String, (Hidden, bool)>,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The dialog for one, or for a new one.
    Ask(Option<u32>),
    Connect(u32),
    Found(u32, u64, Option<Hidden>),
    Answered(u32, u64, Result<Link, Problem>),
    /// The name of a secret, and whether the store has it now.
    Kept(String, bool),
    Forgotten(bool),
    Disconnect(u32),
    /// None is where a person starts.
    Look(u32, Option<String>),
    Looked(u32, u64, Result<(String, Vec<Entry>), Problem>),
    Press(u32, usize, Press),
    Check(u32, usize),
    CheckAll(u32),
}

pub fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

/// The folder around this one. None at the top.
pub fn above(folder: &str) -> Option<String> {
    let (above, last) = folder.trim_end_matches('/').rsplit_once('/')?;
    (!last.is_empty()).then(|| if above.is_empty() { "/".into() } else { above.into() })
}

/// Every folder on the way to this one: what it is called, and its path.
pub fn way_to(folder: &str) -> Vec<(String, String)> {
    let mut all = vec![("/".to_string(), "/".to_string())];
    for name in folder.split('/').filter(|n| !n.is_empty()) {
        let path = join(&all[all.len() - 1].1, name);
        all.push((name.into(), path));
    }
    all
}

impl Servers {
    /// Also says whether there was a file that can't be read. It is put aside, not overwritten.
    pub fn load(file: Option<PathBuf>) -> (Self, bool) {
        let bytes = file.as_deref().and_then(|f| std::fs::read(f).ok());
        let read = bytes.map(|b| serde_json::from_slice::<Vec<Saved>>(&b));
        let broken = matches!(read, Some(Err(_)));
        if let Some(file) = file.as_deref().filter(|_| broken) {
            let _ = std::fs::rename(file, file.with_extension("broken.json"));
        }
        let all = read.and_then(Result::ok).unwrap_or_default();
        (
            Self { all, live: HashMap::new(), reach: Reach::Real, file, turns: 0, typed: HashMap::new() },
            broken,
        )
    }

    pub fn get(&self, id: u32) -> Option<&Saved> {
        self.all.iter().find(|s| s.id == id)
    }

    pub fn is_open(&self, id: u32) -> bool {
        matches!(self.live.get(&id), Some(Live { status: Status::Open(_), .. }))
    }

    fn next(&mut self, id: u32) -> &mut Live {
        self.turns += 1;
        let live = self.live.entry(id).or_default();
        live.turn = self.turns;
        live
    }

    /// The answer belongs to the last thing that was asked.
    fn now(&mut self, id: u32, turn: u64) -> Option<&mut Live> {
        self.live.get_mut(&id).filter(|live| live.turn == turn)
    }

    fn close(&mut self, id: u32, status: Status) {
        let turn = self.next(id).turn;
        self.live.insert(id, Live { status, turn, ..Live::default() });
    }
}

fn say(message: Message) -> AppMessage {
    AppMessage::Servers(message)
}

impl App {
    fn keep_servers(&mut self) {
        let file = self.servers.file.as_deref();
        if file.is_some_and(|file| prefs::write(file, &self.servers.all).is_err()) {
            self.notice = Some(words::NOT_SAVED.into());
        }
    }

    /// Saves what was written in the dialog, and connects.
    pub fn save_server(&mut self, mut new: Saved, typed: Option<Hidden>) -> Task<AppMessage> {
        let id = new.id;
        let before = self.servers.get(id).and_then(Saved::secret);
        let remember = new.remember;
        if let Some(old) = self.servers.all.iter_mut().find(|s| s.id == id) {
            // The key belongs to the address.
            new.key = old.key.take().filter(|_| (&old.host, old.port) == (&new.host, new.port));
            *old = new;
        } else {
            new.key = None;
            self.servers.all.push(new);
        }
        self.keep_servers();
        self.servers.close(id, Status::Closed);
        self.close_dialog();
        self.page = Page::Server(id);
        let forget = before.map_or_else(Task::none, |name| self.forget_unused(name));
        Task::batch([forget, self.sign_in_with(id, typed, remember)])
    }

    /// With what was just written, or with what is known.
    pub fn sign_in_with(&mut self, id: u32, typed: Option<Hidden>, remember: bool) -> Task<AppMessage> {
        let Some(server) = self.servers.all.iter_mut().find(|s| s.id == id) else { return Task::none() };
        let changed = std::mem::replace(&mut server.remember, remember) != remember;
        let name = server.secret();
        if changed {
            self.keep_servers();
        }
        let mut forget = Task::none();
        if let Some(name) = name {
            if let Some(words) = typed {
                self.servers.typed.insert(name.clone(), (words, true));
            } else if let Some(known) = self.servers.typed.get_mut(&name) {
                known.1 = true;
            }
            forget = self.forget_unused(name);
        }
        Task::batch([forget, self.connect_server(id)])
    }

    /// Takes a secret out of the store when no server may keep it there any more, and out of the memory when none has
    /// it. Two entries for one address, or two that use one key, share theirs.
    fn forget_unused(&mut self, name: String) -> Task<AppMessage> {
        let mut users = self.servers.all.iter().filter(|s| s.secret().as_ref() == Some(&name)).peekable();
        if users.peek().is_none() {
            self.servers.typed.remove(&name);
        } else if users.any(|s| s.remember) {
            return Task::none();
        }
        Task::perform(self.servers.reach.clone().forget(name), |gone| say(Message::Forgotten(gone)))
    }

    /// The person says that this is the key of the server.
    pub fn trust_server(&mut self, id: u32, key: String) -> Task<AppMessage> {
        if let Some(server) = self.servers.all.iter_mut().find(|s| s.id == id) {
            server.key = Some(key);
        }
        self.keep_servers();
        self.close_dialog();
        self.connect_server(id)
    }

    pub fn remove_server(&mut self, id: u32) -> Task<AppMessage> {
        let Some(place) = self.servers.all.iter().position(|s| s.id == id) else { return Task::none() };
        let gone = self.servers.all.remove(place);
        self.servers.live.remove(&id);
        self.keep_servers();
        self.close_dialog();
        self.page = Page::Servers;
        gone.secret().map_or_else(Task::none, |name| self.forget_unused(name))
    }

    fn connect_server(&mut self, id: u32) -> Task<AppMessage> {
        let Some(server) = self.servers.get(id).cloned() else { return Task::none() };
        let live = self.servers.next(id);
        live.status = Status::Opening;
        live.trouble = None;
        let turn = live.turn;
        match server.secret() {
            Some(name) if !self.servers.typed.contains_key(&name) => {
                let find = self.servers.reach.clone().find(name);
                Task::perform(find, move |found| say(Message::Found(id, turn, found)))
            }
            _ => self.reach_server(&server, turn),
        }
    }

    fn reach_server(&mut self, server: &Saved, turn: u64) -> Task<AppMessage> {
        let id = server.id;
        let words = server.secret().and_then(|name| self.servers.typed.get(&name)).map(|t| t.0.clone());
        let with = match (&server.way, words) {
            (Way::Password, Some(words)) => SignIn::Password(words),
            (Way::Password, None) => {
                self.ask_sign_in(id, false);
                return focus(FIRST);
            }
            (Way::Key { file }, words) => SignIn::Key { file: file.clone(), words },
            (Way::Agent, _) => SignIn::Agent,
        };
        let work = self.servers.reach.clone().connect(server.address(), server.key.clone(), with);
        Task::perform(work, move |answer| say(Message::Answered(id, turn, answer)))
    }

    /// Asks for the password, or for the words that open the key.
    fn ask_sign_in(&mut self, id: u32, wrong: bool) {
        let says = if wrong { words::NOT_ACCEPTED } else { words::NEEDS_PASSWORD };
        self.servers.close(id, Status::Failed(says.into()));
        let remember = self.servers.get(id).is_none_or(|s| s.remember);
        self.ask_unless_busy(Dialog::sign_in(id, wrong, remember));
    }

    /// What somebody is writing in another dialog stays there. The server says what it needs.
    fn ask_unless_busy(&mut self, dialog: Dialog) {
        if self.dialog.is_none() {
            self.open_dialog(dialog);
        }
    }

    fn server_answered(&mut self, id: u32, answer: Result<Link, Problem>) -> Task<AppMessage> {
        let Some(server) = self.servers.get(id).cloned() else { return Task::none() };
        let problem = match answer {
            Ok(link) => {
                if let Some(live) = self.servers.live.get_mut(&id) {
                    live.status = Status::Open(link);
                }
                let look = self.look_in(id, None);
                // Only one that works is kept.
                let typed = server.secret().and_then(|n| self.servers.typed.get_mut(&n).map(|t| (n, t)));
                let Some((name, (words, fresh @ true))) = typed.filter(|_| server.remember) else {
                    return look;
                };
                *fresh = false;
                let keep = self.servers.reach.clone().keep(name.clone(), words.clone());
                return Task::batch([look, Task::perform(keep, move |kept| say(Message::Kept(name, kept)))]);
            }
            Err(problem) => problem,
        };
        self.servers.close(id, Status::Failed(words::server_problem(&problem)));
        match problem {
            Problem::NewKey { key, fingerprint } => {
                self.ask_unless_busy(Dialog::Trust { id, key, fingerprint, before: None });
            }
            Problem::KeyChanged { before, key, fingerprint } => {
                self.ask_unless_busy(Dialog::Trust { id, key, fingerprint, before: Some(before) });
            }
            Problem::Refused if server.way == Way::Password => return self.ask_again(&server, true),
            Problem::KeyLocked { wrong } => return self.ask_again(&server, wrong),
            _ => {}
        }
        Task::none()
    }

    fn ask_again(&mut self, server: &Saved, wrong: bool) -> Task<AppMessage> {
        if let Some(name) = server.secret() {
            self.servers.typed.remove(&name);
        }
        self.ask_sign_in(server.id, wrong);
        focus(FIRST)
    }

    fn look_in(&mut self, id: u32, folder: Option<String>) -> Task<AppMessage> {
        let live = self.servers.next(id);
        let Status::Open(link) = &live.status else { return Task::none() };
        live.looking = true;
        let (work, turn) = (link.clone().look(folder), live.turn);
        Task::perform(work, move |answer| say(Message::Looked(id, turn, answer)))
    }

    fn press_entry(&mut self, id: u32, place: usize, press: Press) -> Task<AppMessage> {
        let how = self.how();
        let Some(live) = self.servers.live.get_mut(&id) else { return Task::none() };
        let all: Vec<Id> = (0..live.entries.len() as u64).map(Id).collect();
        live.chosen.press(Id(place as u64), how, &all);
        let opens = |e: &&Entry| matches!(e.kind, Kind::Folder | Kind::Link);
        match live.entries.get(place).filter(opens) {
            Some(entry) if press == Press::Twice && how == How::Only => {
                let folder = join(&live.folder, &entry.name);
                self.look_in(id, Some(folder))
            }
            _ => Task::none(),
        }
    }

    pub fn update_servers(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Ask(id) => {
                self.open_dialog(Dialog::server(&self.servers.all, id));
                return focus(FIRST);
            }
            Message::Connect(id) => {
                self.page = Page::Server(id);
                return self.connect_server(id);
            }
            Message::Found(id, turn, found) => {
                let Some(server) = self.servers.get(id).cloned() else { return Task::none() };
                if self.servers.now(id, turn).is_none() {
                    return Task::none();
                }
                if let (Some(name), Some(words)) = (server.secret(), found) {
                    self.servers.typed.insert(name, (words, false));
                }
                return self.reach_server(&server, turn);
            }
            Message::Answered(id, turn, answer) => {
                if self.servers.now(id, turn).is_some() {
                    return self.server_answered(id, answer);
                }
            }
            // The store may have been slow, and the person may have changed their mind since.
            Message::Kept(name, true) => return self.forget_unused(name),
            Message::Kept(_, false) => self.notice = Some(words::NOT_KEPT.into()),
            Message::Forgotten(gone) => {
                if !gone {
                    self.notice = Some(words::NOT_FORGOTTEN.into());
                }
            }
            Message::Disconnect(id) => self.servers.close(id, Status::Closed),
            Message::Look(id, folder) => return self.look_in(id, folder),
            Message::Looked(id, turn, answer) => {
                let Some(live) = self.servers.now(id, turn) else { return Task::none() };
                live.looking = false;
                match answer {
                    Ok((folder, entries)) => {
                        let same = live.folder == folder;
                        (live.folder, live.entries, live.trouble) = (folder, entries, None);
                        live.chosen = Chosen::default();
                        // Another folder begins at its top.
                        if !same {
                            return snap_to(FILES, RelativeOffset::START);
                        }
                    }
                    Err(Problem::Unreachable(why)) => {
                        let why = words::server_problem(&Problem::Unreachable(why));
                        self.servers.close(id, Status::Failed(why));
                    }
                    // The folder from before stays.
                    Err(problem) => live.trouble = Some(words::server_problem(&problem)),
                }
            }
            Message::Press(id, place, press) => return self.press_entry(id, place, press),
            Message::Check(id, place) => {
                if let Some(live) = self.servers.live.get_mut(&id) {
                    live.chosen.toggle(Id(place as u64));
                }
            }
            Message::CheckAll(id) => {
                if let Some(live) = self.servers.live.get_mut(&id) {
                    let all: Vec<Id> = (0..live.entries.len() as u64).map(Id).collect();
                    if all.iter().all(|id| live.chosen.has(*id)) {
                        live.chosen.clear();
                    } else {
                        live.chosen.all(&all);
                    }
                }
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z22_ways_through_folders() {
        assert_eq!((join("/", "a"), join("/a", "b")), ("/a".into(), "/a/b".into()));
        let up = |f| above(f);
        assert_eq!((up("/"), up("/a"), up("/a/b/")), (None, Some("/".into()), Some("/a".into())));
        let way: Vec<_> = way_to("/var/www").into_iter().map(|w| w.1).collect();
        assert_eq!(way, ["/", "/var", "/var/www"]);
    }

    #[test]
    fn z22_a_broken_file_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("zdm-servers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("servers.json");
        assert!(!Servers::load(Some(file.clone())).1, "none yet");
        std::fs::write(&file, "{ half").unwrap();
        assert!(Servers::load(Some(file.clone())).1);
        assert_eq!(std::fs::read(dir.join("servers.broken.json")).unwrap(), b"{ half");
        let one = Saved {
            id: 1,
            name: "Home".into(),
            host: "nas.example".into(),
            port: 22,
            user: "me".into(),
            way: Way::Key { file: "~/.ssh/id".into() },
            remember: true,
            key: None,
        };
        prefs::write(&file, &vec![one.clone()]).unwrap();
        assert_eq!(Servers::load(Some(file)).0.all, [one]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
