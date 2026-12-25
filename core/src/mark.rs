//! The mark of a file from the internet. Windows, macOS and programs like Office ask before they open such a file, or
//! open it with less rights. A browser sets it, so ZDM must too. Only the kind of place is written, no address.
use std::path::Path;

/// Where the disk can't keep the mark, the file is still the person's.
#[cfg(windows)]
pub(crate) fn from_the_internet(file: &Path) {
    // A second stream of the same file. It goes along when the file is renamed.
    let mut stream = file.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let _ = std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

#[cfg(target_os = "macos")]
pub(crate) fn from_the_internet(file: &Path) {
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let mark = format!("0081;{now:x};Zero Download Manager;");
    let mut xattr = std::process::Command::new("/usr/bin/xattr");
    let _ = xattr.args(["-w", "com.apple.quarantine", &mark]).arg(file).status();
}

/// Linux has no such mark that programs heed.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn from_the_internet(_: &Path) {}
