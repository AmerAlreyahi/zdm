//! What changes something on a server: sending files, new folders, other names, deleting.
use std::io::SeekFrom;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::Metadata;
use russh_sftp::protocol::{OpenFlags, StatusCode};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _, AsyncWriteExt as _};

use crate::sftp::in_time;
use crate::{Address, Problem, Sftp, Shelf, is_a_name};

const PIECE: usize = 256 * 1024;
/// After a break the last bytes are sent again: some of them may not have arrived.
const AGAIN: u64 = 2 << 20;
/// Tries in a row without getting further.
const TRIES: u32 = 6;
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

fn local(e: &std::io::Error) -> Problem {
    Problem::Here(e.to_string())
}

/// A name nobody else uses, beside the file it becomes.
fn part_name(path: &str) -> String {
    use std::hash::{BuildHasher as _, RandomState};
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    // Servers allow 255 bytes for a name.
    let mut end = name.len().min(200);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{folder}/.{}.{:016x}.zdmpart", &name[..end], RandomState::new().hash_one(path))
}

/// Where a file really goes: a link on the server stays, and what it leads to is written.
struct Target {
    path: String,
    /// The permissions of the file that is there now.
    mode: Option<u32>,
}

impl Sftp {
    async fn target(&self, path: &str, replace: bool) -> Result<Target, Problem> {
        in_time(async {
            let there = match self.files.symlink_metadata(path).await {
                Ok(there) => there,
                Err(e) if missing(&e) => return Ok(Target { path: path.into(), mode: None }),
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
                return Ok(Target { path: real, mode: mode.permissions });
            }
            if there.is_dir() {
                return Err(Problem::Exists);
            }
            Ok(Target { path: path.into(), mode: there.permissions })
        })
        .await
    }

    /// Sends what is missing of `file` to `part`, from where it stopped.
    async fn send(
        &self,
        file: &mut tokio::fs::File,
        size: u64,
        part: &str,
        mode: Option<u32>,
        begun: &mut bool,
        way: &Way,
    ) -> Result<(), Problem> {
        let mut to = in_time(async {
            if *begun {
                return Ok(self.files.open_with_flags(part, OpenFlags::WRITE).await?);
            }
            // Private until it is whole: then it gets the permissions of the one before, or the usual ones.
            let private = Metadata { permissions: Some(0o600), ..Metadata::empty() };
            let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
            Ok(self.files.open_with_flags_and_attributes(part, flags, private).await?)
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
            // Not every server lets a file be anything but its own.
            let mode = Metadata { permissions: Some(mode.unwrap_or(0o644) & 0o777), ..Metadata::empty() };
            let _ = to.set_metadata(mode).await;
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
        in_time(async {
            if replace {
                if self.files.posix_rename(part, target).await? {
                    return Ok(());
                }
                // An old server: for a moment there is neither.
                match self.files.remove_file(target).await {
                    Err(e) if !missing(&e) => return Err(e.into()),
                    _ => {}
                }
            } else if self.files.symlink_metadata(target).await.is_ok() {
                return Err(Problem::Exists);
            }
            Ok(self.files.rename(part, target).await?)
        })
        .await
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

    /// Deletes a file, or a folder with everything in it. A link goes, what it leads to stays.
    pub async fn delete(&self, path: &str) -> Result<(), Problem> {
        let about = in_time(async { Ok(self.files.symlink_metadata(path).await?) }).await?;
        if !about.is_dir() {
            return in_time(async { Ok(self.files.remove_file(path).await?) }).await;
        }
        // Emptied from the inside out. A folder stands here twice: before its content, and after it.
        let mut left = vec![(path.trim_end_matches('/').to_string(), false, 0)];
        while let Some((folder, empty, deep)) = left.pop() {
            if empty {
                in_time(async { Ok(self.files.remove_dir(folder.as_str()).await?) }).await?;
                continue;
            }
            if deep > DEEPEST {
                return Err(Problem::Other("There are too many folders inside of each other.".into()));
            }
            left.push((folder.clone(), true, deep));
            for entry in self.list(&folder).await? {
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

impl Shelf {
    /// Sends a file. Until it is whole it has another name, so that nobody on the server sees half of one. After a break
    /// it goes on where it was. Without `replace` a file that is already there stays.
    pub async fn upload(
        self,
        to: Address,
        file: &Path,
        path: &str,
        replace: bool,
        way: &Way,
    ) -> Result<(), Problem> {
        if !path.rsplit('/').next().is_some_and(is_a_name) {
            return Err(Problem::Other("This name can’t be used.".into()));
        }
        let mut open = tokio::fs::File::open(file).await.map_err(|e| local(&e))?;
        let before = state(&open).await?;
        let target = self.on(&to).await?.target(path, replace).await?;
        let part = part_name(&target.path);
        let (mut begun, mut tries, mut furthest) = (false, 0, 0);
        let sent = loop {
            let work = async {
                let on = self.on(&to).await?;
                on.send(&mut open, before.0, &part, target.mode, &mut begun, way).await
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
            let now = tokio::fs::File::open(file).await.map_err(|e| local(&e))?;
            if state(&now).await? != before {
                return Err(Problem::Here("The file changed while it was sent.".into()));
            }
            self.on(&to).await?.settle(&part, &target.path, replace).await
        };
        let done = done.await;
        if done.is_err() && begun {
            // Nothing half is left behind, if the server can still be reached.
            if let Ok(on) = self.on(&to).await {
                let _ = in_time(async { Ok(on.files.remove_file(part.as_str()).await?) }).await;
            }
        }
        done
    }

    pub async fn make_folder(self, to: Address, path: String) -> Result<(), Problem> {
        self.on(&to).await?.make_folder(&path).await
    }

    pub async fn make_new_folder(self, to: Address, path: String) -> Result<(), Problem> {
        self.on(&to).await?.make_new_folder(&path).await
    }

    pub async fn rename(self, to: Address, from: String, path: String) -> Result<(), Problem> {
        self.on(&to).await?.rename(&from, &path).await
    }

    pub async fn delete(self, to: Address, path: String) -> Result<(), Problem> {
        self.on(&to).await?.delete(&path).await
    }
}
