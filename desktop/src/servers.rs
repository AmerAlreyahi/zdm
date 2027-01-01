//! The servers somebody has saved: signing in, and walking through their folders.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::keyboard::{Modifiers, key::Named};
use iced::widget::operation::{RelativeOffset, focus, snap_to};
use iced::{Point, Task};
use serde::{Deserialize, Serialize};
use zdm_protocol::door::Hidden;
use zdm_protocol::{Download, Id, New, Problem as Waiting, Visit};
use zdm_servers::health::{Container, Order, Reading, Space};
use zdm_servers::invite::{self, Invitation};
use zdm_servers::shelf::On;
use zdm_servers::sync::{self, Stamp};
use zdm_servers::{Address, Entry, Kind, Problem, Protocol, Shelf, SignIn, Way as Progress, secret, shelf};
use zdm_ui_kit::{Press, reveal};

use crate::app::{App, Message as AppMessage, Page};
use crate::choose::{Chosen, How};
use crate::console::Console;
use crate::dialogs::{Dialog, FIRST};
use crate::health::Health;
use crate::server_view::MOST;
use crate::sync::{Pair, Sync};
use crate::uploads::{Message as Upload, Sending};
use crate::{prefs, words};

/// The name of the list of files, to scroll in it.
pub const FILES: &str = "files";
pub const SSH_PORT: u16 = 22;
/// The folder with the keys ZDM has made for this computer.
const KEYS: &str = "keys";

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
    /// Lists from before there was more than one kind don't say it.
    #[serde(default)]
    pub kind: Protocol,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// The folder it opens with. Empty lets the server say.
    #[serde(default)]
    pub start: String,
    pub way: Way,
    /// Its secret may stay in the store of the system.
    pub remember: bool,
    /// The key of the server, once a person has said that it is the right one.
    pub key: Option<String>,
    /// The folders that were compared last.
    #[serde(default)]
    pub pair: Option<Pair>,
    /// A ZDM Server: it has files, and no shell.
    #[serde(default)]
    pub only_files: bool,
}

impl Saved {
    /// What its secret is called in the store of the system. It belongs to the address, so that a password never goes
    /// to another server when the address changes.
    fn secret(&self) -> Option<String> {
        match &self.way {
            Way::Password => {
                let address = format!("{}@{}:{}", self.user, self.host, self.port);
                // One that was encrypted never goes out in the open, not even to the same address.
                let kind = self.kind;
                let is_ssh = kind == Protocol::Sftp;
                Some(if is_ssh { address } else { format!("{}://{address}", kind.scheme()) })
            }
            Way::Key { file } => Some(format!("key {file}")),
            Way::Agent => None,
        }
    }

    pub fn address(&self) -> Address {
        Address {
            kind: self.kind,
            host: self.host.clone(),
            port: self.port,
            user: self.user.clone(),
            start: self.start.clone(),
        }
    }

    /// The terminal, the status, Docker and the space need one on the server.
    pub fn has_shell(&self) -> bool {
        self.kind == Protocol::Sftp && !self.only_files
    }

    /// ZDM may sign in by itself: its key is known, or TLS checks who it is.
    /// A ZDM Server that can download by itself.
    pub fn is_zdm(&self) -> bool {
        self.only_files && self.is_known()
    }

    pub fn is_known(&self) -> bool {
        match self.kind {
            Protocol::Sftp => self.key.is_some(),
            Protocol::Dav | Protocol::S3 | Protocol::Ftps => true,
            // Nothing proves who answers, and the password goes out in the open: in another network, to anybody.
            Protocol::OpenDav => false,
        }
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
    /// Through the shelf, which signs in again when the connection breaks.
    Real(Shelf, Address),
    #[cfg(test)]
    Sample(Arc<crate::sample::Server>),
}

/// What signing in gives. The connection ends with it, if nobody wants it any more.
#[derive(Clone, Debug)]
pub enum Opened {
    Real {
        to: Address,
        key: Option<String>,
        with: SignIn,
        on: On,
    },
    #[cfg(test)]
    Sample(Arc<crate::sample::Server>),
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Link")
    }
}

impl Reach {
    async fn connect(self, to: Address, known: Option<String>, with: SignIn) -> Result<Opened, Problem> {
        match self {
            Self::Real => {
                let on = shelf::connect(&to, known.as_deref(), &with).await?;
                Ok(Opened::Real { to, key: known, with, on })
            }
            #[cfg(test)]
            Self::Sample(server) => server.connect(known.as_deref(), &with).map(|()| Opened::Sample(server)),
        }
    }

    async fn accept(self, with: Invitation, file: PathBuf) -> Result<String, Problem> {
        match self {
            Self::Real => {
                let computer = gethostname::gethostname().to_string_lossy().into_owned();
                invite::accept(with, &file, &computer).await
            }
            #[cfg(test)]
            Self::Sample(server) => {
                server.does(&["accept", &with.to.host, &with.to.user])?;
                if let Some(folder) = file.parent() {
                    std::fs::create_dir_all(folder).unwrap();
                }
                std::fs::write(&file, "key").unwrap();
                Ok(server.key.lock().unwrap().clone())
            }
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

/// What changes something on the server. The sample only writes it down.
macro_rules! order {
    ($name:ident($($what:ident),*)) => {
        pub async fn $name(self, $($what: String),*) -> Result<(), Problem> {
            match self {
                Self::Real(shelf, to) => shelf.$name(to, $($what),*).await,
                #[cfg(test)]
                Self::Sample(server) => server.does(&[stringify!($name), $(&$what),*]),
            }
        }
    };
}

impl Link {
    order!(make_folder(path));
    order!(make_new_folder(path));
    order!(rename(from, path));
    order!(delete(path));

    pub async fn send_links(self, links: String, folder: String, tonight: bool) -> Result<(), Problem> {
        match self {
            Self::Real(shelf, to) => shelf.send_links(to, links, folder, tonight).await,
            #[cfg(test)]
            Self::Sample(server) => server.does(&[if tonight { "tonight" } else { "get" }, &links, &folder]),
        }
    }

    pub async fn root(self, folder: String) -> Result<String, Problem> {
        match self {
            Self::Real(shelf, to) => shelf.root(to, folder).await,
            #[cfg(test)]
            Self::Sample(_) => Ok(folder),
        }
    }

    pub async fn delete_seen(
        self,
        folder: String,
        files: Vec<(String, Stamp)>,
        way: Arc<Progress>,
    ) -> Result<(), Problem> {
        match self {
            Self::Real(shelf, to) => shelf.delete_seen(to, folder, files, way).await,
            #[cfg(test)]
            Self::Sample(server) => {
                let names: Vec<_> = files.iter().map(|f| f.0.as_str()).collect();
                server.does(&["delete_seen", &folder, &names.join(",")])
            }
        }
    }

    pub async fn upload_seen(
        self,
        file: PathBuf,
        path: String,
        seen: Option<Stamp>,
        way: Arc<Progress>,
    ) -> Result<(), Problem> {
        match self {
            Self::Real(shelf, to) => shelf.upload_seen(to, &file, &path, seen, &way).await,
            #[cfg(test)]
            Self::Sample(server) => server.does(&[if seen.is_some() { "replace" } else { "upload" }, &path]),
        }
    }

    pub async fn fetch(self, file: sync::Wanted, way: Arc<Progress>) -> Result<(), Problem> {
        match self {
            Self::Real(shelf, to) => shelf.fetch(to, file, way).await,
            #[cfg(test)]
            Self::Sample(server) => server.does(&["fetch", &file.path, &file.inside]),
        }
    }

    pub async fn health(self) -> Result<Option<Reading>, Problem> {
        match self {
            Self::Real(shelf, to) => shelf.health(to).await,
            #[cfg(test)]
            Self::Sample(server) => Ok(server.health()),
        }
    }

    pub async fn containers(self) -> Result<Option<Vec<Container>>, Problem> {
        match self {
            Self::Real(shelf, to) => shelf.containers(to).await,
            #[cfg(test)]
            Self::Sample(server) => Ok(Some(server.containers())),
        }
    }

    pub async fn container(self, name: String, order: Order) -> Result<(), Problem> {
        match self {
            Self::Real(shelf, to) => shelf.order(to, name, order).await,
            #[cfg(test)]
            Self::Sample(server) => server.does(&[&format!("{order:?}"), &name]),
        }
    }

    pub async fn log(self, name: String) -> Result<String, Problem> {
        match self {
            Self::Real(shelf, to) => shelf.log(to, name).await,
            #[cfg(test)]
            Self::Sample(_) => Ok(format!("{name} \x1b[32mstarted\x1b[0m\nready\n")),
        }
    }

    pub async fn space(self, folder: String) -> Result<Space, Problem> {
        match self {
            Self::Real(shelf, to) => shelf.space(to, folder).await,
            #[cfg(test)]
            Self::Sample(server) => server.space(&folder),
        }
    }

    pub async fn upload(
        self,
        file: PathBuf,
        path: String,
        replace: bool,
        way: Arc<Progress>,
    ) -> Result<(), Problem> {
        match self {
            Self::Real(shelf, to) => shelf.upload(to, &file, &path, replace, &way).await,
            #[cfg(test)]
            Self::Sample(server) => {
                let _ = (file, way);
                server.does(&[if replace { "replace" } else { "upload" }, &path])
            }
        }
    }

    /// A folder and what is in it. None is the one a person starts in.
    pub async fn look(self, folder: Option<String>) -> Result<(String, Vec<Entry>), Problem> {
        match self {
            Self::Real(shelf, to) => shelf.look(to, folder).await,
            #[cfg(test)]
            Self::Sample(server) => server.look(folder),
        }
    }
}

/// What is shown of an open server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Files,
    Terminal,
    Status,
    Docker,
    Space,
    Sync,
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
    pub part: Part,
    /// Why the folder can't be shown.
    pub trouble: Option<String>,
}

pub struct Servers {
    pub all: Vec<Saved>,
    /// Files on their way to each server.
    pub sending: HashMap<u32, Sending>,
    pub consoles: HashMap<u32, Console>,
    pub health: HashMap<u32, Health>,
    pub sync: HashMap<u32, Sync>,
    /// Servers ZDM connects to by itself: they ask nobody anything.
    quiet: HashSet<u32>,
    /// Terminals that were ever opened.
    pub opened: u64,
    pub live: HashMap<u32, Live>,
    pub reach: Reach,
    /// The open connections, shared with the engine.
    pub shelf: Shelf,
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
    /// The sites of FileZilla.
    Import,
    /// What came of an invitation: where the server is, its key, and the one of this computer.
    Invited(Result<Box<Saved>, Problem>),
    Connect(u32),
    Found(u32, u64, Option<Hidden>),
    Answered(u32, u64, Result<Opened, Problem>),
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
    Menu(u32, usize, Point),
    /// What is chosen, with everything in chosen folders.
    Download(u32),
    Gathered(Result<Gathered, Problem>),
    Added {
        failed: usize,
        all: usize,
        closed: usize,
        more: bool,
    },
}

/// A file on a server that is to be downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub path: String,
    pub name: String,
    /// The folders it lies in, from the chosen one on. Each is one clean name for this computer.
    pub inside: Vec<String>,
}

/// Everything in what was chosen.
#[derive(Debug, Clone, Default)]
pub struct Gathered {
    files: Vec<Wanted>,
    /// Folders that can't be read.
    closed: usize,
    /// There were more files than ZDM takes at once.
    more: bool,
}

/// More files than this are not added at once.
const MOST_FILES: usize = 10_000;
/// Folders inside of folders inside of folders.
const DEEPEST: usize = 64;

/// The chosen files, and those in the chosen folders. Links inside of folders are left out: they may lead in circles.
async fn gather(link: Link, folder: String, chosen: Vec<Entry>) -> Result<Gathered, Problem> {
    let (mut files, mut closed) = (Vec::new(), 0);
    let mut open = Vec::new();
    for entry in chosen {
        let path = join(&folder, &entry.name);
        match entry.kind {
            Kind::Folder => open.push((path, vec![zdm_core::safe_name(&entry.name)])),
            _ => files.push(Wanted { path, name: entry.name, inside: Vec::new() }),
        }
    }
    while let Some((folder, inside)) = open.pop() {
        let entries = match link.clone().look(Some(folder.clone())).await {
            Ok((_, entries)) => entries,
            Err(gone @ Problem::Unreachable(_)) => return Err(gone),
            // One folder that is closed is no reason to leave out all others.
            Err(_) => {
                closed += 1;
                continue;
            }
        };
        for entry in entries {
            if files.len() >= MOST_FILES || open.len() >= MOST_FILES {
                return Ok(Gathered { files, closed, more: true });
            }
            let path = join(&folder, &entry.name);
            match entry.kind {
                Kind::Folder if inside.len() < DEEPEST => {
                    let name = zdm_core::safe_name(&entry.name);
                    open.push((path, inside.iter().cloned().chain([name]).collect()));
                }
                Kind::File => files.push(Wanted { path, name: entry.name, inside: inside.clone() }),
                _ => {}
            }
        }
    }
    Ok(Gathered { files, closed, more: false })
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
            Self {
                all,
                live: HashMap::new(),
                sending: HashMap::new(),
                consoles: HashMap::new(),
                health: HashMap::new(),
                sync: HashMap::new(),
                quiet: HashSet::new(),
                opened: 0,
                reach: Reach::Real,
                shelf: Shelf::default(),
                file,
                turns: 0,
                typed: HashMap::new(),
            },
            broken,
        )
    }

    pub fn get(&self, id: u32) -> Option<&Saved> {
        self.all.iter().find(|s| s.id == id)
    }

    pub fn is_open(&self, id: u32) -> bool {
        matches!(self.live.get(&id), Some(Live { status: Status::Open(_), .. }))
    }

    /// A number no question had before.
    pub fn count(&mut self) -> u64 {
        self.turns += 1;
        self.turns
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

    /// Uploads, the terminal, and what is known of its health.
    fn end_work(&mut self, id: u32) {
        self.consoles.remove(&id);
        self.health.remove(&id);
        self.sync.remove(&id);
        if let Some(mut sending) = self.sending.remove(&id) {
            sending.stop();
        }
    }

    /// Ends the connection itself, also for the downloads that go through it.
    fn hang_up(&self, server: &Saved) -> Task<AppMessage> {
        Task::future(self.shelf.clone().take(server.address())).discard()
    }

    /// The whole part is turned off. What is saved stays, also what was typed in this run.
    pub fn close_all(&mut self) -> Task<AppMessage> {
        let ids: Vec<u32> = self.all.iter().map(|s| s.id).collect();
        ids.into_iter().for_each(|id| self.end_work(id));
        self.live.clear();
        self.quiet.clear();
        Task::batch(self.all.iter().map(|server| self.hang_up(server)))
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
            self.notice = Some(words::NOT_SAVED().into());
        }
    }

    /// Adds what another program knew. Nothing is connected: each key is still to be seen by a person.
    pub fn add_servers(&mut self, all: Vec<(Saved, Option<Hidden>)>) -> Task<AppMessage> {
        let (mut tasks, count) = (Vec::new(), all.len());
        let mut id = self.servers.all.iter().map(|s| s.id).max().unwrap_or(0);
        // What a person has written here counts more than what stands in a file.
        let used: HashSet<String> = self.servers.all.iter().filter_map(Saved::secret).collect();
        for (mut server, words) in all {
            id += 1;
            server.id = id;
            if let (Some(name), Some(words)) = (server.secret(), words)
                && !used.contains(&name)
                && !self.servers.typed.contains_key(&name)
            {
                self.servers.typed.insert(name.clone(), (words.clone(), false));
                let keep = self.servers.reach.clone().keep(name.clone(), words);
                tasks.push(Task::perform(keep, move |kept| say(Message::Kept(name.clone(), kept))));
            }
            self.servers.all.push(server);
        }
        self.keep_servers();
        self.page = Page::Servers;
        self.notice = Some(words::servers_added(count));
        Task::batch(tasks)
    }

    /// Remembers which folders were compared.
    pub fn keep_pair(&mut self, id: u32, pair: Pair) {
        let Some(server) = self.servers.all.iter_mut().find(|s| s.id == id) else { return };
        if server.pair.as_ref() != Some(&pair) {
            server.pair = Some(pair);
            self.keep_servers();
        }
    }

    /// Saves what was written in the dialog, and connects.
    pub fn save_server(&mut self, mut new: Saved, typed: Option<Hidden>) -> Task<AppMessage> {
        let id = new.id;
        let old = self.servers.get(id).cloned();
        let before = old.as_ref().and_then(Saved::secret);
        let hang_up = old.map_or_else(Task::none, |old| self.servers.hang_up(&old));
        let remember = new.remember;
        if let Some(old) = self.servers.all.iter_mut().find(|s| s.id == id) {
            // The key belongs to the address.
            let same = (old.kind, &old.host, old.port) == (new.kind, &new.host, new.port);
            new.key = old.key.take().filter(|_| same);
            new.only_files = old.only_files && same;
            new.pair = old.pair.take().filter(|_| same);
            *old = new;
        } else {
            new.key = None;
            self.servers.all.push(new);
        }
        self.keep_servers();
        // What runs on the old address must not look as if it ran on the new one.
        self.servers.end_work(id);
        self.servers.close(id, Status::Closed);
        self.close_dialog();
        self.page = Page::Server(id);
        let forget = before.map_or_else(Task::none, |name| self.forget_unused(name));
        // One after the other, or the new connection would be the one that ends.
        hang_up.chain(Task::batch([forget, self.sign_in_with(id, typed, remember)]))
    }

    /// With what was just written, or with what is known.
    pub fn sign_in_with(&mut self, id: u32, typed: Option<Hidden>, remember: bool) -> Task<AppMessage> {
        self.servers.quiet.remove(&id);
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

    /// Shows an invitation to its server, with a new key for this computer.
    pub fn take_invitation(&mut self, with: Invitation, name: String) -> Task<AppMessage> {
        let Some(keys) = prefs::folder().map(|f| f.join(KEYS)) else { return Task::none() };
        // A new one for each: the server knows this computer by it.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let file = keys.join(format!("{}-{}", with.to.user, now.as_millis()));
        let to = with.to.clone();
        let work = self.servers.reach.clone().accept(with, file.clone());
        Task::perform(work, move |key| {
            say(Message::Invited(key.map(|key| {
                let name = if name.is_empty() { to.host.clone() } else { name };
                Box::new(Saved {
                    id: 0,
                    name,
                    kind: to.kind,
                    host: to.host,
                    port: to.port,
                    user: to.user,
                    start: to.start,
                    way: Way::Key { file: file.display().to_string() },
                    remember: true,
                    key: Some(key),
                    pair: None,
                    only_files: true,
                })
            })))
        })
    }

    /// The key ZDM made for a server goes with it. Those of the person stay.
    fn forget_key(&self, gone: &Saved) {
        let Way::Key { file } = &gone.way else { return };
        let mine = prefs::folder().is_some_and(|f| Path::new(file).parent() == Some(f.join(KEYS).as_path()));
        let used = self.servers.all.iter().any(|s| s.way == gone.way);
        if mine && !used {
            let _ = std::fs::remove_file(file);
        }
    }

    pub fn remove_server(&mut self, id: u32) -> Task<AppMessage> {
        let Some(place) = self.servers.all.iter().position(|s| s.id == id) else { return Task::none() };
        let gone = self.servers.all.remove(place);
        self.forget_key(&gone);
        self.servers.end_work(id);
        self.servers.live.remove(&id);
        self.keep_servers();
        self.close_dialog();
        self.page = Page::Servers;
        let forget = gone.secret().map_or_else(Task::none, |name| self.forget_unused(name));
        Task::batch([self.servers.hang_up(&gone), forget])
    }

    /// Signs in where downloads wait for it, once after the start. A server that was closed by hand stays closed.
    pub fn connect_waiting(&mut self) -> Task<AppMessage> {
        if !self.prefs.servers {
            return Task::none();
        }
        let waits = |s: &&Saved| {
            let to = s.address();
            let stuck = |d: &Download| d.problem == Some(Waiting::SignIn) && shelf::is_on(&d.url, &to);
            s.is_known() && !self.servers.live.contains_key(&s.id) && self.list.iter().any(stuck)
        };
        let all: Vec<u32> = self.servers.all.iter().filter(waits).map(|s| s.id).collect();
        Task::batch(all.into_iter().map(|id| {
            self.servers.quiet.insert(id);
            self.connect_server(id)
        }))
    }

    /// Without a question to anybody. What is wrong stands at the server.
    pub fn connect_quietly(&mut self, id: u32) -> Task<AppMessage> {
        let status = self.servers.live.get(&id).map(|l| &l.status);
        if matches!(status, Some(Status::Open(_) | Status::Opening)) {
            return Task::none();
        }
        self.servers.quiet.insert(id);
        self.connect_server(id)
    }

    fn connect_server(&mut self, id: u32) -> Task<AppMessage> {
        if !self.prefs.servers {
            return Task::none();
        }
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
        let says = if wrong { words::NOT_ACCEPTED() } else { words::NEEDS_PASSWORD() };
        self.servers.close(id, Status::Failed(says.into()));
        let remember = self.servers.get(id).is_none_or(|s| s.remember);
        self.ask_unless_busy(id, Dialog::sign_in(id, wrong, remember));
    }

    /// What somebody is writing in another dialog stays there. The server says what it needs.
    /// Nobody is interrupted either by a server that ZDM connects to by itself.
    fn ask_unless_busy(&mut self, id: u32, dialog: Dialog) {
        if self.dialog.is_none() && !self.servers.quiet.contains(&id) {
            self.open_dialog(dialog);
        }
    }

    fn server_answered(&mut self, id: u32, answer: Result<Opened, Problem>) -> Task<AppMessage> {
        let Some(server) = self.servers.get(id).cloned() else { return Task::none() };
        let problem = match answer {
            Ok(opened) => {
                let link = match opened {
                    Opened::Real { to, key, with, on } => {
                        self.servers.shelf.put(to.clone(), key, with, on);
                        Link::Real(self.servers.shelf.clone(), to)
                    }
                    #[cfg(test)]
                    Opened::Sample(server) => Link::Sample(server),
                };
                // What waited for this goes on.
                let to = server.address();
                let waits = |d: &&Download| d.problem == Some(Waiting::SignIn) && shelf::is_on(&d.url, &to);
                self.list.iter().filter(waits).for_each(|d| self.engine.resume(d.id));
                self.look_again();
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
                self.ask_unless_busy(id, Dialog::Trust { id, key, fingerprint, before: None });
            }
            Problem::KeyChanged { before, key, fingerprint } => {
                self.ask_unless_busy(id, Dialog::Trust { id, key, fingerprint, before: Some(before) });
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

    pub fn look_in(&mut self, id: u32, folder: Option<String>) -> Task<AppMessage> {
        let live = self.servers.next(id);
        let Status::Open(link) = &live.status else { return Task::none() };
        live.looking = true;
        let (work, turn) = (link.clone().look(folder), live.turn);
        Task::perform(work, move |answer| say(Message::Looked(id, turn, answer)))
    }

    /// The entries that are chosen on the page of a server.
    pub fn chosen_entries(&self, id: u32) -> Vec<&Entry> {
        let Some(live) = self.servers.live.get(&id) else { return Vec::new() };
        live.chosen.ids().filter_map(|place| live.entries.get(place.0 as usize)).collect()
    }

    fn download_chosen(&mut self, id: u32) -> Task<AppMessage> {
        let chosen: Vec<Entry> = self.chosen_entries(id).into_iter().cloned().collect();
        let Some(Live { status: Status::Open(link), folder, .. }) = self.servers.live.get(&id) else {
            return Task::none();
        };
        let Some(to) = self.servers.get(id).map(Saved::address).filter(|_| !chosen.is_empty()) else {
            return Task::none();
        };
        let work = gather(link.clone(), folder.clone(), chosen);
        Task::perform(work, move |found| {
            // The whole link from here on: the page may show another server when the answer comes.
            let whole = |mut file: Wanted| {
                file.path = shelf::link(&to, &file.path);
                file
            };
            let found = found.map(|f| Gathered { files: f.files.into_iter().map(whole).collect(), ..f });
            say(Message::Gathered(found))
        })
    }

    fn add_files(&mut self, found: Gathered) -> Task<AppMessage> {
        let Gathered { files, closed, more } = found;
        let new = |file: Wanted| {
            let mut new = self.as_the_browser_says(file.path, Some(file.name), Visit::default());
            if !file.inside.is_empty() {
                // A folder stays together, as it is on the server.
                let folder = PathBuf::from(&self.settings.folder);
                new.folder = file.inside.iter().fold(folder, |f, name| f.join(name)).display().to_string();
            }
            new
        };
        let new: Vec<New> = files.into_iter().map(new).collect();
        let engine = self.engine.clone();
        let work = async move {
            let (all, mut failed) = (new.len(), 0);
            for new in new {
                failed += usize::from(engine.clone().add(new).await.is_err());
            }
            (failed, all)
        };
        Task::perform(work, move |(failed, all)| say(Message::Added { failed, all, closed, more }))
    }

    /// The files that are shown, if this is what one looks at.
    fn files(&mut self, id: u32) -> Option<&mut Live> {
        let live = self.servers.live.get_mut(&id)?;
        (matches!(live.status, Status::Open(_)) && live.part == Part::Files).then_some(live)
    }

    pub fn choose_all_files(&mut self, id: u32) {
        if let Some(live) = self.files(id) {
            live.chosen.all(&(0..live.entries.len() as u64).map(Id).collect::<Vec<_>>());
        }
    }

    /// As in the list of downloads, and as file managers have it.
    pub fn key_on_server(&mut self, id: u32, named: Named, held: Modifiers) -> Task<AppMessage> {
        let size = self.size;
        let Some(live) = self.files(id) else { return Task::none() };
        let one = live.chosen.ids().count();
        match named {
            Named::ArrowDown | Named::ArrowUp => {
                let shown: Vec<Id> = (0..live.entries.len().min(MOST) as u64).map(Id).collect();
                let how = if held.shift() { How::Range } else { How::Only };
                live.chosen.step(named == Named::ArrowDown, how, &shown);
                return live.chosen.stands().map_or_else(Task::none, |at| reveal(FILES, at.0 as usize));
            }
            Named::Enter if one == 1 => {
                let folder = live.chosen.ids().next().and_then(|at| live.entries.get(at.0 as usize));
                let folder = folder.filter(|e| matches!(e.kind, Kind::Folder | Kind::Link));
                if let Some(folder) = folder.map(|e| join(&live.folder, &e.name)) {
                    return self.look_in(id, Some(folder));
                }
            }
            Named::Backspace => {
                if let Some(folder) = above(&live.folder) {
                    return self.look_in(id, Some(folder));
                }
            }
            Named::Delete if one > 0 => return self.update(AppMessage::Uploads(Upload::AskDelete(id))),
            Named::F2 if one == 1 => return self.update(AppMessage::Uploads(Upload::AskRename(id))),
            Named::ContextMenu if one > 0 => {
                self.open_server_menu(Point::new(size.width / 2.0, size.height / 3.0), Some(0))
            }
            Named::F10 if one > 0 && held.shift() => {
                self.open_server_menu(Point::new(size.width / 2.0, size.height / 3.0), Some(0));
            }
            _ => {}
        }
        Task::none()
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
            Message::Import => return self.import_sites(),
            // Also when the dialog was closed meanwhile: the invitation is used, and nobody could come in again.
            Message::Invited(Ok(mut server)) => {
                let id = self.servers.all.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                server.id = id;
                self.servers.all.push(*server);
                self.keep_servers();
                if matches!(self.dialog, Some(Dialog::Server(_))) {
                    self.close_dialog();
                }
                self.page = Page::Server(id);
                return self.connect_server(id);
            }
            Message::Invited(Err(why)) => {
                let why = match why {
                    Problem::Refused => words::INVITATION_USED().into(),
                    why => words::server_problem(&why),
                };
                match &mut self.dialog {
                    Some(Dialog::Server(draft)) => draft.refuse(why),
                    _ => self.notice = Some(why),
                }
            }
            Message::Connect(id) => {
                self.servers.quiet.remove(&id);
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
            Message::Kept(_, false) => self.notice = Some(words::NOT_KEPT().into()),
            Message::Forgotten(gone) => {
                if !gone {
                    self.notice = Some(words::NOT_FORGOTTEN().into());
                }
            }
            Message::Disconnect(id) => {
                self.servers.end_work(id);
                self.servers.close(id, Status::Closed);
                return self.servers.get(id).map_or_else(Task::none, |server| self.servers.hang_up(server));
            }
            Message::Menu(id, place, at) => {
                if let Some(live) = self.servers.live.get_mut(&id) {
                    live.chosen.menu(Id(place as u64));
                    self.open_server_menu(at, None);
                }
            }
            Message::Download(id) => return self.download_chosen(id),
            Message::Gathered(Ok(found)) => return self.add_files(found),
            Message::Gathered(Err(problem)) => self.notice = Some(words::server_problem(&problem)),
            Message::Added { failed, all, closed, more } => {
                self.notice = Some(words::files_added(failed, all, closed, more));
                self.look_again();
            }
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
            kind: Protocol::Sftp,
            start: String::new(),
            host: "nas.example".into(),
            port: 22,
            user: "me".into(),
            way: Way::Key { file: "~/.ssh/id".into() },
            remember: true,
            key: None,
            pair: None,
            only_files: false,
        };
        // As the first version wrote it.
        let old = r#"[{"id":1,"name":"Home","host":"nas.example","port":22,"user":"me","way":{"with":"key","file":"~/.ssh/id"},"remember":true,"key":null}]"#;
        std::fs::write(&file, old).unwrap();
        assert_eq!(Servers::load(Some(file.clone())).0.all, std::slice::from_ref(&one));
        prefs::write(&file, &vec![one.clone()]).unwrap();
        assert_eq!(Servers::load(Some(file)).0.all, [one]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
