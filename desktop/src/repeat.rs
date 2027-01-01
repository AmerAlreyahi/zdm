//! Downloads that come from outside, such as from the browser: saying that they were taken, and asking what to do with a
//! file that is here already. The question has a small window of its own, because nobody asked for the large one.
use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;

use iced::futures::{StreamExt as _, stream};
use iced::keyboard::key::Named;
use iced::widget::{Column, Row, column, container, mouse_area, row};
use iced::window::{self, Level, Position};
use iced::{Element, Length, Size, Task};
use zdm_protocol::door::Answer;
use zdm_protocol::{Download, Id, New, State, Twin};
use zdm_ui_kit::{Kind, Tone, dim, gap, is_rtl, turned};

use crate::app::{App, Message as AppMessage};
use crate::door::Reply;
use crate::kinds::host;
use crate::notices::{self, Notice};
use crate::prefs::Repeats;
use crate::{format, list, tray, words};

/// A file that is here already, and what would bring it once more.
#[derive(Debug, Clone)]
pub struct Repeat {
    new: New,
    twin: Twin,
    have: Download,
    /// What a second copy would be called.
    other: String,
}

/// The small window, and those that wait for an answer in it.
#[derive(Default)]
pub struct Question {
    pub window: Option<window::Id>,
    pub waiting: VecDeque<Repeat>,
    /// Where the arrow keys stand: on an answer, or on a box below them.
    marked: usize,
    /// The answer that the pointer is on.
    over: Option<usize>,
    always: bool,
    others: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// What came is either in the list now, or here already.
    Came(Came),
    /// They have had a moment to learn their size.
    Started(Vec<(Id, String)>),
    Answer(Repeats),
    Always,
    Others,
    /// The pointer came to this answer, or left it.
    Over(usize, bool),
    Show,
    Drag,
    Close,
}

#[derive(Debug, Clone, Default)]
pub struct Came {
    /// With the names they were to have.
    started: Vec<(Id, String)>,
    repeats: Vec<(New, Twin)>,
    failed: usize,
    why: Option<String>,
}

/// How long a download may take to learn its name and size before it is spoken of.
const MOMENT: Duration = Duration::from_millis(1200);
/// Sites that are asked about a file at the same time.
const AT_ONCE: usize = 8;
/// Always in this order, so that a hand learns where each of them is.
const ANSWERS: [Repeats; 3] = [Repeats::Skip, Repeats::KeepBoth, Repeats::Replace];

impl Question {
    fn boxes(&self) -> usize {
        if self.waiting.len() > 1 { 2 } else { 1 }
    }

    /// The answer that most people want: nothing for the same file, the new one for a newer one.
    fn best(&self) -> usize {
        if self.waiting.front().is_some_and(|r| r.twin.changed) { ANSWERS.len() - 1 } else { 0 }
    }

    /// The one that Enter takes.
    fn filled(&self) -> usize {
        if self.marked < ANSWERS.len() { self.marked } else { self.best() }
    }

    pub fn size(&self) -> Size {
        let newer = self.waiting.front().is_some_and(|r| r.twin.changed);
        let instead = if newer { dim::INSTEAD + gap::PAGE } else { 0.0 };
        let more = if self.waiting.len() > 1 { 28.0 } else { 0.0 };
        Size::new(dim::QUESTION, 246.0 + instead + more)
    }

    fn settings(&self) -> window::Settings {
        window::Settings {
            size: self.size(),
            resizable: false,
            decorations: false,
            position: Position::Centered,
            // Somebody is in the browser, and would not find it behind that.
            level: Level::AlwaysOnTop,
            exit_on_close_request: false,
            icon: tray::window_icon(),
            #[cfg(windows)]
            platform_specific: window::settings::PlatformSpecific {
                // By Windows 11. Older ones only have the shadow.
                corner_preference: window::settings::platform::CornerPreference::Round,
                undecorated_shadow: true,
                ..Default::default()
            },
            ..window::Settings::default()
        }
    }
}

/// "a.iso", or "a.iso, and 3 more"
fn names(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [first, rest @ ..] => words::both(first, &words::and_more(rest.len())),
    }
}

/// "Downloads / Programs"
fn place(d: &Download) -> String {
    let path = d.path.trim_end_matches('/').replace('\\', "/");
    let folders: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let folders = &folders[..folders.len().saturating_sub(1)];
    // Signs that keep their order in a language that goes the other way.
    format!("\u{2068}{}\u{2069}", folders[folders.len().saturating_sub(2)..].join(" / "))
}

impl App {
    /// One download from the browser or the command line. The answer goes out at once: a browser that waits too long
    /// takes the file itself, and then it comes twice.
    pub fn take_in(&mut self, new: New, reply: &Reply) -> Task<AppMessage> {
        if let Some(id) = self.engine.like(&new) {
            reply.say(Answer::Added { download: id.0 });
            return self.bring(vec![new]);
        }
        let (reply, name) = (reply.clone(), new.name.clone());
        Task::perform(self.engine.clone().add(new), move |taken| {
            AppMessage::Taken(reply.clone(), name.clone(), taken)
        })
    }

    /// Adds what isn't here yet, and finds out about the rest.
    pub fn bring(&self, all: Vec<New>) -> Task<AppMessage> {
        let engine = self.engine.clone();
        let bring = async move {
            let (mut came, mut known) = (Came::default(), Vec::new());
            for new in all {
                if engine.like(&new).is_some() {
                    known.push(new);
                } else {
                    came.add(engine.clone().add(new.clone()).await, new.name);
                }
            }
            let ask = |new: New| {
                let engine = engine.clone();
                async move { (engine.twin(new.clone()).await, new) }
            };
            let mut known = stream::iter(known).map(ask).buffered(AT_ONCE);
            while let Some((twin, new)) = known.next().await {
                match twin {
                    Some(twin) => came.repeats.push((new, twin)),
                    // It only has the same name.
                    None => came.add(engine.clone().add(new.clone()).await, new.name),
                }
            }
            came
        };
        Task::perform(bring, |came| AppMessage::Repeat(Message::Came(came)))
    }

    /// Those with a number take the place of that download, the others are added.
    fn carry_out(&self, all: Vec<(New, Option<Id>)>) -> Task<AppMessage> {
        if all.is_empty() {
            return Task::none();
        }
        let engine = self.engine.clone();
        let work = async move {
            let mut came = Came::default();
            for (new, place) in all {
                let name = new.name.clone();
                let taken = match place {
                    Some(id) => engine.again(id, new).map(|()| id),
                    None => engine.clone().add(new).await,
                };
                came.add(taken, name);
            }
            came
        };
        Task::perform(work, |came| AppMessage::Repeat(Message::Came(came)))
    }

    pub fn update_repeat(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Came(came) => self.came(came),
            Message::Started(all) => self.tell_started(all),
            Message::Answer(answer) => self.repeat_answered(answer),
            Message::Always => {
                self.repeats.always ^= true;
                Task::none()
            }
            Message::Others => {
                self.repeats.others ^= true;
                Task::none()
            }
            Message::Over(answer, here) => {
                // Coming to one may be told before leaving another.
                if here {
                    self.repeats.over = Some(answer);
                } else if self.repeats.over == Some(answer) {
                    self.repeats.over = None;
                }
                Task::none()
            }
            Message::Show => {
                let id = self.repeats.waiting.front().map(|r| r.twin.id);
                id.map_or_else(Task::none, |id| self.update(AppMessage::ShowFolder(id)))
            }
            Message::Drag => self.repeats.window.map_or_else(Task::none, window::drag),
            Message::Close => {
                self.repeats.waiting.clear();
                self.next_question()
            }
        }
    }

    fn came(&mut self, came: Came) -> Task<AppMessage> {
        self.refresh();
        let (mut todo, mut skipped, mut already) = (Vec::new(), Vec::new(), Vec::new());
        let mut asks = false;
        for (mut new, twin) in came.repeats {
            let Some(have) = self.get(twin.id).cloned() else {
                // Taken out of the list in the meantime.
                todo.push((new, None));
                continue;
            };
            if new.name == host(&new.url) {
                // Nobody gave it a name. The one it has here is better than none.
                new.name.clone_from(&have.name);
                let beside = Path::new(&have.path).parent();
                new.folder = beside.map_or(new.folder, |folder| folder.to_string_lossy().into_owned());
            }
            if have.state != State::Done {
                // On its way, or on again from where it stopped.
                if self.engine.again(twin.id, new).is_ok() {
                    already.push(have);
                }
                continue;
            }
            match self.prefs.repeats {
                _ if !twin.there => todo.push((new, Some(twin.id))),
                Repeats::Skip => skipped.push(have),
                Repeats::Replace => todo.push((new, Some(twin.id))),
                Repeats::KeepBoth => todo.push((new, None)),
                Repeats::Ask => {
                    asks = true;
                    // Pressed twice, it is still one question.
                    self.repeats.waiting.retain(|r| r.twin.id != twin.id);
                    let other = self.engine.name_for(&new);
                    self.repeats.waiting.push_back(Repeat { new, twin, have, other });
                }
            }
        }
        if !already.is_empty() {
            self.refresh();
        }
        let mut tasks = Vec::new();
        if came.failed > 0 {
            self.notice = came.why.or(Some(words::not_added(came.failed, came.started.len() + came.failed)));
            tasks.push(self.show());
        }
        if came.started.is_empty() && todo.is_empty() {
            if let [d, ..] = already.as_slice() {
                tasks.push(self.tell_already(d, already.len()));
            } else if let [d, ..] = skipped.as_slice() {
                let name = names(&skipped.iter().map(|d| d.name.clone()).collect::<Vec<_>>());
                let press = AppMessage::ShowFolder(d.id);
                tasks.push(self.say(Notice { title: words::ALREADY_HERE().into(), body: name, press }));
            }
        }
        if !came.started.is_empty() {
            tasks.push(self.soon(came.started));
        }
        tasks.push(self.carry_out(todo));
        if asks {
            tasks.push(self.ask_about_repeats());
        }
        Task::batch(tasks)
    }

    /// For the pictures.
    #[cfg(test)]
    pub fn sample_question(&mut self, changed: bool, others: bool) {
        let repeats = (100..if others { 103 } else { 101 }).map(|id| {
            let d = self.get(Id(id)).unwrap();
            let twin = Twin { id: d.id, there: true, changed, size: d.size.map(|s| s + 200_000_000) };
            (self.as_the_browser_says(d.url.clone(), Some(d.name.clone()), Default::default()), twin)
        });
        let came = Came { repeats: repeats.collect(), ..Came::default() };
        drop(self.came(came));
    }

    /// After a moment, when more is known of them.
    pub fn soon(&self, started: Vec<(Id, String)>) -> Task<AppMessage> {
        Task::perform(async { tokio::time::sleep(MOMENT).await }, move |()| {
            AppMessage::Repeat(Message::Started(started.clone()))
        })
    }

    fn tell_started(&mut self, all: Vec<(Id, String)>) -> Task<AppMessage> {
        self.refresh();
        let here: Vec<(&Download, String)> =
            all.into_iter().filter_map(|(id, name)| Some((self.get(id)?, name))).collect();
        let running = self.list.iter().filter(|d| d.state == State::Running).count();
        let full = running >= usize::from(self.settings.at_once);
        let notice = match here.as_slice() {
            [] => return Task::none(),
            [(d, wanted)] => {
                let same = |o: &Download| o.id != d.id && o.name.to_lowercase() == wanted.to_lowercase();
                let title = match d.state {
                    State::NeedsYou => words::NEEDS_YOU(),
                    State::Scheduled | State::Paused => words::WAS_ADDED(),
                    State::Waiting if full => words::WAS_ADDED(),
                    _ => words::STARTED(),
                };
                let below = if d.state == State::NeedsYou {
                    words::problem_short(d.problem.as_ref()).into()
                } else if d.name.to_lowercase() != wanted.to_lowercase() && self.list.iter().any(same) {
                    words::other_named(wanted)
                } else {
                    d.size.map_or_else(|| place(d), |size| words::both(&format::size(size), &place(d)))
                };
                Notice {
                    title: title.into(),
                    body: format!("{}\n{below}", d.name),
                    press: AppMessage::ShowDownload(d.id),
                }
            }
            several => Notice {
                title: words::started_many(several.len()),
                body: names(&several.iter().map(|(d, _)| d.name.clone()).collect::<Vec<_>>()),
                press: AppMessage::Show,
            },
        };
        self.say(notice)
    }

    /// `was` is how it stood before it came again.
    fn tell_already(&mut self, was: &Download, count: usize) -> Task<AppMessage> {
        let title = match was.state {
            State::Running => words::ALREADY_RUNS(),
            State::Paused | State::NeedsYou => words::GOES_ON(),
            _ => words::ALREADY_WAITS(),
        };
        let far = match (was.size, list::seconds_left(was)) {
            (Some(size), Some(left)) => {
                words::both(&format::size_of(was.done, size), &words::time_left(left))
            }
            (Some(size), None) => format::size_of(was.done, size),
            _ => place(was),
        };
        let below = if count > 1 { words::and_more(count - 1) } else { far };
        let press = AppMessage::ShowDownload(was.id);
        self.say(Notice { title: title.into(), body: format!("{}\n{below}", was.name), press })
    }

    /// Nothing is said to somebody who has the list before their eyes.
    fn say(&mut self, notice: Notice) -> Task<AppMessage> {
        if !self.prefs.notices || self.in_front {
            return Task::none();
        }
        #[cfg(test)]
        self.told.push(notice.clone());
        // Tests only look at it.
        if cfg!(test) { Task::none() } else { Task::future(notices::show(notice)).discard() }
    }

    fn ask_about_repeats(&mut self) -> Task<AppMessage> {
        if let Some(id) = self.repeats.window {
            return Task::batch([window::resize(id, self.repeats.size()), window::gain_focus(id)]);
        }
        self.repeats.marked = self.repeats.best();
        (self.repeats.over, self.repeats.always, self.repeats.others) = (None, false, false);
        let (id, open) = window::open(self.repeats.settings());
        self.repeats.window = Some(id);
        open.then(window::gain_focus)
    }

    fn next_question(&mut self) -> Task<AppMessage> {
        self.repeats.marked = self.repeats.best();
        if self.repeats.waiting.is_empty() {
            return self.repeats.window.take().map_or_else(Task::none, window::close);
        }
        let size = self.repeats.size();
        self.repeats.window.map_or_else(Task::none, |id| window::resize(id, size))
    }

    fn repeat_answered(&mut self, answer: Repeats) -> Task<AppMessage> {
        let all = self.repeats.always || (self.repeats.others && self.repeats.waiting.len() > 1);
        if self.repeats.always {
            self.prefs.repeats = answer;
            self.save_prefs();
        }
        let count = if all { self.repeats.waiting.len() } else { 1.min(self.repeats.waiting.len()) };
        let answered: Vec<_> = self.repeats.waiting.drain(..count).collect();
        let todo = answered.into_iter().filter_map(|r| match answer {
            Repeats::Skip | Repeats::Ask => None,
            // It may have left the list while the question stood there.
            Repeats::Replace => Some((r.new, self.get(r.twin.id).map(|d| d.id))),
            Repeats::KeepBoth => Some((r.new, None)),
        });
        let work = self.carry_out(todo.collect());
        Task::batch([work, self.next_question()])
    }

    /// Keys in the small window.
    pub fn key_in_question(&mut self, named: Option<Named>, back: bool) -> Task<AppMessage> {
        if self.repeats.waiting.is_empty() {
            return Task::none();
        }
        let count = ANSWERS.len() + self.repeats.boxes();
        let at = self.repeats.marked;
        let (on, off) = ((at + 1) % count, (at + count - 1) % count);
        match named {
            Some(Named::Escape) => return self.update_repeat(Message::Close),
            Some(Named::Tab) => self.repeats.marked = if back { off } else { on },
            Some(Named::ArrowDown) => self.repeats.marked = on,
            Some(Named::ArrowUp) => self.repeats.marked = off,
            Some(Named::ArrowRight) => self.repeats.marked = if is_rtl() { off } else { on },
            Some(Named::ArrowLeft) => self.repeats.marked = if is_rtl() { on } else { off },
            Some(Named::Enter | Named::Space) => {
                let press = match ANSWERS.get(at) {
                    Some(answer) => Message::Answer(*answer),
                    None if at == ANSWERS.len() => Message::Always,
                    None => Message::Others,
                };
                return self.update_repeat(press);
            }
            _ => {}
        }
        Task::none()
    }
}

impl Came {
    fn add(&mut self, taken: Result<Id, String>, name: String) {
        match taken {
            Ok(id) => self.started.push((id, name)),
            Err(why) => {
                self.failed += 1;
                self.why = (self.failed == 1).then_some(why);
            }
        }
    }
}

pub fn view(app: &App) -> Element<'_, AppMessage> {
    let asks = &app.repeats;
    let Some(repeat) = asks.waiting.front() else { return container("").into() };
    let (ui, t) = (app.ui, app.ui.t);
    let say = AppMessage::Repeat;
    let (have, changed) = (&repeat.have, repeat.twin.changed);
    let day = have.finished.map(|at| format::day(at, app.now())).unwrap_or_default();

    let title = if changed { words::SITE_IS_NEWER() } else { words::ALREADY_HERE() };
    let show = ui.link(words::SHOW_FOLDER().into(), say(Message::Show));
    let about = if changed { place(have) } else { words::both(&list::size_words(have), &day) };
    let says = column![
        ui.cut(title, Kind::AskTitle, t.fg),
        ui.cut(have.name.as_str(), Kind::Control, t.fg_2),
        row![ui.cut(about, Kind::Small, t.fg_3), show].spacing(gap::M),
    ];
    let head = row![list::picture(app, have, dim::FILE_XL), container(says).width(Length::Fill)];

    let instead = changed.then(|| {
        let half = |title, size: String, beside: Element<'static, AppMessage>| {
            let size = ui.text(size, Kind::Name, t.fg);
            column![ui.text(title, Kind::Micro, t.fg_3), row![size, beside].spacing(gap::M)]
        };
        let size = repeat.twin.size.map_or_else(|| words::UNKNOWN_SIZE().into(), format::size);
        ui.instead(
            half(words::YOURS(), list::size_words(have), ui.cut(day.clone(), Kind::Small, t.fg_3)),
            half(words::ON_THE_SITE(), size, ui.text(words::NEWER(), Kind::Small, ui.tone(Tone::Good))),
        )
    });
    let buttons = ANSWERS.into_iter().enumerate().map(|(n, answer)| {
        let words = match answer {
            Repeats::Replace => words::REPLACE(),
            Repeats::KeepBoth => words::KEEP_BOTH(),
            _ => words::SKIP(),
        };
        mouse_area(ui.answer(words, n == asks.filled(), say(Message::Answer(answer))))
            .on_enter(say(Message::Over(n, true)))
            .on_exit(say(Message::Over(n, false)))
            .into()
    });
    // What comes of the one they point at.
    let hint = match ANSWERS[asks.over.unwrap_or_else(|| asks.filled())] {
        Repeats::Replace => words::REPLACE_SUB().into(),
        Repeats::KeepBoth => words::keep_both_sub(&repeat.other),
        _ => words::SKIP_SUB().into(),
    };
    let answers = column![Row::with_children(buttons).spacing(gap::M), ui.cut(hint, Kind::Small, t.fg_3)];
    let body = Column::new().push(instead).push(answers.spacing(gap::M)).spacing(gap::PAGE);

    let others = asks.waiting.len() - 1;
    let others = (others > 0).then(|| {
        let on = asks.others || asks.always;
        ui.also(words::also_others(others), on, asks.marked == ANSWERS.len() + 1, say(Message::Others))
    });
    let always =
        ui.also(words::ALWAYS_THIS(), asks.always, asks.marked == ANSWERS.len(), say(Message::Always));
    let foot = column![always, others].spacing(gap::M);
    let close = (words::CLOSE(), say(Message::Close));
    turned(ui.sheet(head.spacing(gap::PAGE), close, say(Message::Drag), body, foot))
}
