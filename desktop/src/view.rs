//! The window as a whole: sidebar, page, and what lies above them.
use iced::Element;
use iced::widget::stack;
use zdm_protocol::{Download, State};
use zdm_ui_kit::{Icon, Inert, Line, MenuEntry, Nav, Shell, turned};

use crate::app::{App, Message, Page};
use crate::kinds::Category;
use crate::{dialogs, format, list, look, one, server_view, updates, words};

pub fn view(app: &App) -> Element<'_, Message> {
    let page = match app.page {
        Page::List(category) => list::view(app, category),
        Page::One(id) => app.get(id).map_or_else(|| list::view(app, None), |d| one::view(app, d)),
        Page::Servers => server_view::all(app),
        Page::Server(id) => {
            app.servers.get(id).map_or_else(|| server_view::all(app), |s| server_view::one(app, s))
        }
        Page::Settings => look::view(app),
    };
    let still = app.dialog.is_some() || app.menu.is_some();
    let window = Inert { content: app.ui.shell(frame(app), page), still };
    stack![window]
        .push(
            app.menu
                .as_ref()
                .map(|menu| app.ui.menu(menu.at, app.size, Message::CloseMenu, menu.marked, entries(app))),
        )
        .push(
            app.drop_place().filter(|_| app.files_over).map(|(_, folder)| server_view::let_go(app, &folder)),
        )
        .push(app.dialog.as_ref().map(|dialog| turned(dialogs::view(app, dialog))))
        .push(app.notice.clone().map(|why| turned(app.ui.toast(why, words::CLOSE(), Message::CloseNotice))))
        .into()
}

fn frame(app: &App) -> Shell<'_, Message> {
    let of = |category| app.list.iter().filter(|d| Category::of(&d.name) == category).count();
    let kinds = Category::ALL.map(|c| {
        let here = Page::List(Some(c));
        (c.name(), Some(of(c)), app.page == here, Message::Go(here))
    });
    let open = app.list.iter().filter(|d| d.state != State::Done).count();
    let speed = format::total(app.list.iter().map(|d| d.speed));
    let runs = app.list.iter().any(App::runs);
    let (value, unit) = format::speed(speed);
    let line = Line {
        values: if runs { app.history.all.iter().copied().collect() } else { Vec::new() },
        bands: 0,
        dot: runs,
        most: None,
    };
    let limit = app.settings.down_limit;
    let below = match (runs, limit) {
        (false, _) => words::NOTHING_RUNS().to_string(),
        (true, 0) => words::NO_LIMIT().to_string(),
        (true, limit) => words::limit(&format::speed_line(limit)),
    };
    let servers = app.servers.all.iter().map(|s| {
        let here = Page::Server(s.id);
        (s.name.as_str(), None, app.page == here, Message::Go(here))
    });
    Shell {
        name: words::APP(),
        search: &app.search,
        search_hint: words::SEARCH(),
        on_search: Box::new(Message::Search),
        nav: vec![
            Nav {
                icon: Icon::Download,
                label: words::DOWNLOADS(),
                count: (open > 0).then_some(open),
                on: matches!(app.page, Page::List(None) | Page::One(_)),
                press: Message::Go(Page::List(None)),
                below: kinds.into(),
            },
            Nav {
                icon: Icon::Server,
                label: words::SERVERS(),
                count: None,
                on: app.page == Page::Servers,
                press: Message::Go(Page::Servers),
                below: servers.collect(),
            },
        ],
        foot: vec![Nav {
            icon: Icon::Gear,
            label: words::SETTINGS(),
            count: None,
            on: app.page == Page::Settings,
            press: Message::Go(Page::Settings),
            below: Vec::new(),
        }],
        speed: (value, unit, line, below),
        ask: updates::ask(app),
        drag: Message::Drag,
        buttons: [
            (words::MINIMISE(), Message::Minimise),
            (words::MAXIMISE(), Message::Maximise),
            (words::CLOSE(), Message::Close),
        ],
        on_resize: Message::Edge,
        width: app.size.width,
    }
}

/// The menu of the chosen rows.
pub fn entries(app: &App) -> Vec<MenuEntry<Message>> {
    if let Page::Server(id) = app.page {
        return server_view::entries(app, id);
    }
    let chosen = app.chosen_downloads();
    let ids = |fits: &dyn Fn(&Download) -> bool| -> Vec<_> {
        chosen.iter().filter(|d| fits(d)).map(|d| d.id).collect()
    };
    let entry = |icon, words: String, press| MenuEntry { icon, words, press, danger: false, apart: false };
    let (run, rest) = (ids(&App::runs), ids(&list::can_go_on));
    let mut all = Vec::new();
    if let [one] = chosen.as_slice()
        && app.page != Page::One(one.id)
    {
        all.push(entry(Icon::Open, words::OPEN().into(), Message::Go(Page::One(one.id))));
    }
    if !run.is_empty() {
        all.push(entry(Icon::Pause, words::several(words::PAUSE(), run.len()), Message::Pause(run)));
    }
    if !rest.is_empty() {
        all.push(entry(Icon::Play, words::several(words::RESUME(), rest.len()), Message::Resume(rest)));
    }
    if let [one] = chosen.as_slice() {
        if list::link_expired(one) {
            all.push(entry(Icon::Link, words::PASTE_LINK().into(), Message::AskNewLink(one.id)));
        }
        all.push(entry(Icon::Folder, words::SHOW_FOLDER().into(), Message::ShowFolder(one.id)));
    }
    // Finished ones have nothing left to wait for.
    let open: Vec<_> = chosen.iter().filter(|d| d.state != State::Done).collect();
    let elsewhere = app.settings.queues.iter().filter(|q| open.iter().any(|d| d.queue != Some(q.id)));
    let open_ids = || open.iter().map(|d| d.id).collect::<Vec<_>>();
    let mut moves: Vec<_> = elsewhere
        .map(|q| entry(Icon::Timer, words::move_to(&q.name), Message::PutIn(open_ids(), Some(q.id))))
        .collect();
    if open.iter().any(|d| d.queue.is_some()) {
        moves.push(entry(Icon::Play, words::OUT_OF_QUEUE().into(), Message::PutIn(open_ids(), None)));
    }
    if let Some(first) = moves.first_mut() {
        first.apart = true;
    }
    all.extend(moves);
    let links: Vec<&str> = chosen.iter().map(|d| d.url.as_str()).collect();
    let copy = entry(Icon::Copy, words::copy_links(links.len()), Message::Copy(links.join("\n")));
    all.push(MenuEntry { apart: true, ..copy });
    let away =
        entry(Icon::Trash, words::several(words::REMOVE(), chosen.len()), Message::AskRemove(ids(&|_| true)));
    all.push(MenuEntry { apart: true, danger: true, ..away });
    all
}
