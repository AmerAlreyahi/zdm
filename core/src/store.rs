//! What is kept on disk between runs.
use crate::{Download, Visit};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const DOWNLOADS: &str = "downloads.json";
pub(crate) const SETTINGS: &str = "settings.json";

/// A download as saved: the list's line and what only the engine needs.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Record {
    #[serde(flatten)]
    pub d: Download,
    pub connections: u8,
    pub validator: Option<String>,
    /// Time spent downloading and bytes received in it, for the average.
    pub ran_ms: u64,
    pub fetched: u64,
    /// Its sign-in is left out when this is written.
    #[serde(default)]
    pub visit: Visit,
    /// The finished file at its path makes room once the new one is complete.
    #[serde(default)]
    pub replace: bool,
}

/// Reads `dir/name`. A file that can't be understood is moved aside, never written over.
pub(crate) fn load<T: DeserializeOwned + Default>(dir: &Path, name: &str) -> io::Result<T> {
    let path = dir.join(name);
    match fs::read(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
        Ok(bytes) => {
            if let Ok(value) = serde_json::from_slice(&bytes) {
                return Ok(value);
            }
        }
        Err(_) => {}
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    fs::rename(&path, dir.join(format!("{name}.damaged-{}", now.as_millis())))?;
    Ok(T::default())
}

/// Replaces `dir/name` in one step, so a crash leaves the old file or the new one.
pub(crate) fn save<T: Serialize>(dir: &Path, name: &str, value: &T) -> io::Result<()> {
    let temporary = dir.join(format!("{name}.tmp"));
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Links can hold tokens.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temporary, dir.join(name))
}
