#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The ZDM window.
mod app;
mod choose;
mod dialogs;
mod engine;
mod format;
mod kinds;
mod list;
mod look;
mod one;
mod parts;
mod prefs;
mod sample;
#[cfg(test)]
mod screens;
mod summary;
mod system;
#[cfg(test)]
mod tests;
mod view;
mod words;

use std::sync::Arc;

use app::{App, Message};
use engine::Engine;
use iced::{Size, Task, Theme, theme, window};
use zdm_ui_kit::{FONTS, SANS, dim};

/// Iced's own colours are only seen where the kit has no say, such as the ground of the window.
fn base(app: &App) -> Theme {
    let t = app.ui.t;
    let palette = theme::Palette {
        background: t.bg,
        text: t.fg,
        primary: t.accent,
        success: t.good,
        warning: t.warn,
        danger: t.bad,
    };
    Theme::custom(words::APP, palette)
}

fn boot() -> (App, Task<Message>) {
    // Runs inside of tokio, so the real engine can be opened here.
    let engine = Engine::Sample(Arc::new(sample::Sample::new()));
    let app = App::new(engine, prefs::folder().map(|f| f.join("window.json")));
    (app, iced::system::theme().map(Message::System))
}

fn main() -> iced::Result {
    let mut settings = iced::Settings { default_font: SANS, ..iced::Settings::default() };
    settings.fonts.extend(FONTS.map(Into::into));
    let window = window::Settings {
        size: Size::new(dim::WINDOW.0, dim::WINDOW.1),
        min_size: Some(Size::new(dim::LEAST_WINDOW.0, dim::LEAST_WINDOW.1)),
        decorations: false,
        exit_on_close_request: false,
        ..window::Settings::default()
    };
    iced::application(boot, App::update, view::view)
        .title(words::FULL_NAME)
        .theme(base)
        .subscription(App::subscription)
        .settings(settings)
        .window(window)
        .run()
}
