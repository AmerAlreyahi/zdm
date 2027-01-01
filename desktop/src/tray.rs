//! The icon beside the clock. ZDM lives on there when its window is closed.
//!
//! Every system has its own way, so the window only knows these three: [`open`], [`say`] and [`presses`].
use std::sync::{Mutex, PoisonError};

use iced::futures::channel::mpsc::{UnboundedSender, unbounded};
use iced::{Subscription, Task};

use crate::app::{Message, Page};
use crate::words;

static PRESSED: Mutex<Option<UnboundedSender<Message>>> = Mutex::new(None);

/// Called by the thread of the icon, and by a notice that was clicked.
pub fn press(message: Message) {
    if let Some(window) = &*PRESSED.lock().unwrap_or_else(PoisonError::into_inner) {
        let _ = window.unbounded_send(message);
    }
}

pub fn presses() -> Subscription<Message> {
    Subscription::run(|| {
        let (tx, rx) = unbounded();
        *PRESSED.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
        rx
    })
}

/// A text that is only looked up when it is shown.
type Says = fn() -> &'static str;

/// What the menu offers, with a line above some.
const ENTRIES: [(bool, Says, Message); 6] = [
    (false, words::OPEN_ZDM, Message::Show),
    (false, words::ADD_COPIED, Message::AddCopied),
    (true, words::PAUSE_ALL, Message::PauseAll),
    (false, words::RESUME_ALL, Message::ResumeAll),
    (true, words::SETTINGS, Message::ShowPage(Page::Settings)),
    (true, words::QUIT, Message::Quit),
];

const SIDE: u32 = 64;
const PICTURE: &[u8] = include_bytes!("../../assets/icons/zdm-64.rgba");

pub fn window_icon() -> Option<iced::window::Icon> {
    iced::window::icon::from_rgba(PICTURE.to_vec(), SIDE, SIDE).ok()
}

#[cfg(target_os = "linux")]
mod system {
    use super::{ENTRIES, Message, PICTURE, SIDE, press, words};
    use ksni::menu::StandardItem;
    use ksni::{Handle, MenuItem, ToolTip, TrayMethods as _};
    use std::sync::OnceLock;

    static ICON: OnceLock<Handle<Icon>> = OnceLock::new();

    pub struct Icon {
        says: String,
    }

    impl ksni::Tray for Icon {
        fn id(&self) -> String {
            "io.github.ameralreyahi.zdm".into()
        }

        fn title(&self) -> String {
            words::FULL_NAME().into()
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip { title: self.says.clone(), ..ToolTip::default() }
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            // The other order: alpha first.
            let data = PICTURE.as_chunks::<4>().0.iter().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
            vec![ksni::Icon { width: SIDE as i32, height: SIDE as i32, data }]
        }

        fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
            press(Message::Show);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let mut menu = Vec::new();
            for (line, says, message) in ENTRIES {
                if line {
                    menu.push(MenuItem::Separator);
                }
                let activate = Box::new(move |_: &mut Self, _: Option<String>| press(message.clone()));
                menu.push(StandardItem { label: says().into(), activate, ..StandardItem::default() }.into());
            }
            menu
        }
    }

    /// False where the desktop has no place for such icons.
    pub async fn open() -> bool {
        match (Icon { says: words::FULL_NAME().into() }).spawn().await {
            Ok(icon) => ICON.set(icon).is_ok(),
            Err(_) => false,
        }
    }

    pub fn say(says: String) {
        if let Some(icon) = ICON.get().cloned() {
            tokio::spawn(async move { icon.update(|icon| icon.says = says).await });
        }
    }
}

#[cfg(target_os = "linux")]
pub fn open() -> Task<Message> {
    Task::perform(system::open(), Message::Tray)
}

#[cfg(not(target_os = "linux"))]
mod system {
    use super::{ENTRIES, Message, PICTURE, SIDE, press, words};
    use std::cell::RefCell;
    use std::sync::Arc;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    thread_local! {
        /// It may only be touched by the thread of the window.
        static ICON: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    }

    fn build() -> Option<TrayIcon> {
        let menu = Menu::new();
        for (i, (line, says, _)) in ENTRIES.iter().enumerate() {
            if *line {
                menu.append(&PredefinedMenuItem::separator()).ok()?;
            }
            menu.append(&MenuItem::with_id(i.to_string(), says(), true, None)).ok()?;
        }
        MenuEvent::set_event_handler(Some(Arc::new(|event: MenuEvent| {
            let entry = event.id.0.parse::<usize>().ok().and_then(|i| ENTRIES.get(i).cloned());
            if let Some((_, _, message)) = entry {
                press(message);
            }
        })));
        TrayIconEvent::set_event_handler(Some(|event| {
            if matches!(
                event,
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
            ) {
                press(Message::Show);
            }
        }));
        TrayIconBuilder::new()
            .with_icon(Icon::from_rgba(PICTURE.to_vec(), SIDE, SIDE).ok()?)
            .with_tooltip(words::FULL_NAME())
            .with_menu(Box::new(menu))
            // The left button opens ZDM. On a Mac both open the menu, as people expect there.
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .build()
            .ok()
    }

    pub fn open() -> bool {
        let icon = build();
        let there = icon.is_some();
        ICON.with_borrow_mut(|place| *place = icon);
        there
    }

    pub fn say(says: String) {
        ICON.with_borrow(|icon| icon.as_ref().map(|icon| icon.set_tooltip(Some(says))));
    }
}

#[cfg(not(target_os = "linux"))]
pub fn open() -> Task<Message> {
    Task::done(Message::Tray(system::open()))
}

pub use system::say;
