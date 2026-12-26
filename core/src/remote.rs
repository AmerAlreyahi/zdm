//! Files that are not on the web but on a server somebody signs in to. The engine doesn't know how: whoever opens it
//! brings something that does, and keeps the sign-in to themselves.
use std::pin::Pin;

pub use bytes::Bytes;

pub type Soon<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait Remote: Send + Sync {
    /// Opens the file behind a link like `sftp://me@nas:22/file`, to be read from `from` on.
    fn open<'a>(&'a self, link: &'a str, from: u64) -> Soon<'a, Result<Found, Refused>>;
}

pub trait Body: Send {
    /// The next bytes. None at the end of the file.
    fn next(&mut self) -> Soon<'_, Result<Option<Bytes>, Refused>>;
}

pub struct Found {
    pub size: Option<u64>,
    /// Something that changes when the file does.
    pub version: Option<String>,
    pub body: Box<dyn Body>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Worth another try.
    Unreachable,
    /// Nobody is signed in to this server.
    SignIn,
    /// Trying again can't help, and why.
    Said(String),
}

/// Whether links that begin so belong to a server somebody signs in to.
pub fn is_server(scheme: &str) -> bool {
    matches!(scheme, "sftp" | "davs" | "dav" | "s3" | "ftps")
}
