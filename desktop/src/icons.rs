//! The real icons of finished files, from the system. An unfinished one shows its type: what a program looks like can't
//! be read before it is here. Linux keeps the drawn types, because its icons would need half of a desktop as a library.
use std::collections::HashMap;

use iced::Task;
use iced::widget::image::Handle;
use zdm_protocol::{Download, Id, State};

use crate::app::Message;

/// None for a file the system had nothing for.
pub type Found = Vec<(Id, Option<Handle>)>;

// ponytail: the newest ones only, 16 KB each. Ask for the visible rows instead if long lists should show more.
const MOST: usize = 300;

#[derive(Default)]
pub struct Icons {
    known: HashMap<Id, Option<Handle>>,
    asking: bool,
}

impl Icons {
    pub fn of(&self, id: Id) -> Option<&Handle> {
        self.known.get(&id)?.as_ref()
    }

    /// Asks for those that are missing, away from the window: a network drive may be slow.
    pub fn look(&mut self, list: &[Download]) -> Task<Message> {
        if !cfg!(any(windows, target_os = "macos")) || self.asking {
            return Task::none();
        }
        self.known.retain(|id, _| list.iter().any(|d| d.id == *id));
        let done = list.iter().rev().filter(|d| d.state == State::Done).take(MOST);
        let missing: Vec<(Id, String)> =
            done.filter(|d| !self.known.contains_key(&d.id)).map(|d| (d.id, d.path.clone())).collect();
        if missing.is_empty() {
            return Task::none();
        }
        self.asking = true;
        let fetch = async move {
            let all = move || missing.into_iter().map(|(id, path)| (id, fetch(&path))).collect();
            tokio::task::spawn_blocking(all).await.unwrap_or_default()
        };
        Task::perform(fetch, Message::Icons)
    }

    pub fn found(&mut self, found: Found) {
        self.asking = false;
        self.known.extend(found);
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn fetch(path: &str) -> Option<Handle> {
    /// Twice the size it is shown at, for sharp screens.
    const SIDE: u16 = 64;
    let icon = file_icon_provider::get_file_icon(path, SIDE).ok()?;
    let whole = icon.pixels.len() == icon.width as usize * icon.height as usize * 4;
    whole.then(|| Handle::from_rgba(icon.width, icon.height, icon.pixels))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn fetch(_: &str) -> Option<Handle> {
    None
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    #[test]
    fn the_system_has_icons() {
        let this = std::env::current_exe().unwrap();
        assert!(super::fetch(&this.to_string_lossy()).is_some());
        assert!(super::fetch("/nowhere/at/all.exe").is_none());
    }
}
