//! Many links at once: one on each line, and `[01-20]` for numbers that go on.
use std::collections::HashMap;
use std::time::Duration;

use iced::futures::{StreamExt as _, stream};
use iced::widget::{Column, column, container, row, text_editor};
use iced::{Alignment, Element, Length, Task};
use zdm_protocol::{New, Probe, Settings};
use zdm_ui_kit::{Button, Head, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::dialogs::{Message, Say, inside, tile_icon};
use crate::kinds::{Category, last_word, link};
use crate::rules::follow;
use crate::{format, words};

/// More than this is most likely a mistake in the numbers.
const MOST: usize = 500;
/// So many questions at once are still polite.
const ASK_AT_ONCE: usize = 6;

#[derive(Debug, Clone, PartialEq)]
enum State {
    Asking,
    Found(Probe),
    Missing(String),
}

struct Item {
    url: String,
    state: State,
    on: bool,
}

pub struct Many {
    text: text_editor::Content,
    items: Vec<Item>,
    too_many: bool,
    /// None puts each file with others of its kind.
    category: Option<Category>,
    queue: Option<u32>,
}

#[derive(Debug, Clone)]
pub enum Change {
    Write(text_editor::Action),
    Answered(String, Result<Probe, String>),
    Include(usize, bool),
    Category(Option<Category>),
    Queue(Option<u32>),
}

/// `a[01-03].zip` is a01.zip, a02.zip and a03.zip; `[a-c]` goes through letters. None for more than `MOST`.
fn expand(line: &str) -> Option<Vec<String>> {
    let mut done = vec![String::new()];
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let close = rest[open..].find(']').map(|at| open + at);
        let series = close.and_then(|close| series(&rest[open + 1..close]).map(|s| (close, s)));
        let (before, parts, after) = match series {
            Some((close, parts)) => (&rest[..open], parts?, &rest[close + 1..]),
            // Only a bracket, as in the address of a computer.
            None => (&rest[..=open], vec![String::new()], &rest[open + 1..]),
        };
        if done.len() * parts.len() > MOST {
            return None;
        }
        done = done.iter().flat_map(|d| parts.iter().map(move |p| format!("{d}{before}{p}"))).collect();
        rest = after;
    }
    done.iter_mut().for_each(|d| d.push_str(rest));
    Some(done)
}

/// What stands between the brackets. The outer None: it isn't a series. The inner one: it is too long.
fn series(words: &str) -> Option<Option<Vec<String>>> {
    let (from, to) = words.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit());
    if digits(from) && digits(to) {
        let (a, b): (u32, u32) = (from.parse().ok()?, to.parse().ok()?);
        if a > b {
            return None;
        }
        // As many digits as the first one has, so 01 is followed by 02.
        let width = if from.starts_with('0') { from.len() } else { 1 };
        return Some(((b - a) < MOST as u32).then(|| (a..=b).map(|n| format!("{n:0width$}")).collect()));
    }
    match (from.as_bytes(), to.as_bytes()) {
        ([a], [b])
            if a <= b
                && (a.is_ascii_lowercase() && b.is_ascii_lowercase()
                    || a.is_ascii_uppercase() && b.is_ascii_uppercase()) =>
        {
            Some(Some((*a..=*b).map(|c| char::from(c).to_string()).collect()))
        }
        _ => None,
    }
}

/// The links in a text, each once. None for too many.
pub fn links(text: &str) -> Option<Vec<String>> {
    let mut all: Vec<String> = Vec::new();
    for line in text.split_whitespace() {
        for url in expand(line)? {
            if link(&url).is_some() && !all.contains(&url) {
                all.push(url);
            }
        }
        if all.len() > MOST {
            return None;
        }
    }
    Some(all)
}

impl Many {
    pub fn new(text: &str) -> Self {
        Self {
            text: text_editor::Content::with_text(text),
            items: Vec::new(),
            too_many: false,
            category: None,
            queue: None,
        }
    }

    /// Reads the text again and returns the links nobody has asked about yet.
    fn read(&mut self) -> Vec<String> {
        let found = links(&self.text.text());
        self.too_many = found.is_none();
        let mut old: HashMap<String, Item> = self.items.drain(..).map(|i| (i.url.clone(), i)).collect();
        let new = |url: String| Item { url, state: State::Asking, on: true };
        self.items = found
            .unwrap_or_default()
            .into_iter()
            .map(|url| old.remove(&url).unwrap_or_else(|| new(url)))
            .collect();
        self.items.iter().filter(|i| i.state == State::Asking).map(|i| i.url.clone()).collect()
    }

    fn wanted(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.on && !matches!(i.state, State::Missing(_)))
    }

    /// The downloads as they would begin now.
    pub fn ready(&self, settings: &Settings, sort: bool) -> Vec<New> {
        let new = |item: &Item| {
            let (name, splits) = match &item.state {
                State::Found(probe) => (probe.name.clone(), probe.resumable),
                // The engine asks again.
                _ => (String::new(), true),
            };
            let kind = if name.is_empty() { last_word(&item.url) } else { name.clone() };
            let mut new = New {
                url: item.url.clone(),
                name,
                folder: inside(&settings.folder, self.category.or_else(|| sort.then(|| Category::of(&kind)))),
                connections: settings.connections,
                start_at: None,
                queue: self.queue,
                sha256: None,
                visit: Default::default(),
            };
            follow(settings, &mut new);
            // What was chosen here counts more than a rule.
            if let Some(category) = self.category {
                new.folder = inside(&settings.folder, Some(category));
            }
            new.queue = self.queue.or(new.queue);
            if !splits {
                new.connections = 1;
            }
            new
        };
        self.wanted().map(new).collect()
    }
}

impl App {
    pub fn change_many(&mut self, number: u64, change: Change) -> Task<AppMessage> {
        let Some(crate::dialogs::Dialog::Many(many)) = &mut self.dialog else { return Task::none() };
        match change {
            Change::Write(action) => {
                let edits = action.is_edit();
                many.text.perform(action);
                if edits {
                    return self.ask_many(number);
                }
            }
            Change::Answered(url, answer) => {
                if let Some(item) = many.items.iter_mut().find(|i| i.url == url) {
                    item.state = answer.map_or_else(State::Missing, State::Found);
                }
            }
            Change::Include(at, on) => {
                if let Some(item) = many.items.get_mut(at) {
                    item.on = on;
                }
            }
            Change::Category(category) => many.category = category,
            Change::Queue(queue) => many.queue = queue,
        }
        Task::none()
    }

    /// Asks the sites about new links, a few at a time.
    pub fn ask_many(&mut self, number: u64) -> Task<AppMessage> {
        let Some(crate::dialogs::Dialog::Many(many)) = &mut self.dialog else { return Task::none() };
        let new = many.read();
        if new.is_empty() {
            self.question = None;
            return Task::none();
        }
        let engine = self.engine.clone();
        let answers = stream::once(async { tokio::time::sleep(Duration::from_millis(500)).await }).flat_map(
            move |()| {
                let engine = engine.clone();
                let ask = move |url: String| {
                    let engine = engine.clone();
                    async move { (url.clone(), engine.probe(url).await) }
                };
                stream::iter(new.clone()).map(ask).buffer_unordered(ASK_AT_ONCE)
            },
        );
        let (task, handle) = Task::run(answers, move |(url, answer)| {
            AppMessage::Dialog(number, Message::Many(Change::Answered(url, answer)))
        })
        .abortable();
        // Writing on ends these questions; the next ones include what is still open.
        self.question = Some(handle.abort_on_drop());
        task
    }

    pub fn add_many(&mut self) -> Task<AppMessage> {
        let Some(crate::dialogs::Dialog::Many(many)) = &self.dialog else { return Task::none() };
        let new = many.ready(&self.settings, self.prefs.sort);
        if new.is_empty() {
            return Task::none();
        }
        self.close_dialog();
        if new.iter().any(|new| self.engine.like(new).is_some()) {
            return self.bring(new);
        }
        let engine = self.engine.clone();
        let add = async move {
            let (mut failed, all) = (0, new.len());
            for new in new {
                failed += usize::from(engine.clone().add(new).await.is_err());
            }
            (failed, all)
        };
        Task::perform(add, |(failed, all)| AppMessage::ManyAdded { failed, all })
    }
}

/// A choice in a list, with its words.
#[derive(Clone, PartialEq)]
pub struct Pick<T>(pub T, pub String);

impl<T> std::fmt::Display for Pick<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

pub fn view<'a>(app: &'a App, to: Say, many: &'a Many) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let say = move |change| to.say(Message::Many(change));
    let editor =
        ui.editor(&many.text, words::LINK_HINT(), dim::EDITOR, move |action| say(Change::Write(action)));
    let mut body = vec![ui.labelled(words::LINKS_LINES(), editor, Some(words::LINKS_SERIES().into()))];
    if many.too_many {
        body.push(ui.notice(words::too_many(MOST), Tone::Warn));
    }
    let lines = many.items.iter().enumerate().map(|(i, item)| {
        let last = || {
            let word = last_word(&item.url);
            if word.is_empty() { item.url.clone() } else { word }
        };
        let (icon, name, below, end) = match &item.state {
            State::Asking => (Icon::Timer, last(), words::LOOKING().to_string(), None),
            State::Found(probe) => {
                let size = probe.size.map_or_else(|| words::UNKNOWN_SIZE().to_string(), format::size);
                (tile_icon(&probe.name), probe.name.clone(), size, None)
            }
            State::Missing(why) => {
                (Icon::Close, last(), why.clone(), Some(ui.status(Icon::Close, words::MISSING(), Tone::Bad)))
            }
        };
        let end = end.unwrap_or_else(|| ui.switch(item.on, say(Change::Include(i, !item.on))));
        let names = column![ui.cut(name, Kind::Body, ui.t.fg), ui.cut(below, Kind::Micro, ui.t.fg_3)];
        let line = row![ui.icon(icon, dim::ICON, Tone::Plain), names.width(Length::Fill), end];
        let line = container(line.spacing(gap::L).align_y(Alignment::Center)).padding([gap::M, 0.0]);
        let rule = (i > 0).then(|| ui.rule());
        Column::new().push(rule).push(line).into()
    });
    if !many.items.is_empty() {
        body.push(ui.box_of(Column::with_children(lines).into(), dim::MANY));
    }
    let kinds = Category::ALL.map(|c| Pick(Some(c), c.name().to_string()));
    let kinds = std::iter::once(Pick(None, words::BY_KIND().to_string())).chain(kinds).collect::<Vec<_>>();
    let kind = kinds.iter().find(|p| p.0 == many.category).cloned();
    let queue = |q: &zdm_protocol::Queue| {
        Pick(Some(q.id), words::queue_from(&q.name, &format::hour_and_minute(q.from)))
    };
    let queues = std::iter::once(Pick(None, words::NO_QUEUE().to_string()));
    let queues = queues.chain(app.settings.queues.iter().map(queue)).collect::<Vec<_>>();
    let in_queue = queues.iter().find(|p| p.0 == many.queue).cloned();
    body.push(
        row![
            ui.labelled(words::CATEGORY(), ui.select(kinds, kind, move |p| say(Change::Category(p.0))), None),
            ui.labelled(words::QUEUE(), ui.select(queues, in_queue, move |p| say(Change::Queue(p.0))), None),
        ]
        .spacing(gap::L)
        .into(),
    );
    let count = many.wanted().count();
    let send = (count > 0).then(|| to.say(Message::Send));
    body.push(ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::add_downloads(count), send),
    ]));
    let found = many.items.iter().filter_map(|i| match &i.state {
        State::Found(probe) => Some(probe.size.unwrap_or(0)),
        _ => None,
    });
    let found: Vec<u64> = found.collect();
    let sub =
        (!found.is_empty()).then(|| words::found_together(found.len(), &format::size(format::total(found))));
    let head = Head { icon: None, title: words::ADD_MANY().into(), sub, close: words::CLOSE() };
    ui.dialog(head, dim::WIDE_DIALOG, AppMessage::CloseDialog, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_letters_go_on() {
        let all = |s: &str| expand(s).unwrap();
        assert_eq!(all("p[01-03].z"), ["p01.z", "p02.z", "p03.z"]);
        assert_eq!(all("p[9-11]"), ["p9", "p10", "p11"]);
        assert_eq!(all("[a-c]"), ["a", "b", "c"]);
        assert_eq!(all("[1-2]x[a-b]"), ["1xa", "1xb", "2xa", "2xb"]);
        for plain in ["http://[::1]/a", "a[", "a[3-1]", "a[]", "a[1-]", "a[a-Z]", "a[1-2"] {
            assert_eq!(all(plain), [plain]);
        }
        assert_eq!(expand("[1-501]"), None);
        assert_eq!(expand("[0-999999999]"), None);
        assert_eq!(expand("[1-100][1-100]"), None);
        assert_eq!(expand("[1-500]").unwrap().len(), 500);
    }

    #[test]
    fn a_text_gives_each_link_once() {
        let text =
            "https://a.example/[1-2].zip\r\n\nnonsense ftp://a/b\nhttps://a.example/2.zip https://b.example/";
        let found = links(text).unwrap();
        assert_eq!(found, ["https://a.example/1.zip", "https://a.example/2.zip", "https://b.example/"]);
        assert_eq!(links("https://a.example/[1-400] https://b.example/[1-400]"), None);
    }
}
