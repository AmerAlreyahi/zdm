//! Files over SSH.
use std::borrow::Cow;
use std::future::Future;
use std::io::SeekFrom;
use std::sync::Arc;
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::{Algorithm, PublicKey, PublicKeyOrCertificate};
use russh::{Disconnect, Preferred};
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::File;
use russh_sftp::protocol::StatusCode;
use tokio::io::AsyncSeekExt as _;

use crate::{Address, Entry, Kind, Problem, SignIn, is_a_name, keys};

/// For reaching the server, for signing in, and for one folder.
const PATIENCE: Duration = Duration::from_secs(30);

impl From<russh::Error> for Problem {
    fn from(e: russh::Error) -> Self {
        match e {
            russh::Error::IO(e) => Self::Unreachable(e.to_string()),
            russh::Error::Disconnect | russh::Error::HUP => Self::Unreachable("The server hung up.".into()),
            e => Self::Other(e.to_string()),
        }
    }
}

impl From<SftpError> for Problem {
    fn from(e: SftpError) -> Self {
        match e {
            SftpError::Status(s) if s.status_code == StatusCode::NoSuchFile => Self::NotFound,
            SftpError::Status(s) if s.status_code == StatusCode::PermissionDenied => Self::NotAllowed,
            SftpError::Status(s) => Self::Other(s.error_message),
            SftpError::IO(e) => Self::Unreachable(e),
            SftpError::Timeout => Self::Unreachable("No answer.".into()),
            e => Self::Other(e.to_string()),
        }
    }
}

pub(crate) async fn in_time<T>(work: impl Future<Output = Result<T, Problem>>) -> Result<T, Problem> {
    match tokio::time::timeout(PATIENCE, work).await {
        Ok(answer) => answer,
        Err(_) => Err(Problem::Unreachable("No answer.".into())),
    }
}

/// Looks at the key of the server before anything else happens.
pub struct Guard {
    known: Option<String>,
}

impl client::Handler for Guard {
    type Error = Problem;

    async fn check_server_key(&mut self, shown: &PublicKeyOrCertificate) -> Result<bool, Problem> {
        match shown {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                keys::check(self.known.as_deref(), key).map(|()| true)
            }
            // Never asked for, so nobody honest sends one.
            PublicKeyOrCertificate::Certificate(_) => Ok(false),
        }
    }
}

/// An open connection. It ends when this is dropped.
pub struct Sftp {
    pub(crate) ssh: Handle<Guard>,
    pub(crate) files: SftpSession,
}

impl std::fmt::Debug for Sftp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sftp")
    }
}

impl Sftp {
    /// `known` is the key remembered for this server. Without it, or with another one, nothing is sent and the answer
    /// is `NewKey` or `KeyChanged`.
    pub async fn connect(to: &Address, known: Option<&str>, with: &SignIn) -> Result<Self, Problem> {
        let mut preferred = Preferred::default();
        // A server may have several keys. It is asked for the one we know, or a new kind of key looks like a changed one.
        if let Some(kind) = known.and_then(|k| PublicKey::from_openssh(k).ok()).map(|k| k.algorithm()) {
            let same = |a: &Algorithm| {
                matches!((a, &kind), (Algorithm::Rsa { .. }, Algorithm::Rsa { .. })) || *a == kind
            };
            let (mut first, rest): (Vec<_>, Vec<_>) = preferred.key.iter().cloned().partition(same);
            first.extend(rest);
            preferred.key = Cow::Owned(first);
        }
        // Not with SHA-1, which can be forged.
        preferred.key.to_mut().retain(|a| !matches!(a, Algorithm::Rsa { hash: None }));
        let mut config = client::Config::default();
        config.preferred = preferred;
        config.keepalive_interval = Some(Duration::from_secs(30));
        config.nodelay = true;
        let guard = Guard { known: known.map(Into::into) };
        let host = to.host.trim_start_matches('[').trim_end_matches(']');
        let mut ssh = in_time(client::connect(Arc::new(config), (host, to.port), guard)).await?;
        in_time(keys::sign_in(&mut ssh, &to.user, with)).await?;
        // Asked for ahead of time, for each part of each file. What is behind the end of a part comes for nothing.
        let config = russh_sftp::client::Config { max_concurrent_reads: 4, ..Default::default() };
        let files = in_time(async {
            let channel = ssh.channel_open_session().await?;
            channel.request_subsystem(true, "sftp").await?;
            Ok(SftpSession::new_with_config(channel.into_stream(), config).await?)
        })
        .await?;
        Ok(Self { ssh, files })
    }

    /// The folder one stands in after signing in.
    pub async fn home(&self) -> Result<String, Problem> {
        in_time(async { Ok(self.files.canonicalize(".").await?.to_string_lossy().into_owned()) }).await
    }

    /// What is in a folder, folders first.
    // ponytail: the whole folder is read before it is shown, and a server may fill the memory for as long as PATIENCE
    // lasts; read it piece by piece if folders with a million files matter.
    pub async fn list(&self, folder: &str) -> Result<Vec<Entry>, Problem> {
        let read = in_time(async { Ok(self.files.read_dir(folder).await?) }).await?;
        let mut all: Vec<Entry> = read
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e))
            .filter(|(name, _)| is_a_name(name))
            .map(|(name, e)| {
                let about = e.metadata();
                let kind = match e.file_type() {
                    t if t.is_dir() => Kind::Folder,
                    t if t.is_symlink() => Kind::Link,
                    t if t.is_file() => Kind::File,
                    _ => Kind::Other,
                };
                Entry {
                    name,
                    kind,
                    size: about.size.filter(|_| kind == Kind::File),
                    changed: about.mtime.map(i64::from),
                    mode: about.permissions.map(|p| p & 0o7777),
                }
            })
            .collect();
        all.sort_by_cached_key(|e| (e.kind != Kind::Folder, e.name.to_lowercase(), e.name.clone()));
        Ok(all)
    }

    pub fn is_open(&self) -> bool {
        !self.ssh.is_closed()
    }

    /// Opens a file to be read from `from` on, with its size and when it was changed.
    pub async fn read(&self, path: &str, from: u64) -> Result<(File, Option<u64>, Option<u32>), Problem> {
        in_time(async {
            let mut file = self.files.open(path).await?;
            let about = file.metadata().await?;
            if about.is_dir() {
                return Err(Problem::Other("This is a folder.".into()));
            }
            file.seek(SeekFrom::Start(from)).await.map_err(|e| Problem::Unreachable(e.to_string()))?;
            Ok((file, about.size, about.mtime))
        })
        .await
    }

    pub async fn close(&self) {
        let _ = self.files.close().await;
        let _ = self.ssh.disconnect(Disconnect::ByApplication, "", "").await;
    }
}
