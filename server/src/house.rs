//! Everybody goes through here. What somebody may do is asked again for every single thing they do, of the list as it is
//! at that moment: whoever is removed is out at once, also in the middle of a file.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use serde::Serialize;

use crate::people::{Book, Person, Right, Wrong, fits, now};
use crate::share::{Entry, Incoming, No, Seen, Share, is_on_its_way, look_around};

/// Wrong words from one address, before it has to wait.
const TRIES: u32 = 5;
const WAIT: u64 = 60 * 60;
/// Addresses that are remembered.
const MOST: usize = 10_000;
/// The log begins a new file then. The oldest goes.
const LOG: u64 = 16 << 20;
const LOGS: u32 = 10;
/// Linux knows no longer ways either.
const LONGEST_WAY: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// Nobody is told whether the name or the password was wrong.
    Wrong,
    /// Too many tries from this address.
    Wait,
}

/// What somebody did.
#[derive(Serialize)]
struct Line<'a> {
    at: u64,
    who: &'a str,
    what: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    path: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<IpAddr>,
}

/// Wrong tries from one address.
#[derive(Default)]
struct Tries {
    /// As whom. Who signs in as themselves only clears their own, or they could go on guessing for others.
    by: Vec<(String, u32)>,
    until: u64,
}

impl Tries {
    fn is_full(&self) -> bool {
        self.by.iter().map(|b| b.1).sum::<u32>() >= TRIES
    }
}

pub struct House {
    own: PathBuf,
    book: RwLock<Arc<Book>>,
    shares: RwLock<HashMap<u32, Arc<Share>>>,
    tries: Mutex<HashMap<IpAddr, Tries>>,
    log: Mutex<()>,
    /// Who began the files that ZDM is sending. After a restart nobody knows, and then more rights are needed.
    parts: Mutex<HashMap<String, u32>>,
    /// Held while one of them is written to, and alone while it gets its name: nothing is written after that.
    naming: RwLock<()>,
    /// Who is connected right now.
    here: Mutex<Vec<Connected>>,
}

/// Somebody who is connected.
#[derive(Clone, Debug, Serialize)]
pub struct Connected {
    #[serde(skip)]
    number: u64,
    pub person: u32,
    pub from: IpAddr,
    /// Seconds since 1970.
    pub since: u64,
    pub password: bool,
}

/// They are here until this is dropped.
pub struct Here {
    house: Arc<House>,
    number: u64,
}

impl Drop for Here {
    fn drop(&mut self) {
        hold(&self.house.here).retain(|c| c.number != self.number);
    }
}

fn hold<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whoever has one address of IPv6 may have all of its network, up to a /48.
fn network(from: IpAddr) -> IpAddr {
    match from.to_canonical() {
        IpAddr::V6(six) => {
            let s = six.segments();
            IpAddr::from([s[0], s[1], s[2], 0, 0, 0, 0, 0])
        }
        four => four,
    }
}

impl House {
    /// `own` is the folder for its own things. Nothing in there is ever shared.
    pub fn open(own: &Path) -> std::io::Result<Arc<Self>> {
        use std::os::unix::fs::DirBuilderExt as _;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(own)?;
        let own = own.canonicalize()?;
        let book = Arc::new(Book::load(&own.join("people.json"))?);
        let house = Self {
            own,
            book: RwLock::default(),
            shares: RwLock::default(),
            tries: Mutex::default(),
            log: Mutex::default(),
            parts: Mutex::default(),
            naming: RwLock::default(),
            here: Mutex::default(),
        };
        house.take(book);
        Ok(Arc::new(house))
    }

    pub fn book(&self) -> Arc<Book> {
        self.book.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn take(&self, book: Arc<Book>) {
        let mut shares = self.shares.write().unwrap_or_else(PoisonError::into_inner);
        shares.retain(|id, _| book.folders.iter().any(|f| f.id == *id));
        for folder in &book.folders {
            // One whose disk isn't there now is tried again when somebody asks for it.
            if !shares.contains_key(&folder.id)
                && let Ok(share) = Share::open(&folder.path, &self.own)
            {
                shares.insert(folder.id, Arc::new(share));
            }
        }
        *self.book.write().unwrap_or_else(PoisonError::into_inner) = book;
    }

    /// Changes who may do what. It counts once it is written down, and not if that fails.
    pub fn change<T>(&self, how: impl FnOnce(&mut Book) -> Result<T, Wrong>) -> Result<T, Wrong> {
        // One after the other, or the later one would undo the first.
        let _one = hold(&self.log);
        let mut book = Book::clone(&self.book());
        let done = how(&mut book)?;
        book.save(&self.own.join("people.json")).map_err(|_| Wrong::NotSaved)?;
        self.take(Arc::new(book));
        Ok(done)
    }

    pub fn own(&self) -> &Path {
        &self.own
    }

    fn share_of(&self, folder: u32) -> Result<(Arc<Share>, PathBuf), No> {
        let book = self.book();
        let folder = book.folders.iter().find(|f| f.id == folder).ok_or(No::NotFound)?;
        Ok((self.the_share(folder.id, &folder.path)?, folder.path.clone()))
    }

    /// A hidden place in a shared folder for one download: its name, and where the engine finds it. Nobody but the owner of
    /// the disk can put anything in the way there: such names are refused to everybody who comes from outside.
    pub fn place_for(&self, folder: u32, inside: &str) -> Result<(String, PathBuf), No> {
        let (share, path) = self.share_of(folder)?;
        let (name, way) = share.new_place(inside)?;
        Ok((name, path.join(way)))
    }

    pub fn deliver(&self, folder: u32, place: &str, name: &str, inside: &str) -> Result<String, No> {
        let new = self.share_of(folder)?.0.deliver(place, name, inside)?;
        let book = self.book();
        let shared = book.folders.iter().find(|f| f.id == folder).map_or("", |f| &f.name);
        let way: Vec<_> = [shared, inside, &new].into_iter().filter(|p| !p.is_empty()).collect();
        self.note("this server", "downloaded", &way.join("/"), None);
        Ok(new)
    }

    /// Whether nothing is left there. What is in a folder that is no longer shared is no longer ours.
    pub fn leave_place(&self, folder: u32, place: &str) -> bool {
        self.share_of(folder).map_or(true, |(share, _)| share.leave_place(place))
    }

    /// All hidden places, with the folder each is in.
    pub fn places(&self) -> Vec<(u32, String)> {
        let of = |folder: u32| {
            let all = self.share_of(folder).and_then(|(share, _)| share.places()).unwrap_or_default();
            all.into_iter().map(move |place| (folder, place))
        };
        self.book().folders.iter().flat_map(|f| of(f.id)).collect()
    }

    pub fn here(&self) -> Vec<Connected> {
        hold(&self.here).clone()
    }

    /// Bytes that are left where this folder lies, and all there are. None if it can't be reached.
    pub fn room(&self, id: u32) -> Option<(u64, u64)> {
        let book = self.book();
        let folder = book.folders.iter().find(|f| f.id == id)?;
        self.the_share(id, &folder.path).ok()?.room().ok()
    }

    /// What is long enough in the bins.
    pub fn empty_bins(&self) {
        let all: Vec<_> =
            self.shares.read().unwrap_or_else(PoisonError::into_inner).values().cloned().collect();
        for share in all {
            if let Err(why) = share.empty_bin() {
                eprintln!("A bin can't be emptied: {why:?}");
            }
        }
    }

    /// The last lines of the log, the newest first.
    pub fn log(&self, most: usize) -> Vec<serde_json::Value> {
        use std::io::{Seek as _, SeekFrom};
        /// Enough for some thousand lines.
        const END: u64 = 1 << 20;
        let read = || -> std::io::Result<Vec<u8>> {
            let mut file = File::open(self.own.join("log.jsonl"))?;
            let from = file.metadata()?.len().saturating_sub(END);
            file.seek(SeekFrom::Start(from))?;
            let mut bytes = Vec::new();
            file.take(END).read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        let bytes = read().unwrap_or_default();
        // The first may be half a line.
        bytes.rsplit(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).take(most).collect()
    }

    /// Shares a folder, if it is one that may be shared.
    pub fn share(&self, name: &str, path: &Path) -> Result<u32, Refused> {
        Share::open(path, &self.own).map_err(Refused::Folder)?;
        let real = path.canonicalize().map_err(|_| Refused::Folder(No::NotFound))?;
        self.change(|book| book.add_folder(name, &real)).map_err(Refused::Wrong)
    }

    /// The folders in a folder of the server, for the owner who looks for one to share, and where that is. Without a path it
    /// begins where the recipe for Docker puts them, if there is something.
    pub fn look_around(&self, path: Option<&str>) -> Result<(String, Vec<Seen>), No> {
        const FIRST: &str = "/shares";
        let look = |path: &str| look_around(path, &self.own).map(|all| (path.to_string(), all));
        match path {
            Some(path) => look(path),
            None => look(FIRST).ok().filter(|(_, all)| !all.is_empty()).map_or_else(|| look("/"), Ok),
        }
    }

    fn the_share(&self, id: u32, path: &Path) -> Result<Arc<Share>, No> {
        let known = self.shares.read().unwrap_or_else(PoisonError::into_inner).get(&id).cloned();
        if let Some(share) = known {
            return Ok(share);
        }
        let share = Arc::new(Share::open(path, &self.own)?);
        let mut shares = self.shares.write().unwrap_or_else(PoisonError::into_inner);
        // The owner may have taken it away just now. The list changes only under this same lock.
        if !self.book().folders.iter().any(|f| f.id == id && f.path == path) {
            return Err(No::NotFound);
        }
        shares.insert(id, share.clone());
        Ok(share)
    }

    /// Writes down who did what. Whoever is outside can't reach this file.
    fn note(&self, who: &str, what: &str, path: &str, from: Option<IpAddr>) {
        use std::os::unix::fs::OpenOptionsExt as _;
        let _one = hold(&self.log);
        let file = self.own.join("log.jsonl");
        if std::fs::metadata(&file).is_ok_and(|a| a.len() > LOG) {
            let old = |n: u32| self.own.join(format!("log.{n}.jsonl"));
            for n in (1..LOGS).rev() {
                let _ = std::fs::rename(old(n), old(n + 1));
            }
            let _ = std::fs::rename(&file, old(1));
        }
        let Ok(mut line) = serde_json::to_vec(&Line { at: now(), who, what, path, from }) else { return };
        line.push(b'\n');
        let open = File::options().append(true).create(true).mode(0o600).open(&file);
        if let Err(why) = open.and_then(|mut f| f.write_all(&line)) {
            eprintln!("The log can't be written: {why}");
        }
    }

    /// Whether this address may try, and what happens if it was wrong. One try at a time: many at once would slip through
    /// before the first is counted, and each takes the processor.
    fn try_once<T>(&self, from: IpAddr, as_whom: &str, is: impl FnOnce() -> Option<T>) -> Result<T, Closed> {
        let address = network(from);
        let shown: String = as_whom.chars().filter(|c| !c.is_control()).take(40).collect();
        let mut tries = hold(&self.tries);
        let time = now();
        tries.retain(|_, t| t.until > time);
        if tries.get(&address).is_some_and(Tries::is_full) {
            return Err(Closed::Wait);
        }
        if let Some(found) = is() {
            if let Some(mine) = tries.get_mut(&address) {
                mine.by.retain(|(whom, _)| *whom != shown);
            }
            return Ok(found);
        }
        if tries.len() >= MOST && !tries.contains_key(&address) {
            // Only the oldest makes room: nobody clears the others by coming from many places.
            let oldest = tries.iter().min_by_key(|(_, t)| t.until).map(|(from, _)| *from);
            oldest.map(|from| tries.remove(&from));
        }
        let mine = tries.entry(address).or_default();
        mine.until = time + WAIT;
        match mine.by.iter_mut().find(|(whom, _)| *whom == shown) {
            Some((_, count)) => *count += 1,
            None => mine.by.push((shown.clone(), 1)),
        }
        let blocked = mine.is_full();
        drop(tries);
        self.note(
            &shown,
            if blocked { "wrong sign-in, has to wait" } else { "wrong sign-in" },
            "",
            Some(from),
        );
        Err(Closed::Wrong)
    }

    fn enter(self: &Arc<Self>, person: &Person, by: By, from: IpAddr) -> Guest {
        self.note(&person.login, "connected", "", Some(from));
        Guest { house: self.clone(), id: person.id, login: person.login.clone(), by, from }
    }

    pub fn sign_in(self: &Arc<Self>, login: &str, password: &str, from: IpAddr) -> Result<Guest, Closed> {
        let book = self.book();
        self.try_once(from, login, || {
            let person = book.by_login(login).filter(|p| book.passwords && !p.is_over(now()));
            let sealed = person.and_then(Book::sealed);
            let good = fits(password, sealed);
            person.zip(sealed).filter(|_| good).map(|(p, sealed)| (p.clone(), By::Password(sealed.into())))
        })
        .map(|(person, by)| self.enter(&person, by, from))
    }

    /// The connection has proven that it has this key.
    pub fn sign_in_with_key(self: &Arc<Self>, login: &str, key: &str, from: IpAddr) -> Option<Guest> {
        let book = self.book();
        let has =
            |p: &&Person| p.login == login && !p.is_over(now()) && p.devices.iter().any(|d| d.key == key);
        Some(self.enter(book.people.iter().find(has)?, By::Key(key.into()), from))
    }

    /// Sets up a computer with an invitation.
    pub fn accept(
        self: &Arc<Self>,
        code: &str,
        device: &str,
        key: &str,
        from: IpAddr,
    ) -> Result<Guest, Closed> {
        let id =
            self.try_once(from, "invitation", || self.change(|book| book.accept(code, device, key)).ok())?;
        let login = self.book().person(id).map(|p| p.login.clone()).ok_or(Closed::Wrong)?;
        self.sign_in_with_key(&login, key, from).ok_or(Closed::Wrong)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Folder(No),
    Wrong(Wrong),
}

/// How somebody came in. Another password, or a computer that was removed, ends it.
#[derive(Clone)]
enum By {
    Password(String),
    Key(String),
}

/// Somebody who is signed in. Ways begin with the name of a shared folder.
#[derive(Clone)]
pub struct Guest {
    house: Arc<House>,
    id: u32,
    login: String,
    by: By,
    from: IpAddr,
}

/// What is needed for something.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    Read,
    Add,
    /// Takes something away: deleting, replacing, another name.
    Change,
}

impl Guest {
    pub fn login(&self) -> &str {
        &self.login
    }

    /// Who they are now. None if they are nobody any more.
    fn me(&self) -> Option<(Arc<Book>, Person)> {
        let book = self.house.book();
        let me = book.person(self.id).filter(|p| !p.is_over(now()))?;
        let same = match &self.by {
            By::Password(sealed) => book.passwords && Book::sealed(me) == Some(sealed),
            By::Key(key) => me.devices.iter().any(|d| d.key == *key),
        };
        let me = me.clone();
        same.then_some((book, me))
    }

    /// Where the server should put what it downloads for them: the number of the shared folder, and the way in it. For now
    /// only its owner may let the server go and get something.
    pub fn target(&self, path: &str) -> Result<(u32, String), No> {
        let (book, me) = self.me().ok_or(No::NotAllowed)?;
        if !me.owner {
            return Err(No::NotAllowed);
        }
        let path = path.trim_matches('/');
        let (name, inside) = path.split_once('/').unwrap_or((path, ""));
        let folder = book.folders.iter().find(|f| f.name == name).ok_or(No::NotFound)?;
        Ok((folder.id, inside.into()))
    }

    /// Shows that they are connected.
    pub fn arrive(&self) -> Here {
        let mut here = hold(&self.house.here);
        let number = here.iter().map(|c| c.number).max().unwrap_or(0) + 1;
        let password = matches!(self.by, By::Password(_));
        here.push(Connected { number, person: self.id, from: self.from, since: now(), password });
        Here { house: self.house.clone(), number }
    }

    pub fn is_here(&self) -> bool {
        self.me().is_some()
    }

    /// The shared folder and the way in it. A folder somebody wasn't given is one that isn't there.
    fn may<'a>(&self, path: &'a str, need: Need) -> Result<(Arc<Share>, &'a str), No> {
        let (book, me) = self.me().ok_or(No::NotAllowed)?;
        if path.len() > LONGEST_WAY {
            // It would also fill the log.
            return Err(No::Name);
        }
        let path = path.trim_matches('/');
        let (name, inside) = path.split_once('/').unwrap_or((path, ""));
        let folder = book.folders.iter().find(|f| f.name == name).ok_or(No::NotFound)?;
        let right = me.right(folder.id).ok_or(No::NotFound)?;
        let may = match need {
            Need::Read => true,
            Need::Add => right == Right::Write,
            Need::Change => right == Right::Write && !me.keeps_all,
        };
        if !may {
            return Err(No::NotAllowed);
        }
        Ok((self.house.the_share(folder.id, &folder.path)?, inside))
    }

    fn note(&self, what: &str, path: &str) {
        self.house.note(&self.login, what, path.trim_matches('/'), Some(self.from));
    }

    pub fn list(&self, path: &str) -> Result<Vec<Entry>, No> {
        if path.trim_matches('/').is_empty() {
            let (book, me) = self.me().ok_or(No::NotAllowed)?;
            let mine = book.folders.iter().filter(|f| me.right(f.id).is_some());
            let mut all: Vec<_> = mine
                .map(|f| {
                    let now = self.house.the_share(f.id, &f.path).and_then(|share| share.about(""));
                    let changed = now.map_or(0, |about| about.changed);
                    Entry { name: f.name.clone(), is_folder: true, size: 0, changed }
                })
                .collect();
            all.sort_by_key(|e| e.name.to_lowercase());
            return Ok(all);
        }
        let (share, inside) = self.may(path, Need::Read)?;
        share.list(inside)
    }

    pub fn read(&self, path: &str) -> Result<(Reading, Entry), No> {
        let (share, inside) = self.may(path, Need::Read)?;
        let (file, about) = share.read(inside)?;
        self.note("reads", path);
        Ok((Reading { file, guest: self.clone(), path: path.into() }, about))
    }

    pub fn about(&self, path: &str) -> Result<Entry, No> {
        if path.trim_matches('/').is_empty() {
            self.me().ok_or(No::NotAllowed)?;
            return Ok(Entry { name: String::new(), is_folder: true, size: 0, changed: 0 });
        }
        let (share, inside) = self.may(path, Need::Read)?;
        share.about(inside)
    }

    /// Whether this is a half file they have begun themselves.
    fn is_mine(&self, path: &str) -> bool {
        is_on_its_way(path) && hold(&self.house.parts).get(path.trim_matches('/')) == Some(&self.id)
    }

    /// To give one's own half file a name adds something. Everything else takes something away.
    fn need_for(&self, path: &str) -> Need {
        if self.is_mine(path) { Need::Add } else { Need::Change }
    }

    /// The file ZDM is sending, new or from before a break. It gives it its name afterwards.
    pub fn part(&self, path: &str, new: bool) -> Result<Writing, No> {
        let need = if new { Need::Add } else { self.need_for(path) };
        let (share, inside) = self.may(path, need)?;
        let file = On::Part(share.part(inside, new)?, share.clone());
        if new {
            let mut parts = hold(&self.house.parts);
            if parts.len() >= MOST {
                parts.clear();
            }
            parts.insert(path.trim_matches('/').into(), self.id);
        }
        Ok(Writing { file, guest: self.clone(), path: path.into(), need })
    }

    pub fn set_changed(&self, path: &str, at: std::time::SystemTime) -> Result<(), No> {
        let (share, inside) = self.may(path, self.need_for(path))?;
        share.set_changed(inside, at)?;
        self.note("changed the time of", path);
        Ok(())
    }

    /// Begins a file. With `replace` one that is there goes to the bin once the new one is whole.
    pub fn write(&self, path: &str, replace: bool) -> Result<Writing, No> {
        if is_on_its_way(path) {
            return Err(No::Name);
        }
        let need = if replace { Need::Change } else { Need::Add };
        let (share, inside) = self.may(path, need)?;
        let file = On::Whole(share.write(inside)?);
        Ok(Writing { file, guest: self.clone(), path: path.into(), need })
    }

    pub fn make_folder(&self, path: &str) -> Result<(), No> {
        if is_on_its_way(path) {
            return Err(No::Name);
        }
        let (share, inside) = self.may(path, Need::Add)?;
        share.make_folder(inside)?;
        self.note("made the folder", path);
        Ok(())
    }

    /// With `replace` it takes the place of a file, which goes to the bin.
    pub fn rename(&self, from: &str, to: &str, replace: bool) -> Result<(), No> {
        // Nothing that is whole gets the name of half a file, which goes without the bin.
        if is_on_its_way(to) {
            return Err(No::Name);
        }
        let _alone = self.house.naming.write().unwrap_or_else(PoisonError::into_inner);
        let need = self.need_for(from);
        let (share, old) = self.may(from, need)?;
        let (other, new) = self.may(to, need)?;
        if !Arc::ptr_eq(&share, &other) {
            return Err(No::OtherDisk);
        }
        let there = replace && share.about(new).is_ok();
        if there {
            self.may(to, Need::Change)?;
            share.replace(old, new)?;
        } else {
            share.rename(old, new)?;
        }
        hold(&self.house.parts).remove(from.trim_matches('/'));
        self.note(&format!("moved to {to}"), from);
        Ok(())
    }

    pub fn delete(&self, path: &str) -> Result<(), No> {
        if self.is_mine(path) {
            let (share, inside) = self.may(path, Need::Add)?;
            share.discard(inside)?;
            self.note("broke off", path);
            hold(&self.house.parts).remove(path.trim_matches('/'));
            return Ok(());
        }
        let (share, inside) = self.may(path, Need::Change)?;
        share.delete(inside)?;
        self.note("deleted", path);
        Ok(())
    }
}

fn out() -> std::io::Error {
    std::io::ErrorKind::PermissionDenied.into()
}

/// A file somebody reads, for as long as they may.
pub struct Reading {
    file: File,
    guest: Guest,
    path: String,
}

impl Read for Reading {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        self.guest.may(&self.path, Need::Read).map_err(|_| out())?;
        self.file.read(into)
    }
}

impl Reading {
    /// Less than asked for only at the end.
    pub fn read_at(&self, most: usize, at: u64) -> Result<Vec<u8>, No> {
        self.guest.may(&self.path, Need::Read)?;
        let (mut all, mut got) = (vec![0; most], 0);
        while got < most {
            match std::os::unix::fs::FileExt::read_at(&self.file, &mut all[got..], at + got as u64)? {
                0 => break,
                n => got += n,
            }
        }
        all.truncate(got);
        Ok(all)
    }
}

impl std::io::Seek for Reading {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.file.seek(to)
    }
}

enum On {
    /// Nobody sees it before it is whole.
    Whole(Incoming),
    /// ZDM gives it its name by itself.
    Part(File, Arc<Share>),
}

/// A file on its way from somebody. Without `finish` nothing of it stays, except what ZDM can go on with.
pub struct Writing {
    file: On,
    guest: Guest,
    path: String,
    need: Need,
}

impl Write for Writing {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let mut written = 0;
        let done = self.with(|mut file| file.write(bytes).map(|n| written = n));
        done.map_err(|_| out()).map(|()| written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file().flush()
    }
}

impl Writing {
    fn file(&self) -> &File {
        match &self.file {
            On::Whole(file) => &file.file,
            On::Part(file, _) => file,
        }
    }

    /// Does something with the file, if it is still on its way.
    fn with(&self, work: impl FnOnce(&File) -> std::io::Result<()>) -> Result<(), No> {
        let _still = self.guest.house.naming.read().unwrap_or_else(PoisonError::into_inner);
        let (_, inside) = self.guest.may(&self.path, self.need)?;
        if let On::Part(file, share) = &self.file
            && !share.is_still(inside, file)
        {
            return Err(No::NotAllowed);
        }
        Ok(work(self.file())?)
    }

    pub fn write_at(&self, bytes: &[u8], at: u64) -> Result<(), No> {
        self.with(|file| std::os::unix::fs::FileExt::write_all_at(file, bytes, at))
    }

    pub fn set_changed(&self, at: std::time::SystemTime) -> Result<(), No> {
        self.with(|file| file.set_modified(at))
    }

    pub fn size(&self) -> Result<u64, No> {
        Ok(self.file().metadata()?.len())
    }

    pub fn finish(self) -> Result<(), No> {
        self.guest.may(&self.path, self.need)?;
        match self.file {
            On::Whole(file) => file.finish(self.need == Need::Change)?,
            On::Part(file, _) => return Ok(file.sync_all()?),
        }
        self.guest.note("wrote", &self.path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 9));

    struct Place(PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Two folders. Sara reads the first and writes in the second; Omar has nothing.
    fn house(name: &str) -> (Place, Arc<House>, [u32; 3], [u32; 2]) {
        let dir = std::env::temp_dir().join(format!("zdm-house-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["media/films", "photos"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("media/films/one"), "a film").unwrap();
        let house = House::open(&dir.join("own")).unwrap();
        let people = ["amer", "sara", "omar"].map(|p| house.change(|b| b.add_person(p, p)).unwrap());
        for person in people {
            house.change(|b| b.set_password(person, Some("correct horse"))).unwrap();
        }
        house.change(|b| b.let_passwords(true)).unwrap();
        let folders =
            [("Media", "media"), ("Photos", "photos")].map(|(n, p)| house.share(n, &dir.join(p)).unwrap());
        house.change(|b| b.allow(people[1], folders[0], Some(Right::Read))).unwrap();
        house.change(|b| b.allow(people[1], folders[1], Some(Right::Write))).unwrap();
        (Place(dir), house, people, folders)
    }

    fn enter(house: &Arc<House>, login: &str) -> Guest {
        house.sign_in(login, "correct horse", HOME).unwrap_or_else(|e| panic!("{login} {e:?}"))
    }

    fn names(guest: &Guest, path: &str) -> Vec<String> {
        guest.list(path).unwrap().into_iter().map(|e| e.name).collect()
    }

    fn put(guest: &Guest, path: &str, replace: bool) -> Result<(), No> {
        let mut file = guest.write(path, replace)?;
        file.write_all(b"x")?;
        file.finish()
    }

    #[test]
    fn z32_each_sees_only_theirs() {
        let (_on, house, _, _) = house("sees");
        let (amer, sara, omar) = (enter(&house, "amer"), enter(&house, "sara"), enter(&house, "omar"));
        assert_eq!(names(&amer, "/"), ["Media", "Photos"]);
        assert_eq!(names(&sara, ""), ["Media", "Photos"]);
        assert!(names(&omar, "").is_empty());
        // What isn't given can't be told from what isn't there.
        for path in ["Media", "Media/films/one", "Nothing", "Nothing/x"] {
            assert_eq!(omar.list(path).err(), Some(No::NotFound), "{path}");
            assert_eq!(omar.read(path).err(), Some(No::NotFound), "{path}");
            assert_eq!(omar.delete(path).err(), Some(No::NotFound), "{path}");
            assert_eq!(put(&omar, path, false).err(), Some(No::NotFound), "{path}");
        }
        assert_eq!(names(&sara, "Media/films"), ["one"]);
        for wrong in [
            put(&sara, "Media/films/two", false),
            put(&sara, "Media/films/one", true),
            sara.make_folder("Media/x"),
            sara.delete("Media/films/one"),
            sara.rename("Media/films/one", "Media/films/two", false),
            sara.rename("Media/films/one", "Photos/one", false),
            sara.rename("Photos/none", "Media/none", false),
        ] {
            assert_eq!(wrong, Err(No::NotAllowed), "only to read");
        }
        put(&sara, "Photos/new", false).unwrap();
        sara.make_folder("Photos/2026").unwrap();
        sara.rename("Photos/new", "Photos/2026/new", false).unwrap();
        assert_eq!(amer.rename("Photos/2026/new", "Media/new", false), Err(No::OtherDisk));
        for bad in ["Photos/../Media/films/one", "Photos/..", "../own/people.json"] {
            assert!(amer.read(bad).is_err(), "{bad}");
        }
        // The shared folder itself is not theirs to delete.
        assert_eq!(sara.delete("Photos"), Err(No::Name));
    }

    #[test]
    fn z32_taken_back_in_the_same_moment() {
        let (on, house, [_, sara_id, _], [media, photos]) = house("back");
        let sara = enter(&house, "sara");
        let (mut reading, _) = sara.read("Media/films/one").unwrap();
        let mut writing = sara.write("Photos/half", false).unwrap();
        let mut two = [0; 2];
        assert_eq!(reading.read(&mut two).unwrap(), 2);
        writing.write_all(b"half").unwrap();
        // One folder is taken, and the other becomes one to read.
        house.change(|b| b.allow(sara_id, media, None)).unwrap();
        house.change(|b| b.allow(sara_id, photos, Some(Right::Read))).unwrap();
        assert!(reading.read(&mut two).is_err() && writing.write(b"more").is_err());
        assert_eq!(writing.finish(), Err(No::NotAllowed));
        assert_eq!(std::fs::read_dir(on.0.join("photos")).unwrap().count(), 0);
        assert_eq!(names(&sara, ""), ["Photos"]);
        // May add, but nothing that is there goes away.
        house.change(|b| b.allow(sara_id, photos, Some(Right::Write))).unwrap();
        house.change(|b| b.limit(sara_id, true, None)).unwrap();
        put(&sara, "Photos/a", false).unwrap();
        assert_eq!(put(&sara, "Photos/a", false), Err(No::Exists));
        assert_eq!(put(&sara, "Photos/a", true), Err(No::NotAllowed));
        assert_eq!(sara.delete("Photos/a"), Err(No::NotAllowed));
        assert_eq!(sara.rename("Photos/a", "Photos/b", false), Err(No::NotAllowed));
        // Another password ends what came in with the old one, and so does the end of their time.
        house.change(|b| b.set_password(sara_id, Some("another horse"))).unwrap();
        assert!(!sara.is_here() && sara.list("").is_err());
        let sara = house.sign_in("sara", "another horse", HOME).unwrap();
        house.change(|b| b.limit(sara_id, false, Some(now()))).unwrap();
        assert!(!sara.is_here());
        assert_eq!(house.sign_in("sara", "another horse", HOME).err(), Some(Closed::Wrong));
        house.change(|b| b.limit(sara_id, false, None)).unwrap();
        assert!(sara.is_here());
        house.change(|b| b.remove_person(sara_id)).unwrap();
        assert!(!sara.is_here() && sara.read("Photos/a").is_err());
    }

    #[test]
    fn z37_half_files_are_no_way_around_the_rules() {
        let (on, house, [_, sara_id, omar_id], [_, photos]) = house("parts");
        for person in [sara_id, omar_id] {
            house.change(|b| b.allow(person, photos, Some(Right::Write))).unwrap();
            house.change(|b| b.limit(person, true, None)).unwrap();
        }
        let (amer, sara, omar) = (enter(&house, "amer"), enter(&house, "sara"), enter(&house, "omar"));
        let part = "Photos/.a.1.zdmpart";
        let held = sara.part(part, true).unwrap();
        held.write_at(b"whole", 0).unwrap();
        // Half a file belongs to whoever began it.
        assert_eq!(omar.part(part, false).err(), Some(No::NotAllowed));
        assert_eq!(omar.rename(part, "Photos/a", false), Err(No::NotAllowed));
        assert_eq!(omar.delete(part), Err(No::NotAllowed));
        drop(sara.part(part, false).unwrap());
        sara.rename(part, "Photos/a", false).unwrap();
        // It has its name now, and nobody writes to it any more.
        assert_eq!(held.write_at(b"other", 0), Err(No::NotAllowed));
        assert_eq!(held.set_changed(std::time::UNIX_EPOCH), Err(No::NotAllowed));
        assert_eq!(sara.set_changed("Photos/a", std::time::UNIX_EPOCH), Err(No::NotAllowed));
        assert_eq!(std::fs::read(on.0.join("photos/a")).unwrap(), b"whole");
        // Nothing whole becomes half a file, to be deleted without the bin.
        assert_eq!(amer.rename("Photos/a", part, false), Err(No::Name));
        assert_eq!(put(&amer, part, false), Err(No::Name));
        assert_eq!(amer.make_folder(part), Err(No::Name));
        std::fs::write(on.0.join("photos/.b.zdmpart"), "of somebody").unwrap();
        assert_eq!(sara.delete("Photos/.b.zdmpart"), Err(No::NotAllowed));
        amer.delete("Photos/.b.zdmpart").unwrap();
        assert_eq!(std::fs::read_dir(on.0.join("photos/.zdm-bin")).unwrap().count(), 2, "it is in the bin");
    }

    #[test]
    fn z32_guessing_takes_too_long() {
        let (_on, house, [_, sara, _], _) = house("guess");
        for i in 0..TRIES {
            assert_eq!(
                house.sign_in(["sara", "nobody"][i as usize % 2], "wrong", HOME).err(),
                Some(Closed::Wrong)
            );
        }
        assert_eq!(house.sign_in("sara", "correct horse", HOME).err(), Some(Closed::Wait));
        assert_eq!(house.accept("zdm1-x", "PC", "key", HOME).err(), Some(Closed::Wait), "nor with codes");
        // Others are not kept out by that.
        assert!(house.sign_in("sara", "correct horse", "192.168.1.10".parse().unwrap()).is_ok());
        assert_eq!(network("::ffff:192.168.1.9".parse().unwrap()), HOME);
        let six = |a: &str| network(a.parse().unwrap());
        assert_eq!(six("2001:db8:1:2:3::1"), six("2001:db8:1:3:4::9"));
        assert_ne!(six("2001:db8:1::1"), six("2001:db8:2::1"));
        // Who has a password of their own can't use it to go on guessing for others.
        let inside = "192.168.1.12".parse().unwrap();
        for _ in 0..TRIES {
            assert_eq!(house.sign_in("amer", "wrong", inside).err(), Some(Closed::Wrong));
            let own = house.sign_in("omar", "correct horse", inside);
            assert!(own.is_ok() || own.err() == Some(Closed::Wait));
        }
        assert_eq!(house.sign_in("amer", "correct horse", inside).err(), Some(Closed::Wait));
        // Many other places don't make it forget who has to wait.
        let many = |n: u32| IpAddr::from([10, (n >> 16) as u8, (n >> 8) as u8, n as u8]);
        {
            let mut tries = hold(&house.tries);
            for n in 0..MOST as u32 {
                tries.insert(many(n), Tries { by: vec![("x".into(), 1)], until: now() + WAIT - 9 });
            }
        }
        assert_eq!(house.sign_in("amer", "wrong", "172.16.0.1".parse().unwrap()).err(), Some(Closed::Wrong));
        assert!(hold(&house.tries).len() <= MOST + 2);
        assert_eq!(house.sign_in("amer", "correct horse", inside).err(), Some(Closed::Wait));
        // An invitation brings a computer in, and only until it is removed.
        let code = house.change(|b| b.invite(sara)).unwrap();
        let there = "192.168.1.11".parse().unwrap();
        let guest = house.accept(&code, "Sara-PC", "key", there).unwrap();
        assert_eq!(guest.login(), "sara");
        assert!(
            house.sign_in_with_key("sara", "key", there).is_some()
                && house.sign_in_with_key("sara", "other", there).is_none()
        );
        assert!(house.sign_in_with_key("amer", "key", there).is_none(), "not as somebody else");
        house.change(|b| b.remove_device(sara, "key")).unwrap();
        assert!(!guest.is_here() && house.sign_in_with_key("sara", "key", there).is_none());
    }

    #[test]
    fn z32_everything_is_written_down_and_kept() {
        let (on, house, _, _) = house("log");
        let sara = enter(&house, "sara");
        put(&sara, "Photos/a", false).unwrap();
        sara.delete("Photos/a").unwrap();
        drop(sara.read("Media/films/one").unwrap());
        let _ = house.sign_in("x\n{\"at\":1}", "wrong", HOME);
        let log = std::fs::read_to_string(on.0.join("own/log.jsonl")).unwrap();
        let what: Vec<String> = log
            .lines()
            .map(|l| {
                let line: serde_json::Value = serde_json::from_str(l).unwrap();
                format!("{} {}", line["who"].as_str().unwrap(), line["what"].as_str().unwrap())
            })
            .collect();
        let is = ["sara connected", "sara wrote", "sara deleted", "sara reads", "x{\"at\":1} wrong sign-in"];
        assert_eq!(what, is);
        assert!(!log.contains("correct horse"));
        // Nobody pushes out what they did with endless ways.
        assert_eq!(sara.read(&format!("{}Photos/a", "/".repeat(5000))).err(), Some(No::Name));
        std::fs::write(on.0.join("own/log.jsonl"), vec![b'x'; LOG as usize + 1]).unwrap();
        sara.make_folder("//Photos/b/").unwrap();
        assert_eq!(std::fs::metadata(on.0.join("own/log.1.jsonl")).unwrap().len(), LOG + 1);
        assert!(std::fs::read_to_string(on.0.join("own/log.jsonl")).unwrap().contains("\"Photos/b\""));
        // The same after a restart; its own folder is never shared.
        let own = on.0.join("own");
        assert_eq!(house.share("Own", &own), Err(Refused::Folder(No::Forbidden)));
        assert_eq!(house.share("All", &on.0), Err(Refused::Folder(No::Forbidden)));
        drop(sara);
        drop(house);
        let again = House::open(&own).unwrap();
        assert_eq!(names(&enter(&again, "sara"), ""), ["Media", "Photos"]);
        std::fs::write(own.join("people.json"), "{").unwrap();
        assert!(House::open(&own).is_err(), "a broken list opens nothing");
    }
}
