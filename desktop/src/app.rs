//! What the window knows and how it answers.
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

use iced::keyboard::{Key, Modifiers, key::Named};
use iced::theme::Mode as SystemMode;
use iced::window::{self, Direction};
use iced::{Point, Size, Subscription, Task};
use zdm_protocol::{Download, Id, State};
use zdm_ui_kit::{Press, SEARCH, Tokens, Ui, dim};

use crate::choose::Chosen;
use crate::dialogs::{self, Dialog};
use crate::engine::Engine;
use crate::kinds::{Category, is_link};
use crate::prefs::{Dock, Mode, Prefs};
use crate::system;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Everything, or only one kind of file.
    List(Option<Category>),
    One(Id),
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
    // The window itself
    Opened(window::Id),
    Resized(Size),
    System(SystemMode),
    Drag,
    Edge(Direction),
    Minimise,
    Maximise,
    Close,
    Closed,
    Key(Key, Modifiers),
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
    AskRemove(Vec<Id>),
    AskNewLink(Id),
    Dialog(dialogs::Message),
    CloseDialog,
    CloseNotice,
    // Looks
    Mode(Mode),
    Theme(&'static str),
}

/// Speeds of the last two minutes, two a second.
#[derive(Default)]
pub struct History {
    pub all: VecDeque<f32>,
    pub each: HashMap<Id, VecDeque<f32>>,
}

const REMEMBERED: usize = 240;

impl History {
    fn note(&mut self, list: &[Download]) {
        let push = |line: &mut VecDeque<f32>, speed: u64| {
            line.push_back(speed as f32);
            if line.len() > REMEMBERED {
                line.pop_front();
            }
        };
        push(&mut self.all, list.iter().map(|d| d.speed).sum());
        for d in list.iter().filter(|d| d.state == State::Running) {
            push(self.each.entry(d.id).or_default(), d.speed);
        }
        self.each.retain(|id, _| list.iter().any(|d| d.id == *id && d.state != State::Done));
    }
}

pub struct App {
    pub ui: Ui,
    pub engine: Engine,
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
    /// An open menu, at the pointer or at the "More" button.
    pub menu: Option<Option<Point>>,
    pub dialog: Option<Dialog>,
    /// The question about a link that is on its way. Dropping it ends it.
    pub question: Option<iced::task::Handle>,
    pub notice: Option<String>,
    pub size: Size,
    window: Option<window::Id>,
    /// A fixed moment for pictures.
    pub fixed_now: Option<i64>,
}

fn ui_of(prefs: &Prefs, dark: bool) -> Ui {
    Ui { t: Tokens::from(prefs.theme(dark)) }
}

impl App {
    pub fn new(engine: Engine, prefs_file: Option<PathBuf>) -> Self {
        let prefs = prefs_file.as_deref().map(Prefs::load).unwrap_or_default();
        let mut app = Self {
            ui: ui_of(&prefs, true),
            list: engine.list(),
            engine,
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
            question: None,
            notice: None,
            size: Size::new(dim::WINDOW.0, dim::WINDOW.1),
            window: None,
            fixed_now: None,
        };
        app.chosen.step(true, &app.shown_ids());
        app
    }

    pub fn now(&self) -> i64 {
        self.fixed_now.unwrap_or_else(|| chrono::Local::now().timestamp())
    }

    pub fn get(&self, id: Id) -> Option<&Download> {
        self.list.iter().find(|d| d.id == id)
    }

    /// The rows of the list, in their order.
    pub fn shown(&self) -> Vec<&Download> {
        let Page::List(category) = self.page else { return Vec::new() };
        let words: Vec<String> = [&self.search, &self.find]
            .into_iter()
            .flat_map(|s| s.split_whitespace())
            .map(str::to_lowercase)
            .collect();
        let fits = |d: &&Download| {
            let here = match category {
                Some(category) => Category::of(&d.name) == category,
                // A search from the top bar looks at everything.
                None => !self.search.is_empty() || self.filter.fits(d.state),
            };
            let text = || format!("{} {}", d.name, d.url).to_lowercase();
            here && (words.is_empty() || words.iter().all(|w| text().contains(w)))
        };
        self.list.iter().filter(fits).collect()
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

    fn refresh(&mut self) {
        let before = std::mem::replace(&mut self.list, self.engine.list());
        let mut open = Vec::new();
        for d in self.list.iter().filter(|d| d.state == State::Done) {
            let was_done = before.iter().any(|b| b.id == d.id && b.state == State::Done);
            if !was_done && self.prefs.open_folder.contains(&d.id.0) {
                open.push(d.id);
            }
        }
        for id in open {
            self.prefs.open_folder.remove(&id.0);
            self.save_prefs();
            self.show_folder(id);
        }
        if let Page::One(id) = self.page
            && self.get(id).is_none()
        {
            self.page = Page::List(None);
        }
        self.keep_shown();
    }

    fn keep_shown(&mut self) {
        if matches!(self.page, Page::List(_)) {
            let shown = self.shown_ids();
            self.chosen.keep(&shown);
        }
    }

    fn show_folder(&mut self, id: Id) {
        if let Some(Err(why)) = self.get(id).map(|d| system::show(&d.path)) {
            self.notice = Some(why);
        }
    }

    fn save_prefs(&mut self) {
        if let Some(Err(why)) = self.prefs_file.as_deref().map(|file| self.prefs.save(file)) {
            self.notice = Some(why.to_string());
        }
        self.ui = ui_of(&self.prefs, self.dark);
    }

    fn on_window(&self, act: impl FnOnce(window::Id) -> Task<Message>) -> Task<Message> {
        self.window.map_or_else(Task::none, act)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        if !matches!(message, Message::Tick | Message::Resized(_) | Message::Menu(..) | Message::MenuHere) {
            self.menu = None;
        }
        match message {
            Message::Tick => {
                self.refresh();
                if self.list.iter().any(Self::runs) {
                    self.history.note(&self.list);
                }
            }
            Message::Opened(id) => self.window = Some(id),
            Message::Resized(size) => self.size = size,
            Message::System(mode) => {
                self.dark = mode != SystemMode::Light;
                self.ui = ui_of(&self.prefs, self.dark);
            }
            Message::Drag => return self.on_window(window::drag),
            Message::Edge(to) => return self.on_window(|id| window::drag_resize(id, to)),
            Message::Minimise => return self.on_window(|id| window::minimize(id, true)),
            Message::Maximise => return self.on_window(window::toggle_maximize),
            Message::Close => return Task::perform(self.engine.clone().close(), |()| Message::Closed),
            Message::Closed => return iced::exit(),
            Message::Key(key, modifiers) => return self.key(&key, modifiers),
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
            Message::Press(id, how) => {
                let shown = self.shown_ids();
                self.chosen.press(id, how, &shown);
                if how == Press::Double {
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
                self.menu = Some(Some(at));
            }
            Message::MenuHere => self.menu = Some(None),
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
            Message::OpenPage(url) => self.notice = system::open_page(&url).err(),
            Message::Copy(words) => return iced::clipboard::write(words),
            Message::Pasted(words) => {
                let words = words.unwrap_or_default();
                if self.dialog.is_none() && is_link(words.trim()) {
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
            Message::AskAdd => return self.open_add(String::new()),
            Message::AskRemove(ids) => {
                if !ids.is_empty() {
                    self.dialog = Some(Dialog::Remove { ids, delete: false });
                }
            }
            Message::AskNewLink(id) => {
                self.dialog = Some(Dialog::new_link(id));
                return iced::widget::operation::focus(dialogs::FIRST);
            }
            Message::Dialog(message) => return self.answer(message),
            Message::CloseDialog => self.dialog = None,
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

    fn open_add(&mut self, link: String) -> Task<Message> {
        self.dialog = Some(Dialog::add(&self.engine.settings()));
        let ask = if link.is_empty() { Task::none() } else { self.answer(dialogs::Message::Link(link)) };
        Task::batch([ask, iced::widget::operation::focus(dialogs::FIRST)])
    }

    /// What a dialog has done is in the list at once.
    pub fn finish_dialog(&mut self, added: Option<Id>) {
        self.dialog = None;
        if let Some(id) = added {
            self.page = Page::List(None);
            self.filter = Filter::All;
            self.search.clear();
            self.find.clear();
            self.chosen.only(id);
        }
        self.refresh();
    }

    fn key(&mut self, key: &Key, modifiers: Modifiers) -> Task<Message> {
        if let Key::Named(Named::Tab) = key {
            return if modifiers.shift() {
                iced::widget::operation::focus_previous()
            } else {
                iced::widget::operation::focus_next()
            };
        }
        if self.dialog.is_some() {
            if *key == Key::Named(Named::Escape) {
                self.dialog = None;
            }
            return Task::none();
        }
        let chosen: Vec<Id> = self.chosen.ids().collect();
        let shown = self.shown_ids();
        match key.as_ref() {
            Key::Character("v") if modifiers.command() => {
                return iced::clipboard::read().map(Message::Pasted);
            }
            Key::Character("n") if modifiers.command() => return self.open_add(String::new()),
            Key::Character("f") if modifiers.command() => return iced::widget::operation::focus(SEARCH),
            Key::Character("a") if modifiers.command() => self.chosen.all(&shown),
            Key::Named(Named::Escape) => match self.page {
                Page::List(_) => self.chosen.clear(),
                _ => return self.update(Message::Go(Page::List(None))),
            },
            Key::Named(Named::ArrowDown) => self.chosen.step(true, &shown),
            Key::Named(Named::ArrowUp) => self.chosen.step(false, &shown),
            Key::Named(Named::Enter) if chosen.len() == 1 && !shown.is_empty() => {
                self.page = Page::One(chosen[0])
            }
            Key::Named(Named::Delete) if !shown.is_empty() => return self.update(Message::AskRemove(chosen)),
            _ => {}
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        // Nothing asks the engine while nothing can change by itself.
        let beat = if self.list.iter().any(Self::runs) {
            Some(Duration::from_millis(500))
        } else if self.list.iter().any(|d| d.state == State::Scheduled) {
            Some(Duration::from_secs(5))
        } else {
            None
        };
        let beat =
            beat.map_or_else(Subscription::none, |every| iced::time::every(every).map(|_| Message::Tick));
        let events = iced::event::listen_with(|event, status, id| match event {
            iced::Event::Window(window::Event::Opened { .. }) => Some(Message::Opened(id)),
            iced::Event::Window(window::Event::Resized(size)) => Some(Message::Resized(size)),
            iced::Event::Window(window::Event::CloseRequested) => Some(Message::Close),
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
                if status == iced::event::Status::Ignored
                    && (modifiers.command()
                        || matches!(
                            key,
                            Key::Named(
                                Named::Tab
                                    | Named::Escape
                                    | Named::Enter
                                    | Named::Delete
                                    | Named::ArrowUp
                                    | Named::ArrowDown
                            )
                        )) =>
            {
                Some(Message::Key(key, modifiers))
            }
            _ => None,
        });
        Subscription::batch([beat, events, iced::system::theme_changes().map(Message::System)])
    }
}
