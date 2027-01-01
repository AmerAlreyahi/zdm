//! Uses the window like a person. The numbers of the sample: 1 ubuntu, 2 blender, 3 site-backup, 4 release-build
//! run, 5 nasa is paused, 6 stm32h7 needs a link, 7 gutenberg waits for the night, from 100 on they are done.
use iced::keyboard::Key;
use iced::keyboard::Modifiers;
use iced::keyboard::key::{Code, Named};
use iced::{Event, Point, Size, window};
use zdm_protocol::{Id, Probe, Problem, Settings, State};

use crate::app::{App, Filter, Message, Page};
use crate::dialogs::{Dialog, Message as Ask};
use crate::engine::Engine;
use crate::prefs::Dock;
use crate::sample::Sample;
use crate::stage::Stage;
use crate::words;

const BLENDER: &str = "blender-5.0-linux-x64.tar.xz";
const NASA: &str = "nasa-earth-2026-8k.mp4";
const RELEASE: &str = "release-build.zip";

fn stage() -> Stage {
    Stage::new(Sample::new())
}

fn pause_button_of(stage: &mut Stage, name: &str) -> Point {
    // At the end of the row, under the last column.
    let row = stage.find(name).unwrap().center();
    Point::new(1022.0, row.y)
}

fn finish(stage: &mut Stage, id: u64) {
    stage.sample.edit(Id(id), |d| {
        d.state = State::Done;
        d.speed = 0;
        d.parts.iter_mut().for_each(|p| (p.done, p.speed) = (p.end - p.start, 0));
    });
    stage.tell(Message::Tick);
}

#[test]
fn a_finger_on_a_button_stays_on_its_row() {
    let mut s = stage();
    // Something stays chosen, or the summary would go and the buttons with it.
    s.click("site-backup-2026-12-24");
    let place = pause_button_of(&mut s, BLENDER);
    s.point_at(place);
    s.down();
    // The row above leaves the list, and the third one moves under the pointer.
    finish(&mut s, 1);
    s.up();
    assert_eq!(s.get(3).state, State::Running, "nobody pressed this one");
    // The pressed one is no longer under the pointer, so nothing happens to it either.
    assert_eq!(s.get(2).state, State::Running);
}

#[test]
fn enter_after_a_click_belongs_to_the_clicked_row() {
    let mut s = stage();
    let place = pause_button_of(&mut s, BLENDER);
    s.point_at(place);
    s.down();
    s.up();
    assert_eq!(s.get(2).state, State::Paused);
    finish(&mut s, 1);
    s.key(Named::Enter);
    assert_eq!((s.get(2).state, s.get(3).state), (State::Running, State::Running), "the same button again");
}

#[test]
fn ctrl_and_shift_are_known_to_the_window() {
    let mut s = stage();
    assert_eq!(s.chosen(), [1], "the first one when it opens");
    s.click(BLENDER);
    assert_eq!(s.chosen(), [2]);
    s.hold(Modifiers::COMMAND);
    s.click(BLENDER);
    s.click(BLENDER);
    s.click(NASA);
    assert_eq!(s.chosen(), [2, 5], "held once for both rows");
    s.hold(Modifiers::SHIFT);
    s.click(RELEASE);
    assert_eq!(s.chosen(), [4, 5]);
    // Ctrl is let go while a dialog is open.
    s.hold(Modifiers::COMMAND);
    s.stroke(Key::Character("n".into()), Code::KeyN);
    assert!(matches!(s.app.dialog, Some(Dialog::Add(_))));
    s.hold(Modifiers::empty());
    s.click("Cancel");
    s.click("site-backup-2026-12-24");
    assert_eq!(s.chosen(), [3]);
    // Or in another window.
    s.hold(Modifiers::COMMAND);
    s.event(Event::Window(window::Event::Unfocused));
    s.click(NASA);
    assert_eq!(s.chosen(), [5]);
}

#[test]
fn shortcuts_work_on_any_keyboard() {
    let mut s = stage();
    s.hold(Modifiers::COMMAND);
    // Ctrl A on an Arabic layout, then with Caps Lock.
    s.stroke(Key::Character("ش".into()), Code::KeyA);
    assert_eq!(s.chosen().len(), 7);
    s.hold(Modifiers::empty());
    s.key(Named::Escape);
    assert!(s.chosen().is_empty());
    s.hold(Modifiers::COMMAND);
    s.stroke(Key::Character("A".into()), Code::KeyA);
    assert_eq!(s.chosen().len(), 7);
    s.hold(Modifiers::COMMAND | Modifiers::ALT);
    s.stroke(Key::Character("n".into()), Code::KeyN);
    assert!(s.app.dialog.is_none(), "AltGr writes a letter");
}

#[test]
fn keys_belong_to_the_field_somebody_writes_in() {
    let mut s = stage();
    s.click("Find");
    s.write("n");
    let chosen = s.chosen();
    s.key(Named::ArrowDown);
    s.key(Named::Enter);
    assert_eq!((s.app.page, s.chosen()), (Page::List(None), chosen));
    s.write("asa");
    assert_eq!(s.app.find, "nasa", "the cursor is still there");
    s.click(NASA);
    s.key(Named::Enter);
    assert_eq!(s.app.page, Page::One(Id(5)), "and now they belong to the list");
}

#[test]
fn arrow_keys_bring_the_row_into_view() {
    let mut s = stage();
    s.tell(Message::Filter(Filter::Finished));
    assert!(s.find("6-krita-6.0-x64.appimage").is_some());
    let last = s.app.shown().last().unwrap().name.clone();
    s.key(Named::ArrowUp);
    assert_eq!(s.chosen(), [137]);
    let end = s.find(&last).expect("the last row is in view");
    assert!(end.y > 800.0, "at the lower end: {end:?}");
    s.key(Named::ArrowUp);
    assert_eq!(s.find(&last), Some(end), "one step inside the view moves nothing");
}

#[test]
fn the_summary_comes_and_goes_without_moving_the_list() {
    let mut s = stage();
    s.tell(Message::Filter(Filter::Finished));
    s.key(Named::ArrowUp);
    let last = s.app.shown().last().unwrap().name.clone();
    let place = |s: &mut Stage| s.find(&last).map(|r| r.y);
    let before = place(&mut s);
    assert!(before.is_some());
    s.key(Named::Escape);
    assert!(s.chosen().is_empty());
    assert_eq!(place(&mut s), before);
    s.click(&last);
    assert_eq!(place(&mut s), before);
    s.tell(Message::Dock(Dock::Off));
    assert_eq!(place(&mut s), before);
}

#[test]
fn a_right_click_opens_the_menu_and_it_works() {
    let mut s = stage();
    s.right_click(RELEASE);
    assert_eq!(s.chosen(), [4]);
    s.click("Remove");
    assert!(s.app.menu.is_none(), "it closes by itself");
    assert!(matches!(&s.app.dialog, Some(Dialog::Remove { ids, .. }) if *ids == [Id(4)]));
    s.click("Remove the download");
    assert!(s.app.dialog.is_none() && s.app.get(Id(4)).is_none());
}

#[test]
fn a_menu_closes_when_its_downloads_change() {
    let mut s = stage();
    s.right_click(BLENDER);
    s.tell(Message::Tick);
    assert!(s.app.menu.is_some());
    s.sample.edit(Id(3), |d| d.state = State::Paused);
    s.tell(Message::Tick);
    assert!(s.app.menu.is_some(), "another one");
    s.sample.edit(Id(2), |d| d.state = State::Paused);
    s.tell(Message::Tick);
    assert!(s.app.menu.is_none(), "Pause would become Resume under the pointer");
    s.right_click(BLENDER);
    finish(&mut s, 2);
    assert!(s.chosen().is_empty() && s.app.menu.is_none());
    s.tell(Message::Copy(String::new()));
    assert!(!s.asked.iter().any(|a| a.contains("Clipboard")), "{:?}", s.asked);
}

#[test]
fn the_menu_works_with_the_keyboard() {
    let mut s = stage();
    s.click(BLENDER);
    s.key(Named::ContextMenu);
    let marked = |s: &Stage| s.app.menu.as_ref().and_then(|m| m.marked);
    assert_eq!(marked(&s), Some(0));
    s.key(Named::ArrowDown);
    s.key(Named::Enter);
    assert_eq!(s.get(2).state, State::Paused, "Open, then Pause");
    s.key(Named::ContextMenu);
    s.key(Named::ArrowUp);
    s.key(Named::Escape);
    assert!(s.app.menu.is_none());
    assert_eq!(s.chosen(), [2], "Escape closed only the menu");
    s.key(Named::Escape);
    assert!(s.chosen().is_empty());
}

#[test]
fn nothing_behind_a_dialog_can_be_pressed() {
    let mut s = stage();
    let place = s.find("Pause all").unwrap().center();
    s.click("Add a link");
    s.point_at(place);
    s.down();
    s.up();
    assert_eq!(s.get(1).state, State::Running);
    s.key(Named::Delete);
    assert!(matches!(s.app.dialog, Some(Dialog::Add(_))));
    s.key(Named::Escape);
    assert!(s.app.dialog.is_none(), "at once, also with the cursor in a field");
}

fn found(name: &str) -> Result<Probe, String> {
    Ok(Probe { name: name.into(), size: Some(9), resumable: true })
}

fn ready(app: &App) -> Option<zdm_protocol::New> {
    if let Some(Dialog::Add(add)) = &app.dialog { add.ready() } else { None }
}

#[test]
fn a_link_is_asked_about_and_added() {
    let mut s = stage();
    s.click("Add a link");
    s.write("https://example.com/new.iso");
    let new = ready(&s.app).expect("the sample has answered");
    assert_eq!((new.url.as_str(), new.name.as_str()), ("https://example.com/new.iso", "new.iso"));
    assert!(new.folder.ends_with("Programs"), "{}", new.folder);
    assert_eq!((new.connections, new.start_at, new.sha256), (8, None, None));

    let number = s.app.dialog_number;
    s.tell(Message::Dialog(number, Ask::Answered(1, found("old.zip"))));
    assert_eq!(ready(&s.app).unwrap().name, "new.iso", "a late answer about an older link");
    s.tell(Message::Dialog(number, Ask::Checksum("abc".into())));
    assert_eq!(ready(&s.app), None, "half a checksum");
    s.tell(Message::Dialog(number, Ask::Checksum("AB".repeat(32))));
    s.click("Night");
    let new = ready(&s.app).unwrap();
    assert_eq!(new.sha256, Some("ab".repeat(32)));
    assert_eq!(new.queue, Some(1));

    s.tell(Message::Dialog(number, Ask::Added(Err("The disk is full.".into()))));
    assert!(s.find("The disk is full.").is_some(), "it stays, to try again");
    s.click("Download");
    assert!(s.app.dialog.is_none());
    assert_eq!(s.chosen(), [138]);
}

#[test]
fn a_late_answer_never_lands_in_another_dialog() {
    let mut s = stage();
    s.click("Add a link");
    s.write("https://example.com/one.iso");
    let old = s.app.dialog_number;
    let adding = s.begin(Message::Dialog(old, Ask::Send));
    s.key(Named::Escape);
    s.tell(Message::AskNewLink(Id(6)));
    s.run(adding);
    assert!(matches!(s.app.dialog, Some(Dialog::NewLink { .. })), "the new dialog stays");
    assert!(s.app.get(Id(138)).is_some(), "and the download is in the list");
    s.tell(Message::Dialog(old, Ask::Added(Err("The disk is full.".into()))));
    assert!(matches!(&s.app.dialog, Some(Dialog::NewLink { error: None, .. })));
    assert_eq!(s.app.notice.as_deref(), Some("The disk is full."));

    // The same kind of dialog, opened again.
    s.tell(Message::AskAdd);
    let old = s.app.dialog_number;
    s.tell(Message::AskAdd);
    s.tell(Message::Dialog(s.app.dialog_number, Ask::Link("https://example.com/two.iso".into())));
    s.tell(Message::Dialog(old, Ask::Answered(1, found("wrong.zip"))));
    assert_eq!(ready(&s.app).unwrap().name, "two.iso");
    s.tell(Message::CloseDialog);
    s.app.notice = None;
    s.tell(Message::Dialog(old, Ask::Linked(Err("Gone.".into()))));
    assert_eq!(s.app.notice.as_deref(), Some("Gone."));
}

#[test]
fn a_site_that_does_not_answer_can_be_asked_again_or_ignored() {
    let mut s = stage();
    s.click("Add a link");
    let number = s.app.dialog_number;
    let asking = s.begin(Message::Dialog(number, Ask::Link("https://example.com/film.mp4?x=1".into())));
    assert_eq!(ready(&s.app), None, "still asking");
    s.tell(Message::Dialog(number, Ask::Answered(1, Err("No answer.".into()))));
    let new = ready(&s.app).expect("it can be added all the same");
    assert_eq!(new.name, "", "the engine finds a name");
    assert!(new.folder.ends_with("Video"));
    drop(asking);
    s.click("Try again");
    assert_eq!(ready(&s.app).unwrap().name, "film.mp4?x=1", "the sample's answer");
}

#[test]
fn writing_a_folder_goes_on_when_the_site_answers() {
    let mut s = stage();
    s.click("Add a link");
    s.tell(Message::Dialog(s.app.dialog_number, Ask::Link("https://example.com/a.iso".into())));
    let Some(Dialog::Add(add)) = &s.app.dialog else { panic!() };
    // Windows joins it with a backslash.
    let folder = add.folder.clone();
    s.click(&folder);
    s.write("X");
    let number = s.app.dialog_number;
    s.tell(Message::Dialog(number, Ask::Answered(1, Err("No answer.".into()))));
    s.write("Y");
    let Some(Dialog::Add(add)) = &s.app.dialog else { panic!() };
    assert!(add.folder.contains("XY"), "{}", add.folder);
}

#[test]
fn only_finished_files_can_be_deleted_too() {
    let mut s = stage();
    s.tell(Message::AskRemove(vec![Id(5)]));
    assert!(s.find("Also delete the finished file, 391 MB").is_none());
    assert!(s.find("It isn’t finished. The 408 MB that are here will be deleted.").is_some());
    s.click("Cancel");

    s.tell(Message::AskRemove(vec![Id(2), Id(5), Id(100)]));
    assert!(s.find("Also delete the finished file, 391 MB").is_some());
    s.tell(Message::Dialog(s.app.dialog_number, Ask::Delete(true)));
    // One arrives while the question is on the screen.
    finish(&mut s, 2);
    s.click("Remove 3 downloads");
    let removed = s.sample.removed.lock().unwrap().clone();
    assert_eq!(removed, [(Id(2), false), (Id(5), false), (Id(100), true)]);

    s.tell(Message::AskRemove(vec![Id(1)]));
    finish(&mut s, 1);
    assert!(s.find(words::REMOVE_ARRIVED()).is_some());
}

#[test]
fn an_empty_folder_becomes_the_usual_one() {
    let sample = Sample::new();
    sample.set_settings(Settings::default());
    let mut s = Stage::new(sample);
    let folder = s.app.settings.folder.clone();
    assert!(std::path::Path::new(&folder).is_absolute(), "{folder}");
    assert_eq!(s.sample.settings().folder, folder, "the engine knows it too");
    s.click("Add a link");
    s.write("https://example.com/a.iso");
    assert!(ready(&s.app).unwrap().folder.starts_with(&folder));
    let mut nowhere = Dialog::add(&Settings::default(), true);
    if let Dialog::Add(add) = &mut nowhere {
        add.answer = crate::dialogs::Answer::Found(found("a.iso").unwrap());
        assert_eq!(add.ready(), None, "never a folder without a beginning");
    }
}

#[test]
fn searches_and_tabs_work_together() {
    let mut s = stage();
    s.click("Finished, 38");
    assert!(s.chosen().is_empty(), "what can't be seen isn't chosen");
    s.click("Search downloads");
    s.write("example");
    assert_eq!(s.app.filter, Filter::All, "a new search looks everywhere");
    assert_eq!(s.shown().len(), 41, "three that are open and 38 finished ones");
    s.click("Needs you, 1");
    assert_eq!(s.shown(), [6], "a tab narrows the results");
    s.write("s");
    s.tell(Message::Search(String::new()));
    s.tell(Message::Filter(Filter::All));

    s.tell(Message::Find("KRITA".into()));
    assert!(s.shown().contains(&100), "Find sees finished ones in All");
    s.tell(Message::Filter(Filter::Running));
    assert!(s.shown().is_empty(), "and only the tab elsewhere");
    assert!(s.find("All, 7").is_some() && s.find("Finished, 7").is_some(), "the tabs count what was found");
}

#[test]
fn a_file_of_unknown_size_is_never_complete() {
    let mut s = stage();
    s.sample.edit(Id(2), |d| {
        d.size = None;
        d.parts.truncate(1);
        // The engine ends such a part where it has come to.
        d.parts[0].end = d.parts[0].start + d.parts[0].done;
    });
    s.tell(Message::Tick);
    s.click(BLENDER);
    assert_eq!(crate::parts::working(s.get(2)), 1);
    s.click("Connections");
    assert!(s.find("100%").is_none_or(|r| r.y < 500.0), "only on the scale");
    s.tell(Message::Go(Page::One(Id(2))));
    assert!(s.find("1 part").is_some() && s.find("100%").is_none());
    s.sample.edit(Id(2), |d| d.state = State::Paused);
    s.tell(Message::Tick);
    assert_eq!(crate::parts::working(s.get(2)), 0, "nothing comes while it rests");
}

#[test]
fn a_download_before_its_first_byte() {
    let mut s = stage();
    s.sample.edit(Id(7), |d| (d.parts, d.size) = (Vec::new(), None));
    s.tell(Message::Go(Page::One(Id(7))));
    s.tell(Message::Tick);
    assert!(s.find("0 parts").is_none() && s.find(words::NOT_BEGUN()).is_some());
}

#[test]
fn wishes_end_with_their_download() {
    let mut s = stage();
    for id in [2, 5] {
        s.tell(Message::OpenWhenDone(Id(id), true));
    }
    s.app.engine.remove(Id(2), false);
    s.tell(Message::Tick);
    assert_eq!(s.app.prefs.open_folder.iter().copied().collect::<Vec<_>>(), [5]);
}

#[test]
fn trouble_is_said_in_calm_words() {
    let mut s = stage();
    s.sample.edit(Id(1), |d| d.path = "nowhere/at/all.iso".into());
    s.tell(Message::Tick);
    s.tell(Message::ShowFolder(Id(1)));
    assert_eq!(s.app.notice.as_deref(), Some(words::NO_FOLDER()));
    s.tell(Message::OpenPage("file:///etc/passwd".into()));
    assert_eq!(s.app.notice.as_deref(), Some(words::NO_PAGE()));
}

#[test]
fn numbers_from_a_site_can_be_nonsense() {
    let mut s = stage();
    for id in [1, 2] {
        s.sample.edit(Id(id), |d| {
            (d.size, d.speed) = (Some(u64::MAX), 1);
            d.problem = Some(Problem::NoSpace { needed: u64::MAX, free: 0 });
        });
    }
    s.tell(Message::Tick);
    s.hold(Modifiers::COMMAND);
    s.stroke(Key::Character("a".into()), Code::KeyA);
    s.tell(Message::Go(Page::One(Id(1))));
    assert!(s.find("Speed").is_some());
}

#[test]
fn closing_hides_the_window_first_and_never_waits_for_ever() {
    let mut s = stage();
    let closing = s.begin(Message::Close);
    s.tell(Message::Close);
    assert!(s.asked.is_empty(), "once is enough");
    s.run(closing);
    let at = |s: &Stage, what: &str| s.asked.iter().position(|a| a.contains(what));
    let (hidden, exit) = (at(&s, "SetMode").or(at(&s, "Window")), at(&s, "Exit"));
    assert!(hidden.is_some() && hidden < exit, "{:?}", s.asked);

    let mut s = stage();
    s.sample.stuck();
    s.tell(Message::Close);
    assert!(at(&s, "Exit").is_some(), "after a few seconds");
}

#[test]
fn it_starts_without_an_engine() {
    let mut app = App::new(Err("The list can't be read.".into()), None);
    assert!(matches!(app.engine, Engine::Off));
    app.prefs.open_folder.insert(3);
    drop(app.update(Message::Resized(Size::new(1440.0, 900.0))));
    drop(app.update(Message::Tick));
    drop(app.update(Message::AskAdd));
    assert!(app.dialog.is_none());
    assert!(app.prefs.open_folder.contains(&3), "a list that can't be read isn't an empty one");
    let mut s = stage();
    s.app = app;
    assert!(s.find(words::NO_ENGINE()).is_some());
}

#[test]
fn when_everything_has_finished_it_says_so() {
    let mut s = stage();
    let open: Vec<u64> = s.app.list.iter().filter(|d| d.state != State::Done).map(|d| d.id.0).collect();
    open.into_iter().for_each(|id| finish(&mut s, id));
    assert!(s.find(words::ALL_HERE()).is_some());
    s.click(words::SHOW_FINISHED());
    assert!(s.find(words::ALL_HERE()).is_none() && !s.app.shown().is_empty());
}

#[test]
fn closing_leaves_it_beside_the_clock() {
    let mut s = stage();
    s.tell(Message::Tray(true));
    s.asked.clear();
    s.tell(Message::Close);
    assert!(!s.app.has_window() && !s.asked.join(" ").contains("Exit"), "{:?}", s.asked);
    // Downloads are still looked after, and the window can come back.
    s.tell(Message::Tick);
    s.tell(Message::Show);
    assert!(s.app.has_window());
    s.tell(Message::Quit);
    assert!(s.asked.join(" ").contains("Exit"), "{:?}", s.asked);
}

#[test]
fn woken_by_a_download_it_stays_beside_the_clock() {
    use crate::door::Reply;
    use zdm_protocol::door::{Answer, Ask};
    let mut s = stage();
    s.tell(Message::Tray(true));
    s.tell(Message::Close);
    assert!(!s.app.has_window());
    let (reply, mut said) = Reply::new();
    let add = Ask::Add {
        url: "https://a.example/1.zip".into(),
        name: None,
        referrer: None,
        cookies: None,
        user_agent: None,
        folder: None,
        queue: None,
    };
    s.tell(Message::Asked(add, reply));
    assert!(matches!(said.try_recv(), Ok(Answer::Added { .. })));
    assert!(!s.app.has_window(), "nobody asked for the window");
    // Without the icon it would run unseen.
    s.tell(Message::Tray(false));
    assert!(s.app.has_window());
}

#[test]
fn a_new_version_is_offered_and_taken_only_when_asked() {
    use crate::updates::{Message as Update, State as Is};
    use zdm_update::{Error, Kind, Release};
    let release = Release { version: "9.0.0".into(), files: Default::default() };
    let mut s = stage();
    s.app.updates.installed = Kind::AppImage("/nowhere/ZDM.AppImage".into());
    s.app.updates.source = zdm_update::Source::new("http://127.0.0.1:1/", zdm_update::PUBLIC_KEY, true);
    s.tell(Message::Update(Update::Looked(Ok(Some(release.clone())))));
    assert!(s.find("ZDM 9.0.0 is ready").is_some());
    s.click(words::LATER());
    assert!(s.find("ZDM 9.0.0 is ready").is_none());

    // Still there in the settings. A release without a file for this system changes nothing.
    s.tell(Message::Go(Page::Settings));
    s.tell(Message::Update(Update::Take));
    assert_eq!(s.app.updates.state, Is::Trouble(Error::NotForThisSystem));
    assert!(s.app.has_window(), "the old one stays");

    // Asked once a day, and never when it is switched off.
    s.app.prefs.looked = s.app.now() - 60;
    s.app.updates.state = Is::Quiet;
    s.tell(Message::Update(Update::Hourly));
    assert_eq!(s.app.updates.state, Is::Quiet);
    s.app.prefs.looked = 0;
    s.tell(Message::Update(Update::Auto(false)));
    s.tell(Message::Update(Update::Hourly));
    assert_eq!(s.app.updates.state, Is::Quiet);
}

#[test]
fn the_browser_hands_a_download_over() {
    use crate::door::Reply;
    use zdm_protocol::door::{Answer, Ask, Hidden, Link};
    let mut s = stage();
    let ask = |s: &mut Stage, what| {
        let (reply, mut said) = Reply::new();
        s.tell(Message::Asked(what, reply));
        said.try_recv().expect("an answer")
    };
    let before = s.app.list.len();
    let add = |url: &str| Ask::Add {
        url: url.into(),
        name: Some("trip.mp4".into()),
        referrer: None,
        cookies: Some(Hidden("id=secret".into())),
        user_agent: None,
        folder: None,
        queue: None,
    };
    assert!(!format!("{:?}", add("https://a.example/1")).contains("secret"));
    let Answer::Added { download } = ask(&mut s, add("https://a.example/1")) else { panic!() };
    assert_eq!(s.app.list.len(), before + 1);
    let new = s.app.get(Id(download)).unwrap();
    assert!(new.path.contains("Video") && new.path.ends_with("trip.mp4"), "{}", new.path);

    assert_eq!(ask(&mut s, Ask::Open { download: Some(download) }), Answer::Ok);
    assert!(s.app.page == Page::One(Id(download)));
    let link = |url: &str| Link { url: url.into(), name: None };
    let many = Ask::AddMany {
        links: vec![link("https://a.example/a.zip"), link("javascript:alert(1)")],
        page: None,
    };
    assert_eq!(ask(&mut s, many), Answer::Count { count: 1 });
    assert!(matches!(ask(&mut s, Ask::Hello { browser: "Firefox".into() }), Answer::App { .. }));
    assert!(s.app.prefs.browsers.contains("Firefox"));
    s.tell(Message::Go(Page::Settings));
    s.click(words::BROWSER());
    assert!(s.find(words::CONNECTED()).is_some() && s.find(words::NOT_CONNECTED()).is_some());
    let _ = s.begin(Message::Quit);
    assert!(matches!(ask(&mut s, add("https://a.example/2")), Answer::No { .. }), "the browser keeps it");
}

fn from_browser(s: &mut Stage, url: &str, name: &str) -> u64 {
    use crate::door::Reply;
    use zdm_protocol::door::{Answer, Ask};
    let (reply, mut said) = Reply::new();
    let add = Ask::Add {
        url: url.into(),
        name: Some(name.into()),
        referrer: None,
        cookies: None,
        user_agent: None,
        folder: None,
        queue: None,
    };
    s.tell(Message::Asked(add, reply));
    let Ok(Answer::Added { download }) = said.try_recv() else { panic!("the browser waits") };
    download
}

const KRITA: &str = "https://archive.example.org/krita-6.0-x64.appimage";
const KRITA_FILE: &str = "krita-6.0-x64.appimage";

/// The browser hands over a file that is here already, and ZDM asks.
fn ask_about_krita() -> Stage {
    let mut s = stage();
    let before = s.app.list.len();
    assert_eq!(from_browser(&mut s, KRITA, KRITA_FILE), 100);
    assert!(s.app.repeats.window.is_some() && s.app.list.len() == before);
    s.small = true;
    s
}

#[test]
fn z71_a_download_that_starts_says_so_beside_the_clock() {
    let mut s = stage();
    let id = from_browser(&mut s, "https://a.example/trip.mp4", "trip.mp4");
    let told = s.app.told.pop().expect("a notice");
    assert_eq!(told.title, words::STARTED());
    assert!(told.body.starts_with("trip.mp4\n") && told.body.contains("GB"), "{}", told.body);
    s.tell(Message::Go(Page::Settings));
    s.tell(told.press);
    assert!(s.app.page == Page::List(None) && s.chosen() == [id]);

    // Another file with the same name: both stay, and the notice tells why it is called something else.
    s.sample.edit(Id(id), |d| d.name = "trip (2).mp4".into());
    s.sample.edit(Id(5), |d| d.name = "trip.mp4".into());
    s.tell(Message::Repeat(crate::repeat::Message::Started(vec![(Id(id), "trip.mp4".into())])));
    assert!(s.app.told.pop().unwrap().body.ends_with(&words::other_named("trip.mp4")));

    // Nobody needs it with the list before their eyes, and some never want it.
    s.tell(Message::Focused);
    from_browser(&mut s, "https://a.example/1.zip", "1.zip");
    assert!(s.app.told.is_empty());
    s.tell(Message::Left);
    s.tell(Message::Go(Page::Settings));
    s.tell(Message::Set(crate::look::Change::Notices(false)));
    from_browser(&mut s, "https://a.example/2.zip", "2.zip");
    assert!(s.app.told.is_empty());
}

#[test]
fn z71_a_file_on_its_way_is_not_taken_twice() {
    let mut s = stage();
    let before = s.app.list.len();
    let link = s.get(1).url.clone();
    assert_eq!(from_browser(&mut s, &link, "ubuntu-26.04-desktop-amd64.iso"), 1);
    assert_eq!(s.app.told.pop().unwrap().title, words::ALREADY_RUNS());
    let link = s.get(5).url.clone();
    assert_eq!(from_browser(&mut s, &link, NASA), 5);
    assert_eq!(s.get(5).state, State::Running, "it goes on where it was");
    assert_eq!(s.app.told.pop().unwrap().title, words::GOES_ON());
    assert!(s.app.list.len() == before && s.app.repeats.window.is_none());
}

#[test]
fn z71_a_file_that_is_here_is_asked_about() {
    // Enter takes the filled button, which changes nothing here.
    let mut s = ask_about_krita();
    assert!(s.find(words::ALREADY_HERE()).is_some() && s.find(KRITA_FILE).is_some());
    let before = s.app.list.len();
    // Clicked again in the browser, it is still one question.
    from_browser(&mut s, KRITA, KRITA_FILE);
    s.key(Named::Enter);
    assert!(s.app.repeats.window.is_none() && s.app.list.len() == before);
    assert_eq!(s.get(100).state, State::Done);

    let mut s = ask_about_krita();
    s.click(words::REPLACE());
    assert!(s.app.repeats.window.is_none() && s.app.list.len() == before);
    assert_eq!(s.get(100).state, State::Running);
    assert_eq!(s.app.told.pop().unwrap().title, words::STARTED());

    // One to the right, then the space bar.
    let mut s = ask_about_krita();
    s.key(Named::ArrowRight);
    s.key(Named::Space);
    assert!(s.app.list.len() == before + 1 && s.get(100).state == State::Done);

    // Closing it is a no. The large window is not touched by its keys.
    let mut s = ask_about_krita();
    s.key(Named::Escape);
    assert!(s.app.repeats.window.is_none() && s.app.has_window() && s.app.list.len() == before);
}

#[test]
fn z71_the_line_below_tells_what_the_button_does() {
    const BOTH: &str = "The new one becomes krita-6.0-x64 (2).appimage";
    let mut s = ask_about_krita();
    // The three share a line, the harmless one first.
    let at = [words::SKIP(), words::KEEP_BOTH(), words::REPLACE()].map(|w| s.find(w).unwrap().center());
    assert!(at[0].x < at[1].x && at[1].x < at[2].x && at.iter().all(|p| (p.y - at[0].y).abs() < 1.0));
    // First of the one that Enter takes, then of the one pointed at, and back.
    assert!(s.find(words::SKIP_SUB()).is_some());
    s.point(words::KEEP_BOTH());
    assert!(s.find(BOTH).is_some() && s.find(words::SKIP_SUB()).is_none());
    s.point(words::REPLACE());
    assert!(s.find(words::REPLACE_SUB()).is_some() && s.find(BOTH).is_none());
    s.point(words::ALREADY_HERE());
    assert!(s.find(words::SKIP_SUB()).is_some());
    s.key(Named::ArrowRight);
    assert!(s.find(BOTH).is_some());
    s.key(Named::ArrowLeft);
    assert!(s.find(words::SKIP_SUB()).is_some());
    // The boxes come after the buttons. After a tick it still waits for an answer.
    s.key(Named::ArrowUp);
    s.key(Named::Space);
    assert!(s.app.repeats.window.is_some());
    s.click(words::SKIP());
    assert_eq!(s.app.prefs.repeats, crate::prefs::Repeats::Skip);
}

#[test]
fn z71_the_answer_can_hold_for_all_that_come() {
    let mut s = ask_about_krita();
    let before = s.app.list.len();
    s.click(words::ALWAYS_THIS());
    s.click(words::SKIP());
    assert_eq!(s.app.prefs.repeats, crate::prefs::Repeats::Skip);
    from_browser(&mut s, KRITA, KRITA_FILE);
    assert!(s.app.repeats.window.is_none() && s.app.list.len() == before);
    let told = s.app.told.pop().unwrap();
    assert!(told.title == words::ALREADY_HERE() && told.body == KRITA_FILE);
    // In the settings it can be taken back.
    s.small = false;
    s.tell(Message::Go(Page::Settings));
    s.click(words::DOWNLOADS());
    s.tell(Message::Set(crate::look::Change::Repeats(crate::prefs::Repeats::Ask)));
    from_browser(&mut s, KRITA, KRITA_FILE);
    assert!(s.app.repeats.window.is_some());
}

#[test]
fn z71_a_changed_file_offers_the_new_one_and_a_deleted_one_just_comes() {
    let mut s = stage();
    s.sample.changed.lock().unwrap().push(Id(100));
    from_browser(&mut s, KRITA, KRITA_FILE);
    s.small = true;
    assert!(s.find(words::SITE_IS_NEWER()).is_some() && s.find("591 MB").is_some());
    assert!(s.find(words::REPLACE_SUB()).is_some());
    s.key(Named::Enter);
    assert_eq!(s.get(100).state, State::Running);

    let mut s = stage();
    s.sample.gone.lock().unwrap().push(Id(100));
    from_browser(&mut s, KRITA, KRITA_FILE);
    assert!(s.app.repeats.window.is_none());
    assert_eq!(s.get(100).state, State::Running);
}

#[test]
fn z71_many_at_once_make_one_question_and_one_notice() {
    use crate::door::Reply;
    use zdm_protocol::door::{Answer, Ask, Link};
    let many = |s: &mut Stage| {
        let link = |url: &str| Link { url: url.into(), name: None };
        let inkscape = s.get(101).url.clone();
        let links = vec![link(KRITA), link("https://a.example/a.zip"), link(&inkscape)];
        let links = links.into_iter().chain([link("https://a.example/b.zip")]).collect();
        let (reply, mut said) = Reply::new();
        s.tell(Message::Asked(Ask::AddMany { links, page: None }, reply));
        assert_eq!(said.try_recv(), Ok(Answer::Count { count: 4 }));
        s.small = true;
    };
    let mut s = stage();
    let before = s.app.list.len();
    many(&mut s);
    assert_eq!(s.app.list.len(), before + 2);
    assert_eq!(s.app.told.pop().unwrap().title, "2 downloads started");
    assert!(s.app.told.is_empty());
    s.click("Do the same for the other one");
    s.click(words::REPLACE());
    assert!(s.app.repeats.window.is_none());
    assert!([100, 101].iter().all(|id| s.get(*id).state == State::Running));

    // Or one after the other.
    let mut s = stage();
    many(&mut s);
    s.click(words::REPLACE());
    assert!(s.app.repeats.window.is_some());
    s.click(words::SKIP());
    assert!(s.app.repeats.window.is_none());
    assert_eq!([100, 101].map(|id| s.get(id).state), [State::Running, State::Done]);
}

#[test]
fn a_queue_is_a_group_of_the_list() {
    let mut s = stage();
    // The night stands below the others, and its line can start it.
    assert!(s.find("Night").is_some() && s.find("from 02:00 to 07:00").is_some());
    assert_eq!(s.app.shown().last().unwrap().id, Id(7));
    s.tell(Message::PutIn(vec![Id(5)], Some(1)));
    let last: Vec<u64> = s.app.shown().iter().rev().take(2).map(|d| d.id.0).collect();
    assert_eq!(last, [7, 5]);
    s.click(words::START_NOW());
    assert_eq!(s.app.get(Id(7)).unwrap().state, State::Running);

    // Changing one: nothing is saved while an hour or all days are missing.
    s.tell(Message::AskQueue(Some(1)));
    let number = s.app.dialog_number;
    let ready = |s: &Stage| matches!(&s.app.dialog, Some(Dialog::Queue(draft)) if draft.ready().is_some());
    use crate::queues::Change;
    let change = |s: &mut Stage, change| s.tell(Message::Dialog(number, Ask::Queue(change)));
    change(&mut s, Change::From("25:00".into()));
    assert!(!ready(&s) && s.find(words::HOUR_BAD()).is_some());
    change(&mut s, Change::From("1:30".into()));
    (0..7).for_each(|day| change(&mut s, Change::Day(day)));
    assert!(!ready(&s) && s.find(words::NO_DAY()).is_some());
    s.click("Sat");
    s.click(words::SAVE());
    assert!(s.app.dialog.is_none() && s.find("from 01:30 to 07:00, Sat").is_some());

    // A new one, and one that goes. Its downloads stay.
    s.tell(Message::AskQueue(None));
    s.write("Lunch");
    s.click(words::SAVE());
    assert_eq!(s.app.settings.queues.iter().map(|q| q.id).collect::<Vec<_>>(), [1, 2]);
    s.tell(Message::AskQueue(Some(1)));
    s.click(words::DELETE_QUEUE());
    assert_eq!(s.app.settings.queues.len(), 1);
    assert!(s.app.get(Id(7)).is_some());
}

#[test]
fn many_links_at_once() {
    use crate::many::Change;
    let mut s = stage();
    let before = s.app.list.len();
    // One link opens the small window, several the large one.
    s.tell(Message::Pasted(Some("https://a.example/one.zip".into())));
    assert!(matches!(s.app.dialog, Some(Dialog::Add(_))));
    s.tell(Message::CloseDialog);
    s.tell(Message::Pasted(Some("https://a.example/part-[01-03].zip\nhttps://a.example/trip.mp4".into())));
    assert!(s.find("4 found, 23.6 GB together.").is_some(), "the sites were asked");
    let number = s.app.dialog_number;
    let change = |s: &mut Stage, change| s.tell(Message::Dialog(number, Ask::Many(change)));
    change(&mut s, Change::Include(0, false));
    change(&mut s, Change::Answered("https://a.example/part-02.zip".into(), Err("Not there.".into())));
    assert!(s.find("Missing").is_some());
    change(&mut s, Change::Queue(Some(1)));
    s.click("Add 2 downloads");
    assert!(s.app.dialog.is_none());
    assert_eq!(s.app.list.len(), before + 2);
    let new: Vec<_> = s.app.list[before..].iter().map(|d| (d.name.as_str(), d.queue)).collect();
    assert_eq!(new, [("part-03.zip", Some(1)), ("trip.mp4", Some(1))]);
    assert!(s.app.list[before].path.contains("Archives") && s.app.list[before + 1].path.contains("Video"));

    // A mistake in the numbers adds nothing.
    s.tell(Message::Pasted(Some("https://a.example/[1-9999].zip".into())));
    assert!(s.find("That is more than 500 links. Add them in parts.").is_some());
    s.tell(Message::Dialog(s.app.dialog_number, Ask::Send));
    assert_eq!(s.app.list.len(), before + 2);
}

#[test]
fn the_settings_reach_the_engine() {
    use crate::look::Change;
    let mut s = stage();
    s.tell(Message::Go(Page::Settings));
    let set = |s: &mut Stage, change| s.tell(Message::Set(change));
    set(&mut s, Change::Connections(4));
    set(&mut s, Change::AtOnce(5));
    set(&mut s, Change::Limit("2.5".into()));
    set(&mut s, Change::Limit("2.5x".into()));
    assert!(s.find(words::LIMIT_BAD()).is_some(), "the last good one stays");
    set(&mut s, Change::Browsed(Some("D:/Files".into())));
    set(&mut s, Change::Browsed(None));
    let is = s.sample.settings();
    assert_eq!(
        (is.connections, is.at_once, is.down_limit, is.folder.as_str()),
        (4, 5, 2_500_000, "D:/Files")
    );
    assert_eq!(is.queues.len(), 1, "the queues are still there");

    // Without sorting every file goes straight into the folder.
    set(&mut s, Change::Sort(false));
    s.tell(Message::Go(Page::List(None)));
    s.tell(Message::Pasted(Some("https://a.example/trip.mp4".into())));
    assert_eq!(ready(&s.app).unwrap().folder, "D:/Files");
}

#[test]
fn a_file_that_was_deleted_is_not_called_here() {
    let mut s = stage();
    s.tell(Message::Filter(Filter::Finished));
    let first = s.app.shown()[0].id;
    assert!(s.find(words::NOT_THERE()).is_none());
    s.tell(Message::Missing(vec![first]));
    assert!(s.find(words::NOT_THERE()).is_some());
    let file = std::env::temp_dir().join(format!("zdm-there-{}", std::process::id()));
    std::fs::write(&file, "x").unwrap();
    let there = |id: u64, path: &std::path::Path| (Id(id), path.display().to_string());
    assert_eq!(crate::system::missing(vec![there(1, &file), there(2, &file.with_extension("no"))]).len(), 1);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(crate::system::missing(vec![there(1, &file)]), [Id(1)]);
}

#[test]
fn the_command_line_asks_through_the_door() {
    use crate::door::Reply;
    use zdm_protocol::door::{Answer, Ask};
    let mut s = stage();
    let ask = |s: &mut Stage, what| {
        let (reply, mut said) = Reply::new();
        s.tell(Message::Asked(what, reply));
        said.try_recv().expect("an answer")
    };
    let Answer::Downloads { downloads } = ask(&mut s, Ask::List) else { panic!() };
    assert_eq!(downloads.len(), s.app.list.len());
    assert_eq!(ask(&mut s, Ask::Pause { download: Some(1) }), Answer::Ok);
    assert_eq!(s.app.get(Id(1)).unwrap().state, State::Paused);
    assert!(matches!(ask(&mut s, Ask::Pause { download: Some(9999) }), Answer::No { .. }));
    let add = |queue: &str| Ask::Add {
        url: "https://a.example/f.zip".into(),
        name: None,
        referrer: None,
        cookies: None,
        user_agent: None,
        folder: Some("D:/There".into()),
        queue: Some(queue.into()),
    };
    assert!(matches!(ask(&mut s, add("Lunch")), Answer::No { .. }));
    let Answer::Added { download } = ask(&mut s, add("night")) else { panic!() };
    let new = s.app.get(Id(download)).unwrap();
    assert!(new.queue == Some(1) && new.path.starts_with("D:/There"), "{}", new.path);
}

#[test]
fn a_rule_counts_for_all_ways_to_add() {
    use crate::rules::Change;
    let mut s = stage();
    s.tell(Message::AskRule(None));
    let number = s.app.dialog_number;
    let change = |s: &mut Stage, change| s.tell(Message::Dialog(number, Ask::Rule(change)));
    change(&mut s, Change::Site("https://images.nasa.gov/some/page".into()));
    s.tell(Message::Dialog(number, Ask::Send));
    assert!(s.app.dialog.is_some(), "a rule that says nothing");
    change(&mut s, Change::Folder("Space".into()));
    change(&mut s, Change::Connections(Some(3)));
    change(&mut s, Change::Queue(Some(1)));
    s.tell(Message::Dialog(number, Ask::Send));
    assert!(s.app.dialog.is_none() && s.sample.settings().rules.len() == 1);

    // The window for one link shows what the rule says, and forgets it with the link.
    s.tell(Message::Pasted(Some("https://images.nasa.gov/a.mp4".into())));
    let new = ready(&s.app).unwrap();
    assert!(
        new.folder.starts_with("C:/Users/me/Downloads") && new.folder.ends_with("Space"),
        "{}",
        new.folder
    );
    assert_eq!((new.connections, new.queue), (3, Some(1)));
    s.tell(Message::Dialog(s.app.dialog_number, Ask::Link("https://other.example/b.zip".into())));
    let new = ready(&s.app).unwrap();
    assert_eq!((new.connections, new.queue), (8, None));
    assert!(new.folder.contains("Archives"), "{}", new.folder);
    s.tell(Message::CloseDialog);

    // Many links: each by its own site, but what is chosen there counts more.
    let before = s.app.list.len();
    s.tell(Message::Pasted(Some("https://images.nasa.gov/a.mp4 https://other.example/b.zip".into())));
    s.click("Add 2 downloads");
    let paths: Vec<_> = s.app.list[before..].iter().map(|d| (d.path.contains("Space"), d.queue)).collect();
    assert_eq!(paths, [(true, Some(1)), (false, None)]);

    s.tell(Message::AskRule(Some(0)));
    s.click(words::DELETE_RULE());
    assert!(s.sample.settings().rules.is_empty() && s.app.dialog.is_none());
}

/// A window that has one server, reached without a network.
fn with_a_server() -> (Stage, std::sync::Arc<crate::sample::Server>) {
    let server = std::sync::Arc::new(crate::sample::Server {
        key: std::sync::Mutex::new("first".into()),
        password: "right".into(),
        ..Default::default()
    });
    let mut s = stage();
    s.app.servers.reach = crate::servers::Reach::Sample(server.clone());
    s.click(words::SERVERS());
    s.click(words::ADD_SERVER());
    s.click("files.example.org");
    s.write("nas.example");
    let say = |change| Message::Dialog(s.app.dialog_number, Ask::Server(change));
    let (user, password) = (
        say(crate::server_dialogs::Change::User("me".into())),
        say(crate::server_dialogs::Change::Password(zdm_protocol::door::Hidden("right".into()))),
    );
    s.tell(user);
    s.tell(password);
    s.click(words::CONNECT());
    (s, server)
}

#[test]
fn z22_a_new_server_is_checked_then_opened() {
    let (mut s, server) = with_a_server();
    assert!(s.find("SHA256:first").is_some(), "the fingerprint");
    assert!(server.heard.lock().unwrap().is_empty(), "nothing said before the check");
    s.click(words::IT_MATCHES());
    assert!(s.app.dialog.is_none() && s.app.servers.is_open(1));
    assert_eq!(*server.heard.lock().unwrap(), ["right"]);
    assert_eq!(server.kept.lock().unwrap().keys().collect::<Vec<_>>(), ["me@nas.example:22"]);
    // Double click opens a folder, the button goes back, and a closed one leaves everything as it was.
    assert!(s.find("index.html").is_some());
    s.click("assets");
    s.down();
    s.up();
    assert_eq!(s.app.servers.live[&1].folder, "/var/www/studio-site/assets");
    assert!(s.find(words::EMPTY_FOLDER()).is_some());
    s.click("studio-site");
    s.click("logs");
    s.down();
    s.up();
    let live = &s.app.servers.live[&1];
    assert!(live.folder.ends_with("studio-site") && live.trouble.is_some() && !live.entries.is_empty());
    // The sign-in is known now: nobody is asked again.
    s.click(words::DISCONNECT());
    assert!(!s.app.servers.is_open(1));
    s.click(words::CONNECT());
    assert!(s.app.servers.is_open(1) && s.app.dialog.is_none());
}

#[test]
fn z22_a_changed_key_and_a_changed_password() {
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    s.click(words::DISCONNECT());
    server.heard.lock().unwrap().clear();
    *server.key.lock().unwrap() = "second".into();
    s.click(words::CONNECT());
    assert!(s.find("SHA256:first").is_some() && s.find("SHA256:second").is_some());
    s.click(words::DONT_CONNECT());
    assert!(!s.app.servers.is_open(1) && server.heard.lock().unwrap().is_empty());
    assert_eq!(s.app.servers.all[0].key.as_deref(), Some("first"), "not believed");

    // The old key again, and a password that is no longer right.
    *server.key.lock().unwrap() = "first".into();
    s.app.servers.all[0].user = "you".into();
    s.click(words::TRY_AGAIN());
    assert!(s.find(&words::sign_in_to("nas.example")).is_some(), "asked for the one of another user");
    s.write("wrong");
    s.key(Named::Enter);
    assert!(s.find(words::NOT_ACCEPTED()).is_some());
    s.write("right");
    s.key(Named::Enter);
    assert!(s.app.servers.is_open(1));

    // Another address is another server: neither the key nor the password goes there.
    server.heard.lock().unwrap().clear();
    s.click(words::EDIT());
    let host = crate::server_dialogs::Change::Host("other.example".into());
    s.tell(Message::Dialog(s.app.dialog_number, Ask::Server(host)));
    s.click(words::CONNECT());
    assert!(s.app.servers.all[0].key.is_none() && server.heard.lock().unwrap().is_empty());
}

#[test]
fn z22_removing_a_server_forgets_its_password() {
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    s.click(words::EDIT());
    s.click(words::REMOVE_SERVER());
    s.click(words::REMOVE_SERVER());
    assert!(s.app.servers.all.is_empty() && server.kept.lock().unwrap().is_empty());
    assert!(s.find(words::NO_SERVERS()).is_some());
}

#[test]
fn z22_what_is_forgotten_is_gone_from_the_store() {
    use crate::server_dialogs::Change;
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let kept = || server.kept.lock().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(kept(), ["me@nas.example:22"]);
    let edit = |s: &mut Stage, change| {
        s.click(words::EDIT());
        s.tell(Message::Dialog(s.app.dialog_number, Ask::Server(change)));
        s.click(words::CONNECT());
    };
    // "Remember it" off: it still works now, but nothing stays. The next look shows it as it was left.
    edit(&mut s, Change::Remember(false));
    assert!(s.app.servers.is_open(1) && kept().is_empty(), "{:?}", kept());
    edit(&mut s, Change::Name("NAS".into()));
    assert!(s.app.servers.is_open(1) && kept().is_empty(), "an edit of the name brought it back");
    edit(&mut s, Change::Remember(true));
    assert_eq!(kept(), ["me@nas.example:22"]);
    // A slow store that is done only after the person has changed their mind.
    edit(&mut s, Change::Remember(false));
    let (name, late) = ("me@nas.example:22".to_string(), zdm_protocol::door::Hidden("right".into()));
    server.kept.lock().unwrap().insert(name.clone(), late);
    s.tell(Message::Servers(crate::servers::Message::Kept(name, true)));
    assert!(kept().is_empty(), "it came back");
    edit(&mut s, Change::Remember(true));
    assert_eq!(kept(), ["me@nas.example:22"]);
    // Another address leaves nothing of the old one behind.
    edit(&mut s, Change::Host("other.example".into()));
    assert!(kept().is_empty(), "{:?}", kept());
}

#[test]
fn z22_a_late_answer_never_reaches_another_server() {
    use crate::server_dialogs::Change;
    use crate::servers::{Message as About, Reach};
    let mut s = stage();
    let server = crate::sample::Server { key: std::sync::Mutex::new("old".into()), ..Default::default() };
    s.app.servers.reach = Reach::Sample(std::sync::Arc::new(server));
    let add = |s: &mut Stage, host: &str| {
        s.tell(Message::Servers(About::Ask(None)));
        let typed = zdm_protocol::door::Hidden("secret".into());
        for change in [Change::Host(host.into()), Change::User("me".into()), Change::Password(typed)] {
            s.tell(Message::Dialog(s.app.dialog_number, Ask::Server(change)));
        }
        s.begin(Message::Dialog(s.app.dialog_number, Ask::Send))
    };
    // The answer of the first is still on the way when it is removed and another one takes its number.
    let late = add(&mut s, "old.example");
    s.tell(Message::Servers(About::Ask(Some(1))));
    s.click(words::REMOVE_SERVER());
    s.click(words::REMOVE_SERVER());
    let _waits = add(&mut s, "new.example");
    assert_eq!(s.app.servers.all[0].id, 1, "the same number");
    s.run(late);
    assert!(s.app.dialog.is_none(), "the key of the old server is offered for the new one");
}

#[test]
fn z23_files_and_folders_of_a_server_are_downloaded() {
    let (mut s, _) = with_a_server();
    s.click(words::IT_MATCHES());
    let before = s.app.list.len();
    s.click("index.html");
    s.hold(Modifiers::COMMAND);
    s.click("content");
    s.hold(Modifiers::empty());
    s.click("Download 2");
    let new: Vec<_> =
        s.app.list[before..].iter().map(|d| (d.url.as_str(), d.path.replace('\\', "/"))).collect();
    let on = "sftp://me@nas.example:22/var/www/studio-site";
    let urls: Vec<_> = new.iter().map(|(url, _)| url.strip_prefix(on).unwrap()).collect();
    assert_eq!(urls, ["/index.html", "/content/about.md", "/content/..%5Cnews/first%20post.md"]);
    // A folder stays together, and its names can't lead out of it on any system.
    let paths: Vec<_> = new.iter().map(|(_, path)| path.rsplit_once("Downloads/").unwrap().1).collect();
    assert_eq!(paths, ["Documents/index.html", "content/about.md", "content/_news/first post.md"]);
    assert_eq!(s.app.notice.as_deref(), Some("3 downloads added. One folder can’t be read."));

    // Right-click has the same, and an empty folder is said to be empty.
    s.right_click("assets");
    s.click(words::DOWNLOAD());
    assert_eq!(s.app.notice.as_deref(), Some("There are no files in there."));
}

#[test]
fn z23_a_page_can_not_reach_for_files_on_a_server() {
    use zdm_protocol::door::{Answer, Ask, Link};
    let (mut s, _) = with_a_server();
    s.click(words::IT_MATCHES());
    let before = s.app.list.len();
    let url = || "sftp://me@nas.example:22/etc/shadow".to_string();
    let one = Ask::Add {
        url: url(),
        name: None,
        referrer: None,
        cookies: None,
        user_agent: None,
        folder: None,
        queue: None,
    };
    for ask in [one, Ask::AddMany { links: vec![Link { url: url(), name: None }], page: None }] {
        let (reply, mut said) = crate::door::Reply::new();
        s.tell(Message::Asked(ask, reply));
        assert!(matches!(said.try_recv().unwrap(), Answer::No { .. } | Answer::Count { count: 0 }));
    }
    s.tell(Message::Pasted(Some(url())));
    assert!(s.app.dialog.is_none() && s.app.list.len() == before);
}

#[test]
fn z23_what_waited_for_a_server_goes_on_when_it_opens() {
    let (mut s, _) = with_a_server();
    let stuck = |id: u64, url: &str| (Id(id), url.to_string());
    let (mine, other) = (stuck(1, "sftp://me@nas.example:22/a.iso"), stuck(2, "sftp://me@other:22/b.iso"));
    for (id, url) in [&mine, &other] {
        s.sample.edit(*id, |d| {
            let why = Some(zdm_protocol::Problem::SignIn);
            (d.url, d.state, d.problem) = (url.clone(), State::NeedsYou, why);
        });
    }
    s.tell(Message::Tick);
    assert_eq!(s.get(1).state, State::NeedsYou);
    s.click(words::IT_MATCHES());
    assert_ne!(s.get(1).state, State::NeedsYou);
    assert_eq!(s.get(2).state, State::NeedsYou, "on another server");
}

#[test]
fn z23_files_dropped_on_a_server_are_sent() {
    use crate::uploads::Message as Upload;
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let dir = std::env::temp_dir().join(format!("zdm-drop-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("content")).unwrap();
    for name in ["new.txt", "index.html", "content/about.md", "content/more.md"] {
        std::fs::write(dir.join(name), "x").unwrap();
    }
    let did = || std::mem::take(&mut *server.did.lock().unwrap());
    let on = "/var/www/studio-site";
    // Held over the window it says where they would go.
    s.event(iced::Event::Window(iced::window::Event::FileHovered(dir.join("new.txt"))));
    assert!(s.find(words::LET_GO()).is_some());
    s.event(iced::Event::Window(iced::window::Event::FileDropped(dir.join("new.txt"))));
    assert_eq!(did(), [format!("upload {on}/new.txt")]);
    assert!(s.find(words::LET_GO()).is_none() && s.app.servers.sending.is_empty());

    // What is there already, also deep in a folder, is only replaced after somebody has said so.
    let both = || vec![dir.join("index.html"), dir.join("content")];
    s.tell(Message::Uploads(Upload::Picked(1, both())));
    assert!(s.find("2 files are already there").is_some() && s.find("about.md").is_some());
    assert!(did().is_empty());
    s.click(words::LEAVE_THEM());
    assert_eq!(did(), [format!("make_folder {on}/content"), format!("upload {on}/content/more.md")]);
    s.tell(Message::Uploads(Upload::Picked(1, both())));
    s.click(words::REPLACE());
    let all = did();
    assert_eq!(all.iter().filter(|d| d.starts_with("replace")).count(), 2, "{all:?}");

    // One that fails is said, and doesn't stop the others. Without a server the rest isn't tried.
    *server.fails.lock().unwrap() = Some(("more.md".into(), zdm_servers::Problem::NotAllowed));
    s.tell(Message::Uploads(Upload::Picked(1, vec![dir.join("content/more.md"), dir.join("new.txt")])));
    assert_eq!(did(), [format!("upload {on}/new.txt")]);
    assert!(s.app.notice.as_deref().unwrap().starts_with("more.md wasn’t sent"), "{:?}", s.app.notice);
    *server.fails.lock().unwrap() = Some(("more.md".into(), zdm_servers::Problem::Unreachable("x".into())));
    s.tell(Message::Uploads(Upload::Picked(1, vec![dir.join("content/more.md"), dir.join("new.txt")])));
    assert!(did().is_empty() && s.app.notice.as_deref().unwrap().starts_with("2 files weren’t sent"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn z23_folders_names_and_deleting_on_a_server() {
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let did = || std::mem::take(&mut *server.did.lock().unwrap());
    let on = "/var/www/studio-site";
    s.click(words::NEW_FOLDER());
    s.write("a/b");
    s.key(Named::Enter);
    assert!(s.app.dialog.is_some() && did().is_empty(), "a name with a / in it");
    s.key(Named::Escape);
    s.click(words::NEW_FOLDER());
    s.write("news");
    s.key(Named::Enter);
    assert_eq!(did(), [format!("make_new_folder {on}/news")]);
    s.right_click("index.html");
    s.click(words::RENAME());
    let number = s.app.dialog_number;
    s.tell(Message::Dialog(number, Ask::Name("start.html".into())));
    s.key(Named::Enter);
    assert_eq!(did(), [format!("rename {on}/index.html {on}/start.html")]);
    s.right_click("styles.css");
    s.click(words::DELETE_THERE());
    assert!(did().is_empty(), "not without asking");
    s.click(words::DELETE_THERE());
    assert_eq!(did(), [format!("delete {on}/styles.css")]);
}

#[test]
fn z58_the_files_of_a_server_by_keyboard() {
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let id = s.app.servers.all[0].id;
    let did = || std::mem::take(&mut *server.did.lock().unwrap());
    let chosen = |s: &Stage| s.app.chosen_entries(id).iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    did();
    s.key(Named::ArrowDown);
    s.key(Named::ArrowDown);
    assert_eq!(chosen(&s), ["content"]);
    s.key(Named::F2);
    assert!(matches!(&s.app.dialog, Some(Dialog::Name { from: Some(_), .. })));
    s.key(Named::Escape);
    s.key(Named::Delete);
    assert!(matches!(&s.app.dialog, Some(Dialog::DeleteFiles { paths, .. }) if paths.len() == 1));
    s.key(Named::Escape);
    assert!(did().is_empty(), "nothing without a yes");
    s.key(Named::ContextMenu);
    assert!(s.app.menu.is_some());
    s.key(Named::Escape);
    assert!(s.app.page == Page::Server(id) && s.app.menu.is_none());
    s.key(Named::Enter);
    assert_eq!(s.app.servers.live[&id].folder, "/var/www/studio-site/content");
    s.key(Named::Backspace);
    assert_eq!(s.app.servers.live[&id].folder, "/var/www/studio-site");
    // In another part of the page the keys touch no files.
    s.app.servers.live.get_mut(&id).unwrap().part = crate::servers::Part::Sync;
    s.app.choose_all_files(id);
    s.key(Named::Delete);
    assert!(s.app.dialog.is_none());
}

#[test]
fn what_is_painted_anew_looks_like_a_fresh_window() {
    for scale in [1.0, 1.25] {
        let mut s = stage();
        s.tell(Message::Resized(iced::Size::new(1000.0, 640.0)));
        let one = s.app.list.iter().position(|d| d.speed > 0).unwrap();
        s.app.list.iter_mut().for_each(|d| d.speed = 0);
        let mut painted = crate::stage::Painted::default();
        let mut wrong = Vec::new();
        // The number gets longer and shorter, and what stands behind it moves.
        for speed in (0..24).map(|i| i * 743_000 % 11_500_000) {
            s.app.list[one].speed = speed;
            s.app.history.note(&s.app.list);
            // A point at a round corner may be a shade off. A letter has more than twenty.
            let points = s.repaint(&mut painted, scale);
            if points > 6 {
                wrong.push((speed, points));
            }
        }
        assert!(wrong.is_empty(), "at {scale}: {wrong:?}");
    }
}

#[test]
fn z58_a_slider_by_keyboard() {
    let mut s = stage();
    s.tell(Message::Go(Page::Settings));
    let before = s.app.settings.connections;
    for _ in 0..40 {
        s.key(Named::Tab);
        s.key(Named::ArrowRight);
        if s.app.settings.connections != before {
            break;
        }
    }
    assert_eq!(s.app.settings.connections, before + 1);
    s.key(Named::ArrowLeft);
    assert_eq!(s.app.settings.connections, before);
}

#[test]
fn z25_the_terminal_of_a_server() {
    use crate::console::{Event as Heard, Message as Console};
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    s.click(words::TERMINAL());
    let typed = || std::mem::take(&mut *server.typed.lock().unwrap());
    assert!(s.app.servers.consoles[&1].term.words().starts_with("user@studio"));
    // It has the keyboard at once, with every key: Escape and Tab don't leave the page.
    s.write("ls");
    s.key(Named::Enter);
    s.key(Named::Tab);
    s.key(Named::Escape);
    s.hold(Modifiers::CTRL);
    s.stroke(Key::Character("c".into()), Code::KeyC);
    s.hold(Modifiers::empty());
    assert_eq!(typed(), b"ls\r\t\x1b\x03");
    assert_eq!(s.app.page, Page::Server(1));
    // As many letters as fit.
    s.event(iced::Event::Window(iced::window::Event::RedrawRequested(std::time::Instant::now())));
    let (columns, lines) = s.app.servers.consoles[&1].term.size();
    assert!(columns > 120 && lines > 25, "{columns} {lines}");
    // A question of a program is answered, pasted words don't run by themselves.
    let heard = |s: &mut Stage, number, bytes: &[u8]| {
        s.tell(Message::Console(Console::Heard(1, number, Heard::Said(bytes.to_vec()))));
    };
    heard(&mut s, 1, b"\x1b[?2004h\x1b[6n");
    assert_eq!(typed(), b"\x1b[1;16R");
    s.tell(Message::Console(Console::Pasted(1, Some("rm\n".into()))));
    assert_eq!(typed(), b"\x1b[200~rm\r\x1b[201~");
    // Words are chosen with the mouse and copied, and then it still has the keyboard.
    s.event(iced::Event::Window(iced::window::Event::RedrawRequested(std::time::Instant::now())));
    let corner = s.find(words::terminal_keys()).unwrap();
    // In the empty edge: that is a part of it as well.
    let first = Point::new(corner.x + 3.0, 265.0);
    s.point_at(first);
    s.down();
    s.point_at(first + iced::Vector::new(70.0, 0.0));
    s.up();
    assert_eq!(s.app.servers.consoles[&1].term.picked().as_deref(), Some("user@stu"));
    s.hold(Modifiers::COMMAND | Modifiers::SHIFT);
    s.stroke(Key::Character("c".into()), Code::KeyC);
    s.hold(Modifiers::empty());
    assert!(typed().is_empty());
    s.write("x");
    assert_eq!(typed(), b"x");
    // What is written in the search isn't for the server.
    s.click(words::SEARCH());
    s.write("x");
    assert!(typed().is_empty() && s.app.search == "x");
    s.app.page = Page::Server(1);

    // The files and back: it is still the same one. After its end a new one takes nothing from the old.
    s.click(words::FILES());
    assert!(s.find("index.html").is_some());
    s.click(words::TERMINAL());
    assert!(s.app.servers.consoles[&1].term.words().starts_with("user@studio"));
    s.tell(Message::Console(Console::Heard(1, 1, Heard::Over(None))));
    s.click(words::NEW_TERMINAL());
    heard(&mut s, 1, b"late");
    assert!(!s.app.servers.consoles[&1].term.words().contains("late"));
    // Another address is another server: nothing of the old one stays on its page.
    s.click(words::EDIT());
    let host = crate::server_dialogs::Change::Host("other.example".into());
    s.tell(Message::Dialog(s.app.dialog_number, Ask::Server(host)));
    s.click(words::CONNECT());
    assert!(s.app.servers.consoles.is_empty());
    s.write("right");
    s.key(Named::Enter);
    s.click(words::IT_MATCHES());
    s.click(words::TERMINAL());
    assert_eq!(s.app.servers.consoles.len(), 1);
    s.click(words::DISCONNECT());
    assert!(s.app.servers.consoles.is_empty());
}

#[test]
fn z25_the_status_is_read_only_while_somebody_looks() {
    use crate::health::Message as Health;
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let asked = || *server.asked.lock().unwrap();
    // The round goes on by itself; this test looks away in the middle of it.
    let round = s.begin(Message::Console(crate::console::Message::Show(1, crate::servers::Part::Status)));
    drop(round);
    let reading = server.health();
    s.app.page = Page::List(None);
    s.tell(Message::Health(Health::Read(1, 1, Ok(reading))));
    assert_eq!(asked(), 1, "only by the test itself");
    s.app.page = Page::Server(1);
    assert!(s.find(words::DISKS()).is_some() && s.find("postgres").is_some());
    // An answer of a round that is over changes nothing.
    s.tell(Message::Health(Health::Read(1, 1, Ok(None))));
    assert!(s.find(words::DISKS()).is_some());
    // Numbers no honest server has are still only numbers on the page.
    let huge = zdm_servers::health::Disk { place: "/".into(), used: u64::MAX, size: 1 };
    let mut odd = server.health().unwrap();
    (odd.up, odd.memory, odd.memory_used, odd.disks) = (1e12, 1, u64::MAX, vec![huge]);
    s.app.servers.health.get_mut(&1).unwrap().note(odd);
    assert!(s.find(words::DISKS()).is_some());
    s.click(words::DOCKER());
    assert!(s.find(&words::containers(5, 3)).is_some() && s.find("worker").is_some());
    s.click(words::DISCONNECT());
    assert!(s.app.servers.health.is_empty());
}

#[test]
fn z25_containers_and_space() {
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let did = || std::mem::take(&mut *server.did.lock().unwrap());
    s.click(words::DOCKER());
    s.click(words::START_IT());
    assert_eq!(did(), ["Start worker"]);
    s.click(words::STOP());
    assert!(did().is_empty() && s.find(&words::stop_title("cache")).is_some(), "not without asking");
    s.point(words::CANCEL());
    let cancel = s.find(words::CANCEL()).unwrap();
    s.point_at(cancel.center() + iced::Vector::new(80.0, 0.0));
    s.down();
    s.up();
    assert_eq!(did(), ["Stop cache"]);
    assert!(s.app.dialog.is_none());
    s.click(words::LOG());
    let Some(crate::dialogs::Dialog::Log { term, .. }) = &s.app.dialog else { panic!("no log") };
    assert_eq!(term.words(), "cache started\nready");
    // Its picture takes the keys, but Escape closes it.
    s.key(Named::Escape);
    assert!(s.app.dialog.is_none());

    s.click(words::SPACE_USED());
    assert!(s.find("backups-old").is_some() && s.find("/var/www/studio-site").is_some());
    s.click("content");
    s.down();
    s.up();
    assert_eq!(s.app.servers.health[&1].space.folder, "/var/www/studio-site/content");
    // One that can't be counted leaves what is there.
    s.tell(Message::Health(crate::health::Message::Count(1, "/root".into())));
    let space = &s.app.servers.health[&1].space;
    assert!(space.trouble.is_some() && space.folder.ends_with("content") && space.counting.is_none());
}

#[test]
fn z23_zdm_connects_by_itself_when_downloads_wait() {
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let wait = |s: &mut Stage| {
        s.sample.edit(Id(1), |d| {
            d.url = "sftp://me@nas.example:22/a.iso".into();
            (d.state, d.problem) = (State::NeedsYou, Some(zdm_protocol::Problem::SignIn));
        });
        s.app.page = Page::List(None);
        s.tell(Message::Tick);
    };
    // Closed by hand: it stays closed.
    s.click(words::DISCONNECT());
    wait(&mut s);
    assert!(!s.app.servers.is_open(1));
    // After a start.
    s.app.servers.live.clear();
    wait(&mut s);
    assert!(s.app.servers.is_open(1) && s.get(1).state != State::NeedsYou);
    assert_eq!(s.app.page, Page::List(None), "nobody is taken elsewhere");
    // Without encryption ZDM never signs in by itself: in another network anybody could answer.
    for (kind, asks) in [(zdm_servers::Protocol::OpenDav, false), (zdm_servers::Protocol::Dav, true)] {
        s.app.servers.live.clear();
        s.app.servers.all[0].kind = kind;
        s.sample.edit(Id(1), |d| {
            d.url = format!("{}://me@nas.example:22/a.iso", kind.scheme());
            (d.state, d.problem) = (State::NeedsYou, Some(zdm_protocol::Problem::SignIn));
        });
        s.tell(Message::Tick);
        assert_eq!(!s.app.servers.live.is_empty(), asks, "{kind:?}");
    }
    s.app.servers.all[0].kind = zdm_servers::Protocol::Sftp;
    // With another key it says nothing and asks nothing; whoever opens the page sees why.
    *server.key.lock().unwrap() = "second".into();
    server.heard.lock().unwrap().clear();
    s.app.servers.live.clear();
    wait(&mut s);
    assert!(!s.app.servers.is_open(1) && s.app.dialog.is_none() && server.heard.lock().unwrap().is_empty());
    s.tell(Message::Tick);
    s.tell(Message::Servers(crate::servers::Message::Connect(1)));
    assert!(s.find(words::KEY_CHANGED()).is_some());
}

#[test]
fn z24_a_sync_is_seen_before_it_happens() {
    use crate::servers::Part;
    use crate::sync::Message as Sync;
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let did = || std::mem::take(&mut *server.did.lock().unwrap());
    let on = "/var/www/studio-site";
    let dir = std::env::temp_dir().join(format!("zdm-pair-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("content/news")).unwrap();
    for (name, size) in [("new.txt", 3), ("content/news/a.md", 3), ("logs", 1), ("index.html", 13_000)] {
        std::fs::write(dir.join(name), vec![b'x'; size]).unwrap();
    }
    let dir = dir.canonicalize().unwrap();
    s.click(words::SYNC());
    assert_eq!(s.app.servers.live[&1].part, Part::Sync);
    let look = |s: &mut Stage| {
        s.tell(Message::Sync(Sync::Look(1)));
    };
    look(&mut s);
    assert!(s.app.servers.sync[&1].found.is_none(), "no folder here yet");
    s.tell(Message::Sync(Sync::Here(1, dir.display().to_string())));
    s.tell(Message::Sync(Sync::Delete(1)));
    look(&mut s);
    assert!(did().is_empty(), "looking changes nothing");
    let acts = |s: &Stage| -> Vec<String> {
        let found = s.app.servers.sync[&1].found.as_ref().unwrap();
        found.changes.iter().map(|c| format!("{} {:?}", c.path, c.act)).collect()
    };
    // `logs` is a folder there that nobody can read, and `latest` a link: neither is touched.
    assert_eq!(
        acts(&s),
        [
            ".htaccess Delete",
            "config.toml Delete",
            "content/..\\news/first post.md Delete",
            "content/about.md Delete",
            "content/news/a.md Send",
            "index.html Send",
            "logs Keep",
            "new.txt Send",
            "styles.css Delete",
        ]
    );
    // One is left out by hand; the one in the way can't be switched on.
    let place = |s: &Stage, path: &str| {
        let found = s.app.servers.sync[&1].found.as_ref().unwrap();
        found.changes.iter().position(|c| c.path == path).unwrap()
    };
    for path in ["config.toml", "logs"] {
        let at = place(&s, path);
        s.tell(Message::Sync(Sync::Toggle(1, at)));
    }
    assert!(acts(&s).contains(&"config.toml Keep".into()) && acts(&s).contains(&"logs Keep".into()));
    s.tell(Message::Sync(Sync::Go(1)));
    assert!(did().is_empty(), "not without asking");
    s.click(words::DELETE_NOTHING());
    let all = did();
    let is = [
        format!("make_folder {on}/content/news"),
        format!("upload {on}/content/news/a.md"),
        format!("replace {on}/index.html"),
        format!("upload {on}/new.txt"),
    ];
    assert_eq!(all, is);
    // It looks again by itself. Now with deleting.
    assert!(s.app.servers.sync[&1].found.is_some() && s.app.notice.is_none());
    s.tell(Message::Sync(Sync::Go(1)));
    s.click(&words::sync_and_delete(5));
    let all = did();
    assert_eq!(all[0], format!("delete_seen {on} .htaccess,config.toml,styles.css"));
    assert_eq!(all.iter().filter(|d| d.starts_with("delete_seen")).count(), 3);
    // Another folder: what was found no longer counts, and a late answer neither.
    s.tell(Message::Sync(Sync::Here(1, "/somewhere/else".into())));
    assert!(s.app.servers.sync[&1].found.is_none());
    s.tell(Message::Sync(Sync::Go(1)));
    assert!(did().is_empty() && s.app.dialog.is_none());
    // The folders are remembered with the server.
    let pair = s.app.servers.all[0].pair.clone().unwrap();
    assert!(pair.here == dir.display().to_string() && pair.there == on && pair.delete);

    // From the server: nothing is deleted here.
    s.tell(Message::Sync(Sync::Here(1, dir.display().to_string())));
    s.tell(Message::Sync(Sync::Down(1, true)));
    look(&mut s);
    assert!(acts(&s).iter().all(|a| !a.ends_with("Delete")), "{:?}", acts(&s));
    s.tell(Message::Sync(Sync::Go(1)));
    let all = did();
    assert!(all.iter().all(|d| d.starts_with("fetch")) && !all.is_empty(), "{all:?}");
    assert!(!all.iter().any(|d| d.contains("..")), "a name that leads out: {all:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn z26_sites_of_filezilla_come_along() {
    use crate::servers::Way;
    use zdm_servers::Protocol;
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let dir = std::env::temp_dir().join(format!("zdm-sites-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sitemanager.xml");
    std::fs::write(&file, crate::import::SITES).unwrap();
    s.click(words::SERVERS());
    s.click(words::IMPORT());
    let choose = |s: &mut Stage, file: &std::path::Path| {
        let number = s.app.dialog_number;
        s.tell(Message::Dialog(number, Ask::Sites(Some(file.to_path_buf()))));
    };
    // Something else is said to be something else.
    std::fs::write(dir.join("other.xml"), "<html></html>").unwrap();
    choose(&mut s, &dir.join("other.xml"));
    assert!(s.find("This isn’t a file with FileZilla’s sites").is_some());
    choose(&mut s, &file);
    assert!(s.find("5 sites can be added").is_some());
    assert!(s.find("1 is here already").is_some() && s.find("4 can’t be added").is_some());
    let mine = || server.kept.lock().unwrap().get("me@nas.example:22").map(|w| w.0.clone());
    let before = mine();
    assert_eq!(before.as_deref(), Some("right"));
    s.click(&words::add_servers(5));
    assert_eq!(mine(), before, "the password somebody wrote here stays");
    let all: Vec<_> = s.app.servers.all[1..]
        .iter()
        .map(|a| (a.id, a.name.as_str(), a.kind, a.host.as_str(), a.port, a.start.as_str()))
        .collect();
    assert_eq!(
        all,
        [
            (2, "Studio", Protocol::Sftp, "files.example.org", 2222, "/var/www"),
            (3, "Web", Protocol::Ftps, "web.example.org", 21, ""),
            (4, "Cloud", Protocol::Dav, "cloud.example.org", 443, "/dav"),
            (5, "key.example.org", Protocol::Sftp, "key.example.org", 22, ""),
            (6, "Mine with another folder", Protocol::Sftp, "nas.example", 22, "/etc"),
        ]
    );
    assert!(s.app.servers.all[1..].iter().all(|a| a.key.is_none()), "each key is still to be seen");
    assert_eq!(s.app.servers.all[4].way, Way::Key { file: "/home/me/.ssh/id".into() });
    // The password went to the store, and nowhere else.
    assert_eq!(server.kept.lock().unwrap().get("me@files.example.org:2222").unwrap().0, "one");
    assert!(!format!("{:?}", s.app.servers.all).contains("one\""));
    assert!(s.app.dialog.is_none() && !s.app.servers.is_open(2), "nobody is connected by itself");
    // A second time there is nothing left to add.
    s.click(words::IMPORT());
    choose(&mut s, &file);
    assert!(s.find("6 are here already").is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn z36_an_invitation_is_all_one_needs() {
    use crate::servers::Way;
    let (mut s, server) = with_a_server();
    s.click(words::IT_MATCHES());
    let words_of = |code: char| {
        let (code, finger) = (code.to_string().repeat(40), "A".repeat(43));
        format!("zdm1-{code}@home.example:7422#{finger}?sara")
    };
    let paste = |s: &mut Stage, words: String| {
        s.click(words::SERVERS());
        s.click(words::ADD_SERVER());
        let number = s.app.dialog_number;
        s.tell(Message::Dialog(number, Ask::Server(crate::server_dialogs::Change::Host(words))));
    };
    // One that was used says so, and leaves nothing behind.
    *server.fails.lock().unwrap() = Some(("accept".into(), zdm_servers::Problem::Refused));
    paste(&mut s, words_of('a'));
    assert!(s.find("To home.example, as sara").is_some() && s.find(words::USER_NAME()).is_none());
    s.click(words::CONNECT());
    assert!(s.find(words::INVITATION_USED()).is_some() && s.app.servers.all.len() == 1);
    s.key(Named::Escape);
    *server.fails.lock().unwrap() = None;
    paste(&mut s, words_of('b'));
    s.key(Named::Enter);
    assert!(s.app.dialog.is_none() && s.app.servers.is_open(2), "connected, with no more questions");
    let new = s.app.servers.all[1].clone();
    assert_eq!((new.host.as_str(), new.port, new.user.as_str()), ("home.example", 7422, "sara"));
    assert!(s.find(words::SYNC()).is_some() && s.find(words::TERMINAL()).is_none(), "it has only files");
    // The server gets files by itself, into the folder that is shown.
    let did = || std::mem::take(&mut *server.did.lock().unwrap());
    did();
    s.click(words::ADD_LINK_FAR());
    s.write("nonsense");
    s.key(Named::Enter);
    assert!(did().is_empty() && s.app.dialog.is_some());
    let number = s.app.dialog_number;
    s.tell(Message::Dialog(number, Ask::Link("https://site.example/film.mkv".into())));
    s.click(words::TONIGHT());
    *server.fails.lock().unwrap() =
        Some(("tonight".into(), zdm_servers::Problem::Other("Only the owner.".into())));
    s.click(words::DOWNLOAD());
    assert!(s.find("Only the owner.").is_some());
    *server.fails.lock().unwrap() = None;
    s.click(words::DOWNLOAD());
    assert_eq!(did(), ["tonight https://site.example/film.mkv /var/www/studio-site"]);
    assert!(s.app.dialog.is_none() && s.app.notice.as_deref() == Some(words::SENT_FAR()));
    // From the browser: ZDM asks where to, connects by itself and shows the folders at the top.
    drop(s.app.update_servers(crate::servers::Message::Disconnect(2)));
    use zdm_protocol::door::Answer;
    let ask = |s: &mut Stage, what| {
        let (reply, mut said) = crate::door::Reply::new();
        s.tell(Message::Asked(what, reply));
        said.try_recv().expect("an answer")
    };
    let choose = |url: &str| zdm_protocol::door::Ask::Choose { url: url.into() };
    assert!(matches!(ask(&mut s, choose("file:///etc/passwd")), Answer::No { .. }) && s.app.dialog.is_none());
    assert_eq!(ask(&mut s, choose("https://site.example/clip.mkv")), Answer::Ok);
    assert!(s.find(words::DOWNLOAD_TO()).is_some());
    assert!(matches!(ask(&mut s, choose("https://site.example/x")), Answer::No { .. }), "nothing is lost");
    let number = s.app.dialog_number;
    s.tell(Message::Dialog(number, Ask::On(Some(2))));
    assert!(s.app.servers.is_open(2));
    {
        let live = s.app.servers.live.get_mut(&2).unwrap();
        live.folder = "/".into();
    }
    did();
    assert!(s.find(words::CHOOSE_ONE()).is_some());
    s.click(words::DOWNLOAD());
    assert!(did().is_empty(), "not before a folder is chosen");
    let number = s.app.dialog_number;
    s.tell(Message::Dialog(number, Ask::Folder("content".into())));
    s.click(words::DOWNLOAD());
    assert_eq!(did(), ["get https://site.example/clip.mkv /content"]);
    // And back to this computer, with the same link.
    assert_eq!(ask(&mut s, choose("https://site.example/clip.mkv")), Answer::Ok);
    for to in [Some(2), None] {
        let number = s.app.dialog_number;
        s.tell(Message::Dialog(number, Ask::On(to)));
    }
    assert!(matches!(&s.app.dialog, Some(Dialog::Add(add)) if add.link == "https://site.example/clip.mkv"));
    s.key(Named::Escape);
    let Way::Key { file } = &new.way else { panic!("{new:?}") };
    assert!(new.key.is_some() && std::path::Path::new(file).exists());
    // The code itself is written down nowhere, and the key goes with the server.
    assert!(!format!("{:?}", s.app.servers.all).contains("bbbb"));
    drop(s.app.remove_server(2));
    assert!(!std::path::Path::new(file).exists());
}
