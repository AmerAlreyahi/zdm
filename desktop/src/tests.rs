//! Uses the window like a person: clicks on what can be read, then looks at what changed.
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::{Event, Size, mouse};
use zdm_protocol::{Id, Probe, State};

use crate::app::{App, Filter, Message, Page};
use crate::dialogs::{Dialog, Message as Ask};
use crate::sample::Sample;
use crate::screens::{app, open, tell};

fn start() -> App {
    app(Sample::new(), Size::new(1440.0, 956.0), false)
}

/// Do something in the window and let the app answer.
fn act(app: &mut App, what: impl FnOnce(&mut iced_test::Simulator<'_, Message>)) {
    let mut ui = open(app);
    what(&mut ui);
    let messages: Vec<Message> = ui.into_messages().collect();
    messages.into_iter().for_each(|m| tell(app, m));
}

fn click(app: &mut App, words: &str) {
    act(app, |ui| {
        ui.click(words).unwrap();
    });
}

fn chosen(app: &App) -> Vec<u64> {
    app.chosen.ids().map(|id| id.0).collect()
}

fn key(app: &mut App, key: Key, modifiers: Modifiers) {
    tell(app, Message::Key(key, modifiers));
}

#[test]
fn rows_are_chosen_by_click_ctrl_and_shift() {
    let mut app = start();
    assert_eq!(chosen(&app), [1], "the first one when it opens");
    click(&mut app, "blender-5.0-linux-x64.tar.xz");
    assert_eq!(chosen(&app), [2]);
    let held = |app: &mut App, keys: Modifiers, words: &str| {
        act(app, |ui| {
            ui.simulate([Event::Keyboard(keyboard::Event::ModifiersChanged(keys))]);
            ui.click(words).unwrap();
        });
    };
    held(&mut app, Modifiers::COMMAND, "nasa-earth-2026-8k.mp4");
    assert_eq!(chosen(&app), [2, 5]);
    held(&mut app, Modifiers::SHIFT, "release-build.zip");
    assert_eq!(chosen(&app), [4, 5]);
    key(&mut app, Key::Character("a".into()), Modifiers::COMMAND);
    assert_eq!(chosen(&app).len(), 7);
    key(&mut app, Key::Named(Named::Escape), Modifiers::empty());
    assert!(chosen(&app).is_empty());
}

#[test]
fn right_click_opens_the_menu_and_it_works() {
    let mut app = start();
    act(&mut app, |ui| {
        let at = ui.find("release-build.zip").unwrap();
        ui.point_at(at.bounds().center());
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))]);
    });
    assert_eq!(chosen(&app), [4]);
    assert!(app.menu.is_some());
    click(&mut app, "Remove");
    assert!(app.menu.is_none(), "it closes by itself");
    assert!(matches!(&app.dialog, Some(Dialog::Remove { ids, delete: false }) if *ids == [Id(4)]));
    click(&mut app, "Remove the download");
    assert!(app.dialog.is_none() && app.get(Id(4)).is_none());
}

#[test]
fn nothing_behind_a_dialog_can_be_pressed() {
    let mut app = start();
    let place = open(&app).find("Pause all").unwrap().bounds().center();
    click(&mut app, "Add a link");
    assert!(matches!(app.dialog, Some(Dialog::Add(_))));
    act(&mut app, |ui| {
        assert!(ui.find("Pause all").is_err(), "not with the keyboard");
        ui.point_at(place);
        ui.simulate(iced_test::simulator::click());
    });
    assert!(app.list.iter().any(|d| d.state == State::Running));
    key(&mut app, Key::Named(Named::Delete), Modifiers::empty());
    assert!(matches!(app.dialog, Some(Dialog::Add(_))));
    key(&mut app, Key::Named(Named::Escape), Modifiers::empty());
    assert!(app.dialog.is_none());
}

#[test]
fn a_link_is_asked_about_and_added() {
    let mut app = start();
    let found = |name: &str| Ok(Probe { name: name.into(), size: Some(9), resumable: true });
    tell(&mut app, Message::AskAdd);
    let ready = |app: &App| match &app.dialog {
        Some(Dialog::Add(add)) => add.ready(app.now()),
        _ => None,
    };
    tell(&mut app, Message::Dialog(Ask::Link("https://example.com/old.zip".into())));
    tell(&mut app, Message::Dialog(Ask::Link(" https://example.com/new.iso ".into())));
    tell(&mut app, Message::Dialog(Ask::Answered(1, found("old.zip"))));
    assert_eq!(ready(&app), None, "a late answer about another link");
    tell(&mut app, Message::Dialog(Ask::Answered(2, found("new.iso"))));
    let new = ready(&app).unwrap();
    assert_eq!((new.url.as_str(), new.name.as_str()), ("https://example.com/new.iso", "new.iso"));
    assert!(new.folder.ends_with("Programs"), "{}", new.folder);
    assert_eq!((new.connections, new.start_at, new.sha256), (8, None, None));

    tell(&mut app, Message::Dialog(Ask::Checksum("abc".into())));
    assert_eq!(ready(&app), None, "half a checksum");
    tell(&mut app, Message::Dialog(Ask::Checksum("AB".repeat(32))));
    tell(&mut app, Message::Dialog(Ask::Tonight(true)));
    let new = ready(&app).unwrap();
    assert_eq!(new.sha256, Some("ab".repeat(32)));
    assert!(new.start_at.is_some_and(|at| at > app.now()));

    tell(&mut app, Message::Dialog(Ask::Added(Err("The disk is full".into()))));
    assert!(matches!(&app.dialog, Some(Dialog::Add(add)) if add.error.is_some()), "it stays to try again");
    tell(&mut app, Message::Dialog(Ask::Added(Ok(Id(7)))));
    assert!(app.dialog.is_none());
    assert_eq!(chosen(&app), [7]);
}

#[test]
fn search_filters_and_pages() {
    let mut app = start();
    let names = |app: &App| app.shown().iter().map(|d| d.id.0).collect::<Vec<_>>();
    click(&mut app, "Finished, 38");
    assert_eq!(app.filter, Filter::Finished);
    assert!(chosen(&app).is_empty(), "what can't be seen isn't chosen");
    tell(&mut app, Message::Search("UBUNTU iso".into()));
    assert_eq!(names(&app), [1], "the search looks everywhere");
    tell(&mut app, Message::Go(Page::Settings));
    tell(&mut app, Message::Go(Page::List(None)));
    tell(&mut app, Message::Filter(Filter::Waiting));
    assert_eq!(names(&app), [5, 7]);
    tell(&mut app, Message::Go(Page::One(Id(5))));
    app.engine.remove(Id(5), false);
    tell(&mut app, Message::Tick);
    assert_eq!(app.page, Page::List(None), "its download is gone");
}
