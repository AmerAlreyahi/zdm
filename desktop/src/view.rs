//! The window as a whole: sidebar, page, and what lies above them.
use iced::Element;
use iced::widget::stack;
use zdm_protocol::{Download, State};
use zdm_ui_kit::{Folds, Icon, Inert, Line, Mark, MenuEntry, Nav, Shell, Twig, turned};

use crate::app::{App, Message, Page};
use crate::kinds::Category;
use crate::prefs::Branch;
use crate::{dialogs, format, list, look, one, server_view, updates, words};

pub fn view(app: &App) -> Element<'_, Message> {
    let page = match app.page {
        Page::List(category) => list::view(app, category),
        Page::Queue(_) => list::view(app, None),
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

/// Lines below a line of the sidebar, unless somebody closed it.
fn hang<'a>(
    app: &App,
    mut nav: Nav<'a, Message>,
    branch: Branch,
    below: Vec<Twig<'a, Message>>,
) -> Nav<'a, Message> {
    if !below.is_empty() {
        let open = !app.prefs.folded.contains(&branch);
        let label = if open { words::FOLD() } else { words::UNFOLD() };
        nav.folds = Some(Folds { open, label, press: Message::Fold(branch) });
        nav.below = below;
    }
    nav
}

/// Everything, and each kind of file below it.
fn downloads(app: &App) -> Nav<'_, Message> {
    let of = |category| app.list.iter().filter(|d| Category::of(&d.name) == category).count();
    let kinds = Category::ALL.map(|c| {
        let here = Page::List(Some(c));
        let mark = Mark::Icon(c.icon());
        let end = Some(of(c).to_string());
        Twig { mark, label: c.name(), end, on: app.page == here, press: Message::Go(here) }
    });
    let open = app.list.iter().filter(|d| d.state != State::Done).count();
    let on = matches!(app.page, Page::List(None) | Page::One(_));
    let mut nav = Nav::new(Icon::Download, words::DOWNLOADS(), on, Message::Go(Page::List(None)));
    nav.badge = (open > 0).then_some(open);
    hang(app, nav, Branch::Downloads, kinds.into())
}

/// Each queue with the hour it starts.
fn queues(app: &App) -> Nav<'_, Message> {
    let all = app.settings.queues.iter().map(|q| {
        let here = Page::Queue(q.id);
        let end = Some(format::hour_and_minute(q.from));
        Twig {
            mark: Mark::Icon(Icon::Moon),
            label: &q.name,
            end,
            on: app.page == here,
            press: Message::Go(here),
        }
    });
    let all: Vec<_> = all.collect();
    // They have no page together.
    let press = if all.is_empty() { Message::AskQueue(None) } else { Message::Fold(Branch::Queues) };
    let mut nav = Nav::new(Icon::Timer, words::QUEUES(), false, press);
    nav.add = Some((words::ADD_QUEUE(), Message::AskQueue(None)));
    hang(app, nav, Branch::Queues, all)
}

/// Each server, and whether it is open.
fn servers(app: &App) -> Nav<'_, Message> {
    let all = app.servers.all.iter().map(|s| {
        let here = Page::Server(s.id);
        let (tone, says) = server_view::dot(app.servers.live.get(&s.id));
        Twig {
            mark: Mark::Dot(tone, says),
            label: &s.name,
            end: None,
            on: app.page == here,
            press: Message::Go(here),
        }
    });
    let here = app.page == Page::Servers;
    let nav = Nav::new(Icon::Server, words::SERVERS(), here, Message::Go(Page::Servers));
    hang(app, nav, Branch::Servers, all.collect())
}

fn frame(app: &App) -> Shell<'_, Message> {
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
    let mut nav = vec![downloads(app), queues(app)];
    // Who wants a download manager only never sees a server.
    if app.prefs.servers {
        nav.push(servers(app));
    }
    let settings = Message::Go(Page::Settings);
    Shell {
        name: words::APP(),
        search: &app.search,
        search_hint: words::SEARCH(),
        on_search: Box::new(Message::Search),
        nav,
        foot: vec![Nav::new(Icon::Gear, words::SETTINGS(), app.page == Page::Settings, settings)],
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
        gradient: app.prefs.gradient,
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
