//! The page with all servers, and the one with the files of a server.
use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length};
use zdm_protocol::Id;
use zdm_servers::{Entry, Kind as What, Protocol};
use zdm_ui_kit::{Button, Icon, Kind, Level, MenuEntry, Tone, dim, gap, turned};

use crate::app::{App, Message as AppMessage, Page};
use crate::servers::{FILES, Live, Message, Part, Saved, Status, above, join, way_to};
use crate::uploads::{Message as Upload, Sending};
use crate::{console, format, health, sync, words};

const CARDS: usize = 3;
/// More lines than this make the window slow.
// ponytail: build only the lines in sight when somebody needs folders with more.
pub const MOST: usize = 2_000;

fn say(message: Message) -> AppMessage {
    AppMessage::Servers(message)
}

/// The same in the sidebar: a dot, and what it means.
pub fn dot(live: Option<&Live>) -> (Tone, &str) {
    match live.map(|l| &l.status) {
        Some(Status::Open(_)) => (Tone::Good, words::CONNECTED()),
        Some(Status::Opening) => (Tone::Quiet, words::CONNECTING()),
        Some(Status::Failed(why)) => (Tone::Warn, why),
        Some(Status::Closed) | None => (Tone::Quiet, words::NOT_OPEN()),
    }
}

fn standing<'a>(app: &'a App, live: Option<&'a Live>) -> Element<'a, AppMessage> {
    let ui = app.ui;
    match live.map(|l| &l.status) {
        Some(Status::Open(_)) => ui.status(Icon::Check, words::CONNECTED(), Tone::Good),
        Some(Status::Opening) => ui.status(Icon::Timer, words::CONNECTING(), Tone::Quiet),
        Some(Status::Failed(why)) => ui.status(Icon::Warn, why.as_str(), Tone::Warn),
        Some(Status::Closed) | None => ui.status(Icon::Power, words::NOT_OPEN(), Tone::Quiet),
    }
}

fn card<'a>(app: &'a App, server: &'a Saved) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let live = app.servers.live.get(&server.id);
    let names = column![
        ui.cut(server.name.as_str(), Kind::Title, ui.t.fg),
        ui.cut(server.host.as_str(), Kind::Micro, ui.t.fg_3)
    ];
    let edit = Some(say(Message::Ask(Some(server.id))));
    let edit = ui.icon_button(Button::Quiet, Icon::Edit, words::EDIT_SERVER(), dim::CONTROL, edit);
    let head = row![ui.tile(Icon::Server, false, false), names.width(Length::Fill), edit];
    let fact = |label, value: String| {
        ui.between(ui.text(label, Kind::Small, ui.t.fg_3), ui.text(value, Kind::Small, ui.t.fg_2))
    };
    let open = Some(AppMessage::Go(Page::Server(server.id)));
    let press = match live.map(|l| &l.status) {
        Some(Status::Open(_)) => ui.button_grow(Button::Main, Icon::Folder, words::OPEN_FILES().into(), open),
        Some(Status::Opening) => ui.button_grow(Button::Plain, Icon::Power, words::CONNECT().into(), None),
        _ => {
            let press = Some(say(Message::Connect(server.id)));
            ui.button_grow(Button::Plain, Icon::Power, words::CONNECT().into(), press)
        }
    };
    let all = column![
        head.spacing(gap::L).align_y(Alignment::Center),
        standing(app, live),
        column![
            fact(words::KIND(), words::kind_of(server.kind).into()),
            fact(words::SIGNS_IN_AS(), server.user.clone())
        ]
        .spacing(gap::S),
        row![press],
    ];
    ui.card(all.spacing(gap::XL)).into()
}

pub fn all(app: &App) -> Element<'_, AppMessage> {
    let ui = app.ui;
    let servers = &app.servers.all;
    let add = ui.button(Button::Main, Some(Icon::Plus), words::ADD_SERVER(), Some(say(Message::Ask(None))));
    let import = ui.button(Button::Plain, Some(Icon::Download), words::IMPORT(), Some(say(Message::Import)));
    if servers.is_empty() {
        let empty = ui.empty(Icon::Server, words::NO_SERVERS(), words::NO_SERVERS_SUB(), vec![add, import]);
        return ui.still_page(empty);
    }
    let open = servers.iter().filter(|s| app.servers.is_open(s.id)).count();
    let title = column![
        ui.text(words::SERVERS(), Kind::PageTitle, ui.t.fg),
        ui.cut(words::servers_saved(servers.len(), open), Kind::Plain, ui.t.fg_2)
    ];
    let cards = servers.chunks(CARDS).map(|line| {
        let mut level = Level::new(gap::PAGE);
        for place in 0..CARDS {
            // An empty place keeps the others in their columns.
            let card = line.get(place).map_or_else(|| Column::new().into(), |s| card(app, s));
            level = level.card(Length::Fill, card);
        }
        level.into()
    });
    let cards = Column::with_children(cards).spacing(gap::PAGE);
    ui.page(
        column![ui.between(title.spacing(gap::HAIR), row![import, add].spacing(gap::M)), cards]
            .spacing(gap::PAGE),
    )
}

fn cells<'a>(all: [Element<'a, AppMessage>; 4]) -> Row<'a, AppMessage> {
    let cells = [50, 14, 24, 12]
        .into_iter()
        .zip(all)
        .map(|(share, cell)| container(cell).padding([0.0, gap::M]).width(Length::FillPortion(share)).into());
    Row::with_children(cells).align_y(Alignment::Center).height(Length::Fill)
}

/// `rwxr-xr-x` is what programs show; `755` is what people type.
fn mode_words(mode: Option<u32>) -> String {
    mode.map_or(String::new(), |m| format!("{m:o}"))
}

fn line<'a>(
    app: &'a App,
    id: u32,
    live: &'a Live,
    place: usize,
    entry: &'a Entry,
) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let t = ui.t;
    let me = Id(place as u64);
    let on = live.chosen.has(me);
    let picture = match entry.kind {
        What::Folder => ui.tile(Icon::Folder, false, false),
        What::Link => ui.tile(Icon::Link, false, false),
        What::File | What::Other => ui.file(&entry.name, dim::FILE),
    };
    let name = row![
        ui.checkbox(on, say(Message::Check(id, place))),
        row![picture, ui.cut(entry.name.as_str(), Kind::Name, t.fg)]
            .spacing(gap::NAME)
            .align_y(Alignment::Center),
    ];
    let day = entry.changed.map_or(String::new(), |at| format::day(at, app.now()));
    let row = cells([
        name.spacing(gap::L).align_y(Alignment::Center).into(),
        ui.text(entry.size.map_or(String::new(), format::size), Kind::Plain, t.fg_2),
        ui.text(day, Kind::Plain, t.fg_2),
        ui.text(mode_words(entry.mode), Kind::Small, t.fg_3),
    ]);
    let beside = place == 0 || on || live.chosen.has(Id(place as u64 - 1));
    ui.choosable(
        row,
        on,
        !beside,
        move |press| say(Message::Press(id, place, press)),
        move |at| say(Message::Menu(id, place, at)),
    )
}

fn table<'a>(app: &'a App, id: u32, live: &'a Live) -> Element<'a, AppMessage> {
    let ui = app.ui;
    if live.entries.is_empty() {
        if live.looking {
            return ui.empty(Icon::Folder, words::OPENING(), "", Vec::new());
        }
        return ui.empty(Icon::Folder, words::EMPTY_FOLDER(), words::EMPTY_FOLDER_SUB(), Vec::new());
    }
    let label = |words: &'static str| ui.text(words, Kind::Column, ui.t.fg_3);
    let all = (0..live.entries.len()).all(|i| live.chosen.has(Id(i as u64)));
    let name = row![ui.checkbox(all, say(Message::CheckAll(id))), label(words::NAME())].spacing(gap::L);
    let head = cells([
        name.align_y(Alignment::Center).into(),
        label(words::SIZE()),
        label(words::CHANGED()),
        label(words::MODE_COLUMN()),
    ]);
    let shown = live.entries.iter().enumerate().take(MOST);
    let rows = ui.rows(shown.map(|(place, entry)| (place, line(app, id, live, place, entry))));
    let more = live.entries.len().saturating_sub(MOST);
    let more = (more > 0).then(|| ui.note(words::more_files(more), Kind::Small, ui.t.fg_3));
    let rows = ui.scroll(column![rows].push(more)).id(FILES).height(Length::Fill);
    column![container(head).height(dim::TABLE_HEAD), rows].spacing(gap::M).into()
}

/// How far an upload is.
pub fn uploading<'a>(app: &'a App, id: u32, sending: &'a Sending) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let ((at, count), (sent, all)) = (sending.count(), sending.bytes());
    let stopping = sending.way.stop.load(std::sync::atomic::Ordering::Relaxed);
    let title = if stopping {
        words::STOPPING().to_string()
    } else if sending.sync {
        words::syncing(at, count)
    } else {
        words::uploading(at, count)
    };
    let words =
        column![ui.cut(title, Kind::Name, ui.t.fg), ui.cut(sending.now.name(), Kind::Micro, ui.t.fg_3)];
    let part = if all == 0 { 0.0 } else { sent as f32 / all as f32 };
    let stop = (!stopping).then(|| AppMessage::Uploads(Upload::Stop(id)));
    let line = row![
        container(words).width(Length::FillPortion(2)),
        container(ui.bar(part, Tone::Good)).width(Length::FillPortion(3)),
        ui.text(format::size_of(sent, all), Kind::Small, ui.t.fg_2),
        ui.button(Button::Plain, None, words::STOP(), stop),
    ];
    ui.card(line.spacing(gap::XL).align_y(Alignment::Center)).into()
}

/// Shown while files are held over the page.
pub fn let_go<'a>(app: &'a App, folder: &str) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let here = folder.rsplit('/').find(|name| !name.is_empty()).unwrap_or("/");
    let words = column![
        ui.icon(Icon::Upload, dim::CONTROL, Tone::Plain),
        ui.text(words::LET_GO(), Kind::DialogTitle, ui.t.fg),
        ui.text(words::they_go_to(here), Kind::Plain, ui.t.fg_2),
    ];
    let words = words.spacing(gap::M).align_x(Alignment::Center);
    container(ui.card(words).width(Length::Shrink)).center(Length::Fill).into()
}

/// A long way without its middle: where one is matters more than how one came there.
fn short(mut steps: Vec<(String, String)>) -> Vec<(String, String)> {
    const ENDS: usize = 3;
    if steps.len() > ENDS + 2 {
        let left_out = steps.len() - ENDS;
        // It leads to the folder before the ones that are shown.
        steps[left_out - 1].0 = "…".into();
        steps.drain(1..left_out - 1);
    }
    steps
}

fn way<'a>(app: &'a App, id: u32, live: &'a Live) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let up = above(&live.folder).map(|f| say(Message::Look(id, Some(f))));
    let up = ui.icon_button(Button::Plain, Icon::Up, words::FOLDER_ABOVE(), dim::CONTROL, up);
    let mut crumbs = Row::new().spacing(gap::S).align_y(Alignment::Center);
    let steps = short(way_to(&live.folder));
    let last = steps.len() - 1;
    for (i, (name, path)) in steps.into_iter().enumerate() {
        if i > 0 {
            crumbs = crumbs.push(ui.icon(Icon::Arrow, 12.0, Tone::Quiet));
        }
        crumbs = crumbs.push(if i == last {
            ui.cut(name, Kind::SmallStrong, ui.t.fg)
        } else {
            ui.link(name, say(Message::Look(id, Some(path))))
        });
    }
    let again = Some(say(Message::Look(id, Some(live.folder.clone()))));
    let again = ui.icon_button(Button::Plain, Icon::Refresh, words::LOOK_AGAIN(), dim::CONTROL, again);
    // A path goes from left to right in every language.
    let crumbs = container(turned(crumbs)).width(Length::Fill).clip(true);
    let press = |message| Some(AppMessage::Uploads(message));
    let new = ui.button(Button::Plain, Some(Icon::Plus), words::NEW_FOLDER(), press(Upload::AskFolder(id)));
    let send = ui.button(Button::Plain, Some(Icon::Upload), words::UPLOAD(), press(Upload::Pick(id)));
    // The top is only the list of shared folders.
    let far = app.servers.get(id).is_some_and(|s| s.only_files) && live.folder != "/";
    let far = far.then(|| {
        ui.button(Button::Plain, Some(Icon::Link), words::ADD_LINK_FAR(), press(Upload::AskFar(id)))
    });
    row![up, crumbs, again].push(far).push(new).push(send).spacing(gap::M).align_y(Alignment::Center).into()
}

/// The menu of the chosen files.
pub fn entries(app: &App, id: u32) -> Vec<MenuEntry<AppMessage>> {
    let chosen = app.chosen_entries(id);
    let Some(live) = app.servers.live.get(&id).filter(|_| !chosen.is_empty()) else { return Vec::new() };
    let entry = |icon, words: String, press| MenuEntry { icon, words, press, danger: false, apart: false };
    let mut all = Vec::new();
    if let [one] = chosen.as_slice()
        && matches!(one.kind, What::Folder | What::Link)
    {
        let folder = join(&live.folder, &one.name);
        all.push(entry(Icon::Open, words::OPEN().into(), say(Message::Look(id, Some(folder)))));
    }
    let get = words::several(words::DOWNLOAD(), chosen.len());
    all.push(entry(Icon::Download, get, say(Message::Download(id))));
    let paths: Vec<String> = chosen.iter().map(|e| join(&live.folder, &e.name)).collect();
    let copy = entry(Icon::Copy, words::copy_paths(paths.len()), AppMessage::Copy(paths.join("\n")));
    all.push(MenuEntry { apart: true, ..copy });
    if chosen.len() == 1 {
        let press = AppMessage::Uploads(Upload::AskRename(id));
        all.push(entry(Icon::Edit, words::RENAME().into(), press));
    }
    let away = words::several(words::DELETE_THERE(), chosen.len());
    let away = entry(Icon::Trash, away, AppMessage::Uploads(Upload::AskDelete(id)));
    all.push(MenuEntry { apart: true, danger: true, ..away });
    all
}

pub fn one<'a>(app: &'a App, server: &'a Saved) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let id = server.id;
    let title = column![
        ui.cut(server.name.as_str(), Kind::PageTitle, ui.t.fg),
        ui.cut(words::connected_as(&server.user, &server.host), Kind::Plain, ui.t.fg_2)
    ];
    let edit = Some(say(Message::Ask(Some(id))));
    let edit = ui.button(Button::Plain, Some(Icon::Edit), words::EDIT(), edit);
    let connect = |words| ui.button(Button::Main, Some(Icon::Power), words, Some(say(Message::Connect(id))));
    let (buttons, body) = match app.servers.live.get(&id) {
        Some(live @ Live { status: Status::Open(_), .. }) => {
            let off = Some(say(Message::Disconnect(id)));
            let off = ui.button(Button::Plain, Some(Icon::Power), words::DISCONNECT(), off);
            let safe = match server.kind {
                Protocol::OpenDav => ui.status(Icon::Warn, words::OPEN_DAV(), Tone::Warn),
                kind => ui.status(Icon::Lock, words::encrypted(kind), Tone::Good),
            };
            let count = live.chosen.ids().count();
            let get = (count > 0).then(|| say(Message::Download(id)));
            let says = words::several(words::DOWNLOAD(), count.max(1));
            let get = ui.button(Button::Main, Some(Icon::Download), says, get);
            let trouble = live.trouble.clone().map(|why| ui.notice(why, Tone::Warn));
            let page = Column::new().push(way(app, id, live)).push(trouble).push(table(app, id, live));
            let page = page.push(app.servers.sending.get(&id).map(|sending| uploading(app, id, sending)));
            let tab = |words: &str, part| {
                let press = AppMessage::Console(console::Message::Show(id, part));
                (words.to_string(), live.part == part, press)
            };
            let mut tabs = vec![tab(words::FILES(), Part::Files), tab(words::SYNC(), Part::Sync)];
            // The others need a shell on the server.
            if server.kind == Protocol::Sftp && !server.only_files {
                tabs.extend([
                    tab(words::TERMINAL(), Part::Terminal),
                    tab(words::STATUS(), Part::Status),
                    tab(words::DOCKER(), Part::Docker),
                    tab(words::SPACE_USED(), Part::Space),
                ]);
            }
            let tabs = ui.choice(tabs);
            let mut buttons = vec![safe, edit, off];
            let page = match live.part {
                Part::Terminal => console::view(app, id),
                Part::Status => health::status(app, id),
                Part::Docker => health::docker(app, id),
                Part::Space => health::space(app, id),
                Part::Sync => sync::view(app, server),
                Part::Files => {
                    buttons.push(get);
                    page.spacing(gap::PAGE).into()
                }
            };
            (buttons, Column::new().push(tabs).push(page).spacing(gap::PAGE).into())
        }
        Some(Live { status: Status::Opening, .. }) => {
            (vec![edit], ui.empty(Icon::Server, words::CONNECTING(), server.host.as_str(), Vec::new()))
        }
        Some(Live { status: Status::Failed(why), .. }) => {
            let again = vec![connect(words::TRY_AGAIN())];
            (vec![edit], ui.empty(Icon::Warn, words::NOT_CONNECTED(), why.as_str(), again))
        }
        _ => {
            let empty = ui.empty(
                Icon::Server,
                words::NOT_OPEN(),
                words::NOT_OPEN_SUB(),
                vec![connect(words::CONNECT())],
            );
            (vec![edit], empty)
        }
    };
    let buttons = Row::with_children(buttons).spacing(gap::M).align_y(Alignment::Center);
    let page = column![
        ui.crumbs(words::SERVERS(), AppMessage::Go(Page::Servers), server.name.clone()),
        ui.between(title.spacing(gap::HAIR), buttons),
        body
    ];
    ui.still_page(page.spacing(gap::PAGE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z23_a_long_way_keeps_its_end() {
        let names = |folder: &str| {
            let steps = short(way_to(folder));
            steps.into_iter().map(|(name, path)| format!("{name}={path}")).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(names("/a/b/c/d"), "/=/ a=/a b=/a/b c=/a/b/c d=/a/b/c/d");
        assert_eq!(names("/a/b/c/d/e"), "/=/ …=/a/b c=/a/b/c d=/a/b/c/d e=/a/b/c/d/e");
        assert_eq!(names("/"), "/=/");
    }
}
