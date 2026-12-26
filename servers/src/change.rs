//! What changes something on a server: sending files, new folders, other names, deleting.
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::Metadata;
use russh_sftp::protocol::{OpenFlags, StatusCode};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _, AsyncWriteExt as _};

use crate::sftp::in_time;
use crate::shelf::On;
use crate::sync::Stamp;
use crate::{Address, Problem, Sftp, Shelf, is_a_name};

const PIECE: usize = 256 * 1024;
/// After a break the last bytes are sent again: some of them may not have arrived.
const AGAIN: u64 = 2 << 20;
/// Tries in a row without getting further.
pub(crate) const TRIES: u32 = 6;
/// How the name of a file ends that is still on its way.
pub(crate) const PART: &str = ".zdmpart";
/// How long a folder that is being emptied may go unchecked. Before every file would take twice as long.
const ASK_AGAIN: Duration = Duration::from_millis(250);
/// Folders inside of folders inside of folders.
const DEEPEST: usize = 64;

/// How far a file has come, and whether to go on. Shared with the window.
#[derive(Debug, Default)]
pub struct Way {
    pub sent: AtomicU64,
    pub stop: AtomicBool,
}

fn missing(e: &SftpError) -> bool {
    matches!(e, SftpError::Status(s) if s.status_code == StatusCode::NoSuchFile)
}

pub(crate) fn local(e: &std::io::Error) -> Problem {
    Problem::Here(e.to_string())
}

/// A name nobody else uses, beside the file it becomes.
pub(crate) fn part_name(path: &str) -> String {
    use std::hash::{BuildHasher as _, RandomState};
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    // Servers allow 255 bytes for a name.
    let mut end = name.len().min(200);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{folder}/.{}.{:016x}{PART}", &name[..end], RandomState::new().hash_one(path))
}

/// The two steps `swap` is made of.
pub(crate) trait Moves: Sync {
    fn move_file(&self, from: &str, to: &str) -> impl Future<Output = Result<(), Problem>> + Send;
    fn drop_file(&self, path: &str) -> impl Future<Output = Result<(), Problem>> + Send;
}

impl Moves for Sftp {
    async fn move_file(&self, from: &str, to: &str) -> Result<(), Problem> {
        in_time(async { Ok(self.files.rename(from, to).await?) }).await
    }

    async fn drop_file(&self, path: &str) -> Result<(), Problem> {
        in_time(async { Ok(self.files.remove_file(path).await?) }).await
    }
}

/// Puts `part` in the place of `target` on a server that doesn't move over another file. The old one steps aside and goes
/// only when the new one is there, so that whatever breaks, a whole file is left.
pub(crate) async fn swap(on: &impl Moves, part: &str, target: &str) -> Result<(), Problem> {
    let aside = part_name(target);
    if let Err(why) = on.move_file(target, &aside).await {
        // It may have happened, and only the answer was lost.
        let _ = on.move_file(&aside, target).await;
        return Err(why);
    }
    if let Err(why) = on.move_file(part, target).await {
        return Err(match on.move_file(&aside, target).await {
            Ok(()) => why,
            Err(_) => {
                let name = aside.rsplit('/').next().unwrap_or_default();
                Problem::Other(format!("It broke off. The file from before may now be called {name}"))
            }
        });
    }
    let _ = on.drop_file(&aside).await;
    Ok(())
}

/// Who may read and write a file once it has arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    /// Like the file that was there, or the one on this computer.
    These(u32),
    /// There was one, and the server doesn't say who may read it.
    OnlyMe,
    /// Whatever is usual there: for a kind of server, or a system here, without such numbers.
    Server,
}

/// A new file is as private as it is here. Others may never write to it.
#[cfg(unix)]
fn like_here(about: &std::fs::Metadata) -> Who {
    Who::These(std::os::unix::fs::PermissionsExt::mode(&about.permissions()) & 0o755)
}

/// Windows has no such numbers.
#[cfg(not(unix))]
fn like_here(_: &std::fs::Metadata) -> Who {
    Who::Server
}

/// Whether the open file is still the one at this path, and the path leads through no link: somebody may have put one
/// in its place since the folder was looked through.
fn still_there(path: &Path, open: std::fs::File) -> bool {
    use same_file::Handle;
    let real = std::fs::canonicalize(path).is_ok_and(|real| real == path);
    let same = || Some(Handle::from_path(path).ok()? == Handle::from_file(open).ok()?);
    real && same() == Some(true)
}

/// A file as it was when it was chosen.
pub(crate) struct Seen {
    path: PathBuf,
    pub size: u64,
    changed: Option<SystemTime>,
}

impl Seen {
    /// Asked before anybody on the server can see the file.
    pub async fn is_the_same(&self) -> Result<(), Problem> {
        let now = tokio::fs::File::open(&self.path).await.map_err(|e| local(&e))?;
        if state(&now).await? != (self.size, self.changed) {
            return Err(Problem::Here("The file changed while it was sent.".into()));
        }
        Ok(())
    }
}

/// Where a file really goes: a link on the server stays, and what it leads to is written.
pub(crate) struct Target {
    pub path: String,
    /// Who may read the file that is there now. None if there is none.
    pub who: Option<Who>,
}

impl Sftp {
    async fn target(&self, path: &str, replace: bool) -> Result<Target, Problem> {
        in_time(async {
            let as_before = |mode: Option<u32>| mode.map_or(Who::OnlyMe, Who::These);
            let there = match self.files.symlink_metadata(path).await {
                Ok(there) => there,
                Err(e) if missing(&e) => return Ok(Target { path: path.into(), who: None }),
                Err(e) => return Err(e.into()),
            };
            if !replace {
                return Err(Problem::Exists);
            }
            if there.file_type().is_symlink() {
                let real = self.files.canonicalize(path).await?.to_string_lossy().into_owned();
                let mode = self.files.metadata(real.as_str()).await?;
                if mode.is_dir() {
                    return Err(Problem::Exists);
                }
                return Ok(Target { path: real, who: Some(as_before(mode.permissions)) });
            }
            if there.is_dir() {
                return Err(Problem::Exists);
            }
            Ok(Target { path: path.into(), who: Some(as_before(there.permissions)) })
        })
        .await
    }

    /// Sends what is missing of `file` to `part`, from where it stopped.
    async fn send(
        &self,
        file: &mut tokio::fs::File,
        seen: &Seen,
        part: &str,
        who: Who,
        begun: &mut bool,
        way: &Way,
    ) -> Result<(), Problem> {
        let size = seen.size;
        let mut to = in_time(async {
            if *begun {
                return Ok(self.files.open_with_flags(part, OpenFlags::WRITE).await?);
            }
            // Private until it is whole, unless nobody here knows better than the server who may read it.
            let start = match who {
                Who::Server => Metadata::empty(),
                Who::These(_) | Who::OnlyMe => Metadata { permissions: Some(0o600), ..Metadata::empty() },
            };
            let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
            Ok(self.files.open_with_flags_and_attributes(part, flags, start).await?)
        })
        .await?;
        *begun = true;
        let here = in_time(async { Ok(to.metadata().await?.size.unwrap_or(0)) }).await?;
        let mut at = if here >= size { here.min(size) } else { here };
        at = at.saturating_sub(AGAIN);
        to.seek(SeekFrom::Start(at)).await.map_err(|e| Problem::Unreachable(e.to_string()))?;
        file.seek(SeekFrom::Start(at)).await.map_err(|e| local(&e))?;
        way.sent.store(at, Ordering::Relaxed);
        let mut piece = vec![0; PIECE];
        while at < size {
            if way.stop.load(Ordering::Relaxed) {
                return Err(Problem::Stopped);
            }
            let most = piece.len().min(usize::try_from(size - at).unwrap_or(usize::MAX));
            let n = file.read(&mut piece[..most]).await.map_err(|e| local(&e))?;
            if n == 0 {
                return Err(Problem::Here("The file got shorter while it was sent.".into()));
            }
            in_time(async {
                to.write_all(&piece[..n]).await.map_err(|e| Problem::Unreachable(e.to_string()))
            })
            .await?;
            at += n as u64;
            way.sent.store(at, Ordering::Relaxed);
        }
        in_time(async {
            to.flush().await.map_err(|e| Problem::Unreachable(e.to_string()))?;
            let _ = to.sync_all().await;
            if let Who::These(mode) = who {
                // Where this isn't possible the file stays private.
                let mode = Metadata { permissions: Some(mode & 0o777), ..Metadata::empty() };
                let _ = to.set_metadata(mode).await;
            }
            // When it was changed goes along, so that it can be compared later.
            let at = seen.changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
            if let Some(at) = at.and_then(|at| u32::try_from(at.as_secs()).ok()) {
                let times = Metadata { atime: Some(at), mtime: Some(at), ..Metadata::empty() };
                let _ = to.set_metadata(times).await;
            }
            let whole = to.metadata().await?.size;
            to.close().await.map_err(|e| Problem::Unreachable(e.to_string()))?;
            if whole.is_some_and(|whole| whole != size) {
                return Err(Problem::Other("The file didn’t arrive whole.".into()));
            }
            Ok(())
        })
        .await
    }

    /// Gives a file that has arrived its real name.
    async fn settle(&self, part: &str, target: &str, replace: bool) -> Result<(), Problem> {
        if replace && in_time(async { Ok(self.files.posix_rename(part, target).await?) }).await? {
            return Ok(());
        }
        let there = in_time(async {
            match self.files.symlink_metadata(target).await {
                Ok(_) => Ok(true),
                Err(e) if missing(&e) => Ok(false),
                Err(e) => Err(e.into()),
            }
        });
        match (there.await?, replace) {
            (false, _) => self.move_file(part, target).await,
            (true, false) => Err(Problem::Exists),
            // An old server.
            (true, true) => swap(self, part, target).await,
        }
    }

    /// One that must not be there yet.
    pub async fn make_new_folder(&self, path: &str) -> Result<(), Problem> {
        in_time(async {
            if self.files.symlink_metadata(path).await.is_ok() {
                return Err(Problem::Exists);
            }
            Ok(self.files.create_dir(path).await?)
        })
        .await
    }

    /// Does no harm if it is already there.
    pub async fn make_folder(&self, path: &str) -> Result<(), Problem> {
        in_time(async {
            match self.files.create_dir(path).await {
                Ok(()) => Ok(()),
                Err(e) => match self.files.metadata(path).await {
                    Ok(there) if there.is_dir() => Ok(()),
                    Ok(_) => Err(Problem::Exists),
                    Err(_) => Err(e.into()),
                },
            }
        })
        .await
    }

    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Problem> {
        in_time(async {
            // Asked first: some servers would write over it.
            if self.files.symlink_metadata(to).await.is_ok() {
                return Err(Problem::Exists);
            }
            Ok(self.files.rename(from, to).await?)
        })
        .await
    }

    /// The path of a folder without a link in it.
    pub(crate) async fn real(&self, folder: &str) -> Result<String, Problem> {
        let real = in_time(async { Ok(self.files.canonicalize(folder).await?) }).await?;
        Ok(real.to_string_lossy().into_owned())
    }

    /// Whether a folder is still at its own path and not a link to another one.
    pub(crate) async fn is_real(&self, folder: &str) -> Result<(), Problem> {
        if self.real(folder).await? == folder {
            return Ok(());
        }
        Err(Problem::Other("Somebody put a link in the place of this folder.".into()))
    }

    /// Deletes a file, or a folder with everything in it. A link goes, what it leads to stays.
    pub async fn delete(&self, path: &str) -> Result<(), Problem> {
        let about = in_time(async { Ok(self.files.symlink_metadata(path).await?) }).await?;
        if !about.is_dir() {
            return in_time(async { Ok(self.files.remove_file(path).await?) }).await;
        }
        // From here on only real paths, without a link in them.
        let path = path.trim_end_matches('/');
        let (above, name) = path.rsplit_once('/').ok_or(Problem::NotFound)?;
        let above = if above.is_empty() { "/" } else { above };
        let above = in_time(async { Ok(self.files.canonicalize(above).await?) }).await?;
        let above = above.to_string_lossy().into_owned();
        let path = format!("{}/{name}", above.trim_end_matches('/'));
        // Emptied from the inside out. A folder stands here twice: before its content, and after it.
        let mut left = vec![(path, false, 0)];
        while let Some((folder, empty, deep)) = left.pop() {
            if empty {
                in_time(async { Ok(self.files.remove_dir(folder.as_str()).await?) }).await?;
                continue;
            }
            if deep > DEEPEST {
                return Err(Problem::Other("There are too many folders inside of each other.".into()));
            }
            // Somebody may have put a link in its place since it was seen: it would lead to files that are not meant.
            // Asked before and after looking into it, and again and again while it is emptied. SFTP can't check and delete
            // in one step: whoever may write around this very folder could still swap it between two questions.
            self.is_real(&folder).await?;
            let entries = self.list(&folder).await?;
            self.is_real(&folder).await?;
            left.push((folder.clone(), true, deep));
            let mut asked = Instant::now();
            for entry in entries {
                if asked.elapsed() >= ASK_AGAIN {
                    self.is_real(&folder).await?;
                    asked = Instant::now();
                }
                let inside = format!("{folder}/{}", entry.name);
                if entry.kind == crate::Kind::Folder {
                    left.push((inside, false, deep + 1));
                } else {
                    in_time(async { Ok(self.files.remove_file(inside.as_str()).await?) }).await?;
                }
            }
        }
        Ok(())
    }
}

/// When a file was changed, and how large it is.
async fn state(file: &tokio::fs::File) -> Result<(u64, Option<SystemTime>), Problem> {
    let about = file.metadata().await.map_err(|e| local(&e))?;
    if !about.is_file() {
        return Err(Problem::Here("This is not a file.".into()));
    }
    Ok((about.len(), about.modified().ok()))
}

/// The steps of an upload, for each kind of server.
impl On {
    /// The file on the server is still the one ZDM saw. If it saw none, whoever sends one finds out by itself.
    async fn is_as_seen(&self, path: &str, seen: Option<Stamp>) -> Result<(), Problem> {
        let (folder, name) = path.rsplit_once('/').ok_or(Problem::NotFound)?;
        let folder = if folder.is_empty() { "/" } else { folder };
        let now = match self {
            Self::Ssh(on) => {
                on.is_real(folder).await?;
                if seen.is_none() {
                    return Ok(());
                }
                let about = in_time(async { Ok(on.files.symlink_metadata(path).await?) }).await?;
                about
                    .file_type()
                    .is_file()
                    .then(|| Stamp { size: about.size.unwrap_or(0), changed: about.mtime.map(i64::from) })
            }
            _ if seen.is_none() => return Ok(()),
            _ => {
                let (_, all) = self.look(Some(folder.into())).await?;
                let file = all.into_iter().find(|e| e.name == name && e.kind == crate::Kind::File);
                file.and_then(|e| Some(Stamp { size: e.size?, changed: e.changed }))
            }
        };
        if now == seen { Ok(()) } else { Err(Problem::Other("It changed after ZDM looked.".into())) }
    }

    async fn target(&self, path: &str, replace: bool) -> Result<Target, Problem> {
        match self {
            Self::Ssh(on) => on.target(path, replace).await,
            Self::Dav(on) => on.target(path, replace).await,
            Self::S3(on) => on.target(path, replace).await,
            Self::Ftp(on) => on.target(path, replace).await,
        }
    }

    async fn send(
        &self,
        file: &mut tokio::fs::File,
        seen: &Seen,
        part: &str,
        (who, replace): (Who, bool),
        begun: &mut bool,
        way: &Arc<Way>,
    ) -> Result<(), Problem> {
        let size = seen.size;
        match self {
            Self::Ssh(on) => on.send(file, seen, part, who, begun, way).await,
            Self::Dav(on) => on.send(file, size, part, begun, way).await,
            Self::Ftp(on) => on.send(file, size, part, begun, way).await,
            Self::S3(on) => on.send(file, seen, part, replace, way).await,
        }
    }

    async fn settle(&self, part: &str, target: &str, replace: bool) -> Result<(), Problem> {
        match self {
            Self::Ssh(on) => on.settle(part, target, replace).await,
            Self::Dav(on) => on.settle(part, target, replace).await,
            Self::Ftp(on) => on.settle(part, target, replace).await,
            // It has its own name already.
            Self::S3(_) => Ok(()),
        }
    }

    async fn discard(&self, part: &str) -> Result<(), Problem> {
        match self {
            // There is never half of one, and what was there before stays.
            Self::S3(_) => Ok(()),
            _ => self.remove(part).await,
        }
    }

    /// Deletes one file.
    pub(crate) async fn remove(&self, part: &str) -> Result<(), Problem> {
        match self {
            Self::Ssh(on) => in_time(async { Ok(on.files.remove_file(part).await?) }).await,
            Self::Dav(on) => on.delete(part).await,
            Self::Ftp(on) => on.remove_file(part).await,
            Self::S3(on) => on.delete(part).await,
        }
    }

    /// The name a file has while it is sent.
    fn part_name(&self, target: &str) -> String {
        if matches!(self, Self::S3(_)) { target.into() } else { part_name(target) }
    }
}

/// The same order for each kind of server.
macro_rules! each {
    ($on:expr, $on_it:ident => $call:expr) => {
        match $on {
            On::Ssh($on_it) => $call,
            On::Dav($on_it) => $call,
            On::S3($on_it) => $call,
            On::Ftp($on_it) => $call,
        }
    };
}

impl Shelf {
    /// Sends a file. `file` is its real path, without a link in it. Until it is whole it has another name, so that nobody on the server sees half of one. After a break
    /// it goes on where it was. Without `replace` a file that is already there stays.
    pub async fn upload(
        self,
        to: Address,
        file: &Path,
        path: &str,
        replace: bool,
        way: &Arc<Way>,
    ) -> Result<(), Problem> {
        self.upload_over(to, file, path, replace, None, way).await
    }

    /// The same, but it only takes the place of the very file ZDM saw, or of none, and goes through no link on the server.
    pub async fn upload_seen(
        self,
        to: Address,
        file: &Path,
        path: &str,
        seen: Option<Stamp>,
        way: &Arc<Way>,
    ) -> Result<(), Problem> {
        self.upload_over(to, file, path, seen.is_some(), Some(seen), way).await
    }

    async fn upload_over(
        self,
        to: Address,
        file: &Path,
        path: &str,
        replace: bool,
        there: Option<Option<Stamp>>,
        way: &Arc<Way>,
    ) -> Result<(), Problem> {
        if !path.rsplit('/').next().is_some_and(is_a_name) {
            return Err(Problem::Other("This name can’t be used.".into()));
        }
        let mut open = tokio::fs::File::open(file).await.map_err(|e| local(&e))?;
        let (size, changed) = state(&open).await?;
        let seen = Seen { path: file.to_path_buf(), size, changed };
        let about = open.metadata().await.map_err(|e| local(&e))?;
        let named = file.to_path_buf();
        let held = open.try_clone().await.map_err(|e| local(&e))?.into_std().await;
        let same = tokio::task::spawn_blocking(move || still_there(&named, held)).await;
        if !same.unwrap_or(false) {
            return Err(Problem::Here("It was moved, or a link was put in its place.".into()));
        }
        let on = self.on(&to).await?;
        if let Some(there) = there {
            on.is_as_seen(path, there).await?;
        }
        let target = on.target(path, replace).await?;
        if there.is_some() && target.path != path {
            // A link was put there after the question before.
            return Err(Problem::Other("It changed after ZDM looked.".into()));
        }
        let who = target.who.unwrap_or_else(|| like_here(&about));
        let part = on.part_name(&target.path);
        drop(on);
        let (mut begun, mut tries, mut furthest) = (false, 0, 0);
        let sent = loop {
            let work = async {
                let on = self.on(&to).await?;
                on.send(&mut open, &seen, &part, (who, replace), &mut begun, way).await
            };
            match work.await {
                Ok(()) => break Ok(()),
                Err(Problem::Unreachable(why)) => {
                    let far = way.sent.load(Ordering::Relaxed);
                    tries = if far > furthest { 1 } else { tries + 1 };
                    furthest = furthest.max(far);
                    if way.stop.load(Ordering::Relaxed) {
                        break Err(Problem::Stopped);
                    }
                    if tries > TRIES {
                        // It answers but doesn't take the file: its disk may be full.
                        let answers = self.on(&to).await.is_ok();
                        break Err(if answers { Problem::Other(why) } else { Problem::Unreachable(why) });
                    }
                    tokio::time::sleep(Duration::from_millis(500) * 2u32.pow(tries - 1)).await;
                }
                Err(problem) => break Err(problem),
            }
        };
        let done = async {
            sent?;
            let on = self.on(&to).await?;
            // S3 has asked by itself, before the file could be seen there.
            if !matches!(on, On::S3(_)) {
                seen.is_the_same().await?;
                if let Some(there) = there {
                    // It may have taken long to get here.
                    on.is_as_seen(path, there).await?;
                }
            }
            on.settle(&part, &target.path, replace).await
        };
        let done = done.await;
        if done.is_err() && begun {
            // Nothing half is left behind, if the server can still be reached.
            if let Ok(on) = self.on(&to).await {
                let _ = on.discard(&part).await;
            }
        }
        done
    }

    pub async fn make_folder(self, to: Address, path: String) -> Result<(), Problem> {
        each!(self.on(&to).await?, on => on.make_folder(&path).await)
    }

    pub async fn make_new_folder(self, to: Address, path: String) -> Result<(), Problem> {
        each!(self.on(&to).await?, on => on.make_new_folder(&path).await)
    }

    pub async fn rename(self, to: Address, from: String, path: String) -> Result<(), Problem> {
        each!(self.on(&to).await?, on => on.rename(&from, &path).await)
    }

    pub async fn delete(self, to: Address, path: String) -> Result<(), Problem> {
        each!(self.on(&to).await?, on => on.delete(&path).await)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    type Files = HashMap<String, &'static str>;

    /// Breaks at one step, before it has happened or after: only the answer is lost then.
    struct Breaks {
        files: Mutex<Files>,
        step: AtomicU64,
        at: u64,
        happened: bool,
    }

    impl Breaks {
        fn work(&self, act: impl Fn(&mut Files) -> Result<(), Problem>) -> Result<(), Problem> {
            let mut files = self.files.lock().unwrap();
            if self.step.fetch_add(1, Ordering::Relaxed) != self.at {
                return act(&mut files);
            }
            if self.happened {
                let _ = act(&mut files);
            }
            Err(Problem::Unreachable("gone".into()))
        }
    }

    impl Moves for Breaks {
        async fn move_file(&self, from: &str, to: &str) -> Result<(), Problem> {
            self.work(|files| {
                // It doesn't move over another file.
                if files.contains_key(to) {
                    return Err(Problem::Exists);
                }
                let file = files.remove(from).ok_or(Problem::NotFound)?;
                files.insert(to.into(), file);
                Ok(())
            })
        }

        async fn drop_file(&self, path: &str) -> Result<(), Problem> {
            self.work(|files| files.remove(path).map(drop).ok_or(Problem::NotFound))
        }
    }

    #[tokio::test]
    async fn z29_a_whole_file_is_left_whatever_breaks() {
        for (at, happened) in (0..6).flat_map(|at| [(at, false), (at, true)]) {
            let files = HashMap::from([("/a/part".to_string(), "new"), ("/a/file".to_string(), "old")]);
            let on = Breaks { files: Mutex::new(files), step: AtomicU64::new(0), at, happened };
            let done = swap(&on, "/a/part", "/a/file").await;
            let files = on.files.into_inner().unwrap();
            // The caller throws the part away after an error.
            let old = files.iter().any(|(name, file)| *file == "old" && name != "/a/part");
            let new = files.get("/a/file") == Some(&"new");
            assert!(old || new, "{at} {happened}: {files:?}");
            assert!(done.is_err() || new, "{at} {happened}: {files:?}");
            // Where nothing else broke, the old one is back under its name.
            assert!(done.is_ok() || files.contains_key("/a/file"), "{at} {happened}: {files:?}");
        }
    }
}
