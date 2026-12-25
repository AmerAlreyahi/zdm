//! Opening folders and pages with the programs of the computer.
use std::path::Path;
use std::process::Command;

use crate::kinds::is_link;

fn start(mut command: Command) -> Result<(), String> {
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    // Someone has to wait for it, or it stays behind as a dead process.
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn opener() -> Command {
    Command::new(if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
}

/// Show a file in its folder, or only the folder where the system can't mark a file.
pub fn show(path: &str) -> Result<(), String> {
    let path = Path::new(path);
    let folder = path.ancestors().skip(1).find(|p| p.is_dir()).ok_or_else(|| path.display().to_string())?;
    let mut command = opener();
    if path.exists() && cfg!(windows) {
        let mut select = std::ffi::OsString::from("/select,");
        select.push(path);
        command.arg(select);
    } else if path.exists() && cfg!(target_os = "macos") {
        command.arg("-R").arg(path);
    } else {
        command.arg(folder);
    }
    start(command)
}

/// Only web pages: a link must never start a program.
pub fn open_page(url: &str) -> Result<(), String> {
    if !is_link(url) {
        return Err(url.into());
    }
    let mut command = opener();
    command.arg(url);
    start(command)
}
