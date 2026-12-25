//! Settings: how the window looks.
use iced::Element;
use iced::widget::{Column, Row, column, container, row};
use zdm_ui_kit::{Kind, THEMES, Theme, dim, gap};

use crate::app::{App, Message};
use crate::prefs::Mode;
use crate::{updates, words};

const IN_A_ROW: usize = 3;

fn section<'a>(app: &App, title: &'a str, body: Element<'a, Message>) -> Element<'a, Message> {
    let title = container(app.ui.text(title, Kind::Title, app.ui.t.fg)).width(dim::SECTION);
    row![title, body].spacing(gap::WIDE).into()
}

fn themes(app: &App, light: bool) -> Element<'_, Message> {
    let ui = app.ui;
    let here = if light { &app.prefs.day } else { &app.prefs.night };
    let all: Vec<&'static Theme> = THEMES.iter().filter(|t| t.light == light).collect();
    let swatch =
        |t: &&'static Theme| ui.swatch(t, words::APP, words::DOWNLOADS, t.key == here, Message::Theme(t.key));
    let rows =
        all.chunks(IN_A_ROW).map(|some| Row::with_children(some.iter().map(swatch)).spacing(gap::M).into());
    ui.card(Column::with_children(rows).spacing(gap::PAGE)).into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let ui = app.ui;
    let head = column![
        ui.text(words::SETTINGS, Kind::PageTitle, ui.t.fg),
        ui.text(words::themes(THEMES.len()), Kind::Plain, ui.t.fg_2)
    ];
    let mode = |words: &str, mode| (words.to_string(), app.prefs.mode == mode, Message::Mode(mode));
    let modes = ui.choice(vec![
        mode(words::AUTOMATIC, Mode::Automatic),
        mode(words::DARK, Mode::Dark),
        mode(words::LIGHT, Mode::Light),
    ]);
    let says = column![
        ui.text(words::LIGHT_OR_DARK, Kind::Body, ui.t.fg),
        ui.text(words::LIGHT_OR_DARK_SUB, Kind::Micro, ui.t.fg_3)
    ];
    let page = column![
        section(app, words::UPDATES, updates::settings(app)),
        ui.rule(),
        section(app, words::MODE, ui.card(ui.between(says, modes)).into()),
        ui.rule(),
        section(app, words::AT_NIGHT, themes(app, false)),
        ui.rule(),
        section(app, words::BY_DAY, themes(app, true)),
    ];
    column![head.spacing(gap::HAIR), ui.page(page.spacing(gap::PAGE))].spacing(gap::PAGE).into()
}
