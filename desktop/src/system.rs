//! Opening folders and pages with the programs of the computer.
use std::path::Path;
use std::process::Command;

use zdm_protocol::Id;

use crate::kinds::link;

fn start(mut command: Command) -> bool {
    let Ok(mut child) = command.spawn() else { return false };
    // Someone has to wait for it, or it stays behind as a dead process.
    std::thread::spawn(move || child.wait());
    true
}

/// The Explorer reads its own words: commas part them, and only backslashes make a path.
#[cfg(any(windows, test))]
fn to_select(path: &str) -> Option<String> {
    (!path.contains('"')).then(|| format!("/select,\"{}\"", path.replace('/', "\\")))
}

/// Windows would also look for "explorer" in the current folder, so its whole path is used.
#[cfg(windows)]
fn explorer(words: &str) -> Command {
    use std::os::windows::process::CommandExt as _;
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut command = Command::new(Path::new(&windows).join("explorer.exe"));
    command.raw_arg(words);
    command
}

#[cfg(windows)]
fn open(what: &str) -> bool {
    !what.contains('"') && start(explorer(&format!("\"{what}\"")))
}

#[cfg(not(windows))]
fn open(what: &str) -> bool {
    let mut command = Command::new(if cfg!(target_os = "macos") { "/usr/bin/open" } else { "xdg-open" });
    command.arg(what);
    start(command)
}

#[cfg(windows)]
fn mark(path: &str) -> bool {
    to_select(path).is_some_and(|words| start(explorer(&words)))
}

#[cfg(target_os = "macos")]
fn mark(path: &str) -> bool {
    let mut command = Command::new("/usr/bin/open");
    command.arg("-R").arg(path);
    start(command)
}

/// Other systems have no common way to mark a file in its folder.
#[cfg(not(any(windows, target_os = "macos")))]
fn mark(_: &str) -> bool {
    false
}

/// Show a file in its folder, or the nearest folder that is still there. False when nothing could be shown.
pub fn show(path: &str) -> bool {
    let place = Path::new(path);
    if place.is_absolute() && place.exists() && mark(path) {
        return true;
    }
    let folder = place.ancestors().skip(1).find(|p| p.is_absolute() && p.is_dir());
    folder.is_some_and(|folder| {
        let folder = folder.to_string_lossy();
        open(&if cfg!(windows) { folder.replace('/', "\\") } else { folder.into_owned() })
    })
}

/// Those that were moved or deleted. What can't be asked, such as a drive that is away, is believed to be there.
pub fn missing(files: Vec<(Id, String)>) -> Vec<Id> {
    let gone = |path: &str| matches!(Path::new(path).try_exists(), Ok(false));
    files.into_iter().filter(|(_, path)| gone(path)).map(|(id, _)| id).collect()
}

/// Only web pages: a link must never start a program.
pub fn open_page(url: &str) -> bool {
    link(url).is_some_and(|url| open(url.as_str()))
}

#[cfg(test)]
mod tests {
    use super::to_select;

    #[test]
    fn the_explorer_gets_one_path() {
        assert_eq!(to_select(r"C:/a, b/c d.iso").as_deref(), Some(r#"/select,"C:\a, b\c d.iso""#));
        assert_eq!(to_select("C:/a\" /root,x"), None);
    }
}
