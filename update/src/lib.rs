//! Finds a newer ZDM on its releases page, checks it and installs it.
//!
//! Nothing is believed without our signature: the list of a release (`latest.json`) is signed with a key whose
//! public half is built in here, and the file must have the SHA-256 from that list. Somebody who only changes the
//! files or the page of a release can't make ZDM install anything. Somebody who takes over the whole GitHub account
//! could have a version built and signed there; see docs/release.md.
mod install;
mod list;

pub use install::{Kind, Ready, describe, kind};
pub use list::{File, Release, SignedList, public_key, sign};

use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

/// Public half of the release key. The owner has the private half, and GitHub for version tags.
pub const PUBLIC_KEY: &str = "b1b039943afd5cc8b3025b85351e9f2a5636134d600d0b79b421679dfbe44e41";
const RELEASES: &str = "https://github.com/AmerAlreyahi/zdm/releases/";
/// Another place for the update test, chosen when the program is built. The signature still counts.
const TEST_PLACE: Option<&str> = option_env!("ZDM_UPDATE_TEST");

const LIST_LIMIT: u64 = 1 << 20;
const FILE_LIMIT: u64 = 400 << 20;

/// Why there is no update, in words for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Offline,
    /// The list or the file isn't what we signed.
    NotOurs,
    /// Nothing for this system in the list.
    NotForThisSystem,
    Disk(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offline => f.write_str("The update couldn't be reached. ZDM tries again later."),
            Self::NotOurs => f.write_str("The update isn't the one we made, so ZDM didn't install it."),
            Self::NotForThisSystem => f.write_str("This version has no update for your system yet."),
            Self::Disk(e) => write!(f, "The update couldn't be saved: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Disk(e.to_string())
    }
}

/// Where updates come from. Only tests use another one than [`Source::default`].
#[derive(Clone)]
pub struct Source {
    place: String,
    key: String,
    http: reqwest::Client,
}

impl Default for Source {
    fn default() -> Self {
        Self::new(TEST_PLACE.unwrap_or(RELEASES), PUBLIC_KEY, TEST_PLACE.is_some())
    }
}

impl Source {
    #[doc(hidden)]
    pub fn new(place: &str, key: &str, plain_http: bool) -> Self {
        let http = reqwest::Client::builder()
            // Also holds for every address a redirect leads to.
            .https_only(!plain_http)
            .user_agent(concat!("ZDM/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        Self { place: place.into(), key: key.into(), http }
    }

    async fn get(
        &self,
        url: &str,
        limit: u64,
        mut each: impl FnMut(&[u8]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let answer = self.http.get(url).send().await.and_then(|r| r.error_for_status());
        let mut answer = answer.map_err(|_| Error::Offline)?;
        let mut got = 0;
        while let Some(piece) = answer.chunk().await.map_err(|_| Error::Offline)? {
            got += piece.len() as u64;
            if got > limit {
                return Err(Error::NotOurs);
            }
            each(&piece)?;
        }
        Ok(())
    }

    /// The newest release, if it is newer than `current`.
    pub async fn look(&self, current: &str) -> Result<Option<Release>, Error> {
        let mut text = Vec::new();
        let url = format!("{}latest/download/latest.json", self.place);
        self.get(&url, LIST_LIMIT, |piece| {
            text.extend_from_slice(piece);
            Ok(())
        })
        .await?;
        let release = SignedList::read(&text, &self.key).ok_or(Error::NotOurs)?;
        Ok(Some(release).filter(|r| r.is_newer_than(current)))
    }

    /// Downloads the file for `target` (see [`Kind::target`]) into `dir` and checks it. `progress` gets the bytes here so far.
    pub async fn download(
        &self,
        release: &Release,
        target: &str,
        dir: &Path,
        mut progress: impl FnMut(u64),
    ) -> Result<Ready, Error> {
        let file = release.files.get(target).ok_or(Error::NotForThisSystem)?;
        let url = format!("{}download/v{}/{}", self.place, release.version, file.name);
        if !file.has_plain_name() || release.number().is_none() || file.size > FILE_LIMIT {
            return Err(Error::NotOurs);
        }
        fs::create_dir_all(dir)?;
        let path = dir.join(&file.name);
        if let Ok(ready) = Ready::check(&path, file) {
            return Ok(ready);
        }
        let part = dir.join(format!("{}.part", file.name));
        let _ = fs::remove_file(&part);
        let mut out = fs::File::create_new(&part)?;
        let (mut digest, mut got) = (Sha256::new(), 0);
        let arrived = self
            .get(&url, file.size, |piece| {
                out.write_all(piece)?;
                digest.update(piece);
                got += piece.len() as u64;
                progress(got);
                Ok(())
            })
            .await;
        let kept = arrived.and_then(|()| Ok(out.sync_all()?));
        drop(out);
        let good = kept.and_then(|()| {
            if list::hex(&digest.finalize()) != file.sha256 {
                return Err(Error::NotOurs);
            }
            Ok(fs::rename(&part, &path)?)
        });
        if let Err(e) = good {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
        // Read back what lies on the disk now; it is held from here until it is installed.
        Ready::check(&path, file)
    }
}
