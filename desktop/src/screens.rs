//! Draws the pages without a window. The pictures go to `target/screens`, to be laid beside the design.
use std::path::PathBuf;
use std::sync::Arc;

use iced::keyboard::Modifiers;
use iced::{Point, Size};
use zdm_protocol::{Id, Probe, Rule};
use zdm_ui_kit::{FONTS, Press, SANS};

use zdm_servers::Protocol;
use zdm_update::{Kind, Release};

use crate::app::{App, Filter, Message, Page, Tab};
use crate::dialogs::{Dialog, Message as Ask};
use crate::engine::Engine;
use crate::kinds::Category;
use crate::prefs::{Dock, Mode};
use crate::sample::{self, Sample};
use crate::server_dialogs::Change;
use crate::servers::{self, Link, Live, Part, Saved, Status, Way};
use crate::updates::State;
use crate::uploads::{Plan, Sending, Step};
use crate::{console, health, look, many, server_switch, sync};

pub fn app(sample: Sample, size: Size, light: bool) -> App {
    let mut app = App::new(Ok(Engine::Sample(Arc::new(sample))), None);
    app.fixed_now = Some(sample::now());
    let mega = |v: &[f32]| v.iter().map(|x| x * 1_000_000.0).collect();
    app.history.all = mega(&sample::ALL_SPEED);
    app.history.each.insert(Id(1), mega(&sample::ONE_SPEED));
    tell(&mut app, Message::Resized(size));
    tell(&mut app, Message::Mode(if light { Mode::Light } else { Mode::Dark }));
    app
}

fn tell(app: &mut App, message: Message) {
    // The task is for a real window.
    drop(app.update(message));
}

/// The window with nobody in front of it.
fn open(app: &App) -> iced_test::Simulator<'_, Message> {
    let mut settings = iced::Settings { default_font: SANS, ..iced::Settings::default() };
    settings.fonts.extend(FONTS.map(Into::into));
    iced_test::Simulator::with_size(settings, app.size, crate::view::view(app))
}

fn draw(app: &App, name: &str) {
    if std::env::var("PICTURE").is_ok_and(|only| only == "none") {
        // Built and laid out, which is where a language can go wrong.
        let _ = open(app).find("");
        return;
    }
    // PICTURE=Main draws only the pages whose name begins so.
    if std::env::var("PICTURE").is_ok_and(|only| !name.starts_with(&only)) {
        return;
    }
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/screens");
    std::fs::create_dir_all(&folder).unwrap();
    for drawn_by in ["-wgpu", "-tiny-skia", ""] {
        // An older picture would only be compared with the new one.
        let _ = std::fs::remove_file(folder.join(format!("{name}{drawn_by}.png")));
    }
    // Pictures are drawn at double size.
    zdm_ui_kit::set_scale(2.0);
    open(app).snapshot(&crate::base(app)).unwrap().matches_image(folder.join(name)).unwrap();
}

#[test]
#[ignore = "draws pictures"]
fn pictures() {
    // `SPEAKS=ar` draws them in Arabic.
    if let Ok(code) = std::env::var("SPEAKS") {
        crate::lang::choose(Some(&code));
    }
    for (light, look) in [(false, "Iris"), (true, "Mist")] {
        let at = |height| Size::new(1440.0, height);
        let name = |page: &str| format!("{page}-{look}");

        let mut main = app(Sample::new(), at(956.0), light);
        draw(&main, &name("Main"));
        tell(&mut main, Message::Tab(Tab::Pieces));
        draw(&main, &name("SidePieces"));
        tell(&mut main, Message::Tab(Tab::Connections));
        draw(&main, &name("SideConnections"));
        tell(&mut main, Message::Go(Page::Queue(1)));
        draw(&main, &name("OneQueue"));

        let mut several = app(Sample::new(), at(849.0), light);
        tell(&mut several, Message::Held(Modifiers::SHIFT));
        tell(&mut several, Message::Press(Id(3), Press::Once));
        tell(&mut several, Message::Menu(Id(3), Point::new(559.0, 404.0)));
        draw(&several, &name("Several"));

        let mut bottom = app(Sample::new(), at(1144.0), light);
        tell(&mut bottom, Message::Dock(Dock::Bottom));
        draw(&bottom, &name("Bottom"));
        tell(&mut bottom, Message::Tab(Tab::Pieces));
        draw(&bottom, &name("BottomPieces"));
        tell(&mut bottom, Message::Tab(Tab::Connections));
        draw(&bottom, &name("BottomConnections"));
        tell(&mut bottom, Message::Held(Modifiers::SHIFT));
        tell(&mut bottom, Message::Press(Id(3), Press::Once));
        draw(&bottom, &name("BottomSeveral"));

        let mut one = app(Sample::new(), at(870.0), light);
        tell(&mut one, Message::Press(Id(1), Press::Twice));
        draw(&one, &name("One"));
        tell(&mut one, Message::Go(Page::One(Id(6))));
        draw(&one, &name("OneExpired"));

        let mut split = app(Sample::split(), at(870.0), light);
        tell(&mut split, Message::Press(Id(1), Press::Twice));
        draw(&split, &name("OneSplit"));

        let mut add = app(Sample::new(), at(900.0), light);
        tell(&mut add, Message::AskAdd);
        draw(&add, &name("AddEmpty"));
        let link = "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso";
        let number = add.dialog_number;
        tell(&mut add, Message::Dialog(number, Ask::Link(link.into())));
        let found = Probe {
            name: "ubuntu-26.04-desktop-amd64.iso".into(),
            size: Some(5_900_000_000),
            resumable: true,
        };
        let number = add.dialog_number;
        tell(&mut add, Message::Dialog(number, Ask::Answered(1, Ok(found))));
        draw(&add, &name("Add"));
        let number = add.dialog_number;
        tell(&mut add, Message::Dialog(number, Ask::Link("https://example.com/film.mp4".into())));
        let failed = Ask::Answered(2, Err("The site didn't answer.".into()));
        let number = add.dialog_number;
        tell(&mut add, Message::Dialog(number, failed));
        draw(&add, &name("AddFailed"));
        tell(&mut add, Message::CloseDialog);
        tell(&mut add, Message::AskRemove(vec![Id(5)]));
        draw(&add, &name("Remove"));
        tell(&mut add, Message::AskRemove(vec![Id(5), Id(100), Id(101)]));
        draw(&add, &name("RemoveMixed"));
        tell(&mut add, Message::AskNewLink(Id(6)));
        draw(&add, &name("NewLink"));
        tell(&mut add, Message::AskQueue(Some(1)));
        draw(&add, &name("Queue"));
        let text =
            "https://data.example.org/set/dataset-part-[01-04].zip\nhttps://data.example.org/set/README.txt";
        tell(&mut add, Message::CloseDialog);
        tell(&mut add, Message::Pasted(Some(text.into())));
        let number = add.dialog_number;
        for (name, size) in [
            ("dataset-part-01.zip", 2_100),
            ("dataset-part-02.zip", 2_100),
            ("dataset-part-03.zip", 1_400),
            ("README.txt", 0),
        ] {
            let size = if size == 0 { 4_000 } else { size * 1_000_000 };
            let found = Ok(Probe { name: name.into(), size: Some(size), resumable: true });
            let found = many::Change::Answered(format!("https://data.example.org/set/{name}"), found);
            tell(&mut add, Message::Dialog(number, Ask::Many(found)));
        }
        let gone = Err(crate::words::engine("This link no longer works. Get a new one from the site."));
        let gone = many::Change::Answered("https://data.example.org/set/dataset-part-04.zip".into(), gone);
        tell(&mut add, Message::Dialog(number, Ask::Many(gone)));
        draw(&add, &name("Many"));

        let mut broken = App::new(Err("ZDM can't use the folder where it keeps its list.".into()), None);
        tell(&mut broken, Message::Resized(at(760.0)));
        tell(&mut broken, Message::Mode(if light { Mode::Light } else { Mode::Dark }));
        draw(&broken, &name("NoEngine"));
        draw(&app(Sample::empty(), at(760.0), light), &name("Empty"));

        let mut on = app(Sample::new(), at(870.0), light);
        tell(&mut on, Message::Go(Page::Servers));
        draw(&on, &name("ServersNone"));
        on.open_dialog(Dialog::Import(Box::new(crate::import::sample())));
        draw(&on, &name("ServersImport"));
        tell(&mut on, Message::CloseDialog);
        let saved = |id, name: &str, host: &str, user: &str| Saved {
            id,
            name: name.into(),
            host: host.into(),
            port: 22,
            kind: Protocol::Sftp,
            start: String::new(),
            user: user.into(),
            way: Way::Password,
            remember: true,
            key: None,
            pair: None,
            only_files: false,
        };
        on.servers.all = vec![
            saved(1, "Studio server", "files.studio.example", "user"),
            saved(2, "Home NAS", "nas.home.example", "amer"),
            saved(3, "Backups", "backup.example", "backups"),
            saved(4, "Old hosting", "old.example", "web12"),
        ];
        let live = |status| Live { status, ..Live::default() };
        let server = Arc::new(sample::Server::default());
        let (folder, entries) = server.look(None).unwrap();
        let mut open = Live { folder, entries, ..live(Status::Open(Link::Sample(server))) };
        open.chosen.only(Id(5));
        on.servers.live.insert(1, open);
        on.servers.live.insert(2, live(Status::Opening));
        on.servers.live.insert(4, live(Status::Failed(crate::words::NEEDS_PASSWORD().into())));
        draw(&on, &name("Servers"));
        tell(&mut on, Message::Go(Page::Server(1)));
        draw(&on, &name("ServerFiles"));
        let file = |name: &str, size, there| Step::File {
            file: name.into(),
            path: format!("/var/www/studio-site/{name}"),
            size,
            there,
        };
        let sending = Sending {
            now: file("hero.webp", 48_000_000, false),
            next: vec![file("index.html", 14_000, true), file("intro.mp4", 90_000_000, false)].into(),
            way: Arc::default(),
            done: (1, 20_000_000),
            failed: Vec::new(),
            sync: false,
        };
        sending.way.sent.store(31_000_000, std::sync::atomic::Ordering::Relaxed);
        on.servers.sending.insert(1, sending);
        draw(&on, &name("ServerUpload"));
        tell(&mut on, Message::Go(Page::Settings));
        tell(&mut on, Message::Set(look::Change::Part(look::Part::Servers)));
        draw(&on, &name("SwitchOn"));
        tell(&mut on, Message::Switch(server_switch::Message::Off));
        draw(&on, &name("SwitchAsk"));
        tell(&mut on, Message::CloseDialog);
        on.prefs.servers_ending = true;
        draw(&on, &name("SwitchEnding"));
        (on.prefs.servers_ending, on.prefs.servers) = (false, false);
        draw(&on, &name("SwitchOff"));
        on.prefs.servers = true;
        tell(&mut on, Message::Go(Page::Server(1)));
        on.files_over = true;
        draw(&on, &name("ServerDrop"));
        on.files_over = false;
        let steps = vec![file("index.html", 14_000, true), file("styles.css", 48_000, true)];
        on.open_dialog(Dialog::Replace { id: 1, plan: Plan { steps, ..Plan::default() } });
        draw(&on, &name("ServerReplace"));
        tell(&mut on, Message::CloseDialog);
        on.servers.sending.clear();
        tell(&mut on, Message::Console(console::Message::Show(1, Part::Terminal)));
        let shell = "\x1b[1;32muser@studio\x1b[0m:\x1b[1;34m~\x1b[0m$ cd /var/www/studio-site && ls\r\n\
            \x1b[1;34massets\x1b[0m  config.toml  \x1b[1;34mcontent\x1b[0m  index.html  \x1b[1;34mlogs\x1b[0m\r\n\
            \x1b[1;32muser@studio\x1b[0m:\x1b[1;34m/var/www/studio-site\x1b[0m$ systemctl status nginx\r\n\
            \x1b[1;32m●\x1b[0m nginx.service - A high performance web server\r\n\
            \x20    Active: \x1b[1;32mactive (running)\x1b[0m since Mon 2026-12-07 04:12:51 UTC; 18 days ago\r\n\
            \x1b[33mwarning:\x1b[0m 2 old logs, \x1b[31m1 error\x1b[0m, \x1b[36m4 workers\x1b[0m, \x1b[35mpid 812\x1b[0m\r\n\
            \x1b[1;32muser@studio\x1b[0m:\x1b[1;34m/var/www/studio-site\x1b[0m$ ";
        let console = on.servers.consoles.get_mut(&1).unwrap();
        console.term.resize(130, 28);
        console.term.feed(shell.as_bytes());
        draw(&on, &name("ServerTerminal"));
        let sample = sample::Server::default();
        let mut health = health::Health::default();
        (0..30).for_each(|_| health.note(sample.health().unwrap()));
        for (i, value) in health.processor.iter_mut().enumerate() {
            *value += sample::ALL_SPEED[i] / 400.0;
        }
        health.docker = Some(Ok(Some(sample.containers())));
        on.servers.health.insert(1, health);
        tell(&mut on, Message::Console(console::Message::Show(1, Part::Status)));
        draw(&on, &name("ServerStatus"));
        tell(&mut on, Message::Console(console::Message::Show(1, Part::Docker)));
        draw(&on, &name("ServerDocker"));
        let log = "\x1b[32mINFO\x1b[0m  worker 1.5 starts\n\x1b[33mWARN\x1b[0m  470 of 512 MB used\n\x1b[31mERROR\x1b[0m killed\n";
        tell(&mut on, Message::Health(health::Message::Log(1, "worker".into(), Ok(log.into()))));
        draw(&on, &name("ServerLog"));
        tell(&mut on, Message::CloseDialog);
        let folder = "/var/www/studio-site".to_string();
        let space = Some(sample.space(&folder).unwrap());
        on.servers.health.get_mut(&1).unwrap().space =
            health::Counted { folder, space, ..Default::default() };
        tell(&mut on, Message::Console(console::Message::Show(1, Part::Space)));
        draw(&on, &name("ServerSpace"));
        tell(&mut on, Message::Console(console::Message::Show(1, Part::Sync)));
        draw(&on, &name("ServerSyncStart"));
        on.servers.sync.insert(1, sync::sample());
        draw(&on, &name("ServerSync"));
        tell(&mut on, Message::Sync(sync::Message::Go(1)));
        draw(&on, &name("ServerSyncDelete"));
        tell(&mut on, Message::CloseDialog);
        on.servers.sync.get_mut(&1).unwrap().found.as_mut().unwrap().changes.clear();
        draw(&on, &name("ServerSyncSame"));
        tell(&mut on, Message::Console(console::Message::Show(1, Part::Files)));
        tell(&mut on, Message::Go(Page::Server(4)));
        draw(&on, &name("ServerFailed"));
        tell(&mut on, Message::Servers(servers::Message::Ask(None)));
        draw(&on, &name("ServerAdd"));
        for change in [Change::Kind(Protocol::Dav), Change::Host("http://nas.home.example/dav".into())] {
            let number = on.dialog_number;
            tell(&mut on, Message::Dialog(number, Ask::Server(change)));
        }
        draw(&on, &name("ServerAddDav"));
        let invitation = format!("zdm1-{}@home.example:7422#{}?sara", "4".repeat(40), "k".repeat(43));
        let number = on.dialog_number;
        tell(&mut on, Message::Dialog(number, Ask::Server(Change::Host(invitation))));
        draw(&on, &name("ServerInvited"));
        tell(
            &mut on,
            Message::Dialog(number, Ask::Server(Change::Host("http://nas.home.example/dav".into()))),
        );
        for change in [Change::Kind(Protocol::S3), Change::Host("https://s3.example.org/photos".into())] {
            let number = on.dialog_number;
            tell(&mut on, Message::Dialog(number, Ask::Server(change)));
        }
        draw(&on, &name("ServerAddS3"));
        for change in [Change::Kind(Protocol::Ftps), Change::Host("ftp://ftp.example.org".into())] {
            let number = on.dialog_number;
            tell(&mut on, Message::Dialog(number, Ask::Server(change)));
        }
        draw(&on, &name("ServerAddFtp"));
        tell(&mut on, Message::Servers(servers::Message::Ask(Some(1))));
        draw(&on, &name("ServerEdit"));
        let print = |c: &str| format!("SHA256:{}", c.repeat(21));
        let trust = |before| Dialog::Trust { id: 1, key: "k".into(), fingerprint: print("x7"), before };
        on.open_dialog(trust(None));
        draw(&on, &name("ServerTrust"));
        on.open_dialog(trust(Some(print("aB"))));
        draw(&on, &name("ServerTrustChanged"));
        on.servers.all[0].kind = Protocol::Dav;
        let fingerprint = ["4F", "A1", "09", "C7"].repeat(8).join(":");
        on.open_dialog(Dialog::Trust { id: 1, key: "k".into(), fingerprint, before: None });
        draw(&on, &name("ServerCertificate"));
        on.servers.all[0].kind = Protocol::Sftp;
        on.open_dialog(Dialog::sign_in(4, true, true));
        draw(&on, &name("ServerSignIn"));

        let mut other = app(Sample::new(), at(1500.0), light);
        tell(&mut other, Message::Go(Page::Settings));
        other.size = at(760.0);
        let rule = |site: &str, folder: Option<&str>, connections| Rule {
            site: site.into(),
            folder: folder.map(Into::into),
            connections,
            queue: None,
        };
        other.settings.rules = vec![
            rule("images.nasa.gov", Some("Videos/Space"), None),
            rule("releases.ubuntu.com", None, Some(8)),
        ];
        other.size = at(900.0);
        draw(&other, &name("Settings"));
        tell(&mut other, Message::AskRule(Some(0)));
        draw(&other, &name("Rule"));
        tell(&mut other, Message::CloseDialog);
        other.size = at(1500.0);
        tell(&mut other, Message::Set(look::Change::Part(look::Part::Appearance)));
        draw(&other, &name("Appearance"));
        other.size = at(900.0);
        other.prefs.browsers.insert("Firefox".into());
        tell(&mut other, Message::Set(look::Change::Part(look::Part::Browser)));
        draw(&other, &name("Browser"));
        tell(&mut other, Message::Set(look::Change::Part(look::Part::Updates)));
        other.updates.state = State::Found(Release { version: "0.2.0".into(), files: Default::default() });
        other.updates.installed = Kind::WindowsSetup;
        other.size = at(1500.0);
        draw(&other, &name("Update"));
        (other.updates.state, other.size) = (State::Quiet, at(956.0));
        tell(&mut other, Message::Go(Page::List(Some(Category::Video))));
        draw(&other, &name("Category"));
        tell(&mut other, Message::Go(Page::List(None)));
        tell(&mut other, Message::Filter(Filter::Finished));
        draw(&other, &name("Finished"));
        draw(&app(Sample::new(), Size::new(980.0, 640.0), light), &name("Small"));
    }
}
