//! The servers somebody is signed in to. The window looks at folders through it and the engine fetches files; when a
//! connection breaks, the next one who needs it signs in again.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use tokio::io::AsyncReadExt as _;
use url::{Position, Url};
use zdm_core::remote::{Body, Bytes, Found, Refused, Remote, Soon};

use crate::dav::Dav;
use crate::ftp::Ftp;
use crate::s3::S3;
use crate::{Address, Entry, Problem, Protocol, Sftp, SignIn};

/// As much as is read before it is handed on.
const PIECE: usize = 64 * 1024;
const PLAIN: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

struct Place {
    to: Address,
    /// What a person has said yes to, if that was needed.
    key: Option<String>,
    with: SignIn,
    /// Locked while signing in, so that eight parts don't do it eight times.
    on: tokio::sync::Mutex<On>,
}

/// An open connection of one kind or the other.
#[derive(Clone)]
pub enum On {
    Ssh(Arc<Sftp>),
    Dav(Arc<Dav>),
    S3(Arc<S3>),
    Ftp(Arc<Ftp>),
}

impl std::fmt::Debug for On {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("On")
    }
}

/// Signs in. `known` is what a person has said yes to: the key of a server over SSH, or a certificate the system doesn't
/// vouch for.
pub async fn connect(to: &Address, known: Option<&str>, with: &SignIn) -> Result<On, Problem> {
    match to.kind {
        Protocol::Sftp => Sftp::connect(to, known, with).await.map(|on| On::Ssh(Arc::new(on))),
        Protocol::Ftps => Ftp::connect(to, known, with).await.map(|on| On::Ftp(Arc::new(on))),
        Protocol::S3 => S3::connect(to, known, with).await.map(|on| On::S3(Arc::new(on))),
        Protocol::Dav | Protocol::OpenDav => {
            Dav::connect(to, known, with).await.map(|on| On::Dav(Arc::new(on)))
        }
    }
}

impl On {
    fn is_open(&self) -> bool {
        match self {
            Self::Ssh(on) => on.is_open(),
            // Each request stands for itself.
            Self::Dav(on) => !on.is_over(),
            // Broken ones are made again by itself.
            Self::S3(_) | Self::Ftp(_) => true,
        }
    }

    async fn close(&self) {
        match self {
            Self::Ssh(on) => on.close().await,
            Self::Ftp(on) => on.close(),
            Self::Dav(_) | Self::S3(_) => {}
        }
    }

    pub(crate) async fn look(&self, folder: Option<String>) -> Result<(String, Vec<Entry>), Problem> {
        let folder = match (folder, self) {
            (Some(folder), _) => folder,
            (None, Self::Ssh(on)) => on.home().await?,
            (None, Self::Dav(on)) => on.home(),
            (None, Self::S3(on)) => on.home(),
            (None, Self::Ftp(on)) => on.home().await?,
        };
        let all = match self {
            Self::Ssh(on) => on.list(&folder).await?,
            Self::Dav(on) => on.list(&folder).await?,
            Self::S3(on) => on.list(&folder).await?,
            Self::Ftp(on) => on.list(&folder).await?,
        };
        Ok((folder, all))
    }

    pub(crate) async fn read(&self, path: &str, from: u64) -> Result<Found, Problem> {
        match self {
            Self::Ssh(on) => {
                let (file, size, changed) = on.read(path, from).await?;
                // Without a date nobody can tell whether it is still the same file.
                let version = size.zip(changed).map(|(size, changed)| format!("{size} {changed}"));
                Ok(Found { size, version, body: Box::new(Reading { file, _on: on.clone() }) })
            }
            Self::Dav(on) => {
                let (reading, size, version) = on.read(path, from).await?;
                Ok(Found { size, version, body: Box::new(reading) })
            }
            Self::S3(on) => {
                let (answer, size, version) = on.read(path, from).await?;
                Ok(Found { size, version, body: Box::new(Pieces(answer)) })
            }
            Self::Ftp(on) => {
                let (reading, size, version) = on.read(path, from).await?;
                Ok(Found { size, version, body: Box::new(reading) })
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct Shelf(Arc<Mutex<HashMap<String, Arc<Place>>>>);

/// Name and port, as they stand in an address.
pub(crate) fn host(to: &Address) -> String {
    let host = to.host.trim_start_matches('[').trim_end_matches(']');
    if host.contains(':') { format!("[{host}]:{}", to.port) } else { format!("{host}:{}", to.port) }
}

/// Words, with everything written out that means something else in an address.
pub(crate) fn written(words: &str) -> String {
    utf8_percent_encode(words, PLAIN).to_string()
}

/// A path, with everything written out that means something else in an address.
pub(crate) fn path(path: &str) -> String {
    let names: Vec<String> =
        path.split('/').map(|name| utf8_percent_encode(name, PLAIN).to_string()).collect();
    let slash = if names.first().is_some_and(String::is_empty) { "" } else { "/" };
    format!("{slash}{}", names.join("/"))
}

/// The link of a file or folder on a server. It says who signs in, never with what.
pub fn link(to: &Address, path: &str) -> String {
    let user = utf8_percent_encode(&to.user, PLAIN);
    format!("{}://{user}@{}{}", to.kind.scheme(), host(to), self::path(path))
}

/// Which server a link belongs to, and the path there.
fn parts(link: &str) -> Option<(String, String)> {
    let url = Url::parse(link).ok().filter(|u| zdm_core::remote::is_server(u.scheme()))?;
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
    pub fn put(&self, to: Address, key: Option<String>, with: SignIn, on: On) {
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

    async fn get(&self, name: &str) -> Result<On, Refusal> {
        let place = self.all().get(name).cloned().ok_or(Refusal::Nobody)?;
        let mut on = place.on.lock().await;
        if matches!(&*on, On::Dav(on) if on.is_over()) {
            // In the open the password is only sent again when a person says so.
            self.all().retain(|_, now| !Arc::ptr_eq(now, &place));
            return Err(Refusal::Nobody);
        }
        if !on.is_open() {
            // The same key and the same sign-in as before, or none at all.
            let again = connect(&place.to, place.key.as_deref(), &place.with).await;
            let again = again.map_err(Refusal::Problem)?;
            // Somebody may have disconnected meanwhile.
            if !self.all().get(name).is_some_and(|now| Arc::ptr_eq(now, &place)) {
                again.close().await;
                return Err(Refusal::Nobody);
            }
            *on = again;
        }
        Ok(on.clone())
    }

    /// The connection to this server, made again if it broke.
    pub(crate) async fn on(&self, to: &Address) -> Result<On, Problem> {
        let (name, _) = parts(&link(to, "/")).ok_or(Problem::NotFound)?;
        self.get(&name).await.map_err(|why| match why {
            Refusal::Nobody => Problem::Unreachable("Disconnected.".into()),
            Refusal::Problem(problem) => problem,
        })
    }

    /// The same, for what only servers over SSH can do.
    pub(crate) async fn ssh(&self, to: &Address) -> Result<Arc<Sftp>, Problem> {
        match self.on(to).await? {
            On::Ssh(on) => Ok(on),
            On::Dav(_) | On::S3(_) | On::Ftp(_) => {
                Err(Problem::Other("This kind of server can’t do that.".into()))
            }
        }
    }

    /// A folder and what is in it. None is the one a person starts in.
    pub async fn look(self, to: Address, folder: Option<String>) -> Result<(String, Vec<Entry>), Problem> {
        self.on(&to).await?.look(folder).await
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
            on.read(&path, from).await.map_err(refused)
        })
    }
}

struct Reading {
    file: russh_sftp::client::fs::File,
    /// The connection ends with the last one who holds it.
    _on: Arc<Sftp>,
}

/// The answer of S3. None for an empty file.
struct Pieces(Option<reqwest::Response>);

impl Body for Pieces {
    fn next(&mut self) -> Soon<'_, Result<Option<Bytes>, Refused>> {
        Box::pin(async move {
            match &mut self.0 {
                Some(answer) => answer.chunk().await.map_err(|_| Refused::Unreachable),
                None => Ok(None),
            }
        })
    }
}

impl Body for crate::ftp::Reading {
    fn next(&mut self) -> Soon<'_, Result<Option<Bytes>, Refused>> {
        Box::pin(async move { crate::ftp::Reading::next(self).await.map_err(refused) })
    }
}

impl Body for crate::dav::Reading {
    fn next(&mut self) -> Soon<'_, Result<Option<Bytes>, Refused>> {
        Box::pin(async move { crate::dav::Reading::next(self).await.map_err(refused) })
    }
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
        let to = |host: &str, user: &str| Address {
            host: host.into(),
            port: 2222,
            user: user.into(),
            ..Address::default()
        };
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
