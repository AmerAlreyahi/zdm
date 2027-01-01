//! Settings: what a new download starts with, how the window looks, and updates.
use iced::widget::{Column, Row, Space, column, container, row};
use iced::{Alignment, Element, Length, Task};
use zdm_ui_kit::{Button, Field, Icon, Kind, THEMES, Theme, Tone, dim, gap, set_still};

use crate::app::{App, Message};
use crate::prefs::Mode;
use crate::{lang, rules, server_switch, updates, words};

/// What it is about at one side, and what can be changed at the other.
pub fn section<'a>(
    app: &App,
    title: &'a str,
    below: impl iced::widget::text::IntoFragment<'a>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let ui = app.ui;
    let says = column![ui.text(title, Kind::Title, ui.t.fg), ui.note(below, Kind::Small, ui.t.fg_3)];
    row![container(says.spacing(gap::XS)).width(dim::SECTION), body].spacing(gap::WIDE).into()
}

fn themes(app: &App, light: bool) -> Element<'_, Message> {
    let ui = app.ui;
    let here = if light { &app.prefs.day } else { &app.prefs.night };
    let all: Vec<&'static Theme> = THEMES.iter().filter(|t| t.light == light).collect();
    let swatch = |t: &&'static Theme| ui.swatch(t, words::theme(t.key), t.key == here, Message::Theme(t.key));
    let in_a_row = if app.size.width < dim::NARROW { 2 } else { 3 };
    let rows = all.chunks(in_a_row).map(|some| {
        // An empty place keeps the others in their columns.
        let empty = (some.len()..in_a_row).map(|_| Space::new().width(Length::Fill).into());
        Row::with_children(some.iter().map(swatch).chain(empty)).spacing(gap::M).into()
    });
    let title = if light { words::BY_DAY() } else { words::AT_NIGHT() };
    let rows = Column::with_children(rows).spacing(gap::M);
    column![ui.text(title, Kind::SmallMedium, ui.t.fg_2), rows].spacing(gap::M).into()
}

/// The parts of the settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Downloads,
    Appearance,
    Browser,
    Servers,
    Updates,
}

#[derive(Debug, Clone)]
pub enum Change {
    Part(Part),
    Connections(u8),
    AtOnce(u8),
    Limit(String),
    Browse,
    Browsed(Option<String>),
    Sort(bool),
    Language(Option<&'static str>),
    Still(bool),
    Gradient(bool),
}

const MB: f64 = 1_000_000.0;
const MOST_CONNECTIONS: u8 = 16;
const MOST_AT_ONCE: u8 = 10;

/// `2.5` for a limit of 2.5 MB a second, nothing for none.
pub fn limit_words(bytes: u64) -> String {
    if bytes == 0 { String::new() } else { (bytes as f64 / MB).to_string() }
}

/// Bytes a second. None while it isn't a number.
fn limit_of(words: &str) -> Option<u64> {
    let words = words.trim().replace(',', ".");
    if words.is_empty() {
        return Some(0);
    }
    let plain = words.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let number = words.parse::<f64>().ok().filter(|n| plain && *n <= 100_000.0)?;
    // Less than this would only look like a broken connection.
    (number == 0.0 || number >= 0.01).then_some((number * MB) as u64)
}

pub fn update(app: &mut App, change: Change) -> Task<Message> {
    match change {
        Change::Part(part) => {
            app.settings_part = part;
            return Task::none();
        }
        Change::Language(code) => {
            app.prefs.language = code.map(Into::into);
            lang::choose(code);
            app.save_prefs();
            return Task::none();
        }
        Change::Still(on) => {
            app.prefs.still = on;
            set_still(on);
            app.save_prefs();
            return Task::none();
        }
        Change::Gradient(on) => {
            app.prefs.gradient = on;
            app.save_prefs();
            return Task::none();
        }
        Change::Sort(on) => {
            app.prefs.sort = on;
            app.save_prefs();
            return Task::none();
        }
        Change::Browse => {
            let start = std::path::PathBuf::from(&app.settings.folder);
            let ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_FOLDER()).set_directory(start);
            return Task::perform(ask.pick_folder(), |picked| {
                Message::Set(Change::Browsed(picked.map(|f| f.path().display().to_string())))
            });
        }
        Change::Browsed(folder) => match folder {
            Some(folder) => app.settings.folder = folder,
            None => return Task::none(),
        },
        Change::Connections(count) => app.settings.connections = count,
        Change::AtOnce(count) => app.settings.at_once = count,
        Change::Limit(words) => {
            let limit = limit_of(&words);
            app.limit = words;
            match limit {
                Some(limit) => app.settings.down_limit = limit,
                None => return Task::none(),
            }
        }
    }
    app.engine.set_settings(app.settings.clone());
    Task::none()
}

pub fn line<'a>(
    app: &App,
    title: &'a str,
    below: impl iced::widget::text::IntoFragment<'a>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let ui = app.ui;
    let says =
        column![ui.text(title, Kind::Body, ui.t.fg), ui.cut(below.into_fragment(), Kind::Micro, ui.t.fg_3)];
    ui.between(says, control)
}

fn downloads(app: &App) -> Element<'_, Message> {
    let ui = app.ui;
    let say = Message::Set;
    let slider = |most, value: u8, change: fn(u8) -> Change| {
        let slider = ui.slider(1, most, value.clamp(1, most), move |n| say(change(n)));
        let value = container(ui.text(value.to_string(), Kind::Strong, ui.t.fg)).width(dim::NUMBER);
        row![container(slider).width(dim::SETTING), value].spacing(gap::M).align_y(Alignment::Center)
    };
    let limit = Field::new(&app.limit, words::NO_LIMIT_HINT(), move |s| say(Change::Limit(s)));
    let limit = row![
        container(ui.field(limit)).width(dim::SHORT_FIELD),
        ui.text(words::MB_S(), Kind::Plain, ui.t.fg_3)
    ];
    let limit_says = if limit_of(&app.limit).is_none() { words::LIMIT_BAD() } else { words::LIMIT_SUB() };
    let speed = column![
        line(
            app,
            words::CONNECTIONS_EACH(),
            words::CONNECTIONS_SUB(),
            slider(MOST_CONNECTIONS, app.settings.connections, Change::Connections)
        ),
        ui.rule(),
        line(
            app,
            words::AT_ONCE_ALL(),
            words::AT_ONCE_SUB(),
            slider(MOST_AT_ONCE, app.settings.at_once, Change::AtOnce)
        ),
        ui.rule(),
        line(app, words::SPEED_LIMIT(), limit_says, limit.spacing(gap::M).align_y(Alignment::Center)),
    ];
    let choose = ui.button(Button::Plain, Some(Icon::Folder), words::CHOOSE(), Some(say(Change::Browse)));
    let saving = column![
        line(app, words::FOLDER(), app.settings.folder.as_str(), choose),
        ui.rule(),
        line(
            app,
            words::SORT(),
            words::SORT_SUB(),
            ui.switch(app.prefs.sort, say(Change::Sort(!app.prefs.sort)))
        ),
    ];
    column![
        section(
            app,
            words::SPEED_TITLE(),
            words::SPEED_TITLE_SUB(),
            ui.card(speed.spacing(gap::PAGE)).into()
        ),
        ui.rule(),
        section(app, words::SAVING(), words::SAVING_SUB(), ui.card(saving.spacing(gap::PAGE)).into()),
        ui.rule(),
        section(app, words::RULES(), words::RULES_SUB(), ui.card(rules::list(app)).into()),
    ]
    .spacing(gap::PAGE)
    .into()
}

#[derive(Clone, PartialEq)]
struct Speaks(Option<&'static str>, &'static str);

impl std::fmt::Display for Speaks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

fn language(app: &App) -> Element<'_, Message> {
    let mut all = vec![Speaks(None, words::LANGUAGE_OF_COMPUTER())];
    all.extend(lang::ALL.iter().map(|l| Speaks(Some(l.code), l.name)));
    let now = all.iter().find(|s| s.0 == app.prefs.language.as_deref()).or(all.first()).cloned();
    let pick = app.ui.select(all, now, |s: Speaks| Message::Set(Change::Language(s.0)));
    line(app, words::LANGUAGE(), words::LANGUAGE_SUB(), container(pick).width(dim::SETTING))
}

fn appearance(app: &App) -> Element<'_, Message> {
    let ui = app.ui;
    let mode = |words: &str, mode| (words.to_string(), app.prefs.mode == mode, Message::Mode(mode));
    let modes = ui.choice(vec![
        mode(words::AUTOMATIC(), Mode::Automatic),
        mode(words::DARK(), Mode::Dark),
        mode(words::LIGHT(), Mode::Light),
    ]);
    let still = ui.switch(app.prefs.still, Message::Set(Change::Still(!app.prefs.still)));
    let gradient = ui.switch(app.prefs.gradient, Message::Set(Change::Gradient(!app.prefs.gradient)));
    let general = column![
        language(app),
        ui.rule(),
        line(app, words::LIGHT_OR_DARK(), words::LIGHT_OR_DARK_SUB(), modes),
        ui.rule(),
        line(app, words::GRADIENT(), words::GRADIENT_SUB(), gradient),
        ui.rule(),
        line(app, words::LESS_MOVEMENT(), words::LESS_MOVEMENT_SUB(), still),
    ];
    let all = column![themes(app, false), themes(app, true)].spacing(gap::PAGE);
    column![
        section(app, words::GENERAL(), words::GENERAL_SUB(), ui.card(general.spacing(gap::PAGE)).into()),
        ui.rule(),
        section(app, words::THEMES(), words::themes(THEMES.len()), all.into()),
    ]
    .spacing(gap::PAGE)
    .into()
}

/// A browser as the extension calls it, and where the extension for it lives.
struct Browser {
    name: &'static str,
    whole: &'static str,
    store: &'static str,
    page: &'static str,
}

const BROWSERS: [Browser; 3] = [
    Browser {
        name: "Chrome",
        whole: "Google Chrome",
        store: "Chrome Web Store",
        page: "https://chromewebstore.google.com/detail/gcpganeamoaamckajfnokpnfmdjmpepc",
    },
    Browser {
        name: "Edge",
        whole: "Microsoft Edge",
        store: "Microsoft Edge Add-ons",
        page: "https://microsoftedge.microsoft.com/addons/detail/zero-download-manager/fcbebdhoafdmehjcndagkhdlncocabaj",
    },
    Browser {
        name: "Firefox",
        whole: "Mozilla Firefox",
        store: "Firefox Add-ons",
        page: "https://addons.mozilla.org/en-US/firefox/addon/zero-download-manager/",
    },
];
const HOW: &str = "https://github.com/AmerAlreyahi/zdm/blob/main/docs/GUIDE.md#the-browser-extension";

fn browsers(app: &App) -> Element<'_, Message> {
    let ui = app.ui;
    let mut all = Column::new().spacing(gap::PAGE);
    for (n, browser) in BROWSERS.iter().enumerate() {
        // An extension can't be seen from outside: ZDM only knows whether it has ever called.
        let (says, state) = if app.prefs.browsers.contains(browser.name) {
            let called = ui.status(Icon::Check, words::CONNECTED(), Tone::Good);
            (words::BROWSER_CALLED().to_string(), called)
        } else {
            let open = Some(Message::OpenPage(browser.page.into()));
            let add = ui.button(Button::Plain, Some(Icon::Plus), words::add_to(browser.name), open);
            (words::store_page(browser.store), add)
        };
        let one = row![ui.icon(Icon::Globe, dim::ICON, Tone::Plain), line(app, browser.whole, says, state)];
        all = all.push((n > 0).then(|| ui.rule()));
        all = all.push(one.spacing(gap::XL).align_y(Alignment::Center));
    }
    let guide = ui.button(Button::Plain, None, words::OPEN_GUIDE(), Some(Message::OpenPage(HOW.into())));
    let guide = line(app, words::NOT_WORKING(), words::ADD_EXTENSION_SUB(), guide);
    column![
        section(app, words::YOUR_BROWSERS(), words::YOUR_BROWSERS_SUB(), ui.card(all).into()),
        ui.rule(),
        section(app, words::EXTENSION(), words::EXTENSION_SUB(), ui.card(guide).into()),
    ]
    .spacing(gap::PAGE)
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let ui = app.ui;
    let (says, page) = match app.settings_part {
        Part::Downloads => (words::DOWNLOADS_SUB(), downloads(app)),
        Part::Appearance => (words::APPEARANCE_SUB(), appearance(app)),
        Part::Browser => (words::BROWSER_SUB(), browsers(app)),
        Part::Servers => (words::SERVERS_TAB_SUB(), server_switch::settings(app)),
        Part::Updates => {
            let all = updates::settings(app);
            (words::ONCE_A_DAY(), section(app, words::UPDATES(), words::NEWER_ZDM(), all))
        }
    };
    let part = |words, part| (words, app.settings_part == part, Message::Set(Change::Part(part)));
    let tabs = ui.page_tabs(vec![
        part(words::DOWNLOADS(), Part::Downloads),
        part(words::APPEARANCE(), Part::Appearance),
        part(words::BROWSER(), Part::Browser),
        part(words::SERVERS(), Part::Servers),
        part(words::UPDATES(), Part::Updates),
    ]);
    let head =
        column![ui.text(words::SETTINGS(), Kind::PageTitle, ui.t.fg), ui.text(says, Kind::Plain, ui.t.fg_2)];
    column![head.spacing(gap::HAIR), tabs, ui.page(page)].spacing(gap::PAGE).into()
}

#[cfg(test)]
mod tests {
    use super::{limit_of, limit_words};

    #[test]
    fn a_limit_is_written_in_megabytes() {
        for (words, is) in [
            ("", Some(0)),
            ("2.5", Some(2_500_000)),
            (" 10 ", Some(10_000_000)),
            ("0,5", Some(500_000)),
            ("0", Some(0)),
        ] {
            assert_eq!(limit_of(words), is, "{words}");
        }
        for bad in ["fast", "-1", "1e9", "NaN", "0.001", "1.2.3", "999999999"] {
            assert_eq!(limit_of(bad), None, "{bad}");
        }
        assert_eq!((limit_words(0).as_str(), limit_words(2_500_000).as_str()), ("", "2.5"));
    }
}
