//! Telling the browsers on this computer where ZDM is, so that the extension can reach it.
use std::path::{Path, PathBuf};

use serde_json::json;
use zdm_update::Kind;

use crate::bridge::{CHROME, FIREFOX};
#[cfg(windows)]
use crate::prefs;

const NAME: &str = "io.github.ameralreyahi.zdm";

/// What the browser reads. Chrome and Firefox name the allowed extension differently.
fn note(program: &Path, firefox: bool) -> String {
    let mut note = json!({
        "name": NAME,
        "description": "Zero Download Manager",
        "path": program,
        "type": "stdio",
    });
    if firefox {
        note["allowed_extensions"] = json!([FIREFOX]);
    } else {
        note["allowed_origins"] = CHROME.iter().map(|id| format!("chrome-extension://{id}/")).collect();
    }
    note.to_string()
}

/// Written at every start, because ZDM may have been moved. Browsers that aren't there are left alone.
pub fn tell(installed: &Kind) {
    // The program inside of an AppImage has another place at each start.
    let program = match installed {
        Kind::AppImage(image) => Some(image.clone()),
        _ => std::env::current_exe().ok(),
    };
    if let Some(program) = program {
        let _ = tell_them(&program);
    }
}

fn write(file: &Path, words: &str) -> Option<()> {
    if std::fs::read_to_string(file).is_ok_and(|old| old == words) {
        return Some(());
    }
    std::fs::create_dir_all(file.parent()?).ok()?;
    std::fs::write(file, words).ok()
}

#[cfg(not(windows))]
fn tell_them(program: &Path) -> Option<()> {
    let home = dirs::home_dir()?;
    for (folder, there, firefox) in places(&home) {
        if there.is_dir() {
            write(&folder.join(format!("{NAME}.json")), &note(program, firefox));
        }
    }
    Some(())
}

/// The folder for the note, the folder that shows that the browser is there, and whether it is a Firefox.
#[cfg(not(windows))]
fn places(home: &Path) -> Vec<(PathBuf, PathBuf, bool)> {
    let (base, chromes, notes, firefoxes, firefox_notes): (_, &[&str], _, &[&str], _) =
        if cfg!(target_os = "macos") {
            let chromes =
                &["Google/Chrome", "Chromium", "Microsoft Edge", "BraveSoftware/Brave-Browser", "Vivaldi"];
            let base = home.join("Library/Application Support");
            (
                base,
                chromes,
                "NativeMessagingHosts",
                &["Library/Application Support/Mozilla"],
                "NativeMessagingHosts",
            )
        } else {
            let chromes =
                &["google-chrome", "chromium", "microsoft-edge", "BraveSoftware/Brave-Browser", "vivaldi"];
            (
                home.join(".config"),
                chromes,
                "NativeMessagingHosts",
                &[".mozilla", ".config/mozilla"],
                "native-messaging-hosts",
            )
        };
    let chromes = chromes.iter().map(|name| base.join(name)).map(|b| (b.join(notes), b, false));
    let firefoxes = firefoxes.iter().map(|name| home.join(name)).map(|b| (b.join(firefox_notes), b, true));
    chromes.chain(firefoxes).collect()
}

/// Windows keeps the place of the note in the registry of this person.
#[cfg(windows)]
fn tell_them(program: &Path) -> Option<()> {
    use std::os::windows::process::CommandExt as _;
    const NO_WINDOW: u32 = 0x0800_0000;
    let folder: PathBuf = prefs::folder()?.join("browsers");
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let reg = Path::new(&windows).join(r"System32\reg.exe");
    for (file, firefox, browsers) in [
        (
            "chrome.json",
            false,
            &[r"Google\Chrome", r"Microsoft\Edge", "Chromium", r"BraveSoftware\Brave-Browser"][..],
        ),
        ("firefox.json", true, &["Mozilla"][..]),
    ] {
        let file = folder.join(file);
        write(&file, &note(program, firefox))?;
        for browser in browsers {
            let key = format!(r"HKCU\Software\{browser}\NativeMessagingHosts\{NAME}");
            let mut command = std::process::Command::new(&reg);
            command.args(["add", &key, "/ve", "/t", "REG_SZ", "/f", "/d"]).arg(&file);
            let _ = command.creation_flags(NO_WINDOW).status();
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_browser_gets_its_own_note() {
        let chrome = note(Path::new("/opt/zdm"), false);
        assert!(
            chrome.contains("allowed_origins")
                && CHROME.iter().all(|id| chrome.contains(id))
                && chrome.contains("/opt/zdm")
        );
        let firefox = note(Path::new("/opt/zdm"), true);
        assert!(
            firefox.contains("allowed_extensions")
                && firefox.contains(FIREFOX)
                && !firefox.contains(CHROME[0])
        );
    }
}
