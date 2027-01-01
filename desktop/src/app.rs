//! What the window knows and how it answers.
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::theme::Mode as SystemMode;
use iced::window::{self, Direction};
use iced::{Event, Point, Size, Subscription, Task, event};
use zdm_protocol::door::{Answer, Ask};
use zdm_protocol::{Download, Id, New, Settings, State, Visit};
use zdm_ui_kit::{Press, SEARCH, Tokens, Ui, dim, reveal, set_scale};

use crate::choose::{Chosen, How};
use crate::dialogs::{self, Dialog};
use crate::door::Reply;
use crate::engine::Engine;
use crate::icons::{self, Icons};
use crate::kinds::{Category, host, link, site};
use crate::many::{self, Many};
use crate::prefs::{Dock, Mode, Prefs};
use crate::queues::Draft;
use crate::servers::{self, Servers};
use crate::updates::{self, Updates};
use crate::{console, format, health, look, prefs, repeat, rules, sync, system, tray, uploads, view, words};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Everything, or only one kind of file.
    List(Option<Category>),
    One(Id),
    Servers,
    Server(u32),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Running,
    Waiting,
    NeedsYou,
    Finished,
}

impl Filter {
    pub const ALL: [Self; 5] = [Self::All, Self::Running, Self::Waiting, Self::NeedsYou, Self::Finished];

    pub fn fits(self, state: State) -> bool {
        match self {
            Self::All => state != State::Done,
            Self::Running => state == State::Running,
            Self::Waiting => matches!(state, State::Waiting | State::Scheduled | State::Paused),
            Self::NeedsYou => state == State::NeedsYou,
            Self::Finished => state == State::Done,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Pieces,
    Connections,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    /// From one of the windows.
    Heard(window::Id, Box<Message>),
    // The window itself
    Opened(window::Id),
    Resized(Size),
    /// How many pixels of the screen make one of ours.
    Scaled(f32),
    System(SystemMode),
    Drag,
    Edge(Direction),
    Minimise,
    Maximise,
    /// The window goes. ZDM stays beside the clock, if it can.
    Close,
    Quit,
    Closed,
    Show,
    ShowPage(Page),
    /// The window, with this download in the list.
    ShowDownload(Id),
    AddCopied,
    /// Put the icon beside the clock, and whether that worked.
    OpenTray,
    Tray(bool),
    Update(updates::Message),
    Icons(icons::Found),
    /// Somebody came back to the window: are the finished files still there?
    Focused,
    /// Somebody went to another window.
    Left,
    Missing(Vec<Id>),
    /// Through the private door.
    Asked(Ask, Reply),
    /// With the name it was to have.
    Taken(Reply, String, Result<Id, String>),
    Repeat(repeat::Message),
    /// Which of Ctrl, Shift and the others are held.
    Held(Modifiers),
    Key(Stroke),
    // Where to look
    Go(Page),
    Filter(Filter),
    Search(String),
    Find(String),
    Dock(Dock),
    Tab(Tab),
    // Rows
    Press(Id, Press),
    Check(Id),
    CheckAll,
    Menu(Id, Point),
    MenuHere,
    CloseMenu,
    // Orders
    Pause(Vec<Id>),
    Resume(Vec<Id>),
    PauseAll,
    ResumeAll,
    ShowFolder(Id),
    OpenPage(String),
    Copy(String),
    Pasted(Option<String>),
    OpenWhenDone(Id, bool),
    // Dialogs
    AskAdd,
    AskMany,
    Set(look::Change),
    ManyAdded {
        failed: usize,
        all: usize,
    },
    AskRemove(Vec<Id>),
    AskNewLink(Id),
    /// None for a new one.
    AskQueue(Option<u32>),
    AskRule(Option<usize>),
    Servers(servers::Message),
    Uploads(uploads::Message),
    Console(console::Message),
    Health(health::Message),
    Sync(sync::Message),
    StartQueue(u32),
    PutIn(Vec<Id>, Option<u32>),
    /// With the number of the dialog it belongs to.
    Dialog(u64, dialogs::Message),
    CloseDialog,
    CloseNotice,
    // Looks
    Mode(Mode),
    Theme(&'static str),
}

/// A key that was pressed.
#[derive(Debug, Clone)]
pub struct Stroke {
    pub key: Key,
    /// The Latin letter in this place of the keyboard, for shortcuts on any layout.
    letter: Option<char>,
    pub held: Modifiers,
    /// A field or button has already used it.
    taken: bool,
}

/// An open menu.
pub struct Menu {
    /// At the pointer, or at the "More" button.
    pub at: Option<Point>,
    /// The entry the arrow keys stand on.
    pub marked: Option<usize>,
    /// What it was opened for. When that changes the entries would move under the pointer, so it closes.
    about: Vec<(Id, State)>,
}

/// The name of the list, to scroll in it.
pub const LIST: &str = "list";
/// How long closing may wait for the engine.
const PATIENCE: Duration = Duration::from_secs(5);

/// Speeds of the last two minutes, two a second.
#[derive(Default)]
pub struct History {
    pub all: VecDeque<f32>,
    pub each: HashMap<Id, VecDeque<f32>>,
}

const REMEMBERED: usize = 240;

impl History {
    pub fn note(&mut self, list: &[Download]) {
        let push = |line: &mut VecDeque<f32>, speed: u64| {
            line.push_back(speed as f32);
            if line.len() > REMEMBERED {
                line.pop_front();
            }
        };
        push(&mut self.all, format::total(list.iter().map(|d| d.speed)));
        for d in list.iter().filter(|d| d.state == State::Running) {
            push(self.each.entry(d.id).or_default(), d.speed);
        }
        self.each.retain(|id, _| list.iter().any(|d| d.id == *id && d.state != State::Done));
    }
}

pub struct App {
    pub ui: Ui,
    pub engine: Engine,
    /// Why there is no engine.
    pub broken: Option<String>,
    pub settings: Settings,
    pub prefs: Prefs,
    /// `None` keeps nothing, for tests.
    prefs_file: Option<PathBuf>,
    dark: bool,
    pub list: Vec<Download>,
    pub history: History,
    pub page: Page,
    pub filter: Filter,
    /// The words in the top bar, and those above the list.
    pub search: String,
    pub find: String,
    pub chosen: Chosen,
    pub tab: Tab,
    pub menu: Option<Menu>,
    pub dialog: Option<Dialog>,
    /// Counts the dialogs, so that a late answer never lands in another one.
    pub dialog_number: u64,
    /// The question about a link that is on its way. Dropping it ends it.
    pub question: Option<iced::task::Handle>,
    pub notice: Option<String>,
    pub settings_part: look::Part,
    /// The speed limit as it is written.
    pub limit: String,
    pub updates: Updates,
    pub servers: Servers,
    /// Files are held over the window.
    pub files_over: bool,
    /// Let go over the window, until the system has told of all of them.
    pub dropped: Vec<PathBuf>,
    pub icons: Icons,
    /// Finished files that are no longer where they were.
    pub missing: HashSet<Id>,
    pub size: Size,
    window: Option<window::Id>,
    /// Files that are here already, and the small window that asks about them.
    pub repeats: repeat::Question,
    /// The large window is the one somebody works in.
    pub in_front: bool,
    /// What would have been said beside the clock.
    #[cfg(test)]
    pub told: Vec<crate::notices::Notice>,
    held: Modifiers,
    closing: bool,
    /// There is an icon beside the clock to come back from.
    tray: bool,
    /// A fixed moment for pictures.
    pub fixed_now: Option<i64>,
}

fn window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(dim::WINDOW.0, dim::WINDOW.1),
        min_size: Some(Size::new(dim::LEAST_WINDOW.0, dim::LEAST_WINDOW.1)),
        decorations: false,
        exit_on_close_request: false,
        icon: tray::window_icon(),
        ..window::Settings::default()
    }
}

fn ui_of(prefs: &Prefs, dark: bool) -> Ui {
    Ui { t: Tokens::from(prefs.theme(dark)) }
}

impl App {
    pub fn new(engine: Result<Engine, String>, prefs_file: Option<PathBuf>) -> Self {
        let (engine, broken) = match engine {
            Ok(engine) => (engine, None),
            Err(why) => (Engine::Off, Some(why)),
        };
        let mut settings = engine.settings();
        if settings.folder.is_empty()
            && let Some(folder) = prefs::downloads()
        {
            settings.folder = folder.display().to_string();
            engine.set_settings(settings.clone());
        }
        let prefs = prefs_file.as_deref().map(Prefs::load).unwrap_or_default();
        let (servers, lost) = Servers::load(prefs_file.as_ref().map(|f| f.with_file_name("servers.json")));
        let mut app = Self {
            ui: ui_of(&prefs, true),
            list: engine.list(),
            engine,
            broken,
            settings,
            prefs,
            prefs_file,
            dark: true,
            history: History::default(),
            page: Page::List(None),
            filter: Filter::All,
            search: String::new(),
            find: String::new(),
            chosen: Chosen::default(),
            tab: Tab::General,
            menu: None,
            dialog: None,
            dialog_number: 0,
            question: None,
            notice: lost.then(|| words::SERVERS_LOST().into()),
            settings_part: look::Part::default(),
            limit: String::new(),
            updates: Updates::new(),
            servers,
            files_over: false,
            dropped: Vec::new(),
            icons: Icons::default(),
            missing: HashSet::new(),
            size: Size::new(dim::WINDOW.0, dim::WINDOW.1),
            window: None,
            repeats: repeat::Question::default(),
            in_front: false,
            #[cfg(test)]
            told: Vec::new(),
            held: Modifiers::empty(),
            closing: false,
            tray: false,
            fixed_now: None,
        };
        app.chosen.step(true, How::Only, &app.shown_ids());
        app.limit = look::limit_words(app.settings.down_limit);
        app
    }

    pub fn now(&self) -> i64 {
        self.fixed_now.unwrap_or_else(|| chrono::Local::now().timestamp())
    }

    pub fn get(&self, id: Id) -> Option<&Download> {
        self.list.iter().find(|d| d.id == id)
    }

    /// What a click on a row means with the keys that are held.
    pub fn how(&self) -> How {
        if self.held.shift() {
            How::Range
        } else if self.held.command() {
            How::Toggle
        } else {
            How::Only
        }
    }

    /// Fits the words of both searches.
    fn fits_words(&self, d: &Download) -> bool {
        if self.search.is_empty() && self.find.is_empty() {
            return true;
        }
        let text = format!("{} {}", d.name, d.url).to_lowercase();
        let words = self.search.split_whitespace().chain(self.find.split_whitespace());
        words.map(str::to_lowercase).all(|w| text.contains(&w))
    }

    /// Whether a download belongs to this choice. Somebody who looks for words in "All" means finished ones too.
    fn fits(&self, d: &Download, filter: Filter) -> bool {
        let looking = !(self.search.trim().is_empty() && self.find.trim().is_empty());
        self.fits_words(d) && (filter.fits(d.state) || (looking && filter == Filter::All))
    }

    pub fn count(&self, filter: Filter) -> usize {
        self.list.iter().filter(|d| self.fits(d, filter)).count()
    }

    /// The rows of the list, in their order.
    pub fn shown(&self) -> Vec<&Download> {
        let fits = |d: &&Download| match self.page {
            Page::List(Some(category)) => Category::of(&d.name) == category && self.fits_words(d),
            Page::List(None) => self.fits(d, self.filter),
            _ => false,
        };
        let mut shown: Vec<&Download> = self.list.iter().filter(fits).collect();
        if self.shows_queues() {
            // Those of a queue stand together, below the ones that run at any hour.
            let place =
                |d: &&Download| d.queue.and_then(|id| self.settings.queues.iter().position(|q| q.id == id));
            shown.sort_by_key(place);
        }
        shown
    }

    /// The list is empty only because everything has finished.
    pub fn all_here(&self) -> bool {
        let looking = !(self.search.trim().is_empty() && self.find.trim().is_empty());
        matches!(self.page, Page::List(None))
            && self.filter == Filter::All
            && !looking
            && self.shown().is_empty()
    }

    fn shown_ids(&self) -> Vec<Id> {
        self.shown().iter().map(|d| d.id).collect()
    }

    pub fn chosen_downloads(&self) -> Vec<&Download> {
        self.list.iter().filter(|d| self.chosen.has(d.id)).collect()
    }

    /// What a button does for these: pause when something runs, otherwise go on.
    pub fn runs(d: &Download) -> bool {
        matches!(d.state, State::Running | State::Waiting)
    }

    pub fn refresh(&mut self) {
        let before = std::mem::replace(&mut self.list, self.engine.list());
        self.settings = self.engine.settings();
        let mut open = Vec::new();
        for d in self.list.iter().filter(|d| d.state == State::Done) {
            let was_done = before.iter().any(|b| b.id == d.id && b.state == State::Done);
            if !was_done && self.prefs.open_folder.contains(&d.id.0) {
                open.push(d.id);
            }
        }
        for id in &open {
            self.show_folder(*id);
        }
        // Forget wishes for downloads that are done or gone.
        if self.broken.is_none() && !self.prefs.open_folder.is_empty() {
            let waits = |id: &u64| self.list.iter().any(|d| d.id.0 == *id && d.state != State::Done);
            let wishes = self.prefs.open_folder.iter().copied().filter(waits).collect();
            if wishes != self.prefs.open_folder {
                self.prefs.open_folder = wishes;
                self.save_prefs();
            }
        }
        if let Page::One(id) = self.page
            && self.get(id).is_none()
        {
            self.page = Page::List(None);
        }
        self.keep_shown();
        if self.menu.as_ref().is_some_and(|menu| menu.about != self.about()) {
            self.menu = None;
        }
    }

    /// The chosen downloads and how they are, which decides what a menu offers.
    fn about(&self) -> Vec<(Id, State)> {
        self.chosen_downloads().iter().map(|d| (d.id, d.state)).collect()
    }

    /// The menu of what is chosen on the page of a server.
    pub fn open_server_menu(&mut self, at: Point, marked: Option<usize>) {
        self.menu = Some(Menu { at: Some(at), marked, about: self.about() });
    }

    fn open_menu(&mut self, at: Option<Point>, marked: Option<usize>) {
        let about = self.about();
        self.menu = (!about.is_empty()).then_some(Menu { at, marked, about });
    }

    fn keep_shown(&mut self) {
        if matches!(self.page, Page::List(_)) {
            let shown = self.shown_ids();
            self.chosen.keep(&shown);
        }
    }

    /// Bring the one chosen row into view.
    fn reveal(&self) -> Task<Message> {
        let place = self.shown().iter().position(|d| Some(d.id) == self.chosen.stands());
        // The line above a queue is as high as a row.
        let above = |row: usize| {
            let queue = self.shown()[row].queue.filter(|_| self.shows_queues());
            let queue = queue.and_then(|id| self.settings.queues.iter().position(|q| q.id == id));
            row + queue.map_or(0, |place| place + 1)
        };
        place.map_or_else(Task::none, |row| reveal(LIST, above(row)))
    }

    fn show_folder(&mut self, id: Id) {
        if self.get(id).is_some_and(|d| !system::show(&d.path)) {
            self.notice = Some(words::NO_FOLDER().into());
        }
    }

    pub fn save_prefs(&mut self) {
        if self.prefs_file.as_deref().is_some_and(|file| self.prefs.save(file).is_err()) {
            self.notice = Some(words::NOT_SAVED().into());
        }
        self.ui = ui_of(&self.prefs, self.dark);
    }

    /// Opens the window, or brings the open one to the front.
    pub fn show(&mut self) -> Task<Message> {
        if self.closing {
            return Task::none();
        }
        if let Some(id) = self.window {
            return Task::batch([window::minimize(id, false), window::gain_focus(id)]);
        }
        let (id, open) = window::open(window_settings());
        self.window = Some(id);
        open.discard()
    }

    /// There is a window, not only the icon beside the clock.
    pub fn is_seen(&self) -> bool {
        self.window.is_some()
    }

    #[cfg(test)]
    pub fn has_window(&self) -> bool {
        self.window.is_some()
    }

    #[cfg(test)]
    pub fn window(&self) -> Option<window::Id> {
        self.window
    }

    /// A question from a second start, an installer or the browser.
    fn asked(&mut self, what: Ask, reply: &Reply) -> Task<Message> {
        if self.closing {
            reply.say(Answer::no("closing", words::IS_CLOSING()));
            return Task::none();
        }
        match what {
            // The door answers this itself.
            Ask::Prove => Task::none(),
            Ask::List => {
                reply.say(Answer::Downloads { downloads: self.engine.list() });
                Task::none()
            }
            Ask::Pause { download } | Ask::Resume { download } => {
                let id = download.map(Id);
                if id.is_some_and(|id| !self.engine.list().iter().any(|d| d.id == id)) {
                    reply.say(Answer::no("unknown-download", words::NO_SUCH_DOWNLOAD()));
                    return Task::none();
                }
                match (matches!(what, Ask::Pause { .. }), id) {
                    (true, Some(id)) => self.engine.pause(id),
                    (true, None) => self.engine.pause_all(),
                    (false, Some(id)) => self.engine.resume(id),
                    (false, None) => self.engine.resume_all(),
                }
                reply.say(Answer::Ok);
                self.look_again();
                Task::none()
            }
            Ask::Quit => {
                reply.say(Answer::Ok);
                self.update(Message::Quit)
            }
            Ask::Open { download } => {
                reply.say(Answer::Ok);
                if let Some(id) = download.map(Id).filter(|id| self.get(*id).is_some()) {
                    self.page = Page::One(id);
                }
                self.show()
            }
            Ask::Hello { browser } => {
                reply.say(Answer::App { app: env!("CARGO_PKG_VERSION").into() });
                if self.prefs.browsers.len() < 16
                    && self.prefs.browsers.insert(browser.chars().take(20).collect())
                {
                    self.save_prefs();
                }
                Task::none()
            }
            Ask::Add { url, name, referrer, cookies, user_agent, folder, queue } => {
                // A page must not reach for files on somebody's own servers.
                if link(&url).is_none() {
                    reply.say(Answer::no("refused", words::ONLY_WEB()));
                    return Task::none();
                }
                let visit = Visit { referrer, user_agent, cookies: cookies.map(|c| c.0) };
                let mut new = self.as_the_browser_says(url, name, visit);
                if let Some(folder) = folder {
                    new.folder = folder;
                }
                if let Some(name) = queue {
                    let same = |q: &&zdm_protocol::Queue| q.name.to_lowercase() == name.to_lowercase();
                    let Some(queue) = self.settings.queues.iter().find(same) else {
                        reply.say(Answer::no("no-queue", words::no_queue(&name)));
                        return Task::none();
                    };
                    new.queue = Some(queue.id);
                }
                self.take_in(new, reply)
            }
            Ask::Choose { url } => {
                if link(&url).is_none() {
                    reply.say(Answer::no("refused", words::ONLY_WEB()));
                    return Task::none();
                }
                // What somebody is writing stays.
                if self.dialog.is_some() || self.broken.is_some() {
                    reply.say(Answer::no("busy", words::ANOTHER_DIALOG()));
                    return self.show();
                }
                reply.say(Answer::Ok);
                Task::batch([self.show(), self.open_add(url)])
            }
            Ask::AddMany { links, page } => {
                let new: Vec<New> = links
                    .into_iter()
                    .filter(|l| link(&l.url).is_some())
                    .map(|l| {
                        self.as_the_browser_says(
                            l.url,
                            l.name,
                            Visit { referrer: page.as_deref().and_then(site), ..Visit::default() },
                        )
                    })
                    .collect();
                // The browser doesn't wait for a thousand files to be made.
                reply.say(Answer::Count { count: new.len() });
                self.bring(new)
            }
        }
    }

    pub fn as_the_browser_says(&self, url: String, name: Option<String>, visit: Visit) -> New {
        // With a name the engine doesn't ask the site first, and the browser gets its answer in time.
        let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| host(&url));
        let folder = dialogs::inside(&self.settings.folder, self.prefs.sort.then(|| Category::of(&name)));
        let mut new = New {
            url,
            name,
            folder,
            connections: self.settings.connections,
            start_at: None,
            queue: None,
            sha256: None,
            visit,
        };
        rules::follow(&self.settings, &mut new);
        new
    }

    fn tell_tray(&self) {
        if self.tray {
            let running = self.count(Filter::Running);
            tray::say(match running {
                0 => words::FULL_NAME().into(),
                _ => words::tray(
                    running,
                    &format::speed_line(format::total(self.list.iter().map(|d| d.speed))),
                ),
            });
        }
    }

    /// Gone from the screen at once. The engine gets a moment to write down where it was.
    pub fn leave(&mut self) -> (Task<Message>, impl Future<Output = ()> + Send + 'static) {
        self.closing = true;
        let hide = self.on_window(|id| window::set_mode(id, window::Mode::Hidden));
        let question = self.repeats.window.take().map_or_else(Task::none, window::close);
        let engine = self.engine.clone();
        let uploads = self.stop_uploads();
        let end = async {
            uploads.await;
            engine.close().await;
        };
        (Task::batch([hide, question]), async { tokio::time::timeout(PATIENCE, end).await.unwrap_or(()) })
    }

    fn on_window(&self, act: impl FnOnce(window::Id) -> Task<Message>) -> Task<Message> {
        self.window.map_or_else(Task::none, act)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let beside_the_menu = matches!(
            message,
            Message::Tick
                | Message::Heard(..)
                | Message::Repeat(_)
                | Message::Taken(..)
                | Message::Left
                | Message::Opened(_)
                | Message::Resized(_)
                | Message::Scaled(_)
                | Message::System(_)
                | Message::Held(_)
                | Message::Key(_)
                | Message::Icons(_)
                | Message::Focused
                | Message::Missing(_)
                | Message::Dialog(..)
        );
        if !beside_the_menu {
            self.menu = None;
        }
        match message {
            Message::Tick => {
                self.refresh();
                if self.list.iter().any(Self::runs) {
                    self.history.note(&self.list);
                }
                self.tell_tray();
                return Task::batch([self.connect_waiting(), self.icons.look(&self.list)]);
            }
            Message::Icons(found) => self.icons.found(found),
            // One that has just closed may still have something to say.
            Message::Heard(id, what) if self.window == Some(id) => return self.update(*what),
            Message::Heard(id, what) if self.repeats.window == Some(id) => match *what {
                Message::Close => return self.update_repeat(repeat::Message::Close),
                Message::Scaled(_) if self.window.is_none() => return self.update(*what),
                Message::Key(stroke) => {
                    let named = if let Key::Named(named) = stroke.key { Some(named) } else { None };
                    return self.key_in_question(named, stroke.held.shift());
                }
                _ => {}
            },
            Message::Heard(..) => {}
            Message::Repeat(message) => return self.update_repeat(message),
            Message::Left => {
                self.in_front = false;
                // Keys that are let go in another window are never heard here.
                self.held = Modifiers::empty();
            }
            Message::Focused => {
                self.in_front = true;
                let done = self.list.iter().rev().filter(|d| d.state == State::Done);
                let done: Vec<_> = done.take(icons::MOST).map(|d| (d.id, d.path.clone())).collect();
                // A drive may be slow or asleep.
                let look = async {
                    tokio::task::spawn_blocking(move || system::missing(done)).await.unwrap_or_default()
                };
                return Task::perform(look, Message::Missing);
            }
            Message::Missing(ids) => self.missing = ids.into_iter().collect(),
            Message::Opened(id) => {
                self.window = Some(id);
                return window::scale_factor(id).map(Message::Scaled);
            }
            Message::Resized(size) => self.size = size,
            Message::Scaled(scale) => set_scale(scale),
            Message::System(mode) => {
                self.dark = mode != SystemMode::Light;
                self.ui = ui_of(&self.prefs, self.dark);
            }
            Message::Drag => return self.on_window(window::drag),
            Message::Edge(to) => return self.on_window(|id| window::drag_resize(id, to)),
            Message::Minimise => return self.on_window(|id| window::minimize(id, true)),
            Message::Maximise => return self.on_window(window::toggle_maximize),
            Message::Close if self.tray && !self.closing => {
                self.dialog = None;
                self.in_front = false;
                return self.window.take().map_or_else(Task::none, window::close);
            }
            Message::OpenTray => return tray::open(),
            Message::Tray(there) => {
                self.tray = there;
                self.tell_tray();
                // With neither an icon nor a window nobody would know that it runs.
                if !there && !self.is_seen() {
                    return self.show();
                }
            }
            Message::Update(message) => return updates::update(self, message),
            Message::Asked(what, reply) => return self.asked(what, &reply),
            Message::Taken(reply, name, taken) => {
                self.refresh();
                match taken {
                    Ok(id) => {
                        reply.say(Answer::Added { download: id.0 });
                        return self.soon(vec![(id, name)]);
                    }
                    Err(why) => reply.say(Answer::no("refused", why)),
                }
            }
            Message::Show => return self.show(),
            Message::ShowPage(page) => {
                self.page = page;
                return self.show();
            }
            Message::ShowDownload(id) => {
                self.point_to(id);
                return self.show();
            }
            Message::AddCopied => return self.show().chain(iced::clipboard::read().map(Message::Pasted)),
            Message::Close | Message::Quit if self.closing => {}
            Message::Close | Message::Quit => {
                let (hide, close) = self.leave();
                return hide.chain(Task::perform(close, |()| Message::Closed));
            }
            Message::Closed => return iced::exit(),
            Message::Held(held) => self.held = held,
            Message::Key(stroke) => return self.key(&stroke),
            Message::Go(page) => {
                if self.page != page {
                    self.find.clear();
                    self.search.clear();
                }
                self.page = page;
                self.keep_shown();
            }
            Message::Filter(filter) => {
                self.filter = filter;
                self.keep_shown();
            }
            Message::Search(words) => {
                if self.search.is_empty() {
                    // A new search looks everywhere. A click on a tab narrows it afterwards.
                    self.filter = Filter::All;
                }
                self.search = words;
                self.page = Page::List(None);
                self.keep_shown();
            }
            Message::Find(words) => {
                self.find = words;
                self.keep_shown();
            }
            Message::Dock(dock) => {
                self.prefs.dock = dock;
                self.save_prefs();
            }
            Message::Tab(tab) => self.tab = tab,
            Message::Press(id, press) => {
                let how = self.how();
                self.chosen.press(id, how, &self.shown_ids());
                if press == Press::Twice && how == How::Only {
                    self.page = Page::One(id);
                }
            }
            Message::Check(id) => self.chosen.toggle(id),
            Message::CheckAll => {
                let shown = self.shown_ids();
                if shown.iter().all(|id| self.chosen.has(*id)) {
                    self.chosen.clear();
                } else {
                    self.chosen.all(&shown);
                }
            }
            Message::Menu(id, at) => {
                self.chosen.menu(id);
                self.open_menu(Some(at), None);
            }
            Message::MenuHere => self.open_menu(None, None),
            Message::CloseMenu => {}
            Message::Pause(ids) => {
                ids.into_iter().for_each(|id| self.engine.pause(id));
                self.refresh();
            }
            Message::Resume(ids) => {
                ids.into_iter().for_each(|id| self.engine.resume(id));
                self.refresh();
            }
            Message::PauseAll => {
                self.engine.pause_all();
                self.refresh();
            }
            Message::ResumeAll => {
                self.engine.resume_all();
                self.refresh();
            }
            Message::ShowFolder(id) => self.show_folder(id),
            Message::OpenPage(url) => {
                if !system::open_page(&url) {
                    self.notice = Some(words::NO_PAGE().into());
                }
            }
            Message::Copy(words) if words.is_empty() => {}
            Message::Copy(words) => return iced::clipboard::write(words),
            Message::Pasted(words) => {
                let words = words.unwrap_or_default();
                // One link has a window of its own; several, or a series of numbers, belong in the other.
                if self.dialog.is_none() && many::links(&words).is_none_or(|links| links.len() > 1) {
                    return self.open_many(&words);
                }
                if self.dialog.is_none() && link(&words).is_some() {
                    return self.open_add(words.trim().to_string());
                }
            }
            Message::OpenWhenDone(id, on) => {
                if on {
                    self.prefs.open_folder.insert(id.0);
                } else {
                    self.prefs.open_folder.remove(&id.0);
                }
                self.save_prefs();
            }
            Message::Set(change) => return look::update(self, change),
            Message::AskAdd => return self.open_add(String::new()),
            Message::AskMany => return self.open_many(""),
            Message::ManyAdded { failed, all } => {
                if failed > 0 {
                    self.notice = Some(words::not_added(failed, all));
                }
                self.look_again();
            }
            Message::AskRemove(ids) => {
                if !ids.is_empty() {
                    let dialog = Dialog::remove(ids, &self.list);
                    self.open_dialog(dialog);
                }
            }
            Message::AskNewLink(id) => {
                self.open_dialog(Dialog::new_link(id));
                return iced::widget::operation::focus(dialogs::FIRST);
            }
            Message::AskQueue(id) => {
                let draft = Draft::of(self.settings.queues.iter().find(|q| Some(q.id) == id));
                self.open_dialog(Dialog::Queue(draft));
                return iced::widget::operation::focus(dialogs::FIRST);
            }
            Message::AskRule(place) => {
                self.open_dialog(Dialog::Rule(rules::Draft::of(&self.settings.rules, place)));
                return iced::widget::operation::focus(dialogs::FIRST);
            }
            Message::Servers(message) => return self.update_servers(message),
            Message::Uploads(message) => return self.update_uploads(message),
            Message::Console(message) => return self.update_console(message),
            Message::Health(message) => return self.update_health(message),
            Message::Sync(message) => return self.update_sync(message),
            Message::StartQueue(id) => {
                self.engine.start_queue(id);
                self.look_again();
            }
            Message::PutIn(ids, queue) => {
                ids.iter().for_each(|id| self.engine.put_in(*id, queue));
                self.look_again();
            }
            Message::Dialog(number, message) => return self.answer(number, message),
            Message::CloseDialog => self.close_dialog(),
            Message::CloseNotice => self.notice = None,
            Message::Mode(mode) => {
                self.prefs.mode = mode;
                self.save_prefs();
            }
            Message::Theme(key) => {
                // Choosing a theme shows it, also when the other half of the day is on.
                if let Some(theme) = zdm_ui_kit::Theme::find(key) {
                    let (place, mode) = if theme.light {
                        (&mut self.prefs.day, Mode::Light)
                    } else {
                        (&mut self.prefs.night, Mode::Dark)
                    };
                    *place = key.into();
                    if self.prefs.theme(self.dark).light != theme.light {
                        self.prefs.mode = mode;
                    }
                }
                self.save_prefs();
            }
        }
        Task::none()
    }

    pub fn open_dialog(&mut self, dialog: Dialog) {
        self.close_dialog();
        self.dialog_number += 1;
        self.dialog = Some(dialog);
    }

    pub fn close_dialog(&mut self) {
        self.dialog = None;
        // Nobody waits for the answer of the site any more.
        self.question = None;
    }

    fn open_many(&mut self, text: &str) -> Task<Message> {
        if self.broken.is_some() {
            return Task::none();
        }
        self.open_dialog(Dialog::Many(Box::new(Many::new(text))));
        let ask = self.ask_many(self.dialog_number);
        Task::batch([ask, iced::widget::operation::focus(zdm_ui_kit::EDITOR)])
    }

    pub fn open_add(&mut self, link: String) -> Task<Message> {
        if self.broken.is_some() {
            return Task::none();
        }
        self.open_dialog(Dialog::add(&self.settings, self.prefs.sort));
        let ask = if link.is_empty() {
            Task::none()
        } else {
            self.answer(self.dialog_number, dialogs::Message::Link(link))
        };
        Task::batch([ask, iced::widget::operation::focus(dialogs::FIRST)])
    }

    /// What a dialog has done is in the list at once.
    pub fn finish_dialog(&mut self, added: Option<Id>) {
        self.close_dialog();
        self.refresh();
        if let Some(id) = added {
            self.point_to(id);
        }
    }

    /// The list with this one chosen.
    fn point_to(&mut self, id: Id) {
        let done = self.get(id).is_some_and(|d| d.state == State::Done);
        self.page = Page::List(None);
        self.filter = if done { Filter::Finished } else { Filter::All };
        self.search.clear();
        self.find.clear();
        self.chosen.only(id);
    }

    /// The list may have changed behind the back of the window.
    pub fn look_again(&mut self) {
        self.refresh();
    }

    fn key(&mut self, stroke: &Stroke) -> Task<Message> {
        let Stroke { key, letter, held, taken } = stroke;
        let named = if let Key::Named(named) = key { Some(*named) } else { None };
        if named == Some(Named::Escape) {
            // One thing at a time, the topmost first.
            if self.menu.take().is_some() {
            } else if self.dialog.is_some() {
                self.close_dialog();
            } else if !taken {
                match self.page {
                    Page::List(_) => self.chosen.clear(),
                    _ => return self.update(Message::Go(Page::List(None))),
                }
            }
            return Task::none();
        }
        if *taken {
            return Task::none();
        }
        if self.menu.is_some() {
            return self.key_in_menu(named, *held);
        }
        if named == Some(Named::Tab) {
            return if held.shift() {
                iced::widget::operation::focus_previous()
            } else {
                iced::widget::operation::focus_next()
            };
        }
        if self.dialog.is_some() {
            return Task::none();
        }
        if held.command() && !held.alt() {
            match letter {
                Some('v') => return iced::clipboard::read().map(Message::Pasted),
                Some('n') => return self.open_add(String::new()),
                Some('f') => return iced::widget::operation::focus(SEARCH),
                Some('a') => match self.page {
                    Page::Server(id) => self.choose_all_files(id),
                    _ => self.chosen.all(&self.shown_ids()),
                },
                _ => {}
            }
            return Task::none();
        }
        if let (Page::Server(id), Some(named)) = (self.page, named) {
            return self.key_on_server(id, named, *held);
        }
        if !matches!(self.page, Page::List(_)) {
            return Task::none();
        }
        let chosen: Vec<Id> = self.chosen.ids().collect();
        match named {
            Some(Named::ArrowDown | Named::ArrowUp) => {
                let how = if held.shift() { How::Range } else { How::Only };
                self.chosen.step(named == Some(Named::ArrowDown), how, &self.shown_ids());
                return self.reveal();
            }
            Some(Named::Enter) if chosen.len() == 1 => self.page = Page::One(chosen[0]),
            Some(Named::Delete) => return self.update(Message::AskRemove(chosen)),
            Some(Named::ContextMenu) => self.open_menu(None, Some(0)),
            Some(Named::F10) if held.shift() => self.open_menu(None, Some(0)),
            _ => {}
        }
        Task::none()
    }

    fn key_in_menu(&mut self, named: Option<Named>, held: Modifiers) -> Task<Message> {
        let mut entries = view::entries(self);
        let count = entries.len();
        let Some(menu) = self.menu.as_mut().filter(|_| count > 0) else { return Task::none() };
        let down = match named {
            Some(Named::ArrowDown) => true,
            Some(Named::ArrowUp) => false,
            Some(Named::Tab) => !held.shift(),
            Some(Named::Enter) => {
                if let Some(at) = menu.marked.filter(|at| *at < count) {
                    let press = entries.swap_remove(at).press;
                    return self.update(press);
                }
                return Task::none();
            }
            _ => return Task::none(),
        };
        menu.marked = Some(match (menu.marked, down) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        });
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        // Nothing asks the engine while nothing can change by itself.
        let beat = if self.list.iter().any(Self::runs) || !self.servers.sending.is_empty() {
            Some(Duration::from_millis(500))
        } else if self.list.iter().any(|d| d.state == State::Scheduled) {
            Some(Duration::from_secs(5))
        } else {
            None
        };
        let beat =
            beat.map_or_else(Subscription::none, |every| iced::time::every(every).map(|_| Message::Tick));
        Subscription::batch([
            beat,
            event::listen_with(heard),
            iced::system::theme_changes().map(Message::System),
        ])
    }
}

/// What the window hears besides its own buttons and fields.
pub fn heard(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    means(event, status, id).map(|what| Message::Heard(id, Box::new(what)))
}

fn means(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    match event {
        Event::Window(window::Event::Opened { .. }) => Some(Message::Opened(id)),
        Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
        Event::Window(window::Event::Rescaled(scale)) => Some(Message::Scaled(scale)),
        Event::Window(window::Event::FileHovered(_)) => Some(Message::Uploads(uploads::Message::Over(true))),
        Event::Window(window::Event::FilesHoveredLeft) => {
            Some(Message::Uploads(uploads::Message::Over(false)))
        }
        Event::Window(window::Event::FileDropped(file)) => {
            Some(Message::Uploads(uploads::Message::Dropped(file)))
        }
        Event::Window(window::Event::CloseRequested) => Some(Message::Close),
        Event::Window(window::Event::Focused) => Some(Message::Focused),
        Event::Window(window::Event::Unfocused) => Some(Message::Left),
        Event::Keyboard(keyboard::Event::ModifiersChanged(held)) => Some(Message::Held(held)),
        Event::Keyboard(keyboard::Event::KeyPressed { key, physical_key, modifiers, .. }) => {
            let ours = matches!(
                key,
                Key::Named(
                    Named::Tab
                        | Named::Escape
                        | Named::Enter
                        | Named::Space
                        | Named::Delete
                        | Named::ArrowUp
                        | Named::ArrowDown
                        | Named::ArrowLeft
                        | Named::ArrowRight
                        | Named::ContextMenu
                        | Named::Backspace
                        | Named::F2
                        | Named::F10
                )
            );
            (ours || modifiers.command()).then(|| {
                // Also with Caps Lock or an Arabic layout.
                let letter = key.to_latin(physical_key).map(|c| c.to_ascii_lowercase());
                let taken = status == event::Status::Captured;
                Message::Key(Stroke { key, letter, held: modifiers, taken })
            })
        }
        _ => None,
    }
}
