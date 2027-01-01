//! A newer ZDM: looking for it, saying so, and changing places with it.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use iced::widget::{Column, column, row};
use iced::{Alignment, Element, Task};
use zdm_ui_kit::{Button, Icon, Kind, Tone, gap};
use zdm_update::{Error, Kind as Installed, Ready, Release, Source};

use crate::app::{self, App};
use crate::{door, format, prefs, words};

const DAY: i64 = 24 * 60 * 60;

/// The checked file goes from one message to the next, and only one can have it.
#[derive(Clone)]
pub struct Parcel(Arc<Mutex<Option<Ready>>>);

impl std::fmt::Debug for Parcel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Parcel")
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Look if a day has passed.
    Hourly,
    Look,
    Looked(Result<Option<Release>, Error>),
    /// Fetch it and change places, or show its page where ZDM can't do that itself.
    Take,
    Arrived(Result<Parcel, Error>),
    Later,
    Auto(bool),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Quiet,
    Looking,
    /// There is none.
    Newest,
    Found(Release),
    Fetching(Release),
    Trouble(Error),
}

pub struct Updates {
    pub state: State,
    /// The box in the sidebar was sent away until the next start.
    later: bool,
    pub installed: Installed,
    pub source: Source,
}

impl Updates {
    pub fn new() -> Self {
        Self { state: State::Quiet, later: false, installed: zdm_update::kind(), source: Source::default() }
    }
}

fn say(message: Message) -> app::Message {
    app::Message::Update(message)
}

pub fn update(app: &mut App, message: Message) -> Task<app::Message> {
    match message {
        Message::Hourly => {
            // A clock that was set back must not stop it for ever.
            let past = app.now() - app.prefs.looked;
            if app.prefs.look_for_updates && !(0..DAY).contains(&past) {
                return update(app, Message::Look);
            }
        }
        Message::Look if matches!(app.updates.state, State::Looking | State::Fetching(_)) => {}
        Message::Look => {
            app.updates.state = State::Looking;
            let source = app.updates.source.clone();
            let look = async move { source.look(env!("CARGO_PKG_VERSION")).await };
            return Task::perform(look, |found| say(Message::Looked(found)));
        }
        Message::Looked(found) => {
            if found.is_ok() {
                app.prefs.looked = app.now();
                app.save_prefs();
            }
            app.updates.state = match found {
                Ok(Some(release)) => State::Found(release),
                Ok(None) => State::Newest,
                Err(e) => State::Trouble(e),
            };
        }
        Message::Take => {
            let State::Found(release) = &app.updates.state else { return Task::none() };
            let release = release.clone();
            let (Some(target), Some(folder)) = (app.updates.installed.target(), prefs::folder()) else {
                return Task::done(app::Message::OpenPage(release.notes()));
            };
            app.updates.state = State::Fetching(release.clone());
            let source = app.updates.source.clone();
            let fetch = async move {
                let folder: PathBuf = folder.join("updates");
                let ready = source.download(&release, &target, &folder, |_| ()).await?;
                Ok(Parcel(Arc::new(Mutex::new(Some(ready)))))
            };
            return Task::perform(fetch, |parcel| say(Message::Arrived(parcel)));
        }
        Message::Arrived(Err(e)) => app.updates.state = State::Trouble(e),
        Message::Arrived(Ok(parcel)) => {
            let ready = parcel.0.lock().unwrap_or_else(PoisonError::into_inner).take();
            let installed = app.updates.installed.clone();
            let (hide, close) = app.leave();
            let swap = async move {
                close.await;
                // From here on nobody is sent to this ZDM any more.
                door::shut();
                let done = tokio::task::spawn_blocking(move || {
                    ready.is_some_and(|ready| ready.install(&installed).is_ok())
                });
                if !done.await.unwrap_or(false) {
                    // Better the old ZDM than none.
                    let _ = std::env::current_exe().map(|zdm| std::process::Command::new(zdm).spawn());
                }
            };
            return hide.chain(Task::perform(swap, |()| app::Message::Closed));
        }
        Message::Later => app.updates.later = true,
        Message::Auto(on) => {
            app.prefs.look_for_updates = on;
            app.save_prefs();
        }
    }
    Task::none()
}

/// The box above the speed.
pub fn ask(app: &App) -> Option<Element<'_, app::Message>> {
    let ui = app.ui;
    let (release, busy) = match &app.updates.state {
        State::Found(release) if !app.updates.later => (release, false),
        State::Fetching(release) => (release, true),
        _ => return None,
    };
    let itself = app.updates.installed.target().is_some();
    let does = if itself { words::RESTART_NOW() } else { words::SEE_IT() };
    let sub = match (busy, itself) {
        (true, _) => words::FETCHING_UPDATE(),
        (false, true) => words::GO_ON_AFTER(),
        (false, false) => words::HOW_TO_UPDATE(),
    };
    let buttons = row![
        ui.button(Button::Main, None, does, (!busy).then_some(say(Message::Take))),
        ui.button(Button::Quiet, None, words::LATER(), (!busy).then_some(say(Message::Later))),
    ];
    let says = column![
        ui.text(words::update_ready(&release.version), Kind::Strong, ui.t.fg),
        ui.words(sub, Kind::Micro, ui.t.fg_3),
    ];
    Some(column![says.spacing(gap::HAIR), buttons.spacing(gap::S).wrap()].spacing(gap::M).into())
}

/// The part of the settings.
pub fn settings(app: &App) -> Element<'_, app::Message> {
    let ui = app.ui;
    let looked = (app.prefs.looked > 0).then(|| words::looked(&format::day(app.prefs.looked, app.now())));
    let (tone, state) = match &app.updates.state {
        State::Quiet => (Tone::Plain, looked.unwrap_or_default()),
        State::Looking => (Tone::Plain, words::LOOKING_FOR_UPDATE().into()),
        State::Newest => (Tone::Good, words::NEWEST().into()),
        State::Found(release) => (Tone::Good, words::update_ready(&release.version)),
        State::Fetching(_) => (Tone::Plain, words::FETCHING_UPDATE().into()),
        State::Trouble(e) => (Tone::Warn, words::engine(&e.to_string())),
    };
    let busy = matches!(app.updates.state, State::Looking | State::Fetching(_));
    let press = match app.updates.state {
        State::Found(_) if app.updates.installed.target().is_some() => (words::RESTART_NOW(), Message::Take),
        State::Found(_) => (words::SEE_IT(), Message::Take),
        _ => (words::LOOK_NOW(), Message::Look),
    };
    let version = column![
        ui.text(words::version(env!("CARGO_PKG_VERSION")), Kind::Strong, ui.t.fg),
        ui.words(state, Kind::Micro, ui.tone(tone)),
    ];
    let auto = column![
        ui.text(words::LOOK_FOR_UPDATES(), Kind::Body, ui.t.fg),
        ui.text(words::EVERY_DAY(), Kind::Micro, ui.t.fg_3),
    ];
    let on = app.prefs.look_for_updates;
    let rows: Column<'_, _> = column![
        ui.between(
            row![ui.brand(), version].spacing(gap::XL).align_y(Alignment::Center),
            ui.button(Button::Plain, Some(Icon::Refresh), press.0, (!busy).then_some(say(press.1)))
        ),
        ui.rule(),
        ui.between(auto, ui.switch(on, say(Message::Auto(!on)))),
    ];
    ui.card(rows.spacing(gap::L)).into()
}
