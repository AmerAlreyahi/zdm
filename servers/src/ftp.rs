//! Files over FTP with TLS (FTPS). Never without: the password would be read by everybody on the way.
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use suppaftp::list::{File as Line, ListParser};
use suppaftp::tokio::{AsyncRustlsConnector, AsyncRustlsFtpStream, AsyncRustlsStream, TransferStream};
use suppaftp::types::FileType;
use suppaftp::{FtpError, Mode, Status};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _, AsyncWriteExt as _};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use zdm_core::remote::Bytes;

use crate::cert::Check;
use crate::change::{Moves, Target, Way, Who, swap};
use crate::sftp::in_time;
use crate::{Address, Entry, Kind, Problem, SignIn, is_a_name};

const PIECE: usize = 64 * 1024;
/// A folder that needs more words than this is not one a person can look through.
const LONGEST: usize = 32 << 20;
/// Each transfer needs a connection of its own, and many servers allow only a few for one person.
const TRANSFERS: usize = 3;
/// Servers hang up on those who say nothing for a while.
const FRESH: Duration = Duration::from_secs(30);
const ONLY_EMPTY: &str = "Over FTP ZDM deletes only empty folders.";

/// A connection that is signed in.
type Open = AsyncRustlsFtpStream;

pub struct Ftp {
    to: Address,
    password: String,
    tls: Arc<rustls::ClientConfig>,
    idle: Mutex<Vec<(Open, Instant)>>,
    transfers: Arc<Semaphore>,
}

impl From<FtpError> for Problem {
    fn from(e: FtpError) -> Self {
        let FtpError::UnexpectedResponse(answer) = e else { return Self::Unreachable(e.to_string()) };
        let words = String::from_utf8_lossy(&answer.body).to_lowercase();
        let has = |all: &[&str]| all.iter().any(|w| words.contains(w));
        match answer.status.code() {
            530 | 532 => Self::Refused,
            // One number for many things. The words are those of the usual servers.
            550 | 553 if has(&["denied", "not permitted", "permission", "not allowed"]) => Self::NotAllowed,
            550 | 553 if has(&["exists"]) => Self::Exists,
            550 | 450 if has(&["no such", "not found", "doesn't exist", "does not exist", "unavailable"]) => {
                Self::NotFound
            }
            452 | 552 => Self::Other("Its disk is full.".into()),
            421..=451 => Self::Unreachable(words.trim().chars().take(200).collect()),
            _ => Self::Other(words.trim().chars().filter(|c| !c.is_control()).take(200).collect()),
        }
    }
}

/// A line of a command ends with a line break. One in a name would begin another command.
fn plain(path: &str) -> Result<&str, Problem> {
    if path.contains(char::is_control) {
        return Err(Problem::Other("This name can’t be used over FTP.".into()));
    }
    Ok(path)
}

fn entry(line: &Line) -> Option<Entry> {
    let kind = match line {
        line if line.is_directory() => Kind::Folder,
        line if line.is_symlink() => Kind::Link,
        _ => Kind::File,
    };
    let changed = line.modified().duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64);
    let name = line.name().to_string();
    let size = (kind == Kind::File).then(|| line.size() as u64);
    let good = is_a_name(&name) && plain(&name).is_ok();
    good.then_some(Entry { name, kind, size, changed: changed.filter(|c| *c > 0), mode: None })
}

fn around(path: &str) -> (&str, &str) {
    let (folder, name) = path.trim_end_matches('/').rsplit_once('/').unwrap_or(("", path));
    (if folder.is_empty() { "/" } else { folder }, name)
}

impl Moves for Ftp {
    async fn move_file(&self, from: &str, to: &str) -> Result<(), Problem> {
        self.ask(async |line| Ok(line.rename(from, to).await?)).await
    }

    async fn drop_file(&self, path: &str) -> Result<(), Problem> {
        self.remove_file(path).await
    }
}

/// What is in the folder this connection stands in.
async fn look(line: &mut Open) -> Result<Vec<Entry>, Problem> {
    let (words, exact) = match said(line, "MLSD").await {
        Ok(words) => (words, true),
        // Servers from before 2007 don't know it.
        Err(FtpError::UnexpectedResponse(_)) => (said(line, "LIST").await?, false),
        Err(e) => return Err(e.into()),
    };
    let words = words.ok_or_else(|| Problem::Other("This folder is too large.".into()))?;
    let read = |line: &str| {
        if exact {
            ListParser::parse_mlsd(line).ok()
        } else {
            ListParser::parse_posix(line).or_else(|_| ListParser::parse_dos(line)).ok()
        }
    };
    let mut all: Vec<Entry> = words.lines().filter_map(read).filter_map(|l| entry(&l)).collect();
    all.sort_by_cached_key(|e| (e.kind != Kind::Folder, e.name.to_lowercase(), e.name.clone()));
    Ok(all)
}

/// The whole answer to a command that is answered like a file. None if it is too long.
async fn said(line: &mut Open, command: &str) -> Result<Option<String>, FtpError> {
    let begins = [Status::AboutToSend, Status::AlreadyOpen];
    let (_, mut stream) = line.custom_data_command(command, &begins).await?;
    let mut all = Vec::new();
    loop {
        if all.len() > LONGEST {
            return Ok(None);
        }
        if stream.read_buf(&mut all).await.map_err(FtpError::ConnectionError)? == 0 {
            break;
        }
    }
    stream.finish().await?;
    Ok(Some(String::from_utf8_lossy(&all).into_owned()))
}

/// Whether this answer tells of nothing but the folder itself and the one around it. What can't be read counts as something.
fn is_bare(words: &str) -> bool {
    let mut seen = Vec::new();
    words.lines().filter(|l| !l.is_empty()).all(|line| {
        let own = match line.split_once(' ') {
            // type=cdir;modify=20261223213000; .
            Some((facts, name)) if facts.ends_with(';') => {
                let is = |kind: &str| facts.split(';').any(|f| f.eq_ignore_ascii_case(kind));
                if is("type=cdir") || (is("type=dir") && name == ".") {
                    "."
                } else if is("type=pdir") || (is("type=dir") && name == "..") {
                    ".."
                } else {
                    return false;
                }
            }
            _ => match *line.split_ascii_whitespace().collect::<Vec<_>>() {
                ["total", size] if size.parse::<u64>().is_ok() => return true,
                [rights, _, _, _, _, _, _, _, name @ ("." | "..")] if rights.starts_with('d') => name,
                [_, _, "<DIR>", name @ ("." | "..")] => name,
                _ => return false,
            },
        };
        // A second one is something else whose name only looks like it.
        let new = !seen.contains(&own);
        seen.push(own);
        new
    })
}

/// Whether nothing is in the folder this connection stands in, by every way there is to ask.
async fn is_empty(line: &mut Open) -> Result<bool, Problem> {
    let mut answered = false;
    for command in ["MLSD", "LIST", "LIST -a"] {
        match said(line, command).await {
            Ok(Some(words)) if is_bare(&words) => answered = true,
            Ok(_) => return Ok(false),
            Err(FtpError::UnexpectedResponse(_)) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(answered)
}

impl Ftp {
    pub async fn connect(to: &Address, known: Option<&str>, with: &SignIn) -> Result<Self, Problem> {
        let SignIn::Password(password) = with else {
            return Err(Problem::Other("FTP takes only a password.".into()));
        };
        // Neither may begin a command of its own.
        plain(&to.user)?;
        plain(&password.0)?;
        let (check, tls) = Check::new(known)?;
        let on = Self {
            to: to.clone(),
            password: password.0.clone(),
            tls: Arc::new(tls),
            idle: Mutex::default(),
            transfers: Arc::new(Semaphore::new(TRANSFERS)),
        };
        let line = on.dial().await.map_err(|why| check.question().unwrap_or(why))?;
        on.give_back(line);
        on.list(&on.home().await?).await?;
        Ok(on)
    }

    async fn dial(&self) -> Result<Open, Problem> {
        in_time(async {
            let host = self.to.host.trim_start_matches('[').trim_end_matches(']');
            let line = Open::connect((host, self.to.port)).await?;
            let tls = AsyncRustlsConnector::from(tokio_rustls::TlsConnector::from(self.tls.clone()));
            let mut line = match line.into_secure(tls, host).await {
                Err(FtpError::UnexpectedResponse(_)) => {
                    let why = "It has no encryption, and ZDM doesn’t send a password without.";
                    return Err(Problem::Other(why.into()));
                }
                line => line?,
            };
            // The files come from the same computer, whatever it says: nobody can send ZDM to another one.
            line.set_mode(Mode::Passive);
            line.set_passive_nat_workaround(true);
            line.login(&self.to.user, &self.password).await?;
            line.transfer_type(FileType::Binary).await?;
            Ok(line)
        })
        .await
    }

    fn rest(&self) -> std::sync::MutexGuard<'_, Vec<(Open, Instant)>> {
        self.idle.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn line(&self) -> Result<Open, Problem> {
        loop {
            let Some((mut line, since)) = self.rest().pop() else { return self.dial().await };
            let fresh = since.elapsed() < FRESH;
            if fresh || in_time(async { Ok(line.noop().await?) }).await.is_ok() {
                return Ok(line);
            }
        }
    }

    fn give_back(&self, line: Open) {
        let mut idle = self.rest();
        if idle.len() < TRANSFERS {
            idle.push((line, Instant::now()));
        }
    }

    /// Asks something. A connection that broke isn't used again.
    async fn ask<T>(&self, work: impl AsyncFnOnce(&mut Open) -> Result<T, Problem>) -> Result<T, Problem> {
        let mut line = self.line().await?;
        let answer = in_time(work(&mut line)).await;
        if !matches!(answer, Err(Problem::Unreachable(_))) {
            self.give_back(line);
        }
        answer
    }

    pub async fn home(&self) -> Result<String, Problem> {
        if !self.to.start.is_empty() {
            return Ok(self.to.start.clone());
        }
        self.ask(async |line| Ok(line.pwd().await?)).await
    }

    pub async fn list(&self, folder: &str) -> Result<Vec<Entry>, Problem> {
        let folder = plain(folder)?;
        self.ask(async |line| {
            // This way names with spaces are no riddle for old servers, and a folder that isn't there is said to be so.
            line.cwd(folder).await?;
            look(line).await
        })
        .await
    }

    /// What is there. FTP has no good question for it, so the folder around it is looked through.
    async fn about(&self, path: &str) -> Result<Option<Entry>, Problem> {
        let (folder, name) = around(path);
        Ok(self.list(folder).await?.into_iter().find(|e| e.name == name))
    }

    /// The file from `from` on, its size, and something that changes when it does. A server that can't begin in the
    /// middle gives no size: then nobody asks it for pieces.
    pub async fn read(
        &self,
        path: &str,
        from: u64,
    ) -> Result<(Reading, Option<u64>, Option<String>), Problem> {
        let path = plain(path)?;
        let permit = self.transfers.clone().acquire_owned().await;
        let permit = permit.map_err(|_| Problem::Unreachable("Disconnected.".into()))?;
        let mut line = self.line().await?;
        in_time(async {
            let size = line.size(path).await.map(|s| s as u64).ok();
            let changed = line.mdtm(path).await.map(|d| d.to_string()).ok();
            let at = usize::try_from(from).map_err(|_| Problem::Other("It is too large.".into()))?;
            let goes_on = line.resume_transfer(at).await;
            if from > 0 {
                goes_on?;
            } else if goes_on.is_err() {
                let stream = line.retr_as_stream(path).await?;
                return Ok((Reading { stream: Some(stream), _line: line, _permit: permit }, None, None));
            }
            let stream = line.retr_as_stream(path).await?;
            let version = size.zip(changed).map(|(size, changed)| format!("{size} {changed}"));
            Ok((Reading { stream: Some(stream), _line: line, _permit: permit }, size, version))
        })
        .await
    }

    pub(crate) async fn target(&self, path: &str, replace: bool) -> Result<Target, Problem> {
        plain(path)?;
        match self.about(path).await? {
            Some(there) if !replace || there.kind != Kind::File => Err(Problem::Exists),
            _ => Ok(Target { path: path.into(), who: Some(Who::Server) }),
        }
    }

    pub(crate) async fn send(
        &self,
        file: &mut tokio::fs::File,
        size: u64,
        part: &str,
        begun: &mut bool,
        way: &Arc<Way>,
    ) -> Result<(), Problem> {
        let here = |e: std::io::Error| Problem::Here(e.to_string());
        let far = |e: std::io::Error| Problem::Unreachable(e.to_string());
        let part = plain(part)?;
        file.seek(std::io::SeekFrom::Start(0)).await.map_err(here)?;
        way.sent.store(0, Ordering::Relaxed);
        let mut line = self.line().await?;
        *begun = true;
        let mut to = in_time(async { Ok(line.put_with_stream(part).await?) }).await?;
        let (mut piece, mut left) = (vec![0; PIECE], size);
        while left > 0 {
            if way.stop.load(Ordering::Relaxed) {
                return Err(Problem::Stopped);
            }
            let most = piece.len().min(usize::try_from(left).unwrap_or(PIECE));
            let n = file.read(&mut piece[..most]).await.map_err(here)?;
            if n == 0 {
                return Err(Problem::Here("The file got shorter while it was sent.".into()));
            }
            in_time(async { to.write_all(&piece[..n]).await.map_err(far) }).await?;
            left -= n as u64;
            way.sent.fetch_add(n as u64, Ordering::Relaxed);
        }
        in_time(async { Ok(to.finish().await?) }).await?;
        self.give_back(line);
        match self.about(part).await? {
            Some(there) if there.size == Some(size) => Ok(()),
            // Some servers don't show names that begin with a dot.
            None => match self.ask(async |line| Ok(line.size(part).await?)).await? as u64 {
                there if there == size => Ok(()),
                _ => Err(Problem::Other("The file didn’t arrive whole.".into())),
            },
            Some(_) => Err(Problem::Other("The file didn’t arrive whole.".into())),
        }
    }

    pub(crate) async fn settle(&self, part: &str, target: &str, replace: bool) -> Result<(), Problem> {
        // FTP has no "only if it is free": asked right before.
        let there = self.about(target).await?;
        if there.is_some() && !replace {
            return Err(Problem::Exists);
        }
        match self.move_file(part, target).await {
            // Without an answer nobody knows what has happened. Nothing more is touched.
            Err(why @ Problem::Unreachable(_)) => Err(why),
            Err(_) if there.is_some() => swap(self, part, target).await,
            moved => moved,
        }
    }

    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Problem> {
        let (from, to) = (plain(from)?, plain(to)?);
        if self.about(to).await?.is_some() {
            return Err(Problem::Exists);
        }
        self.ask(async |line| Ok(line.rename(from, to).await?)).await
    }

    pub async fn make_new_folder(&self, path: &str) -> Result<(), Problem> {
        let path = plain(path)?;
        if self.about(path).await?.is_some() {
            return Err(Problem::Exists);
        }
        self.ask(async |line| Ok(line.mkdir(path).await?)).await
    }

    pub async fn make_folder(&self, path: &str) -> Result<(), Problem> {
        match self.about(path).await? {
            Some(there) if there.kind != Kind::File => Ok(()),
            Some(_) => Err(Problem::Exists),
            None => self.make_new_folder(path).await,
        }
    }

    pub async fn remove_file(&self, path: &str) -> Result<(), Problem> {
        let path = plain(path)?;
        self.ask(async |line| Ok(line.rm(path).await?)).await
    }

    /// Deletes a file, a link or an empty folder, and never a folder with what is in it: some servers call a link to a
    /// folder a folder, FTP has no question that tells for sure, and whoever empties such a link deletes files somewhere
    /// else. Servers refuse to remove a full one, and it is looked at before, in case one doesn't.
    pub async fn delete(&self, path: &str) -> Result<(), Problem> {
        let path = plain(path)?.trim_end_matches('/');
        match self.about(path).await? {
            None => Err(Problem::NotFound),
            Some(there) if there.kind != Kind::Folder => self.remove_file(path).await,
            Some(_) => match self
                .ask(async |line| {
                    line.cwd(path).await?;
                    let empty = is_empty(line).await?;
                    // Some don't remove the folder one stands in.
                    line.cwd(plain(around(path).0)?).await?;
                    if !empty {
                        return Err(Problem::Other(ONLY_EMPTY.into()));
                    }
                    Ok(line.rmdir(path).await?)
                })
                .await
            {
                Err(why @ (Problem::Unreachable(_) | Problem::NotAllowed)) => Err(why),
                Err(_) => Err(Problem::Other(ONLY_EMPTY.into())),
                Ok(()) => Ok(()),
            },
        }
    }

    /// Hangs up. Transfers that go on end with an error.
    pub fn close(&self) {
        self.transfers.close();
        self.rest().clear();
    }
}

/// A file on its way here. Whoever drops it hangs up: most are left before their end, when another part begins.
pub struct Reading {
    stream: Option<TransferStream<AsyncRustlsStream>>,
    _line: Open,
    _permit: OwnedSemaphorePermit,
}

impl Reading {
    pub async fn next(&mut self) -> Result<Option<Bytes>, Problem> {
        in_time(async {
            let Some(stream) = &mut self.stream else { return Ok(None) };
            let mut piece = Vec::with_capacity(PIECE);
            match stream.read_buf(&mut piece).await {
                Ok(0) => {}
                Ok(_) => return Ok(Some(piece.into())),
                Err(e) => return Err(Problem::Unreachable(e.to_string())),
            }
            // A transfer that broke off looks like the end. Only the server knows whether that was all.
            match self.stream.take() {
                Some(stream) => stream.finish().await.map_err(|e| Problem::Unreachable(e.to_string())),
                None => Ok(()),
            }?;
            Ok(None)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z29_only_what_is_surely_empty_is_empty() {
        let unix = "total 8\r\ndrwxr-xr-x 2 me me 4096 Dec 23 21:30 .\r\ndrwxr-xr-x 9 me me 4096 Dec 23 21:30 ..\r\n";
        let newer = "type=cdir;modify=20261223213000; /a/b\r\ntype=pdir;modify=20261223213000; /a\r\n";
        let windows =
            "12-23-26  09:30PM       <DIR>          .\r\n12-23-26  09:30PM       <DIR>          ..\r\n";
        for words in ["", "total 0\r\n", unix, newer, windows, "type=dir;size=0; .\r\n"] {
            assert!(is_bare(words), "{words}");
        }
        for more in [
            "-rw-r--r-- 1 me me 5 Dec 23 21:30 a.txt",
            "drwxr-xr-x 2 me me 4096 Dec 23 21:30 .hidden",
            "drwxr-xr-x 2 me me 4096 Dec 23 21:30 a .",
            "drwxr-xr-x 2 me me 4096 Dec 23 21:30 \u{a0}.",
            // The name is a space and a dot.
            "drwxr-xr-x 2 me me 4096 Dec 23 21:30  .",
            "type=file;size=5; a.txt",
            "type=file;size=5; .",
            "something nobody can read",
        ] {
            assert!(!is_bare(&format!("{unix}{more}\r\n")), "{more}");
        }
    }
}
