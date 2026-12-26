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
pub const MOST: usize = 300;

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
    let icon = file_icon_provider::get_file_icon(whom_to_ask(path)?, SIDE).ok()?;
    let whole = icon.pixels.len() == icon.width as usize * icon.height as usize * 4;
    whole.then(|| Handle::from_rgba(icon.width, icon.height, icon.pixels))
}

/// A Mac takes the icon from the file or its type, never from another computer.
#[cfg(target_os = "macos")]
fn whom_to_ask(path: &str) -> Option<std::path::PathBuf> {
    Some(path.into())
}

/// On Windows a file can say that its icon lies on another computer. A shortcut that somebody downloaded would then
/// make Windows sign in there, only because ZDM shows it in the list. So only a program is asked for its own icon,
/// which lies inside of it. For all others an empty file with the same ending is asked.
#[cfg(any(windows, all(test, not(target_os = "macos"))))]
fn whom_to_ask(path: &str) -> Option<std::path::PathBuf> {
    use std::path::Path;
    let file = Path::new(path);
    // Not through a link, which may lead to another computer as well.
    if !std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file()) {
        return None;
    }
    let end = file.extension()?.to_str()?.to_lowercase();
    if end == "exe" {
        return Some(file.into());
    }
    let plain = end.len() <= 10 && end.bytes().all(|b| b.is_ascii_alphanumeric());
    if !plain || matches!(end.as_str(), "lnk" | "url" | "scf" | "pif" | "website" | "appref") {
        return None;
    }
    let folder = crate::prefs::folder()?.join("types");
    std::fs::create_dir_all(&folder).ok()?;
    let stand_in = folder.join(format!("type.{end}"));
    std::fs::write(&stand_in, []).ok()?;
    Some(stand_in)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn fetch(_: &str) -> Option<Handle> {
    None
}

#[cfg(all(test, not(target_os = "macos")))]
mod asking {
    use super::whom_to_ask;

    #[test]
    fn what_was_downloaded_is_not_opened_for_its_icon() {
        let folder = std::env::temp_dir().join(format!("zdm-icons-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| {
            let path = folder.join(name);
            std::fs::write(&path, r"[InternetShortcut] IconFile=\\stranger\share\a.ico").unwrap();
            path.to_string_lossy().into_owned()
        };
        for shortcut in ["a.url", "a.lnk", "a.URL", "a.scf", "a.library-ms", "none"] {
            assert_eq!(whom_to_ask(&file(shortcut)), None, "{shortcut}");
        }
        let asked = whom_to_ask(&file("report.pdf")).unwrap();
        assert!(asked.ends_with("type.pdf") && std::fs::read(asked).unwrap().is_empty());
        let program = file("setup.exe");
        assert_eq!(whom_to_ask(&program), Some(program.clone().into()));
        assert_eq!(whom_to_ask("/nowhere/at/all.pdf"), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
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
