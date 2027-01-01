//! What the window remembers between two starts. The engine keeps its own settings.
use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zdm_ui_kit::Theme;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Like the computer.
    #[default]
    Automatic,
    Dark,
    Light,
}

/// A part of the sidebar with lines below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Branch {
    Downloads,
    Queues,
    Servers,
}

/// Where the summary stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Dock {
    #[default]
    Side,
    Bottom,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub mode: Mode,
    /// Keys of the two themes.
    pub night: String,
    pub day: String,
    pub dock: Dock,
    /// Numbers of the downloads whose folder opens when they are done.
    pub open_folder: BTreeSet<u64>,
    pub look_for_updates: bool,
    /// Each kind of file has a folder of its own.
    pub sort: bool,
    /// When it last asked, in seconds since 1970.
    pub looked: i64,
    /// The code of the language somebody chose. None is that of the computer.
    pub language: Option<String>,
    /// Those whose extension has called at least once.
    pub browsers: BTreeSet<String>,
    /// Servers and other PCs. Without them ZDM is a download manager and nothing else.
    pub servers: bool,
    /// They turn off by themselves once nothing moves any more.
    pub servers_ending: bool,
    /// The colour of the theme runs softly around the page.
    pub gradient: bool,
    /// Nothing slides or fades.
    pub still: bool,
    /// Parts of the sidebar that are closed.
    pub folded: BTreeSet<Branch>,
}

const NIGHT: &str = "iris";
const DAY: &str = "mist";

impl Default for Prefs {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            night: NIGHT.into(),
            day: DAY.into(),
            dock: Dock::default(),
            open_folder: BTreeSet::new(),
            look_for_updates: true,
            sort: true,
            looked: 0,
            language: None,
            browsers: BTreeSet::new(),
            servers: true,
            servers_ending: false,
            gradient: false,
            still: false,
            folded: BTreeSet::new(),
        }
    }
}

impl Prefs {
    pub fn theme(&self, computer_is_dark: bool) -> &'static Theme {
        let dark = match self.mode {
            Mode::Automatic => computer_is_dark,
            Mode::Dark => true,
            Mode::Light => false,
        };
        let (key, own) = if dark { (&self.night, NIGHT) } else { (&self.day, DAY) };
        Theme::find(key).or_else(|| Theme::find(own)).unwrap_or(&zdm_ui_kit::THEMES[0])
    }

    /// A missing or broken file gives the normal look. It holds nothing that can't be chosen again.
    pub fn load(file: &Path) -> Self {
        std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        write(file, self)
    }
}

/// Written beside the old file first, so that a crash never leaves half of one.
pub fn write(file: &Path, what: &impl Serialize) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    // One left behind by a crash may have been made for everybody to read.
    let _ = std::fs::remove_file(&new);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Servers, users and habits are nobody else's business.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file_now = options.open(&new)?;
    file_now.write_all(&serde_json::to_vec_pretty(what)?)?;
    // On the disk before the name changes, or a power cut leaves an empty file.
    file_now.sync_all()?;
    drop(file_now);
    std::fs::rename(new, file)
}

/// The folder for ZDM's own files, by the custom of each system.
pub fn folder() -> Option<PathBuf> {
    // Tests leave the person's own files alone.
    #[cfg(test)]
    return Some(std::env::temp_dir().join(format!("zdm-own-{}", std::process::id())));
    #[cfg(not(test))]
    zdm_door::folder()
}

/// The folder where people expect their downloads.
pub fn downloads() -> Option<PathBuf> {
    dirs::download_dir().or_else(|| Some(dirs::home_dir()?.join("Downloads")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_and_survives_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("zdm-prefs-{}", std::process::id()));
        let file = dir.join("deep/window.json");
        assert_eq!(Prefs::load(&file), Prefs::default());
        let prefs = Prefs { night: "rose".into(), dock: Dock::Bottom, ..Prefs::default() };
        prefs.save(&file).unwrap();
        assert_eq!(Prefs::load(&file), prefs);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            // Also over an older file that everybody could read.
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
            prefs.save(&file).unwrap();
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::write(&file, "{ half").unwrap();
        assert_eq!(Prefs::load(&file), Prefs::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_theme_follows_the_computer() {
        let mut prefs = Prefs { night: "gone".into(), ..Prefs::default() };
        assert_eq!(prefs.theme(true).key, "iris", "a theme that no longer exists");
        assert_eq!(prefs.theme(false).key, "mist");
        prefs.night = "station".into();
        assert_eq!(prefs.theme(true).key, "graphite", "the nearest to one that ZDM had before");
        prefs.mode = Mode::Light;
        assert_eq!(prefs.theme(true).key, "mist");
    }
}
