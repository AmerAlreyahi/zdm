//! A folder that is shared, and nothing outside of it.
//!
//! Every way begins at an open handle of the folder, and Linux itself follows it (`openat2`): it refuses links, and whatever
//! leads out, in the same step in which it opens. There is no moment between a check and its use in which somebody could
//! put a link in the place of a folder. Links are refused everywhere, not only those that lead out.
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, ResolveFlags, Stat, fchmod, fstat, mkdirat, openat,
    openat2, renameat_with, statat, unlinkat,
};
use rustix::io::Errno;

/// What was deleted lies here, in the shared folder itself: moving it there takes no time and no space.
const BIN: &str = ".zdm-bin";
/// What this server downloads lies here until it is whole.
const INCOMING: &str = ".zdm-incoming";
/// A file on its way. All names that begin like these two are ours.
const PART: &str = ".zdm-part-";
const OURS: &str = ".zdm-";
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Places of the system. A file put there could run by itself, or tell the passwords of others.
const SYSTEM: [&str; 16] = [
    "/bin", "/boot", "/dev", "/etc", "/lib", "/lib32", "/lib64", "/proc", "/root", "/run", "/sbin", "/sys",
    "/tmp", "/usr", "/var", "/snap",
];
/// In these only what lies deeper can be shared: a whole disk, or everything of one person, is too much.
const WHOLE: [&str; 5] = ["/", "/home", "/media", "/mnt", "/opt"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// This name or this way can't be used.
    Name,
    NotFound,
    /// Something with this name is there already.
    Exists,
    /// A link, a device, or a folder where a file is expected.
    Kind,
    /// The system doesn't let ZDM Server do this.
    NotAllowed,
    Full,
    /// It would have to go to another disk that is mounted in here.
    OtherDisk,
    /// This folder can't be shared.
    Forbidden,
    /// This Linux can't keep a folder closed, or something forbids it to.
    Unsafe,
    Other(Errno),
}

impl From<Errno> for No {
    fn from(e: Errno) -> Self {
        match e {
            Errno::NOENT => Self::NotFound,
            Errno::EXIST | Errno::NOTEMPTY => Self::Exists,
            Errno::XDEV => Self::OtherDisk,
            // A link on the way is LOOP.
            Errno::LOOP | Errno::NOTDIR | Errno::ISDIR | Errno::NXIO => Self::Kind,
            Errno::ACCESS | Errno::PERM | Errno::ROFS => Self::NotAllowed,
            Errno::NOSPC | Errno::DQUOT => Self::Full,
            Errno::NAMETOOLONG | Errno::INVAL | Errno::ILSEQ => Self::Name,
            Errno::NOSYS => Self::Unsafe,
            e => Self::Other(e),
        }
    }
}

impl From<std::io::Error> for No {
    fn from(e: std::io::Error) -> Self {
        Errno::from_io_error(&e).map_or(Self::Other(Errno::IO), Self::from)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_folder: bool,
    pub size: u64,
    /// Seconds since 1970.
    pub changed: i64,
}

/// Something in the bin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deleted {
    /// What it is called in the bin.
    pub id: String,
    /// Where it was.
    pub path: String,
    /// Seconds since 1970.
    pub at: u64,
}

pub struct Share {
    root: OwnedFd,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// A name nobody has yet.
fn number() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    use std::hash::{BuildHasher as _, RandomState};
    format!("{:016x}", RandomState::new().hash_one(COUNT.fetch_add(1, Ordering::Relaxed)))
}

/// A name that can be told to people, and isn't one of ours. Some disks don't tell `.ZDM-BIN` from `.zdm-bin`.
pub(crate) fn is_a_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.len() <= 255
        && !name.contains(|c: char| c == '/' || c.is_control())
        && !name.get(..OURS.len()).is_some_and(|n| n.eq_ignore_ascii_case(OURS))
}

/// What ZDM calls a file until it has sent all of it. It gives the file its name by itself.
pub(crate) fn is_on_its_way(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    name.starts_with('.') && name.ends_with(".zdmpart")
}

/// `a/b/c`, from the shared folder on. The folder itself is empty.
fn way(path: &str) -> Result<&str, No> {
    let path = path.trim_matches('/');
    if path.is_empty() || path.split('/').all(is_a_name) { Ok(path) } else { Err(No::Name) }
}

fn open_in(folder: impl AsFd, path: &str, flags: OFlags) -> Result<OwnedFd, No> {
    let path = if path.is_empty() { "." } else { path };
    open_without_links(folder, Path::new(path), flags, ResolveFlags::BENEATH)
}

fn open_without_links(
    folder: impl AsFd,
    path: &Path,
    flags: OFlags,
    also: ResolveFlags,
) -> Result<OwnedFd, No> {
    let resolve = also | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
    loop {
        match openat2(&folder, path, flags | OFlags::CLOEXEC, Mode::empty(), resolve) {
            // Something was moved at that very moment, and Linux can't be sure.
            Err(Errno::AGAIN | Errno::INTR) => {}
            opened => return Ok(opened?),
        }
    }
}

fn is_file(about: &Stat) -> bool {
    FileType::from_raw_mode(about.st_mode) == FileType::RegularFile
}

fn is_folder(about: &Stat) -> bool {
    FileType::from_raw_mode(about.st_mode) == FileType::Directory
}

fn entry(name: String, about: &Stat) -> Entry {
    let is_folder = is_folder(about);
    let size = if is_folder { 0 } else { u64::try_from(about.st_size).unwrap_or(0) };
    // Its type depends on the processor.
    #[allow(clippy::unnecessary_cast, clippy::useless_conversion)]
    Entry { name, is_folder, size, changed: about.st_mtime as i64 }
}

/// Deletes for good. Each folder is emptied through its own handle, and a link goes without what it leads to.
fn destroy(folder: &OwnedFd, name: &OsStr, deep: usize) -> Result<(), No> {
    if !is_folder(&statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)?) {
        return Ok(unlinkat(folder, name, AtFlags::empty())?);
    }
    if deep == 0 {
        return Err(No::Other(Errno::LOOP));
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let inside = openat(folder, name, flags, Mode::empty())?;
    for entry in Dir::read_from(&inside)? {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name != "." && name != ".." {
            destroy(&inside, name, deep - 1)?;
        }
    }
    Ok(unlinkat(folder, name, AtFlags::REMOVEDIR)?)
}

/// Whether a folder may be shared at all. `own` is where ZDM Server keeps its own things.
fn may_be_shared(real: &Path, own: &Path) -> bool {
    let is = |place: &&str| real == Path::new(place);
    let mut steps = real.components().skip(1).map(|c| c.as_os_str());
    let of_a_person = real.starts_with("/home") && real.components().count() <= 3;
    // What a web server shows is meant to be seen.
    let web = real.starts_with("/var/www");
    !WHOLE.iter().any(is)
        && !of_a_person
        && (web || !SYSTEM.iter().any(|place| real.starts_with(place)))
        // .ssh, .config: programs start what lies there, and keys do too.
        && !steps.any(|name| name.as_bytes().starts_with(b"."))
        && !real.starts_with(own)
        && !own.starts_with(real)
}

/// Whether folders that may be shared can lie in this one. The owner has to walk through it to get to them.
fn leads_on(real: &Path, own: &Path) -> bool {
    let hidden = real.components().skip(1).any(|c| c.as_os_str().as_bytes().starts_with(b"."));
    // In there lies /var/www, and nothing else that is shown.
    let system = real != Path::new("/var") && SYSTEM.iter().any(|place| real.starts_with(place));
    may_be_shared(real, own) || (!hidden && !system && !real.starts_with(own))
}

/// What a disk or an Ubuntu has made for itself. Nobody looks for it.
fn is_of_the_system(name: &str) -> bool {
    name == "lost+found" || name.ends_with(".usr-is-merged")
}

/// A folder of the server, for the owner who looks for one to share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub name: String,
    pub may_be_shared: bool,
    /// False if the system doesn't let ZDM Server in.
    pub opens: bool,
}

/// The folders in a folder of the server: those that may be shared, and those that lead to one. Nothing else of the server
/// is told, no files and no links either. `own` is where ZDM Server keeps its own things.
pub fn look_around(path: &str, own: &Path) -> Result<Vec<Seen>, No> {
    let inside = path.strip_prefix('/').ok_or(No::Name)?;
    if !inside.is_empty() && !inside.split('/').all(is_a_name) {
        return Err(No::Name);
    }
    seen_in(Path::new(path), &std::fs::canonicalize(own)?)
}

fn seen_in(here: &Path, own: &Path) -> Result<Vec<Seen>, No> {
    let own_judged = judged(own);
    if !leads_on(&judged(here), &own_judged) {
        return Err(No::Forbidden);
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY;
    // No step is a link, so this is the very path that was judged.
    let folder = open_without_links(rustix::fs::CWD, here, flags, ResolveFlags::empty())?;
    let mut all = Vec::new();
    for one in Dir::read_from(&folder)? {
        let one = one?;
        let Ok(name) = one.file_name().to_str() else { continue };
        // Not every disk tells what something is.
        let maybe = matches!(one.file_type(), FileType::Directory | FileType::Unknown);
        let there = here.join(name);
        if !maybe || !is_a_name(name) || is_of_the_system(name) || !leads_on(&judged(&there), &own_judged) {
            continue;
        }
        let opens = match open_in(&folder, name, flags) {
            Ok(_) => true,
            Err(No::NotAllowed) => false,
            // Gone by now, or no folder.
            Err(_) => continue,
        };
        let may_be_shared = may_be_shared(&judged(&there), &own_judged);
        // An empty /mnt would only lead nowhere.
        if opens && !may_be_shared && seen_in(&there, own).is_ok_and(|inside| inside.is_empty()) {
            continue;
        }
        all.push(Seen { name: name.into(), may_be_shared, opens });
    }
    all.sort_by_cached_key(|one| (one.name.to_lowercase(), one.name.clone()));
    Ok(all)
}

/// Tests have only the folder for temporary things, which can't be shared: there it counts as `/srv`.
fn judged(path: &Path) -> std::borrow::Cow<'_, Path> {
    #[cfg(test)]
    if let Ok(inside) = path.strip_prefix(std::env::temp_dir()) {
        return Path::new("/srv").join(inside).into();
    }
    path.into()
}

impl Share {
    /// Opens a folder the owner has chosen. `own` is where ZDM Server keeps its own things.
    pub fn open(folder: &Path, own: &Path) -> Result<Self, No> {
        let real = std::fs::canonicalize(folder)?;
        // It has to be there, or nobody can tell whether it lies in the shared folder.
        let own = std::fs::canonicalize(own)?;
        if !may_be_shared(&judged(&real), &judged(&own)) {
            return Err(No::Forbidden);
        }
        Self::hold(&real)
    }

    fn hold(real: &Path) -> Result<Self, No> {
        // The very path that was judged: no step of it may have become a link since.
        // Before Linux 5.6 there is no such promise, and then nothing is shared.
        let flags = OFlags::RDONLY | OFlags::DIRECTORY;
        let root = open_without_links(rustix::fs::CWD, real, flags, ResolveFlags::empty())?;
        drop(open_in(&root, "", flags)?);
        Ok(Self { root })
    }

    /// A way somebody has asked for. It never leads into the bin, whatever that is called: disks of Windows know one folder
    /// by several names, such as `ZDM-BI~1`.
    fn way<'a>(&self, path: &'a str) -> Result<&'a str, No> {
        let path = way(path)?;
        let first = path.split('/').next().unwrap_or_default();
        let look =
            |name: &str| statat(&self.root, name, AtFlags::SYMLINK_NOFOLLOW).map(|a| (a.st_dev, a.st_ino));
        let this = look(first);
        let ours = this.is_ok() && [BIN, INCOMING].iter().any(|name| look(name) == this);
        if ours { Err(No::Name) } else { Ok(path) }
    }

    /// The folder something is in, and its name there.
    fn parts<'a>(&self, path: &'a str) -> Result<(&'a str, &'a str), No> {
        let path = self.way(path)?;
        if path.is_empty() {
            return Err(No::Name);
        }
        Ok(path.rsplit_once('/').unwrap_or(("", path)))
    }

    fn folder(&self, path: &str) -> Result<OwnedFd, No> {
        open_in(&self.root, path, OFlags::RDONLY | OFlags::DIRECTORY)
    }

    /// Bytes that are left for people, and all there are.
    pub fn room(&self) -> Result<(u64, u64), No> {
        let all = rustix::fs::fstatvfs(&self.root)?;
        Ok((all.f_bavail * all.f_frsize, all.f_blocks * all.f_frsize))
    }

    /// What is in a folder, folders first. Links, devices and what is ours are not shown.
    pub fn list(&self, path: &str) -> Result<Vec<Entry>, No> {
        let folder = self.folder(self.way(path)?)?;
        let mut all = Vec::new();
        for one in Dir::read_from(&folder)? {
            let one = one?;
            let Ok(name) = one.file_name().to_str() else { continue };
            if !is_a_name(name) {
                continue;
            }
            // It may be gone by now.
            let Ok(about) = statat(&folder, one.file_name(), AtFlags::SYMLINK_NOFOLLOW) else { continue };
            if is_file(&about) || is_folder(&about) {
                all.push(entry(name.into(), &about));
            }
        }
        all.sort_by_cached_key(|e| (!e.is_folder, e.name.to_lowercase(), e.name.clone()));
        Ok(all)
    }

    /// Opens a file to be read.
    pub fn read(&self, path: &str) -> Result<(File, Entry), No> {
        let (_, name) = self.parts(path)?;
        // Without waiting: a pipe with this name would hold it up forever.
        let file = open_in(&self.root, self.way(path)?, OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY)?;
        let about = fstat(&file)?;
        if !is_file(&about) {
            return Err(No::Kind);
        }
        Ok((File::from(file), entry(name.into(), &about)))
    }

    /// What something is, without opening it.
    pub fn about(&self, path: &str) -> Result<Entry, No> {
        let path = self.way(path)?;
        let about = fstat(open_in(&self.root, path, OFlags::PATH)?)?;
        if !is_file(&about) && !is_folder(&about) {
            return Err(No::Kind);
        }
        Ok(entry(path.rsplit('/').next().unwrap_or_default().into(), &about))
    }

    /// The file ZDM is sending: a new one, or the one from before the connection broke. It is there under its own name.
    pub fn part(&self, path: &str, new: bool) -> Result<File, No> {
        let (folder, name) = self.parts(path)?;
        if !is_on_its_way(name) {
            return Err(No::Name);
        }
        let folder = self.folder(folder)?;
        if new {
            let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            return Ok(File::from(openat(&folder, name, flags, Mode::from_raw_mode(0o644))?));
        }
        let file = open_in(&folder, name, OFlags::WRONLY | OFlags::NONBLOCK)?;
        if is_file(&fstat(&file)?) { Ok(File::from(file)) } else { Err(No::Kind) }
    }

    /// Whether the open file still has this name. Once it has its real one, or another took its place, it isn't on its way.
    pub fn is_still(&self, path: &str, file: &File) -> bool {
        let same = || -> Result<bool, No> {
            let (folder, name) = self.parts(path)?;
            let (there, here) =
                (statat(self.folder(folder)?, name, AtFlags::SYMLINK_NOFOLLOW)?, fstat(file)?);
            Ok((there.st_dev, there.st_ino) == (here.st_dev, here.st_ino))
        };
        same().unwrap_or(false)
    }

    /// Throws away what ZDM has begun to send. Half a file isn't worth a place in the bin.
    pub fn discard(&self, path: &str) -> Result<(), No> {
        let (folder, name) = self.parts(path)?;
        if !is_on_its_way(name) {
            return Err(No::Name);
        }
        Ok(unlinkat(self.folder(folder)?, name, AtFlags::empty())?)
    }

    /// Programs that sync keep the time a file was changed.
    pub fn set_changed(&self, path: &str, at: SystemTime) -> Result<(), No> {
        Ok(self.read(path)?.0.set_modified(at)?)
    }

    pub fn make_folder(&self, path: &str) -> Result<(), No> {
        let (folder, name) = self.parts(path)?;
        Ok(mkdirat(self.folder(folder)?, name, Mode::from_raw_mode(0o755))?)
    }

    /// Begins a file. Nobody sees it before it is whole.
    pub fn write(self: &Arc<Self>, path: &str) -> Result<Incoming, No> {
        let (folder, name) = self.parts(path)?;
        let folder = self.folder(folder)?;
        let part = format!("{PART}{}", number());
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let file = openat(&folder, &part, flags, Mode::from_raw_mode(0o600))?;
        Ok(Incoming {
            share: self.clone(),
            path: path.into(),
            name: name.into(),
            file: File::from(file),
            folder,
            part,
            holds_old: false,
        })
    }

    /// Another name or another folder. It never takes the place of something.
    pub fn rename(&self, from: &str, to: &str) -> Result<(), No> {
        let ((from, old), (to, new)) = (self.parts(from)?, self.parts(to)?);
        let (from, to) = (self.folder(from)?, self.folder(to)?);
        // A link or a device isn't shown, so it can't be moved either.
        let about = statat(&from, old, AtFlags::SYMLINK_NOFOLLOW)?;
        if !is_file(&about) && !is_folder(&about) {
            return Err(No::Kind);
        }
        Ok(renameat_with(&from, old, &to, new, RenameFlags::NOREPLACE)?)
    }

    /// Puts one file in the place of another, which goes to the bin.
    pub fn replace(&self, from: &str, to: &str) -> Result<(), No> {
        let ((from, old), (folder, name)) = (self.parts(from)?, self.parts(to)?);
        let (from, folder) = (self.folder(from)?, self.folder(folder)?);
        if !is_file(&statat(&from, old, AtFlags::SYMLINK_NOFOLLOW)?) {
            return Err(No::Kind);
        }
        self.take_place(&from, old, &folder, name, to).map_err(|(why, _)| why)
    }

    /// `part` gets the name `name`, and what was there goes to the bin. They change places in one step, so that there is
    /// always a whole file. The answer to a failure also says whether `part` is now the name of the file from before.
    fn take_place(
        &self,
        from: &OwnedFd,
        part: &str,
        folder: &OwnedFd,
        name: &str,
        path: &str,
    ) -> Result<(), (No, bool)> {
        let settle = |how| renameat_with(from, part, folder, name, how);
        let no = |e: Errno| (No::from(e), false);
        match settle(RenameFlags::NOREPLACE) {
            Err(Errno::EXIST) => {}
            done => return done.map_err(no),
        }
        if !is_file(&statat(folder, name, AtFlags::SYMLINK_NOFOLLOW).map_err(no)?) {
            return Err((No::Kind, false));
        }
        match settle(RenameFlags::EXCHANGE) {
            // Everything as before if the bin can't take it. If not even that works, the old one stays under the other name.
            Ok(()) => {
                self.put_away(from, part, path).map_err(|why| (why, settle(RenameFlags::EXCHANGE).is_err()))
            }
            // Not every disk can do that.
            Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
                self.put_away(folder, name, path).map_err(|why| (why, false))?;
                settle(RenameFlags::NOREPLACE).map_err(no)
            }
            Err(e) => Err(no(e)),
        }
    }

    /// One of the hidden folders, made if it is missing.
    fn ours(&self, name: &str) -> Result<OwnedFd, No> {
        match mkdirat(&self.root, name, Mode::from_raw_mode(0o700)) {
            Ok(()) | Err(Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
        self.folder(name)
    }

    fn bin(&self) -> Result<OwnedFd, No> {
        self.ours(BIN)
    }

    /// Makes a hidden place for one download that will go to `inside`. The answer is its name, and its way from the shared
    /// folder on.
    pub fn new_place(&self, inside: &str) -> Result<(String, String), No> {
        if !self.about(inside)?.is_folder {
            return Err(No::Kind);
        }
        let (name, all) = (number(), self.ours(INCOMING)?);
        mkdirat(&all, &name, Mode::from_raw_mode(0o700))?;
        let way = format!("{INCOMING}/{name}");
        Ok((name, way))
    }

    /// Puts the file `name` from a hidden place where it belongs, under a name nothing else has there.
    pub fn deliver(&self, place: &str, name: &str, inside: &str) -> Result<String, No> {
        /// `film (2).mkv` and so on.
        const TRIES: u32 = 1000;
        if !is_a_name(name) || !is_a_name(place) {
            return Err(No::Name);
        }
        let from = open_in(self.ours(INCOMING)?, place, OFlags::RDONLY | OFlags::DIRECTORY)?;
        let file = open_in(&from, name, OFlags::RDONLY | OFlags::NONBLOCK)?;
        if !is_file(&fstat(&file)?) {
            return Err(No::Kind);
        }
        let to = self.folder(self.way(inside)?)?;
        fchmod(&file, Mode::from_raw_mode(0o644))?;
        let (stem, end) = name.rfind('.').filter(|at| *at > 0).map_or((name, ""), |at| name.split_at(at));
        for n in 1..TRIES {
            let new = if n == 1 { name.to_string() } else { format!("{stem} ({n}){end}") };
            match renameat_with(&from, name, &to, &new, RenameFlags::NOREPLACE) {
                Err(Errno::EXIST) => {}
                done => return Ok(done.map(|()| new)?),
            }
        }
        Err(No::Exists)
    }

    /// Takes a hidden place away, with what is still in it. Whether it is gone: something may just be written there.
    pub fn leave_place(&self, place: &str) -> bool {
        let gone = || match self.folder(INCOMING) {
            Ok(all) if is_a_name(place) => destroy(&all, OsStr::new(place), 4),
            Ok(_) => Ok(()),
            Err(no) => Err(no),
        };
        matches!(gone(), Ok(()) | Err(No::NotFound))
    }

    /// The hidden places there are.
    pub fn places(&self) -> Result<Vec<String>, No> {
        let all = match self.folder(INCOMING) {
            Err(No::NotFound) => return Ok(Vec::new()),
            all => all?,
        };
        let names =
            Dir::read_from(&all)?.filter_map(|one| one.ok()?.file_name().to_str().ok().map(Into::into));
        Ok(names.filter(|name: &String| is_a_name(name)).collect())
    }

    /// Into the bin, from where it can come back for 30 days.
    pub fn delete(&self, path: &str) -> Result<(), No> {
        let (folder, name) = self.parts(path)?;
        let folder = self.folder(folder)?;
        let about = statat(&folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
        if !is_file(&about) && !is_folder(&about) {
            return Err(No::Kind);
        }
        self.put_away(&folder, name, path)
    }

    /// Moves `name` out of `folder` into the bin, as what was at `path`.
    fn put_away(&self, folder: &OwnedFd, name: &str, path: &str) -> Result<(), No> {
        let bin = self.bin()?;
        let id = format!("{}-{}", now(), number());
        // First where it was, then the thing itself: whatever breaks, nothing is there that nobody knows.
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let from = format!("{id}.from");
        let mut note = File::from(openat(&bin, &from, flags, Mode::from_raw_mode(0o600))?);
        note.write_all(self.way(path)?.as_bytes())?;
        if let Err(e) = renameat_with(folder, name, &bin, &id, RenameFlags::NOREPLACE) {
            let _ = unlinkat(&bin, &from, AtFlags::empty());
            return Err(e.into());
        }
        Ok(())
    }

    /// What is in the bin, the newest first.
    pub fn deleted(&self) -> Result<Vec<Deleted>, No> {
        let bin = match self.folder(BIN) {
            Err(No::NotFound) => return Ok(Vec::new()),
            bin => bin?,
        };
        let mut all = Vec::new();
        for one in Dir::read_from(&bin)? {
            let one = one?;
            let Some(id) = one.file_name().to_str().ok().and_then(|n| n.strip_suffix(".from")) else {
                continue;
            };
            let Some(at) = id.split_once('-').and_then(|(at, _)| at.parse().ok()) else { continue };
            let mut path = String::new();
            let note = open_in(&bin, &format!("{id}.from"), OFlags::RDONLY | OFlags::NONBLOCK)?;
            let _ = File::from(note).take(8192).read_to_string(&mut path);
            // Somebody with a hand on the disk may have written anything there.
            if way(&path).is_ok_and(|p| !p.is_empty()) && statat(&bin, id, AtFlags::SYMLINK_NOFOLLOW).is_ok()
            {
                all.push(Deleted { id: id.into(), path, at });
            }
        }
        all.sort_by(|a, b| (b.at, &b.id).cmp(&(a.at, &a.id)));
        Ok(all)
    }

    /// Back to where it was. If something else is there by now, it stays in the bin.
    pub fn restore(&self, id: &str) -> Result<String, No> {
        let one = self.deleted()?.into_iter().find(|d| d.id == id).ok_or(No::NotFound)?;
        let (folder, name) = self.parts(&one.path)?;
        let bin = self.folder(BIN)?;
        renameat_with(&bin, id, self.folder(folder)?, name, RenameFlags::NOREPLACE)?;
        let _ = unlinkat(&bin, format!("{id}.from"), AtFlags::empty());
        Ok(one.path)
    }

    /// Deletes for good what has been in the bin for 30 days.
    pub fn empty_bin(&self) -> Result<(), No> {
        self.empty_before(now().saturating_sub(KEPT.as_secs()))
    }

    fn empty_before(&self, before: u64) -> Result<(), No> {
        /// Folders inside of folders inside of folders.
        const DEEPEST: usize = 256;
        let old: Vec<_> = self.deleted()?.into_iter().filter(|d| d.at < before).collect();
        if old.is_empty() {
            return Ok(());
        }
        let bin = self.folder(BIN)?;
        for one in old {
            destroy(&bin, OsStr::new(&one.id), DEEPEST)?;
            unlinkat(&bin, format!("{}.from", one.id), AtFlags::empty())?;
        }
        Ok(())
    }
}

/// A file on its way. Without `finish` nothing of it stays.
pub struct Incoming {
    share: Arc<Share>,
    path: String,
    name: String,
    pub file: File,
    folder: OwnedFd,
    /// What it is called until it is whole.
    part: String,
    /// The file from before has the name of the part, and must not be deleted with it.
    holds_old: bool,
}

impl Incoming {
    /// It is whole and gets its name. With `replace` the file from before goes to the bin.
    pub fn finish(mut self, replace: bool) -> Result<(), No> {
        fchmod(&self.file, Mode::from_raw_mode(0o644))?;
        self.file.sync_all()?;
        if !replace {
            let how = RenameFlags::NOREPLACE;
            return Ok(renameat_with(&self.folder, &self.part, &self.folder, self.name.as_str(), how)?);
        }
        let done = self.share.take_place(&self.folder, &self.part, &self.folder, &self.name, &self.path);
        done.map_err(|(why, holds_old)| {
            self.holds_old = holds_old;
            why
        })
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        // After `finish` nothing has this name any more.
        if !self.holds_old {
            let _ = unlinkat(&self.folder, &self.part, AtFlags::empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    use super::*;

    struct Place(PathBuf);

    impl Place {
        /// `in` is shared, `out` is not.
        fn new(name: &str) -> (Self, Arc<Share>) {
            let dir = std::env::temp_dir().join(format!("zdm-share-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("in/a/deep")).unwrap();
            std::fs::create_dir_all(dir.join("out")).unwrap();
            std::fs::write(dir.join("in/a/file"), "inside").unwrap();
            std::fs::write(dir.join("out/file"), "secret").unwrap();
            let share = Share::hold(&dir.join("in").canonicalize().unwrap()).unwrap();
            (Self(dir), Arc::new(share))
        }

        fn has(&self, path: &str) -> bool {
            self.0.join(path).symlink_metadata().is_ok()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn text(share: &Share, path: &str) -> Result<String, No> {
        let mut words = String::new();
        share.read(path)?.0.read_to_string(&mut words)?;
        Ok(words)
    }

    fn put(share: &Arc<Share>, path: &str, words: &str, replace: bool) -> Result<(), No> {
        let mut file = share.write(path)?;
        file.file.write_all(words.as_bytes())?;
        file.finish(replace)
    }

    /// What is told of a folder: its name, whether it may be shared, and whether it opens.
    fn told(path: &Path, own: &Path) -> Result<Vec<(String, bool, bool)>, No> {
        let all = look_around(path.to_str().unwrap(), own)?;
        Ok(all.into_iter().map(|s| (s.name, s.may_be_shared, s.opens)).collect())
    }

    #[test]
    fn z37_only_folders_to_share_are_told() {
        let (on, _share) = Place::new("look");
        let dir = on.0.canonicalize().unwrap();
        let (own, inside) = (dir.join("data/own"), dir.join("in"));
        std::fs::create_dir_all(own.join("secret")).unwrap();
        for name in ["in/.ssh/deep", "in/Films/New", "in/.zdm-bin", "in/lost+found", "data/other"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        std::fs::write(inside.join("letter.txt"), "secret").unwrap();
        symlink("/etc", inside.join("system")).unwrap();
        symlink("../out", inside.join("link")).unwrap();
        let yes = |name: &str| (name.to_string(), true, true);
        assert_eq!(told(&inside, &own), Ok(vec![yes("a"), yes("Films")]));
        assert_eq!(told(&inside.join("Films"), &own), Ok(vec![yes("New")]));
        // What holds its own things only leads on, and they are never told.
        let all = told(&dir, &own).unwrap();
        assert_eq!(all, [("data".into(), false, true), yes("in"), yes("out")]);
        assert_eq!(told(&dir.join("data"), &own), Ok(vec![yes("other")]));
        for hidden in [own.clone(), own.join("secret"), inside.join(".ssh"), inside.join(".ssh/deep")] {
            assert_eq!(told(&hidden, &own), Err(No::Forbidden), "{hidden:?}");
        }
        for link in ["link", "link/file", "system", "system/ssl"] {
            assert_eq!(told(&inside.join(link), &own), Err(No::Kind), "{link}");
        }
        let dir = dir.to_str().unwrap();
        for bad in ["", "in", "//etc", "/..", "/srv/../etc", "/srv/./x", "/srv//x", "/srv/", "/a\nb"] {
            assert_eq!(look_around(bad, &own), Err(No::Name), "{bad}");
        }
        for bad in ["in/../../etc", "in/..", "in/.zdm-bin"] {
            assert_eq!(look_around(&format!("{dir}/{bad}"), &own), Err(No::Name), "{bad}");
        }
        for system in ["/etc", "/etc/ssl", "/proc", "/root", "/usr/share", "/var/lib", "/var/log", "/dev"] {
            assert_eq!(look_around(system, &own), Err(No::Forbidden), "{system}");
        }
        // The top of this very computer, whatever is on it.
        for one in look_around("/", &own).unwrap() {
            let there = Path::new("/").join(&one.name);
            let system = one.name != "var" && SYSTEM.iter().any(|place| judged(&there).starts_with(place));
            assert!(!system && !one.name.starts_with('.'), "{}", one.name);
        }
    }

    #[test]
    fn z37_where_one_can_walk() {
        let own = Path::new("/srv/zdm/own");
        let only_on =
            ["/", "/home", "/home/sara", "/mnt", "/media", "/opt", "/var", "/srv", "/srv/zdm"].map(Path::new);
        for path in only_on {
            assert!(leads_on(path, own) && !may_be_shared(path, own), "{path:?}");
        }
        for path in ["/shares", "/srv/films", "/home/sara/Videos", "/mnt/disk", "/var/www"].map(Path::new) {
            assert!(leads_on(path, own) && may_be_shared(path, own), "{path:?}");
        }
        for path in
            ["/etc", "/var/lib", "/root", "/home/sara/.ssh", "/srv/zdm/own", "/srv/zdm/own/x", "/srv/.x"]
                .map(Path::new)
        {
            assert!(!leads_on(path, own) && !may_be_shared(path, own), "{path:?}");
        }
    }

    /// As in Docker, where ZDM Server isn't root. Root may open everything, so there this shows nothing.
    #[test]
    fn z37_a_closed_folder_says_so() {
        let (on, _share) = Place::new("closed");
        let (dir, own) = (on.0.canonicalize().unwrap(), on.0.join("out"));
        let closed = dir.join("in/closed");
        std::fs::create_dir(&closed).unwrap();
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&closed).is_ok() {
            return;
        }
        let all = told(&dir.join("in"), &own).unwrap();
        assert_eq!(all, [("a".into(), true, true), ("closed".into(), true, false)]);
        assert_eq!(told(&closed, &own), Err(No::NotAllowed));
    }

    #[test]
    fn z31_nothing_leads_out() {
        let (on, share) = Place::new("out");
        symlink("../out", on.0.join("in/link")).unwrap();
        symlink(on.0.join("out/file"), on.0.join("in/file-link")).unwrap();
        symlink("a", on.0.join("in/honest")).unwrap();
        for bad in [
            "../out/file",
            "a/../../out/file",
            "/../out/file",
            "a/./file",
            "a//file",
            ".zdm-bin",
            ".ZDM-Bin/x",
            ".zdm-part-1",
            "a\nb",
        ] {
            assert_eq!(share.read(bad).err(), Some(No::Name), "{bad}");
            assert_eq!(share.list(bad).err(), Some(No::Name), "{bad}");
            assert_eq!(share.write(bad).err(), Some(No::Name), "{bad}");
            assert_eq!(share.delete(bad).err(), Some(No::Name), "{bad}");
            assert_eq!(share.rename("a/file", bad).err(), Some(No::Name), "{bad}");
        }
        for link in ["link/file", "file-link", "honest/file", "link"] {
            assert_eq!(share.read(link).err(), Some(No::Kind), "{link}");
            assert!(share.make_folder(&format!("{link}/new")).is_err(), "{link}");
            assert!(share.write(&format!("{link}/new")).is_err(), "{link}");
        }
        assert_eq!(share.delete("link"), Err(No::Kind));
        assert_eq!(share.rename("link", "other"), Err(No::Kind));
        assert_eq!(share.rename("link/file", "mine").err(), Some(No::Kind));
        assert_eq!(put(&share, "file-link", "x", true), Err(No::Kind));
        let names: Vec<_> = share.list("").unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["a"], "links are not even shown");
        assert_eq!(std::fs::read_dir(on.0.join("out")).unwrap().count(), 1);
        assert_eq!(std::fs::read(on.0.join("out/file")).unwrap(), b"secret");
        // A pipe would hold up whoever opens it.
        let pipe = std::process::Command::new("mkfifo").arg(on.0.join("in/pipe")).status();
        if pipe.is_ok_and(|s| s.success()) {
            assert_eq!(share.read("pipe").err(), Some(No::Kind));
        }
    }

    /// Somebody changes a folder for a link to another one again and again, as fast as they can.
    #[test]
    fn z31_no_way_out_while_folders_are_swapped() {
        let (on, share) = Place::new("swap");
        symlink("../out", on.0.join("in/b")).unwrap();
        let (stop, inside) = (AtomicBool::new(false), on.0.join("in"));
        let (mut read, mut refused, mut written) = (0, 0, 0);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let folder = Share::hold(&inside).unwrap().root;
                // It also ends when the test has failed.
                let begun = Instant::now();
                while !stop.load(Ordering::Relaxed) && begun.elapsed() < Duration::from_secs(10) {
                    renameat_with(&folder, "a", &folder, "b", RenameFlags::EXCHANGE).unwrap();
                }
            });
            let begun = Instant::now();
            let mut round = 0u32;
            while begun.elapsed() < Duration::from_secs(2) {
                round += 1;
                match text(&share, "a/file") {
                    Ok(words) => {
                        assert_eq!(words, "inside", "read something outside");
                        read += 1;
                    }
                    Err(No::Kind) => refused += 1,
                    // It has its other name from below for a moment.
                    Err(No::NotFound) => {}
                    Err(e) => panic!("{e:?}"),
                }
                if let Ok(all) = share.list("a") {
                    assert!(all.iter().any(|e| e.name == "deep"), "listed something outside: {all:?}");
                }
                let name = format!("a/new{}", round % 50);
                written += u32::from(put(&share, &name, "new", true).is_ok());
                let _ = share.make_folder(&format!("a/folder{}", round % 50));
                let _ = share.rename("a/file", "a/file2").and_then(|()| share.rename("a/file2", "a/file"));
                // It may have been left under the other name by the swap.
                for place in ["a", "b"] {
                    let _ = share.rename(&format!("{place}/file2"), &format!("{place}/file"));
                }
                let _ = share.delete(&name);
            }
            stop.store(true, Ordering::Relaxed);
        });
        assert!(read > 100 && refused > 100 && written > 100, "{read} {refused} {written}");
        let out: Vec<_> =
            std::fs::read_dir(on.0.join("out")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(out, ["file"], "something was written outside");
        assert_eq!(std::fs::read(on.0.join("out/file")).unwrap(), b"secret");
    }

    #[test]
    fn z31_files_come_whole_and_never_vanish() {
        let (on, share) = Place::new("files");
        let mut half = share.write("a/film").unwrap();
        half.file.write_all(b"half").unwrap();
        assert!(!on.has("in/a/film"));
        assert_eq!(share.list("a").unwrap().len(), 2, "nobody sees it yet");
        drop(half);
        assert_eq!(std::fs::read_dir(on.0.join("in/a")).unwrap().count(), 2, "nothing half stays");

        put(&share, "a/film", "one", false).unwrap();
        assert_eq!(std::fs::metadata(on.0.join("in/a/film")).unwrap().permissions().mode() & 0o777, 0o644);
        assert_eq!(put(&share, "a/film", "two", false), Err(No::Exists));
        assert_eq!(text(&share, "a/film").unwrap(), "one");
        put(&share, "a/film", "two", true).unwrap();
        assert_eq!(text(&share, "a/film").unwrap(), "two");
        assert_eq!(put(&share, "a/deep", "x", true), Err(No::Kind), "never in the place of a folder");
        assert_eq!(share.rename("a/film", "a/file"), Err(No::Exists));
        assert_eq!(share.rename("a", "a/deep/a"), Err(No::Name), "not into itself");

        // The one from before is in the bin and can come back, but not over the new one.
        let [old] = share.deleted().unwrap().try_into().unwrap();
        assert_eq!(old.path, "a/film");
        assert_eq!(share.restore(&old.id), Err(No::Exists));
        share.rename("a/film", "a/film 2").unwrap();
        assert_eq!(share.restore(&old.id).as_deref(), Ok("a/film"));
        assert_eq!(text(&share, "a/film").unwrap(), "one");
        assert!(share.deleted().unwrap().is_empty());

        // Where the bin can't be used, the file from before stays where it is.
        std::fs::set_permissions(on.0.join("in/.zdm-bin"), std::fs::Permissions::from_mode(0o500)).unwrap();
        if std::fs::write(on.0.join("in/.zdm-bin/x"), "").is_err() {
            assert_eq!(put(&share, "a/film", "three", true), Err(No::NotAllowed));
            assert_eq!(text(&share, "a/film").unwrap(), "one");
            assert_eq!(share.delete("a/film"), Err(No::NotAllowed));
            assert_eq!(std::fs::read_dir(on.0.join("in/a")).unwrap().count(), 4);
        }
        std::fs::set_permissions(on.0.join("in/.zdm-bin"), std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn z31_the_bin_is_emptied_after_a_while() {
        let (on, share) = Place::new("bin");
        symlink("../../out", on.0.join("in/a/link")).unwrap();
        share.delete("a").unwrap();
        assert!(!on.has("in/a") && share.list("").unwrap().is_empty());
        share.empty_bin().unwrap();
        assert_eq!(share.deleted().unwrap().len(), 1, "not before its time");
        assert_eq!(share.restore("../a"), Err(No::NotFound));
        share.empty_before(now() + 10).unwrap();
        assert_eq!(std::fs::read_dir(on.0.join("in/.zdm-bin")).unwrap().count(), 0);
        assert!(on.has("out/file"), "deleted through a link");
    }

    #[test]
    fn z31_only_the_very_folder_that_was_judged() {
        let (on, _) = Place::new("judged");
        let real = on.0.canonicalize().unwrap();
        symlink("out", on.0.join("link")).unwrap();
        std::fs::create_dir(on.0.join("out/b")).unwrap();
        assert_eq!(Share::hold(&real.join("link")).err(), Some(No::Kind));
        assert_eq!(Share::hold(&real.join("link/b")).err(), Some(No::Kind), "a link on the way");
        assert!(Share::hold(&real.join("out/b")).is_ok());
    }

    #[test]
    fn z31_what_may_be_shared() {
        let own = Path::new("/srv/zdm");
        for good in
            ["/srv/films", "/DATA/Media", "/mnt/disk/films", "/home/me/Public", "/var/www/site", "/data"]
        {
            assert!(may_be_shared(Path::new(good), own), "{good}");
        }
        for bad in [
            "/",
            "/home",
            "/home/me",
            "/home/me/.ssh",
            "/home/me/x/.config/y",
            "/etc",
            "/etc/cron.d",
            "/root/x",
            "/usr/bin",
            "/var",
            "/var/lib/docker",
            "/mnt",
            "/proc/1",
            "/srv",
            "/srv/zdm",
            "/srv/zdm/keys",
        ] {
            assert!(!may_be_shared(Path::new(bad), own), "{bad}");
        }
        let link = std::env::temp_dir().join(format!("zdm-share-etc-{}", std::process::id()));
        symlink("/etc", &link).unwrap();
        assert_eq!(
            Share::open(&link, &std::env::temp_dir()).err(),
            Some(No::Forbidden),
            "a link is what it leads to"
        );
        assert_eq!(
            Share::open(&link, &link.join("not there")).err(),
            Some(No::NotFound),
            "without its own folder"
        );
        std::fs::remove_file(link).unwrap();
    }
}
