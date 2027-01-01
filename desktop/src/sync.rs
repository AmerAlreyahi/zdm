//! Makes a folder here and one on a server alike. First ZDM looks and shows what it would do; nothing is touched before
//! somebody presses Sync.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length, Task};
use serde::{Deserialize, Serialize};
use zdm_servers::sync::{self, Act, Change, Node, Rules, Stamp, Tree, Wanted, Why};
use zdm_servers::{Problem, Protocol};
use zdm_ui_kit::{Button, Field, Head, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::dialogs::{self, Dialog};
use crate::servers::{Link, Saved, Status, join};
use crate::uploads::{Plan, Step};
use crate::{format, words};

/// More lines than this make the window slow.
const MOST: usize = 2_000;

/// Two folders and how they are compared. Kept with the server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pair {
    pub here: String,
    pub there: String,
    /// From the server to this computer.
    pub down: bool,
    pub delete: bool,
    pub by_size: bool,
    /// Also .git and node_modules.
    pub all: bool,
}

/// What looking has found.
#[derive(Debug, Clone)]
pub struct Found {
    pub changes: Vec<Change>,
    pub same: usize,
    /// The real folders.
    here: PathBuf,
    there: String,
    down: bool,
    /// Folders that are there already, on the side the files go to.
    folders: BTreeSet<String>,
}

#[derive(Default)]
pub struct Sync {
    pub pair: Pair,
    /// The last look. A late answer to an older one is dropped.
    turn: u64,
    pub looking: bool,
    pub found: Option<Found>,
    pub trouble: Option<String>,
    /// None shows all.
    pub show: Option<Act>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Here(u32, String),
    There(u32, String),
    Browse(u32),
    Browsed(u32, Option<String>),
    Down(u32, bool),
    Delete(u32),
    BySize(u32),
    All(u32),
    Look(u32),
    Looked(u32, u64, Result<Found, Problem>),
    Show(u32, Option<Act>),
    Toggle(u32, usize),
    Go(u32),
}

fn say(message: Message) -> AppMessage {
    AppMessage::Sync(message)
}

/// `~` is what people write for their own folder.
fn whole(folder: &str) -> Option<PathBuf> {
    let folder = folder.trim();
    let path = match (folder.strip_prefix('~'), std::env::home_dir()) {
        (Some(""), Some(home)) => home,
        (Some(rest), Some(home)) if rest.starts_with(['/', '\\']) => home.join(&rest[1..]),
        _ => PathBuf::from(folder),
    };
    path.is_absolute().then_some(path)
}

/// Step by step: Windows doesn't know `/` in the real path of a folder.
fn step_in(root: &Path, inside: &str) -> PathBuf {
    inside.split('/').fold(root.to_path_buf(), |path, name| path.join(name))
}

/// Looks at both folders. The one files go to may be missing.
async fn find(link: Link, pair: Pair, rules: Rules) -> Result<Found, Problem> {
    let here = whole(&pair.here).ok_or_else(|| Problem::Here(words::WHOLE_PATH().into()))?;
    let there = match link.clone().root(pair.there.trim().to_string()).await {
        Err(Problem::NotFound) if rules.up => pair.there.trim().to_string(),
        there => there?,
    };
    let missing = |root: String| Tree { root, nodes: BTreeMap::new() };
    let mine = {
        let here = here.clone();
        tokio::task::spawn_blocking(move || {
            if !rules.up && !here.exists() {
                return Ok(missing(here.display().to_string()));
            }
            sync::here(&here, !pair.all)
        })
    };
    let far = sync::there(there.clone(), !pair.all, |folder| link.clone().look(Some(folder))).await;
    let far = match far {
        Err(Problem::NotFound) if rules.up => missing(there),
        far => far?,
    };
    let mine = mine.await.map_err(|e| Problem::Other(e.to_string()))??;
    let (from, to) = if rules.up { (&mine, &far) } else { (&far, &mine) };
    let (changes, same) = sync::compare(from, to, rules);
    let folders = to.nodes.iter().filter(|(_, node)| matches!(node, Node::Folder { .. }));
    let folders = folders.map(|(path, _)| path.clone()).collect();
    Ok(Found { changes, same, here: PathBuf::from(&mine.root), there: far.root, down: !rules.up, folders })
}

impl Found {
    fn count(&self, act: Act) -> usize {
        self.changes.iter().filter(|c| c.act == act).count()
    }

    fn bytes(&self) -> u64 {
        self.changes.iter().filter(|c| c.act == Act::Send).filter_map(|c| c.from).map(|s| s.size).sum()
    }

    /// Everything that is to be done, in its order: a name must be free before something else takes it.
    fn steps(&self, delete: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        let on_server = |path: &str| join(&self.there, path);
        let of = |act| self.changes.iter().filter(move |c| c.act == act);
        if delete && !self.down {
            let mut folders: BTreeMap<&str, Vec<(String, Stamp)>> = BTreeMap::new();
            for change in of(Act::Delete) {
                let (folder, name) = change.path.rsplit_once('/').unwrap_or(("", &change.path));
                folders.entry(folder).or_default().extend(change.to.map(|seen| (name.to_string(), seen)));
            }
            for (folder, files) in folders {
                let folder = if folder.is_empty() { self.there.clone() } else { on_server(folder) };
                steps.push(Step::Delete { folder, files });
            }
        }
        let mut made = BTreeSet::new();
        for change in of(Act::Send) {
            let Some(from) = change.from else { continue };
            if self.down {
                steps.push(Step::Get(Wanted {
                    path: on_server(&change.path),
                    root: self.here.clone(),
                    inside: change.path.clone(),
                    from,
                    to: change.to,
                }));
                continue;
            }
            let ends = change.path.match_indices('/').map(|(end, _)| &change.path[..end]);
            for folder in std::iter::once("").chain(ends) {
                if !self.folders.contains(folder) && made.insert(folder) {
                    let path = if folder.is_empty() { self.there.clone() } else { on_server(folder) };
                    steps.push(Step::Folder(path));
                }
            }
            steps.push(Step::Put {
                file: step_in(&self.here, &change.path),
                path: on_server(&change.path),
                size: from.size,
                seen: change.to,
            });
        }
        steps
    }
}

fn rules(server: &Saved, pair: &Pair) -> Rules {
    Rules {
        up: !pair.down,
        delete: pair.delete && can_delete(server.kind, pair),
        by_size: pair.by_size,
        dated: server.kind == Protocol::Sftp,
    }
}

/// Nothing is deleted on this computer, and nothing over FTP: what is a folder there may lead to somewhere else.
fn can_delete(kind: Protocol, pair: &Pair) -> bool {
    !pair.down && kind != Protocol::Ftps
}

impl App {
    /// The tab is opened: with the folders of the last time, or the one that is shown.
    pub fn show_sync(&mut self, id: u32) {
        if self.servers.sync.contains_key(&id) {
            return;
        }
        let there = self.servers.live.get(&id).map(|l| l.folder.clone()).unwrap_or_default();
        let pair = self.servers.get(id).and_then(|s| s.pair.clone());
        let pair = pair.unwrap_or(Pair { there, ..Pair::default() });
        self.servers.sync.insert(id, Sync { pair, ..Sync::default() });
    }

    pub fn look_for_sync(&mut self, id: u32) -> Task<AppMessage> {
        let turn = self.servers.count();
        let link = match self.servers.live.get(&id).map(|l| &l.status) {
            Some(Status::Open(link)) => link.clone(),
            _ => return Task::none(),
        };
        let (Some(server), Some(sync)) = (self.servers.get(id), self.servers.sync.get(&id)) else {
            return Task::none();
        };
        if !sync.is_ready() {
            return Task::none();
        }
        let (pair, rules) = (sync.pair.clone(), rules(server, &sync.pair));
        self.keep_pair(id, pair.clone());
        if let Some(sync) = self.servers.sync.get_mut(&id) {
            (sync.turn, sync.looking, sync.found, sync.trouble) = (turn, true, None, None);
        }
        Task::perform(find(link, pair, rules), move |found| say(Message::Looked(id, turn, found)))
    }

    /// After somebody has seen what will be deleted, or if nothing is.
    pub fn begin_sync(&mut self, id: u32, delete: bool) -> Task<AppMessage> {
        if self.servers.sending.contains_key(&id) {
            return Task::none();
        }
        let found = self.servers.sync.get_mut(&id).filter(|s| !s.looking).and_then(|s| s.found.take());
        let Some(found) = found else { return Task::none() };
        let steps = found.steps(delete);
        if steps.is_empty() {
            return self.look_for_sync(id);
        }
        let task = self.send_files(id, Plan { steps, ..Plan::default() }, true);
        if let Some(sending) = self.servers.sending.get_mut(&id) {
            sending.sync = true;
        }
        task
    }

    pub fn update_sync(&mut self, message: Message) -> Task<AppMessage> {
        use Message as M;
        let (M::Here(id, _)
        | M::There(id, _)
        | M::Browse(id)
        | M::Browsed(id, _)
        | M::Down(id, _)
        | M::Delete(id)
        | M::BySize(id)
        | M::All(id)
        | M::Look(id)
        | M::Looked(id, ..)
        | M::Show(id, _)
        | M::Toggle(id, _)
        | M::Go(id)) = message;
        let Some(sync) = self.servers.sync.get_mut(&id) else { return Task::none() };
        let before = sync.pair.clone();
        match message {
            M::Here(_, folder) | M::Browsed(_, Some(folder)) => sync.pair.here = folder,
            M::There(_, folder) => sync.pair.there = folder,
            M::Browsed(_, None) => {}
            M::Browse(_) => {
                let mut ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_FOLDER());
                if let Some(start) = whole(&sync.pair.here) {
                    ask = ask.set_directory(start);
                }
                return Task::perform(ask.pick_folder(), move |picked| {
                    say(M::Browsed(id, picked.map(|f| f.path().display().to_string())))
                });
            }
            M::Down(_, down) => sync.pair.down = down,
            M::Delete(_) => sync.pair.delete ^= true,
            M::BySize(_) => sync.pair.by_size ^= true,
            M::All(_) => sync.pair.all ^= true,
            M::Look(_) => return self.look_for_sync(id),
            M::Looked(_, turn, found) if sync.turn == turn && sync.looking => {
                sync.looking = false;
                sync.show = None;
                match found {
                    Ok(found) => sync.found = Some(found),
                    Err(problem) => sync.trouble = Some(words::server_problem(&problem)),
                }
            }
            M::Looked(..) => {}
            M::Show(_, show) => sync.show = show,
            M::Toggle(_, place) => {
                let change = sync.found.as_mut().and_then(|f| f.changes.get_mut(place));
                if let Some(change) = change.filter(|c| c.why.is_open()) {
                    change.act = match (change.act, change.why) {
                        (Act::Keep, Why::Only) => Act::Delete,
                        (Act::Keep, _) => Act::Send,
                        _ => Act::Keep,
                    };
                }
            }
            M::Go(_) => {
                let deletes = sync.found.as_ref().is_some_and(|f| f.count(Act::Delete) > 0);
                if !deletes {
                    return self.begin_sync(id, false);
                }
                if !self.servers.sending.contains_key(&id) {
                    self.open_dialog(Dialog::Sync(id));
                }
                return Task::none();
            }
        }
        if sync.pair != before {
            // What was found belongs to other folders.
            (sync.found, sync.trouble, sync.looking) = (None, None, false);
        }
        Task::none()
    }
}

impl Sync {
    fn is_ready(&self) -> bool {
        !self.looking && !self.pair.here.trim().is_empty() && self.pair.there.trim().starts_with('/')
    }
}

fn why_of(why: Why, down: bool) -> (Icon, &'static str, Tone) {
    match why {
        Why::New => (Icon::Plus, words::SYNC_NEW(), Tone::Good),
        Why::Newer if down => (Icon::Download, words::NEWER_THERE(), Tone::Plain),
        Why::Newer => (Icon::Upload, words::NEWER_HERE(), Tone::Plain),
        Why::Size => (if down { Icon::Download } else { Icon::Upload }, words::OTHER_SIZE(), Tone::Plain),
        Why::Older if down => (Icon::Warn, words::OLDER_THERE(), Tone::Warn),
        Why::Older => (Icon::Warn, words::OLDER_HERE(), Tone::Warn),
        Why::Only => (Icon::Trash, words::ONLY_THERE(), Tone::Bad),
        Why::InTheWay => (Icon::Warn, words::IN_THE_WAY(), Tone::Warn),
        Why::Name => (Icon::Warn, words::NAME_NOT_HERE(), Tone::Warn),
    }
}

fn cells<'a>(all: [Element<'a, AppMessage>; 6]) -> Row<'a, AppMessage> {
    let cells = [6, 38, 22, 11, 11, 12]
        .into_iter()
        .zip(all)
        .map(|(share, cell)| container(cell).padding([0.0, gap::M]).width(Length::FillPortion(share)).into());
    Row::with_children(cells).align_y(Alignment::Center)
}

fn table<'a>(app: &'a App, id: u32, sync: &'a Sync, found: &'a Found) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let t = ui.t;
    let label = |words| ui.column(words);
    let now = if found.down { words::HERE_NOW() } else { words::THERE_NOW() };
    let head = cells([
        label(""),
        label(words::FILE()),
        label(words::DIFFERENCE()),
        label(now),
        label(words::AFTER()),
        label(words::WHAT_HAPPENS()),
    ]);
    let shown = found.changes.iter().enumerate().filter(|(_, c)| sync.show.is_none_or(|act| c.act == act));
    let size = |stamp: Option<Stamp>| stamp.map_or(words::NONE().to_string(), |s| format::size(s.size));
    let line = |(place, change): (usize, &'a Change)| {
        let (icon, why, tone) = why_of(change.why, found.down);
        let after = match change.act {
            Act::Send => change.from,
            Act::Delete => None,
            Act::Keep => change.to,
        };
        let act = match change.act {
            Act::Send if found.down => words::GET(),
            Act::Send => words::SEND(),
            Act::Delete => words::DELETE_THERE(),
            Act::Keep => words::KEEP(),
        };
        let open = change.why.is_open();
        let switch = open.then(|| ui.switch(change.act != Act::Keep, say(Message::Toggle(id, place))));
        let row = cells([
            switch.unwrap_or_else(|| label("")),
            ui.cut(change.path.as_str(), Kind::Name, t.fg),
            ui.state(icon, why, tone),
            ui.text(size(change.to), Kind::Plain, t.fg_2),
            ui.text(size(after), Kind::Plain, t.fg_2),
            ui.cut(act, Kind::Plain, if change.act == Act::Delete { t.bad } else { t.fg_2 }),
        ]);
        (place, container(row).height(dim::CONTROL).align_y(Alignment::Center).into())
    };
    let count = shown.clone().count();
    let rows = ui.rows(shown.take(MOST).map(line));
    let more = (count > MOST).then(|| ui.note(words::more_files(count - MOST), Kind::Small, t.fg_3));
    let rows = ui.scroll(Column::new().push(rows).push(more)).height(Length::Fill);
    let tab = |words: &str, act: Option<Act>| {
        let count = act.map_or(found.changes.len(), |act| found.count(act));
        (words::counted(words, count), sync.show == act, say(Message::Show(id, act)))
    };
    let send = if found.down { words::GET() } else { words::SEND() };
    let mut tabs = vec![tab(words::ALL(), None), tab(send, Some(Act::Send))];
    if !found.down {
        tabs.push(tab(words::DELETE_THERE(), Some(Act::Delete)));
    }
    tabs.push(tab(words::KEPT(), Some(Act::Keep)));
    let title = ui.between(ui.text(words::WOULD_CHANGE(), Kind::Title, t.fg), ui.choice(tabs));
    column![title, container(head).height(dim::TABLE_HEAD), rows].spacing(gap::M).into()
}

fn folders<'a>(app: &'a App, server: &'a Saved, sync: &'a Sync) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let (id, pair) = (server.id, &sync.pair);
    let field = |value: &'a str, empty, icon, change: fn(u32, String) -> Message| {
        let mut field = Field::new(value, empty, move |s| say(change(id, s)));
        (field.icon, field.on_submit) = (Some(icon), Some(say(Message::Look(id))));
        ui.field(field)
    };
    let browse = Some(say(Message::Browse(id)));
    let browse = ui.icon_button(Button::Plain, Icon::Folder, words::CHOOSE_FOLDER(), dim::CONTROL, browse);
    let here = row![field(&pair.here, words::SYNC_HERE_HINT(), Icon::Disk, Message::Here), browse];
    let ways = ui.choice(vec![
        (words::TO_SERVER().into(), !pair.down, say(Message::Down(id, false))),
        (words::FROM_SERVER().into(), pair.down, say(Message::Down(id, true))),
    ]);
    let there = field(&pair.there, words::SYNC_THERE_HINT(), Icon::Server, Message::There);
    let here = ui.labelled(words::THIS_COMPUTER(), here.spacing(gap::S), None);
    let there = column![ui.cut(server.name.as_str(), Kind::Small, ui.t.fg_2), there].spacing(gap::S);
    let there = there.width(Length::Fill);
    let ways = column![ui.text(words::DIRECTION(), Kind::Small, ui.t.fg_2), ways].spacing(gap::S);
    // In a narrow window the folders keep their room, and the direction stands below them.
    let places: Element<'a, AppMessage> = if app.size.width < dim::NARROW {
        column![row![here, there].spacing(gap::XL), ways].spacing(gap::XL).into()
    } else {
        row![here, ways, there].spacing(gap::XL).into()
    };
    let switch = |on, words: &'static str, change| {
        row![ui.switch(on, say(change)), ui.text(words, Kind::Small, ui.t.fg_2)]
            .spacing(gap::M)
            .align_y(Alignment::Center)
    };
    let delete = can_delete(server.kind, pair)
        .then(|| switch(pair.delete, words::DELETE_ONLY_THERE(), Message::Delete(id)));
    let busy = app.servers.sending.contains_key(&id);
    let look = (sync.is_ready() && !busy).then(|| say(Message::Look(id)));
    let words = if sync.found.is_some() { words::LOOK_AGAIN() } else { words::LOOK() };
    let (kind, icon) =
        if sync.found.is_some() { (Button::Plain, Icon::Refresh) } else { (Button::Main, Icon::Search) };
    let options = Row::new()
        .push(delete)
        .push(switch(pair.by_size, words::BY_SIZE(), Message::BySize(id)))
        .push(switch(!pair.all, words::LEAVE_OUT(), Message::All(id)))
        .spacing(gap::PAGE)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(gap::M);
    let options = ui.between(options, ui.button(kind, Some(icon), words, look));
    ui.card(column![places, options].spacing(gap::XL)).into()
}

pub fn view<'a>(app: &'a App, server: &'a Saved) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let id = server.id;
    let Some(sync) = app.servers.sync.get(&id) else { return Column::new().into() };
    let (rest, end) = rest(app, id, sync);
    let page = Column::new().push(folders(app, server, sync)).spacing(gap::PAGE);
    if app.size.height < dim::LOW {
        let page = page.push(container(rest).height(dim::LOW_TABLE)).push(end);
        return ui.scroll_clear(page).height(Length::Fill).into();
    }
    page.push(rest).push(end).into()
}

/// What stands below the two folders, and the card at the end.
fn rest<'a>(
    app: &'a App,
    id: u32,
    sync: &'a Sync,
) -> (Element<'a, AppMessage>, Option<Element<'a, AppMessage>>) {
    let ui = app.ui;
    let empty = |icon, title, says: Cow<'a, str>| (ui.empty(icon, title, says, Vec::new()), None);
    if let Some(sending) = app.servers.sending.get(&id) {
        return (crate::server_view::uploading(app, id, sending), None);
    }
    if sync.looking {
        return empty(Icon::Search, words::COMPARING(), "".into());
    }
    if let Some(why) = &sync.trouble {
        return empty(Icon::Warn, words::NOT_COMPARED(), why.as_str().into());
    }
    let Some(found) = &sync.found else {
        return empty(Icon::Refresh, words::SYNC(), words::SYNC_SUB().into());
    };
    if found.changes.is_empty() {
        return empty(Icon::Check, words::BOTH_SAME(), words::same_files(found.same).into());
    }
    let (send, delete, keep) = (found.count(Act::Send), found.count(Act::Delete), found.count(Act::Keep));
    let says = column![
        ui.text(words::sync_sum(send, delete, keep, found.down), Kind::Name, ui.t.fg),
        ui.text(
            words::sync_rest((send > 0).then(|| format::size(found.bytes())), found.same),
            Kind::Small,
            ui.t.fg_2
        ),
    ];
    let go = (send + delete > 0).then(|| say(Message::Go(id)));
    let end = ui.between(says, ui.button(Button::Main, Some(Icon::Refresh), words::SYNC(), go));
    (table(app, id, sync, found), Some(ui.card(end).into()))
}

/// Before something is deleted.
pub fn confirm<'a>(app: &'a App, to: dialogs::Say, id: u32) -> Element<'a, AppMessage> {
    const NAMED: usize = 6;
    let ui = app.ui;
    let Some(found) = app.servers.sync.get(&id).and_then(|s| s.found.as_ref()) else {
        return Column::new().into();
    };
    let (send, delete) = (found.count(Act::Send), found.count(Act::Delete));
    let mut names = Column::new().spacing(gap::XS);
    for change in found.changes.iter().filter(|c| c.act == Act::Delete).take(NAMED) {
        names = names.push(ui.cut(change.path.as_str(), Kind::Body, ui.t.fg));
    }
    if delete > NAMED {
        names = names.push(ui.text(words::and_more(delete - NAMED), Kind::Small, ui.t.fg_3));
    }
    let press = |on| Some(to.say(dialogs::Message::Replace(on)));
    let without = (send > 0).then(|| ui.button(Button::Plain, None, words::DELETE_NOTHING(), press(false)));
    let mut answers = vec![ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog))];
    answers.extend(without);
    answers.push(ui.button(Button::Danger, None, words::sync_and_delete(delete), press(true)));
    let head = Head {
        icon: Some((Icon::Trash, Tone::Bad)),
        title: words::sync_title(send, delete),
        sub: Some(words::NO_BIN().into()),
        close: words::CLOSE(),
    };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, vec![ui.found(names), ui.answers(answers)])
}

/// What the approved picture shows.
#[cfg(test)]
pub fn sample() -> Sync {
    let one = |path: &str, why, act, from: Option<u64>, to: Option<u64>| {
        let stamp = |size| Stamp { size, changed: Some(0) };
        Change { path: path.into(), why, act, from: from.map(stamp), to: to.map(stamp) }
    };
    let changes = vec![
        one("assets/hero.webp", Why::Size, Act::Send, Some(388_000), Some(402_000)),
        one("config.toml", Why::Older, Act::Keep, Some(2_000), Some(2_000)),
        one("content/news/winter.md", Why::New, Act::Send, Some(4_000), None),
        one("index.html", Why::Newer, Act::Send, Some(14_000), Some(13_000)),
        one("old/landing.html", Why::Only, Act::Delete, None, Some(9_000)),
        one("sitemap.xml", Why::New, Act::Send, Some(31_000), None),
        one("uploads", Why::InTheWay, Act::Keep, Some(1_000), None),
    ];
    let (here, there) = ("/home/user/Projects/studio-site", "/var/www/studio-site");
    let pair = Pair { here: here.into(), there: there.into(), delete: true, ..Pair::default() };
    let folders = ["", "assets", "content", "old"].map(String::from).into();
    let found = Found { changes, same: 1_182, here: here.into(), there: there.into(), down: false, folders };
    Sync { pair, found: Some(found), ..Sync::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z24_steps_in_their_order() {
        let found = sample().found.unwrap();
        let steps: Vec<_> = found
            .steps(true)
            .into_iter()
            .map(|step| match step {
                Step::Folder(path) => format!("folder {path}"),
                Step::Put { path, seen, .. } => format!("send {path} {}", seen.is_some()),
                Step::File { .. } => "file".into(),
                Step::Delete { folder, files } => format!("delete {folder} {}", files[0].0),
                Step::Get(_) => "get".into(),
            })
            .collect();
        let on = "/var/www/studio-site";
        let is = [
            format!("delete {on}/old landing.html"),
            format!("send {on}/assets/hero.webp true"),
            format!("folder {on}/content/news"),
            format!("send {on}/content/news/winter.md false"),
            format!("send {on}/index.html true"),
            format!("send {on}/sitemap.xml false"),
        ];
        assert_eq!(steps, is);
        assert_eq!(found.steps(false).len(), 5);
        // Down: nothing is ever deleted here.
        let down = Found { down: true, ..found };
        assert!(down.steps(true).iter().all(|s| matches!(s, Step::Get(_))));
    }

    #[test]
    fn z24_only_whole_paths_here() {
        assert_eq!(whole("site"), None);
        assert_eq!(whole("  "), None);
        assert_eq!(whole("~me/site"), None);
        let home = std::env::home_dir().unwrap();
        assert_eq!(whole("~/site"), Some(home.join("site")));
        assert_eq!(whole("~"), Some(home));
    }
}
