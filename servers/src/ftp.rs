//! Files over FTP with TLS (FTPS). Never without: the password would be read by everybody on the way.
use std::collections::HashMap;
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
/// Folders inside of folders inside of folders.
const DEEPEST: usize = 64;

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

/// Goes to a folder. The answer is where the server says that is.
async fn stand(line: &mut Open, folder: &str) -> Result<String, Problem> {
    in_time(async {
        line.cwd(folder).await?;
        Ok(line.pwd().await?)
    })
    .await
}

/// Goes into the folder `name` of the one this connection stands in, if it still is a folder and not a link.
///
/// Some servers say only where one asked to go, not where one is. So it is also looked at right before. FTP can't do both in
/// one step: whoever may write around this folder could still swap it in the moment between.
async fn enter(line: &mut Open, around: &str, name: &str) -> Result<String, Problem> {
    let all = in_time(look(line)).await?;
    let truth = in_time(truth(line, &all)).await?;
    // Exactly one with this name, and all agree that it is a folder.
    let mut same = all.iter().filter(|e| e.name == name);
    let (Some(there), None) = (same.next(), same.next()) else { return Err(changed()) };
    if !is_folder(there, &truth)? {
        return Err(changed());
    }
    let is = format!("{}/{name}", around.trim_end_matches('/'));
    if stand(line, name).await? == is { Ok(is) } else { Err(changed()) }
}

fn changed() -> Problem {
    Problem::Other("Somebody changed this folder while it was being deleted.".into())
}

/// Deletes the folder `name` of the one this connection stands in, with everything in it.
async fn empty(line: &mut Open, base: &str, name: &str) -> Result<(), Problem> {
    // The folders on the way down, and for each those that are left in it.
    let mut way: Vec<(String, Vec<String>)> = Vec::new();
    let mut next = Some(name.to_string());
    loop {
        if let Some(name) = next.take() {
            if way.len() > DEEPEST {
                return Err(Problem::Other("There are too many folders inside of each other.".into()));
            }
            let around = way.last().map_or(base, |w| &w.0);
            let here = enter(line, around, &name).await?;
            let mut folders = Vec::new();
            let all = in_time(look(line)).await?;
            let truth = in_time(truth(line, &all)).await?;
            // All of it is clear before the first is deleted.
            let all: Vec<(bool, Entry)> =
                all.into_iter().map(|e| Ok((is_folder(&e, &truth)?, e))).collect::<Result<_, Problem>>()?;
            for (goes_in, entry) in all {
                if goes_in {
                    folders.push(entry.name);
                } else {
                    in_time(async { Ok(line.rm(&entry.name).await?) }).await?;
                }
            }
            way.push((here, folders));
        }
        let Some((here, folders)) = way.last_mut() else { return Ok(()) };
        if let Some(name) = folders.pop() {
            next = Some(name);
            continue;
        }
        // Empty: back to the folder around it, which has to be the same as before.
        let name = around(here).1.to_string();
        way.pop();
        let around = way.last().map_or(base, |w| &w.0);
        if stand(line, around).await? != *around {
            return Err(changed());
        }
        in_time(async { Ok(line.rmdir(&name).await?) }).await?;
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
    let read = |line: &str| if exact { ListParser::parse_mlsd(line).ok() } else { old_line(line) };
    let mut all: Vec<Entry> = words.lines().filter_map(read).filter_map(|l| entry(&l)).collect();
    all.sort_by_cached_key(|e| (e.kind != Kind::Folder, e.name.to_lowercase(), e.name.clone()));
    Ok(all)
}

/// A line of the older listing, as `ls -l` or Windows writes it.
fn old_line(line: &str) -> Option<Line> {
    ListParser::parse_posix(line).or_else(|_| ListParser::parse_dos(line)).ok()
}

/// What names really are. None where the answers are not clear.
type Truth = HashMap<String, Option<Kind>>;

/// What the names in the folder this connection stands in really are. `all` is what the newer listing says.
///
/// That one says of a link to a folder on some servers that it is a folder. Whoever empties that deletes files somewhere
/// else. The older one is `ls -l`, which shows links as links.
async fn truth(line: &mut Open, all: &[Entry]) -> Result<Truth, Problem> {
    let large = || Problem::Other("This folder is too large.".into());
    let plain = said(line, "LIST").await?.ok_or_else(large)?;
    // This one also shows the hidden ones. Where something has this very name, it would tell of what is in there.
    let hidden = if all.iter().any(|e| e.name == "-a") {
        String::new()
    } else {
        match said(line, "LIST -a").await {
            Err(FtpError::UnexpectedResponse(_)) => String::new(),
            words => words?.ok_or_else(large)?,
        }
    };
    Ok(judge(&plain, &hidden))
}

/// Puts both older listings together. A name that is told of in two ways is not clear.
fn judge(plain: &str, hidden: &str) -> Truth {
    let read = |words: &str| {
        let mut all = Truth::new();
        for entry in words.lines().filter_map(old_line).filter_map(|l| entry(&l)) {
            all.entry(entry.name).and_modify(|kind| *kind = None).or_insert(Some(entry.kind));
        }
        all
    };
    let mut truth = read(plain);
    for (name, kind) in read(hidden) {
        match truth.get_mut(&name) {
            Some(known) if *known == kind => {}
            Some(known) => *known = None,
            // Only hidden ones may be missing in the first.
            None => {
                let kind = kind.filter(|_| name.starts_with('.'));
                truth.insert(name, kind);
            }
        }
    }
    truth
}

/// Whether to go into this one to empty it. False for all that can be deleted by its name, links among them.
fn is_folder(entry: &Entry, truth: &Truth) -> Result<bool, Problem> {
    // The older listing loses spaces at the edges of a name, and then it may tell of another one.
    let whole = entry.name.trim() == entry.name;
    match truth.get(&entry.name).copied().flatten().filter(|_| whole) {
        Some(Kind::Link) => Ok(false),
        Some(kind) if kind == entry.kind => Ok(entry.kind == Kind::Folder),
        // A file is deleted by its name, and nothing else goes with it.
        _ if entry.kind == Kind::File => Ok(false),
        _ => Err(Problem::Other(format!(
            "The server doesn’t say clearly whether {} is a folder or a link, so ZDM stopped there.",
            entry.name
        ))),
    }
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

    /// Deletes a file, or a folder with everything in it. A link goes, what it leads to stays.
    pub async fn delete(&self, path: &str) -> Result<(), Problem> {
        let path = plain(path)?.trim_end_matches('/');
        let Some(there) = self.about(path).await? else { return Err(Problem::NotFound) };
        let around_it = plain(around(path).0)?;
        let known = self.ask(async |line| {
            line.cwd(around_it).await?;
            let all = look(line).await?;
            truth(line, &all).await
        });
        if !is_folder(&there, &known.await?)? {
            return self.remove_file(path).await;
        }
        let (folder, name) = around(path);
        // All on one connection that stands in the folder it empties, and names without a way. Where the server really goes
        // into a folder, a link that is put in its place later leads nowhere else.
        let mut line = self.line().await?;
        let done = async {
            let base = stand(&mut line, folder).await?;
            empty(&mut line, &base, name).await
        };
        let done = done.await;
        if !matches!(done, Err(Problem::Unreachable(_))) {
            self.give_back(line);
        }
        done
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
    fn z29_strange_names_are_left_alone() {
        let folder = |name: &str| Entry {
            name: name.into(),
            kind: Kind::Folder,
            size: None,
            changed: None,
            mode: None,
        };
        let dir = |name: &str| format!("drwxr-xr-x 2 me me 4096 Dec 23 21:30 {name}\r\n");
        let link = |name: &str| format!("lrwxrwxrwx 1 me me 9 Dec 23 21:30 {name} -> /srv/all\r\n");
        // A link, and a folder whose name only has a space more, in either order.
        for (one, two) in [(link("x"), dir("\u{a0}x")), (dir("\u{a0}x"), link("x")), (link("x"), dir(" x"))] {
            let truth = judge(&format!("{one}{two}"), "");
            assert!(!matches!(is_folder(&folder("x"), &truth), Ok(true)), "{one}{two}");
            for name in ["\u{a0}x", " x", "x "] {
                assert!(is_folder(&folder(name), &truth).is_err(), "{name:?}");
            }
        }
        // The second listing told of another folder: what it says of ours doesn't count.
        assert!(is_folder(&folder("x"), &judge(&link("x"), &dir("x"))).is_err());
        assert!(is_folder(&folder("x"), &judge("", &dir("x"))).is_err());
        // Hidden ones are only in the second.
        assert_eq!(is_folder(&folder(".git"), &judge("", &dir(".git"))), Ok(true));
        assert_eq!(is_folder(&folder("x"), &judge(&dir("x"), &dir("x"))), Ok(true));
        assert_eq!(is_folder(&folder("x"), &judge(&dir("x"), "")), Ok(true));
    }

    #[test]
    fn z29_a_link_is_never_taken_for_a_folder() {
        let newer = |line: &str| entry(&ListParser::parse_mlsd(line).unwrap()).unwrap();
        let older = |lines: &str| judge(lines, "");
        // Both say "folder" in the newer listing.
        let (real, link) = (
            newer("type=dir;modify=20261223213000; photos"),
            newer("type=dir;modify=20261223213000; everything"),
        );
        assert_eq!((real.kind, link.kind), (Kind::Folder, Kind::Folder));
        let file = newer("type=file;size=5;modify=20261223213000; a.txt");
        let unix = older(
            "drwxr-xr-x 2 me me 4096 Dec 23 21:30 photos\r\nlrwxrwxrwx 1 me me 9 Dec 23 21:30 everything -> /srv/all\r\n\
             -rw-r--r-- 1 me me 5 Dec 23 21:30 a.txt\r\n",
        );
        assert_eq!(is_folder(&real, &unix), Ok(true));
        assert_eq!(is_folder(&link, &unix), Ok(false), "only the link itself is deleted");
        assert_eq!(is_folder(&file, &unix), Ok(false));
        // Windows shows a link in its own way, which is not that of a folder.
        let windows = older(
            "12-23-26  09:30PM  <DIR>  photos\r\n12-23-26  09:30PM  <SYMLINKD>  everything [D:\\all]\r\n",
        );
        assert_eq!(is_folder(&real, &windows), Ok(true));
        assert!(is_folder(&link, &windows).is_err());
        // One that isn't in the older listing is not touched.
        assert!(is_folder(&link, &Truth::new()).is_err());
        assert_eq!(is_folder(&file, &Truth::new()), Ok(false));
    }
}
