#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The ZDM window.
mod app;
mod bridge;
mod browsers;
mod choose;
mod console;
mod dialogs;
mod door;
mod engine;
mod format;
mod health;
mod icons;
mod import;
mod kinds;
mod lang;
mod list;
mod look;
mod many;
mod notices;
mod one;
mod parts;
mod prefs;
mod queues;
mod repeat;
mod rules;
#[cfg(test)]
mod sample;
#[cfg(test)]
mod screens;
mod server_dialogs;
mod server_view;
mod servers;
#[cfg(test)]
mod stage;
mod summary;
mod sync;
mod system;
#[cfg(test)]
mod tests;
mod tray;
mod updates;
mod uploads;
mod view;
mod words;

use std::time::Duration;

use app::{App, Message};
use iced::{Subscription, Task, Theme, theme};
use zdm_ui_kit::{FONTS, SANS};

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
    Theme::custom(words::APP(), palette)
}

fn hourly() -> Message {
    Message::Update(updates::Message::Hourly)
}

/// Whether a download woke ZDM, and not a person.
fn quietly() -> bool {
    std::env::args().skip(1).any(|arg| arg == bridge::QUIETLY)
}

fn boot() -> (App, Task<Message>) {
    // Runs inside of tokio, which the engine needs.
    let shelf = zdm_servers::Shelf::default();
    let mut app = App::new(engine::open(shelf.clone()), prefs::folder().map(|f| f.join("window.json")));
    app.servers.shelf = shelf;
    lang::choose(app.prefs.language.as_deref());
    let alone = app.broken.is_none();
    if alone {
        door::live();
        let installed = app.updates.installed.clone();
        // Nobody has to wait for the browsers.
        std::thread::spawn(move || {
            browsers::tell(&installed);
            notices::introduce();
        });
    }
    let tasks = [
        // What is broken is always said.
        if alone && quietly() { Task::none() } else { app.show() },
        iced::system::theme().map(Message::System),
        if alone { Task::done(Message::OpenTray) } else { Task::none() },
        Task::done(hourly()),
        // The files that were here before.
        Task::done(Message::Tick),
    ];
    (app, Task::batch(tasks))
}

fn view(app: &App, window: iced::window::Id) -> iced::Element<'_, Message> {
    if app.repeats.window == Some(window) { repeat::view(app) } else { view::view(app) }
}

fn title(app: &App, window: iced::window::Id) -> String {
    if app.repeats.window == Some(window) { words::ALREADY_HERE() } else { words::FULL_NAME() }.into()
}

fn subscription(app: &App) -> Subscription<Message> {
    if app.broken.is_some() {
        return app.subscription();
    }
    let hour = iced::time::every(Duration::from_secs(60 * 60)).map(|_| hourly());
    Subscription::batch([app.subscription(), tray::presses(), door::guests(), hour])
}

/// Read by iced: who draws the window.
const DRAWING: &str = "ICED_BACKEND";

/// Without a real graphics card the system may imitate one. That needs four times the memory, and the driver of a
/// virtual machine left old lines on the screen, so ZDM then draws by itself. The choice can only be passed to a new
/// process.
fn draws_better_alone() -> bool {
    use wgpu::{Backends, Instance, InstanceDescriptor};
    if cfg!(target_os = "macos") || std::env::var_os(DRAWING).is_some() {
        return false;
    }
    let found = Instance::new(&InstanceDescriptor::default()).enumerate_adapters(Backends::all());
    found.iter().all(|card| imitated(&card.get_info()))
}

fn imitated(card: &wgpu::AdapterInfo) -> bool {
    use wgpu::{Backend, DeviceType};
    // Virtual cards may call themselves real ones: Microsoft, VMware, VirtualBox, Red Hat (two numbers), Parallels.
    const MAKERS: [u32; 6] = [0x1414, 0x15ad, 0x80ee, 0x1af4, 0x1b36, 0x1ab8];
    const NAMES: [&str; 4] = ["svga3d", "virgl", "llvmpipe", "virtualbox"];
    let name = card.name.to_lowercase();
    matches!(card.device_type, DeviceType::Cpu | DeviceType::VirtualGpu)
        || MAKERS.contains(&card.vendor)
        || NAMES.iter().any(|virtual_one| name.contains(virtual_one))
        // A real card on Windows 10 or later also knows DirectX 12 or Vulkan.
        || (cfg!(windows) && card.backend == Backend::Gl)
}

#[test]
fn only_real_cards_count() {
    use wgpu::{Backend, DeviceType};
    let card = |name: &str, vendor, device_type, backend| wgpu::AdapterInfo {
        name: name.into(),
        vendor,
        device: 0,
        device_type,
        driver: String::new(),
        driver_info: String::new(),
        backend,
    };
    assert!(imitated(&card("Microsoft Basic Render Driver", 0x1414, DeviceType::Cpu, Backend::Dx12)));
    assert!(imitated(&card("SVGA3D; build: RELEASE", 0, DeviceType::Other, Backend::Gl)));
    assert!(imitated(&card("VMware SVGA 3D", 0x15ad, DeviceType::DiscreteGpu, Backend::Vulkan)));
    assert!(!imitated(&card("NVIDIA GeForce RTX 4070", 0x10de, DeviceType::DiscreteGpu, Backend::Vulkan)));
    assert!(!imitated(&card("Intel(R) UHD Graphics", 0x8086, DeviceType::IntegratedGpu, Backend::Dx12)));
}

fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if bridge::from_a_browser(&args) {
        if bridge::called(&args) {
            let _ = bridge::run();
        }
        return Ok(());
    }
    // The installer asks for this before it changes the files.
    if args.iter().any(|arg| arg == "--quit") {
        std::process::exit(i32::from(!door::end_the_open_one()));
    }
    // Another one may have come up meanwhile. Woken by a download, it isn't brought to the front.
    let another = if quietly() { door::is_open() } else { door::show_the_open_one() };
    if another {
        return Ok(());
    }
    if draws_better_alone()
        && let Ok(program) = std::env::current_exe()
        && std::process::Command::new(program)
            .args(std::env::args_os().skip(1))
            .env(DRAWING, "tiny-skia")
            .spawn()
            .is_ok()
    {
        return Ok(());
    }
    let mut settings = iced::Settings { default_font: SANS, ..iced::Settings::default() };
    settings.fonts.extend(FONTS.map(Into::into));
    iced::daemon(boot, App::update, view)
        .title(title)
        .theme(|app: &App, _| base(app))
        .subscription(subscription)
        .settings(settings)
        .run()
}
