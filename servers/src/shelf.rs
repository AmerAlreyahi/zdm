//! The servers somebody is signed in to. The window looks at folders through it and the engine fetches files; when a
//! connection breaks, the next one who needs it signs in again.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use tokio::io::AsyncReadExt as _;
use url::{Position, Url};
use zdm_core::remote::{Body, Bytes, Found, Refused, Remote, Soon};

use crate::{Address, Entry, Problem, Sftp, SignIn};

/// As much as is read before it is handed on.
const PIECE: usize = 64 * 1024;
const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

struct Place {
    to: Address,
    key: String,
    with: SignIn,
    /// Locked while signing in, so that eight parts don't do it eight times.
    on: tokio::sync::Mutex<Arc<Sftp>>,
}

#[derive(Clone, Default)]
pub struct Shelf(Arc<Mutex<HashMap<String, Arc<Place>>>>);

/// The link of a file or folder on a server. It says who signs in, never with what.
pub fn link(to: &Address, path: &str) -> String {
    let host = to.host.trim_start_matches('[').trim_end_matches(']');
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    let path: Vec<String> =
        path.split('/').map(|name| utf8_percent_encode(name, PLAIN).to_string()).collect();
    let slash = if path.first().is_some_and(String::is_empty) { "" } else { "/" };
    format!("sftp://{}@{host}:{}{slash}{}", utf8_percent_encode(&to.user, PLAIN), to.port, path.join("/"))
}

/// Which server a link belongs to, and the path there.
fn parts(link: &str) -> Option<(String, String)> {
    let url = Url::parse(link).ok().filter(|u| u.scheme() == "sftp")?;
    let path = percent_decode_str(url.path()).decode_utf8().ok()?.into_owned();
    Some((url[..Position::BeforePath].to_string(), path))
}

/// Whether the link is for a file on this server.
pub fn is_on(link: &str, to: &Address) -> bool {
    let here = parts(&self::link(to, "/")).map(|p| p.0);
    here.is_some() && parts(link).map(|p| p.0) == here
}

impl Shelf {
    fn all(&self) -> MutexGuard<'_, HashMap<String, Arc<Place>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps an open connection, and how it was made: in the memory only.
    pub fn put(&self, to: Address, key: String, with: SignIn, on: Arc<Sftp>) {
        if let Some((name, _)) = parts(&link(&to, "/")) {
            let place = Place { to, key, with, on: tokio::sync::Mutex::new(on) };
            self.all().insert(name, Arc::new(place));
        }
    }

    /// Ends the connection. Whoever still reads through it gets no more.
    pub async fn take(self, to: Address) {
        let place = parts(&link(&to, "/")).and_then(|(name, _)| self.all().remove(&name));
        if let Some(place) = place {
            place.on.lock().await.close().await;
        }
    }

    async fn get(&self, name: &str) -> Result<Arc<Sftp>, Refusal> {
        let place = self.all().get(name).cloned().ok_or(Refusal::Nobody)?;
        let mut on = place.on.lock().await;
        if !on.is_open() {
            // The same key and the same sign-in as before, or none at all.
            let again = Sftp::connect(&place.to, Some(&place.key), &place.with).await;
            let again = again.map_err(Refusal::Problem)?;
            // Somebody may have disconnected meanwhile.
            if !self.all().get(name).is_some_and(|now| Arc::ptr_eq(now, &place)) {
                again.close().await;
                return Err(Refusal::Nobody);
            }
            *on = Arc::new(again);
        }
        Ok(on.clone())
    }

    /// The connection to this server, made again if it broke.
    pub(crate) async fn on(&self, to: &Address) -> Result<Arc<Sftp>, Problem> {
        let (name, _) = parts(&link(to, "/")).ok_or(Problem::NotFound)?;
        self.get(&name).await.map_err(|why| match why {
            Refusal::Nobody => Problem::Unreachable("Disconnected.".into()),
            Refusal::Problem(problem) => problem,
        })
    }

    /// A folder and what is in it. None is the one a person starts in.
    pub async fn look(self, to: Address, folder: Option<String>) -> Result<(String, Vec<Entry>), Problem> {
        let on = self.on(&to).await?;
        let folder = match folder {
            Some(folder) => folder,
            None => on.home().await?,
        };
        let all = on.list(&folder).await?;
        Ok((folder, all))
    }
}

enum Refusal {
    Nobody,
    Problem(Problem),
}

fn refused(problem: Problem) -> Refused {
    let said = |words: &str| Refused::Said(words.into());
    match problem {
        Problem::Unreachable(_) => Refused::Unreachable,
        Problem::NotFound => said("The file is no longer on the server."),
        Problem::NotAllowed => said("You are not allowed to read this file."),
        Problem::Other(why) => Refused::Said(format!("The server said: {why}")),
        // The sign-in from before no longer works, or the server is another one.
        _ => Refused::SignIn,
    }
}

impl Remote for Shelf {
    fn open<'a>(&'a self, link: &'a str, from: u64) -> Soon<'a, Result<Found, Refused>> {
        Box::pin(async move {
            let (name, path) = parts(link).ok_or_else(|| Refused::Said("This link isn’t valid.".into()))?;
            let on = self.get(&name).await.map_err(|why| match why {
                Refusal::Nobody => Refused::SignIn,
                Refusal::Problem(problem) => refused(problem),
            })?;
            let (file, size, changed) = on.read(&path, from).await.map_err(refused)?;
            // Without a date nobody can tell whether it is still the same file.
            let version = size.zip(changed).map(|(size, changed)| format!("{size} {changed}"));
            Ok(Found { size, version, body: Box::new(Reading { file, _on: on }) })
        })
    }
}

struct Reading {
    file: russh_sftp::client::fs::File,
    /// The connection ends with the last one who holds it.
    _on: Arc<Sftp>,
}

impl Body for Reading {
    fn next(&mut self) -> Soon<'_, Result<Option<Bytes>, Refused>> {
        Box::pin(async move {
            let mut piece = Vec::with_capacity(PIECE);
            match self.file.read_buf(&mut piece).await {
                Ok(0) => Ok(None),
                Ok(_) => Ok(Some(piece.into())),
                Err(_) => Err(Refused::Unreachable),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z23_links_of_files_on_servers() {
        let to = |host: &str, user: &str| Address { host: host.into(), port: 2222, user: user.into() };
        let table = [
            (
                to("nas.example", "me"),
                "/a b/ü#?%.txt",
                "sftp://me@nas.example:2222/a%20b/%C3%BC%23%3F%25.txt",
            ),
            (to("::1", "a@b:c"), "/x", "sftp://a%40b%3Ac@[::1]:2222/x"),
            (to("[::1]", "me"), "/", "sftp://me@[::1]:2222/"),
        ];
        for (to, path, is) in table {
            let link = link(&to, path);
            assert_eq!(link, is);
            assert_eq!(parts(&link).unwrap().1, path, "and back");
            assert!(is_on(&link, &to));
        }
        let mine = link(&to("nas.example", "me"), "/x");
        for other in [to("nas.example", "you"), to("nas.example.evil", "me"), to("example", "me")] {
            assert!(!is_on(&mine, &other), "{other:?}");
        }
        assert!(parts("https://nas.example/x").is_none());
    }
}
