//! How people get to their folders: SFTP, for ZDM and for programs like FileZilla. Nothing else is answered: no shell, no
//! commands, no ways to other computers.
use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, HashAlg, PrivateKey, PublicKey};
use russh::server::{Auth, ChannelOpenHandle, Msg, Session};
use russh::{Channel, ChannelId, Disconnect, MethodKind, MethodSet};
use russh_sftp::protocol::{
    Attrs, Data, File as Shown, FileAttributes, Handle, Name, OpenFlags, Packet, SftpHandle, SftpString,
    Status, StatusCode, Version,
};
use russh_sftp::server::StatusReply;
use serde::Deserialize;
use tokio::io::{
    AsyncBufReadExt as _, AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, BufReader,
};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use zdm_core::leads_home;

use crate::downloads::Downloads;
use crate::house::{Guest, Here, House, Reading, Writing};
use crate::share::{Entry, No, is_on_its_way};

/// Computers at the same time.
const MOST: usize = 256;
/// Files one of them may have open.
const OPEN: usize = 64;
/// To say who one is.
const PATIENCE: Duration = Duration::from_secs(30);
/// Names in one answer.
const NAMES: usize = 100;
/// Bytes in one answer. Programs ask again for the rest.
const PIECE: u32 = 256 * 1024;
/// What an invitation begins with. Whoever uses one signs in with it as their name, and with the key of their computer.
const INVITATION: &str = "zdm1-";

/// The key of this server, made the first time.
pub fn key(own: &Path) -> io::Result<PrivateKey> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;
    let file = own.join("host_key");
    match std::fs::read_to_string(&file) {
        Ok(words) => return PrivateKey::from_openssh(words).map_err(io::Error::other),
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        Err(_) => {}
    }
    let mut chance = russh::keys::key::safe_rng();
    let key = PrivateKey::random(&mut chance, Algorithm::Ed25519).map_err(io::Error::other)?;
    let words = key.to_openssh(LineEnding::LF).map_err(io::Error::other)?;
    // Never over one that is there: people have compared it.
    let mut open = std::fs::File::options().write(true).create_new(true).mode(0o600).open(&file)?;
    open.write_all(words.as_bytes())?;
    open.sync_all()?;
    Ok(key)
}

/// What a person compares.
pub fn fingerprint(key: &PrivateKey) -> String {
    key.public_key().fingerprint(HashAlg::Sha256).to_string()
}

/// Lets people in until it is dropped. With `passwords` also those who have no key.
/// `downloads` lets the owner send links here.
pub async fn serve(
    house: Arc<House>,
    downloads: Arc<Downloads>,
    door: TcpListener,
    key: PrivateKey,
    passwords: bool,
) -> io::Result<()> {
    let mut methods = vec![MethodKind::PublicKey];
    if passwords {
        methods.push(MethodKind::Password);
    }
    let mut config = russh::server::Config::default();
    config.server_id = russh::SshId::Standard("SSH-2.0-ZDM".into());
    config.methods = MethodSet::from(methods.as_slice());
    config.keys = vec![key];
    config.max_channels = 8;
    config.max_auth_attempts = 6;
    config.inactivity_timeout = Some(Duration::from_secs(15 * 60));
    config.keepalive_interval = Some(Duration::from_secs(60));
    config.nodelay = true;
    let (config, room) = (Arc::new(config), Arc::new(Semaphore::new(MOST)));
    loop {
        let (stream, from) = match door.accept().await {
            Ok(one) => one,
            Err(_) => {
                // Too many open files, or somebody was gone before we looked.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        // Whoever comes when it is full is turned away, and doesn't wait in a line without end.
        let Ok(place) = room.clone().try_acquire_owned() else { continue };
        let inside = Arc::new(AtomicBool::new(false));
        let one = Door {
            house: house.clone(),
            downloads: downloads.clone(),
            from,
            passwords,
            inside: inside.clone(),
            guest: None,
            here: None,
            channels: HashMap::new(),
        };
        let config = config.clone();
        tokio::spawn(async move {
            let _place = place;
            let Ok(running) =
                tokio::time::timeout(PATIENCE, russh::server::run_stream(config, stream, one)).await
            else {
                return;
            };
            let Ok(running) = running else { return };
            let handle = running.handle();
            let late = tokio::spawn(async move {
                tokio::time::sleep(PATIENCE).await;
                if !inside.load(Ordering::Relaxed) {
                    let _ = handle.disconnect(Disconnect::ByApplication, String::new(), String::new()).await;
                }
            });
            let _ = running.await;
            late.abort();
        });
    }
}

/// One computer that knocks.
struct Door {
    house: Arc<House>,
    downloads: Arc<Downloads>,
    from: SocketAddr,
    passwords: bool,
    /// It has said who it is.
    inside: Arc<AtomicBool>,
    guest: Option<Guest>,
    here: Option<Here>,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

/// What may take the processor or a disk does it where nobody else waits.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, russh::Error> {
    tokio::task::spawn_blocking(work).await.map_err(|_| russh::Error::Disconnect)
}

impl Door {
    fn welcome(&mut self, guest: Option<Guest>) -> Auth {
        let Some(guest) = guest else { return Auth::reject() };
        self.inside.store(true, Ordering::Relaxed);
        self.here = Some(guest.arrive());
        self.guest = Some(guest);
        Auth::Accept
    }
}

impl russh::server::Handler for Door {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, russh::Error> {
        if !self.passwords {
            return Ok(Auth::reject());
        }
        let (house, user, password, from) =
            (self.house.clone(), user.to_string(), password.to_string(), self.from.ip());
        let guest = aside(move || house.sign_in(&user, &password, from).ok()).await?;
        Ok(self.welcome(guest))
    }

    /// Called only once the other side has proven that it has the key.
    async fn auth_publickey(
        &mut self,
        user: &str,
        key: russh::server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, russh::Error> {
        // Without the words behind it, which anybody can write.
        let Ok(key) = PublicKey::from(key.public_key.key_data().clone()).to_openssh() else {
            return Ok(Auth::reject());
        };
        let (house, user, from) = (self.house.clone(), user.to_string(), self.from.ip());
        let guest = aside(move || {
            if user.starts_with(INVITATION) {
                // The name of the computer comes after it, for the owner to know it again.
                let (code, device) = user.split_once('+').unwrap_or((&user, "Computer"));
                return house.accept(code, device, &key, from).ok();
            }
            house.sign_in_with_key(&user, &key, from)
        });
        let guest = guest.await?;
        Ok(self.welcome(guest))
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), russh::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn channel_close(&mut self, id: ChannelId, _: &mut Session) -> Result<(), russh::Error> {
        self.channels.remove(&id);
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), russh::Error> {
        let channel = if matches!(name, "sftp" | ZDM) { self.channels.remove(&id) } else { None };
        match (channel, &self.guest) {
            (Some(channel), Some(guest)) if name == ZDM => {
                session.channel_success(id)?;
                tokio::spawn(listen(channel.into_stream(), guest.clone(), self.downloads.clone()));
                Ok(())
            }
            (Some(channel), Some(guest)) => {
                session.channel_success(id)?;
                russh_sftp::server::run(channel.into_stream(), Files::new(guest.clone())).await;
                Ok(())
            }
            _ => session.channel_failure(id),
        }
    }

    async fn shell_request(&mut self, id: ChannelId, session: &mut Session) -> Result<(), russh::Error> {
        session.channel_failure(id)
    }

    async fn exec_request(
        &mut self,
        id: ChannelId,
        _: &[u8],
        session: &mut Session,
    ) -> Result<(), russh::Error> {
        session.channel_failure(id)
    }
}

/// What ZDM can ask for beside files: one line of JSON, and one as the answer.
const ZDM: &str = "zdm";
const LONGEST_ASK: u64 = 64 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Ask {
    /// Links, one on each line, into a folder as the person sees it.
    Download { links: String, to: String, tonight: bool },
}

/// Tests have only their own computer.
fn at_home(link: &str) -> bool {
    leads_home(link) && !(cfg!(test) && link.contains("//127.0.0.1:"))
}

async fn listen(stream: impl AsyncRead + AsyncWrite + Unpin, guest: Guest, downloads: Arc<Downloads>) {
    let (from, mut to) = tokio::io::split(stream);
    let mut line = String::new();
    let mut from = BufReader::new(from.take(LONGEST_ASK));
    let Ok(Ok(_)) = tokio::time::timeout(PATIENCE, from.read_line(&mut line)).await else { return };
    let done = match serde_json::from_str(&line) {
        Ok(Ask::Download { links, to, tonight }) => match guest.target(&to) {
            // From outside nobody reaches into the network here, not even with the key of the owner.
            Ok(_) if links.lines().any(|l| !l.trim().is_empty() && at_home(l)) => {
                Err("Links into the network of the server can only be added on its own page.".into())
            }
            Ok((folder, inside)) => downloads.add(&links, folder, &inside, tonight).await,
            Err(No::NotAllowed) => Err("Only the owner of this server can let it download something.".into()),
            Err(_) => Err("Open one of the shared folders first.".into()),
        },
        Err(_) => Err("This server is older than your ZDM, or newer.".into()),
    };
    let answer = serde_json::json!({ "error": done.err() }).to_string() + "\n";
    let _ = to.write_all(answer.as_bytes()).await;
    let _ = to.shutdown().await;
}

enum Open {
    Folder(Vec<Entry>),
    Read(Arc<Reading>, Entry),
    Write(Arc<Writing>),
}

/// The files of one person, through one channel.
struct Files {
    guest: Guest,
    open: HashMap<Vec<u8>, Open>,
    count: u64,
}

impl From<No> for StatusReply {
    fn from(no: No) -> Self {
        let (code, words) = match no {
            No::NotFound => (StatusCode::NoSuchFile, "It isn't there."),
            // Links are not shown, so there is nothing.
            No::Kind => (StatusCode::NoSuchFile, "It isn't a file or folder ZDM Server shows."),
            No::NotAllowed => (StatusCode::PermissionDenied, "You are not allowed to do this."),
            No::Exists => (StatusCode::Failure, "Something with this name exists already."),
            No::Name => (StatusCode::Failure, "This name can't be used."),
            No::Full => (StatusCode::Failure, "The disk is full."),
            No::OtherDisk => (StatusCode::Failure, "It can't be moved there."),
            No::Forbidden | No::Unsafe | No::Other(_) => (StatusCode::Failure, "The server couldn't do it."),
        };
        code.with_message(words)
    }
}

/// The way as Linux would follow it, without looking at any file. It never leaves the top.
fn plain(path: &SftpString) -> Result<String, StatusReply> {
    let path = path.to_str().map_err(|_| No::Name)?;
    let mut steps: Vec<&str> = Vec::new();
    for step in path.split('/') {
        match step {
            "" | "." => {}
            ".." => drop(steps.pop()),
            step => steps.push(step),
        }
    }
    Ok(format!("/{}", steps.join("/")))
}

fn attributes(entry: &Entry) -> FileAttributes {
    // Nothing is said about what isn't known.
    let time = u32::try_from(entry.changed).ok().filter(|t| *t > 0);
    FileAttributes {
        size: Some(entry.size),
        permissions: Some(if entry.is_folder { 0o040_755 } else { 0o100_644 }),
        mtime: time,
        atime: time,
        ..FileAttributes::empty()
    }
}

/// `posix-rename@openssh.com` names two files, each after its length.
fn two(data: &[u8]) -> Option<(SftpString, SftpString)> {
    let one = |data: &[u8]| -> Option<(Vec<u8>, usize)> {
        let length = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
        let end = 4usize.checked_add(length)?;
        Some((data.get(4..end)?.to_vec(), end))
    };
    let string = |bytes: Vec<u8>| {
        let mut words = SftpString::default();
        words.push_str(bytes);
        words
    };
    let (from, end) = one(data)?;
    let (to, _) = one(&data[end..])?;
    Some((string(from), string(to)))
}

fn time_in(attrs: &FileAttributes) -> Option<SystemTime> {
    attrs.mtime.map(|at| UNIX_EPOCH + Duration::from_secs(at.into()))
}

const POSIX_RENAME: &str = "posix-rename@openssh.com";

impl Files {
    fn new(guest: Guest) -> Self {
        Self { guest, open: HashMap::new(), count: 0 }
    }

    /// Does something with the files of this person, where nobody else waits for the disk.
    async fn with<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Guest) -> Result<T, No> + Send + 'static,
    ) -> Result<T, StatusReply> {
        let guest = self.guest.clone();
        match tokio::task::spawn_blocking(move || work(&guest)).await {
            Ok(done) => Ok(done?),
            Err(_) => Err(StatusCode::Failure.into()),
        }
    }

    fn keep(&mut self, id: u32, open: Open) -> Handle {
        self.count += 1;
        let name = self.count.to_string().into_bytes();
        let handle = SftpHandle::from(&name);
        self.open.insert(name, open);
        Handle { id, handle }
    }

    fn has_room(&self) -> Result<(), StatusReply> {
        if self.open.len() < OPEN {
            Ok(())
        } else {
            Err(StatusCode::Failure.with_message("Too many open files."))
        }
    }
}

fn good(id: u32) -> Status {
    Status { id, status_code: StatusCode::Ok, error_message: "Ok".into(), language_tag: "en".into() }
}

impl russh_sftp::server::Handler for Files {
    type Error = StatusReply;

    fn unimplemented(&self) -> StatusReply {
        StatusCode::OpUnsupported.into()
    }

    async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, StatusReply> {
        let mut version = Version::new();
        version.extensions.insert(POSIX_RENAME.into(), "1".into());
        Ok(version)
    }

    async fn open(
        &mut self,
        id: u32,
        path: SftpString,
        flags: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, StatusReply> {
        self.has_room()?;
        let path = plain(&path)?;
        let has = |flag| flags.contains(flag);
        if !has(OpenFlags::WRITE) {
            let (file, about) = self.with(move |g| g.read(&path)).await?;
            return Ok(self.keep(id, Open::Read(Arc::new(file), about)));
        }
        if is_on_its_way(&path) {
            let new = has(OpenFlags::CREATE);
            let file = self.with(move |g| g.part(&path, new)).await?;
            return Ok(self.keep(id, Open::Write(Arc::new(file))));
        }
        // Only whole files: nobody may see half of one, and what was there before stays in the bin.
        if has(OpenFlags::READ) || has(OpenFlags::APPEND) || !has(OpenFlags::CREATE) {
            return Err(StatusCode::OpUnsupported.with_message("Send the whole file again."));
        }
        let exclude = has(OpenFlags::EXCLUDE);
        let file = self
            .with(move |g| {
                let there = g.about(&path);
                if exclude && there.is_ok() {
                    return Err(No::Exists);
                }
                g.write(&path, there.is_ok())
            })
            .await?;
        Ok(self.keep(id, Open::Write(Arc::new(file))))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, StatusReply> {
        match self.open.remove(handle.as_bytes()).ok_or(StatusCode::Failure)? {
            Open::Write(file) => {
                let file = Arc::into_inner(file).ok_or(StatusCode::Failure)?;
                self.with(move |_| file.finish()).await?;
            }
            Open::Folder(_) | Open::Read(..) => {}
        }
        Ok(good(id))
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, at: u64, len: u32) -> Result<Data, StatusReply> {
        let Some(Open::Read(file, _)) = self.open.get(handle.as_bytes()) else {
            return Err(StatusCode::Failure.into());
        };
        let file = file.clone();
        let data = self.with(move |_| file.read_at(len.min(PIECE) as usize, at)).await?;
        if data.is_empty() && len > 0 { Err(StatusCode::Eof.into()) } else { Ok(Data { id, data }) }
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        at: u64,
        data: Vec<u8>,
    ) -> Result<Status, StatusReply> {
        let Some(Open::Write(file)) = self.open.get(handle.as_bytes()) else {
            return Err(StatusCode::Failure.into());
        };
        let file = file.clone();
        self.with(move |_| file.write_at(&data, at)).await?;
        Ok(good(id))
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, StatusReply> {
        let path = plain(&path)?;
        let about = self.with(move |g| g.about(&path)).await?;
        Ok(Attrs { id, attrs: attributes(&about) })
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, StatusReply> {
        self.stat(id, path).await
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, StatusReply> {
        let attrs = match self.open.get(handle.as_bytes()) {
            Some(Open::Read(_, about)) => attributes(about),
            Some(Open::Write(file)) => {
                let size = file.size()?;
                attributes(&Entry { name: String::new(), is_folder: false, size, changed: 0 })
            }
            _ => return Err(StatusCode::Failure.into()),
        };
        Ok(Attrs { id, attrs })
    }

    /// Only the time counts. Who may read what is decided by the owner, not by whoever sends a file.
    async fn setstat(
        &mut self,
        id: u32,
        path: SftpString,
        attrs: FileAttributes,
    ) -> Result<Status, StatusReply> {
        let path = plain(&path)?;
        if let Some(at) = time_in(&attrs) {
            self.with(move |g| g.set_changed(&path, at)).await?;
        } else {
            // It is said to be good, but not for something that isn't there.
            self.with(move |g| g.about(&path)).await?;
        }
        Ok(good(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        handle: SftpHandle,
        attrs: FileAttributes,
    ) -> Result<Status, StatusReply> {
        let Some(Open::Write(file)) = self.open.get(handle.as_bytes()) else {
            return Err(StatusCode::Failure.into());
        };
        if let Some(at) = time_in(&attrs) {
            file.set_changed(at)?;
        }
        Ok(good(id))
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, StatusReply> {
        self.has_room()?;
        let path = plain(&path)?;
        let mut all = self.with(move |g| g.list(&path)).await?;
        // Taken from the end.
        all.reverse();
        Ok(self.keep(id, Open::Folder(all)))
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, StatusReply> {
        let Some(Open::Folder(left)) = self.open.get_mut(handle.as_bytes()) else {
            return Err(StatusCode::Failure.into());
        };
        if left.is_empty() {
            return Err(StatusCode::Eof.into());
        }
        let next = left.split_off(left.len().saturating_sub(NAMES));
        let files = next.iter().rev().map(|e| Shown::new(e.name.clone(), attributes(e))).collect();
        Ok(Name { id, files })
    }

    async fn remove(&mut self, id: u32, path: SftpString) -> Result<Status, StatusReply> {
        let path = plain(&path)?;
        self.with(move |g| if g.about(&path)?.is_folder { Err(No::Kind) } else { g.delete(&path) }).await?;
        Ok(good(id))
    }

    /// Like everywhere only an empty one.
    async fn rmdir(&mut self, id: u32, path: SftpString) -> Result<Status, StatusReply> {
        let path = plain(&path)?;
        self.with(move |g| if g.list(&path)?.is_empty() { g.delete(&path) } else { Err(No::Exists) }).await?;
        Ok(good(id))
    }

    async fn mkdir(&mut self, id: u32, path: SftpString, _: FileAttributes) -> Result<Status, StatusReply> {
        let path = plain(&path)?;
        self.with(move |g| g.make_folder(&path)).await?;
        Ok(good(id))
    }

    async fn realpath(&mut self, id: u32, path: SftpString) -> Result<Name, StatusReply> {
        Ok(Name { id, files: vec![Shown::dummy(plain(&path)?)] })
    }

    async fn rename(&mut self, id: u32, from: SftpString, to: SftpString) -> Result<Status, StatusReply> {
        let (from, to) = (plain(&from)?, plain(&to)?);
        self.with(move |g| g.rename(&from, &to, false)).await?;
        Ok(good(id))
    }

    async fn extended(&mut self, id: u32, request: String, data: Vec<u8>) -> Result<Packet, StatusReply> {
        if request != POSIX_RENAME {
            return Err(StatusCode::OpUnsupported.into());
        }
        let (from, to) = two(&data).ok_or(StatusCode::BadMessage)?;
        let (from, to) = (plain(&from)?, plain(&to)?);
        self.with(move |g| g.rename(&from, &to, true)).await?;
        Ok(Packet::Status(good(id)))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;

    use zdm_protocol::door::Hidden;
    use zdm_servers::sync::Stamp;
    use zdm_servers::{Address, Problem, Shelf, SignIn, Way, shelf};

    use super::*;
    use crate::people::Right;

    struct Place {
        dir: PathBuf,
        house: Arc<House>,
        downloads: Arc<Downloads>,
        to: Address,
        key: String,
        sara: u32,
        photos: u32,
        _runs: tokio::task::JoinHandle<io::Result<()>>,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Sara reads Media and writes in Photos. There is also Secret, which she wasn't given.
    async fn place(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("zdm-door-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["media/films", "photos", "secret"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::fs::write(dir.join("media/films/one"), different(3_000_000)).unwrap();
        std::fs::write(dir.join("secret/file"), "secret").unwrap();
        std::os::unix::fs::symlink(dir.join("secret"), dir.join("photos/way-out")).unwrap();
        let house = House::open(&dir.join("own")).unwrap();
        house.change(|b| b.add_person("amer", "Amer")).unwrap();
        let sara = house.change(|b| b.add_person("sara", "Sara")).unwrap();
        house.change(|b| b.set_password(sara, Some("correct horse"))).unwrap();
        house.change(|b| b.let_passwords(true)).unwrap();
        let share = |name: &str, folder: &str| house.share(name, &dir.join(folder)).unwrap();
        let (media, photos) = (share("Media", "media"), share("Photos", "photos"));
        share("Secret", "secret");
        house.change(|b| b.allow(sara, media, Some(Right::Read))).unwrap();
        house.change(|b| b.allow(sara, photos, Some(Right::Write))).unwrap();
        let own = key(&dir.join("own")).unwrap();
        assert_eq!(key(&dir.join("own")).unwrap(), own, "the same after a restart");
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = door.local_addr().unwrap().port();
        let public = own.public_key().to_openssh().unwrap();
        let downloads = Downloads::open(house.clone()).unwrap();
        let runs = tokio::spawn(serve(house.clone(), downloads.clone(), door, own, true));
        let to = Address { host: "127.0.0.1".into(), port, user: "sara".into(), ..Address::default() };
        Place { dir, house, downloads, to, key: public, sara, photos, _runs: runs }
    }

    fn different(len: usize) -> Vec<u8> {
        (0..len as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
    }

    fn password(words: &str) -> SignIn {
        SignIn::Password(Hidden(words.into()))
    }

    async fn sign_in(on: &Place, with: SignIn) -> Result<Shelf, Problem> {
        let open = shelf::connect(&on.to, Some(&on.key), &with).await?;
        let shelf = Shelf::default();
        shelf.put(on.to.clone(), Some(on.key.clone()), with, open);
        Ok(shelf)
    }

    async fn names(shelf: &Shelf, on: &Place, folder: &str) -> Vec<String> {
        let (_, all) = shelf.clone().look(on.to.clone(), Some(folder.into())).await.unwrap();
        all.into_iter().map(|e| e.name).collect()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z37_zdm_and_its_server() {
        let on = place("zdm").await;
        assert_eq!(sign_in(&on, password("wrong")).await.err(), Some(Problem::Refused));
        let shelf = sign_in(&on, password("correct horse")).await.unwrap();
        let to = || on.to.clone();
        assert_eq!(names(&shelf, &on, "/").await, ["Media", "Photos"]);
        let (_, top) = shelf.clone().look(to(), Some("/".into())).await.unwrap();
        assert!(top.iter().all(|e| e.changed.is_some_and(|at| at > 1_700_000_000)), "{top:?}");
        assert!(names(&shelf, &on, "/Photos").await.is_empty(), "a link is not even shown");
        assert_eq!(
            on.house.here().iter().map(|h| (h.person, h.password)).collect::<Vec<_>>(),
            [(on.sara, true)]
        );
        for path in ["/Secret", "/Photos/way-out", "/Photos/../Secret", "/../../etc"] {
            assert!(shelf.clone().look(to(), Some(path.into())).await.is_err(), "{path}");
        }
        // Sending, whole, and with its time.
        let (file, up) = (on.dir.canonicalize().unwrap().join("send.bin"), Arc::<Way>::default());
        let big = different(5_000_000);
        std::fs::write(&file, &big).unwrap();
        let long_ago = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(long_ago).unwrap();
        shelf.clone().upload(to(), &file, "/Photos/new ü.bin", false, &up).await.unwrap();
        let there = on.dir.join("photos/new ü.bin");
        assert!(std::fs::read(&there).unwrap() == big, "it differs");
        assert_eq!(std::fs::metadata(&there).unwrap().modified().unwrap(), long_ago);
        assert_eq!(names(&shelf, &on, "/Photos").await, ["new ü.bin"], "nothing half is left");
        let again = shelf.clone().upload(to(), &file, "/Photos/new ü.bin", false, &up).await;
        assert_eq!(again, Err(Problem::Exists));
        std::fs::write(&file, "small").unwrap();
        shelf.clone().upload(to(), &file, "/Photos/new ü.bin", true, &up).await.unwrap();
        assert_eq!(std::fs::read(&there).unwrap(), b"small");
        // Only to read.
        let refused = shelf.clone().upload(to(), &file, "/Media/films/two", false, &up).await;
        assert_eq!(refused, Err(Problem::NotAllowed));
        assert!(shelf.clone().delete(to(), "/Media/films/one".into()).await.is_err());
        assert!(on.dir.join("media/films/one").exists());
        // Folders, names, deleting: what goes is in the bin.
        shelf.clone().make_new_folder(to(), "/Photos/2026".into()).await.unwrap();
        shelf.clone().rename(to(), "/Photos/new ü.bin".into(), "/Photos/2026/a".into()).await.unwrap();
        shelf.clone().delete(to(), "/Photos/2026".into()).await.unwrap();
        assert!(names(&shelf, &on, "/Photos").await.is_empty());
        assert!(std::fs::read_dir(on.dir.join("photos/.zdm-bin")).unwrap().count() >= 6);
        // Coming back, as a sync does it.
        let wanted = zdm_servers::sync::Wanted {
            path: "/Media/films/one".into(),
            root: on.dir.join("down"),
            inside: "one".into(),
            from: Stamp { size: 3_000_000, changed: None },
            to: None,
        };
        shelf.clone().fetch(to(), wanted, Arc::default()).await.unwrap();
        assert!(std::fs::read(on.dir.join("down/one")).unwrap() == different(3_000_000));

        // May add, but take nothing away: ZDM can still send.
        on.house.change(|b| b.limit(on.sara, true, None)).unwrap();
        shelf.clone().upload(to(), &file, "/Photos/b", false, &up).await.unwrap();
        assert_eq!(shelf.clone().upload(to(), &file, "/Photos/b", true, &up).await, Err(Problem::NotAllowed));
        assert!(shelf.clone().delete(to(), "/Photos/b".into()).await.is_err());
        assert_eq!(names(&shelf, &on, "/Photos").await, ["b"], "and nothing half is left");
        // Out at once.
        on.house.change(|b| b.allow(on.sara, on.photos, None)).unwrap();
        assert_eq!(names(&shelf, &on, "/").await, ["Media"]);
        on.house.change(|b| b.remove_person(on.sara)).unwrap();
        assert!(shelf.look(to(), Some("/".into())).await.is_err());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z37_a_break_in_the_middle_is_gone_on_with() {
        let mut on = place("break").await;
        on.to.port = breaks_once(on.to.port, 20_000_000).await;
        let shelf = sign_in(&on, password("correct horse")).await.unwrap();
        let file = on.dir.canonicalize().unwrap().join("send.bin");
        let big = different(60_000_000);
        std::fs::write(&file, &big).unwrap();
        shelf.clone().upload(on.to.clone(), &file, "/Photos/big", false, &Arc::default()).await.unwrap();
        assert!(std::fs::read(on.dir.join("photos/big")).unwrap() == big, "it differs");
        assert_eq!(names(&shelf, &on, "/Photos").await, ["big"]);
    }

    /// A way to the server that breaks once, after so many bytes.
    async fn breaks_once(port: u16, after: usize) -> u16 {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, copy};
        use tokio::net::TcpStream;
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mine = door.local_addr().unwrap().port();
        tokio::spawn(async move {
            let mut first = true;
            while let Ok((here, _)) = door.accept().await {
                let there = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let ((mut from, mut back), (mut answers, mut to)) = (here.into_split(), there.into_split());
                let breaks = std::mem::replace(&mut first, false);
                tokio::spawn(async move {
                    let up = async {
                        let (mut piece, mut sent) = (vec![0; 65_536], 0);
                        while let Ok(n @ 1..) = from.read(&mut piece).await {
                            sent += n;
                            if breaks && sent > after || to.write_all(&piece[..n]).await.is_err() {
                                break;
                            }
                        }
                    };
                    tokio::select! { () = up => {}, _ = copy(&mut answers, &mut back) => {} }
                });
            }
        });
        mine
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z36_zdm_takes_an_invitation() {
        use zdm_servers::invite;
        let on = place("invite").await;
        let finger = fingerprint(&key(&on.dir.join("own")).unwrap());
        let finger = finger.trim_start_matches("SHA256:");
        let words = |code: &str, finger: &str| {
            invite::read(&format!("{code}@127.0.0.1:{}#{finger}?sara", on.to.port)).unwrap()
        };
        let code = on.house.change(|b| b.invite(on.sara)).unwrap();
        let file = on.dir.join("keys/one");
        // Somebody else at this address gets nothing, and nothing is left here.
        let other = invite::accept(words(&code, &"A".repeat(43)), &file, "PC").await;
        assert!(matches!(other, Err(Problem::Other(_))) && !file.exists(), "{other:?}");
        let known = invite::accept(words(&code, finger), &file, "Sara’s PC").await.unwrap();
        assert_eq!(on.house.book().person(on.sara).unwrap().devices[0].name, "Sara’s PC");
        let second = on.dir.join("keys/two");
        let again = invite::accept(words(&code, finger), &second, "PC").await;
        assert!(again == Err(Problem::Refused) && !second.exists(), "{again:?}");
        // From then on with the key, under the name of the person.
        let with = SignIn::Key { file: file.display().to_string(), words: None };
        let open = shelf::connect(&on.to, Some(&known), &with).await.unwrap();
        let shelf = Shelf::default();
        shelf.put(on.to.clone(), Some(known), with, open);
        assert_eq!(names(&shelf, &on, "/").await, ["Media", "Photos"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z39_only_the_owner_sends_links() {
        let mut on = place("send").await;
        let send = async |on: &Place, shelf: &Shelf, link: &str, to: &str| {
            shelf.clone().send_links(on.to.clone(), link.into(), to.into(), true).await
        };
        let sara = sign_in(&on, password("correct horse")).await.unwrap();
        let no = send(&on, &sara, "http://x.example/a", "/Photos").await;
        assert!(matches!(&no, Err(Problem::Other(why)) if why.contains("Only the owner")), "{no:?}");
        on.house.change(|b| b.set_password(1, Some("correct horse"))).unwrap();
        on.to.user = "amer".into();
        let amer = sign_in(&on, password("correct horse")).await.unwrap();
        for (link, to) in [
            ("http://x.example/a", "/"),
            ("http://x.example/a", "/Gone"),
            ("http://x.example/a", "/Media/gone"),
            ("nonsense", "/Media"),
            ("http://x.example/a", "/Media/../Secret"),
        ] {
            assert!(matches!(send(&on, &amer, link, to).await, Err(Problem::Other(_))), "{link} {to}");
        }
        for home in ["http://192.168.1.1/x", "https://a.example/x\nhttp://nas.local/x"] {
            let no = send(&on, &amer, home, "/Media").await;
            assert!(matches!(&no, Err(Problem::Other(why)) if why.contains("its own page")), "{no:?}");
        }
        assert!(on.downloads.list().is_empty());
        // Nobody is there, and that is said at once.
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        send(&on, &amer, &format!("http://{free}/film.mkv"), "/Media/films").await.unwrap();
        let list = on.downloads.list();
        assert_eq!((list[0].name.as_str(), list[0].goes.as_str()), ("film.mkv", "Media / films"));
    }

    /// The programs of OpenSSH, as anybody has them.
    #[tokio::test(flavor = "multi_thread")]
    async fn z37_openssh_with_an_invitation() {
        let on = place("openssh").await;
        let has = |program: &str| Command::new(program).arg("-V").output().is_ok();
        if !has("ssh") || !Path::new("/usr/bin/sftp").exists() {
            eprintln!("no OpenSSH here: not tested");
            return;
        }
        let mine = on.dir.join("mine");
        let made =
            Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&mine).status();
        assert!(made.unwrap().success());
        let known = on.dir.join("known");
        std::fs::write(&known, format!("[127.0.0.1]:{} {}\n", on.to.port, on.key)).unwrap();
        let run = |program: &str, user: &str, rest: &[&str]| {
            let mut command = Command::new(program);
            let port = if program == "ssh" { "-p" } else { "-P" };
            command.args([port, &on.to.port.to_string(), "-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes"]);
            command.args(["-F", "none", "-o", "ConnectTimeout=10", "-o"]);
            command.arg(format!("UserKnownHostsFile={}", known.display())).arg("-i").arg(&mine);
            let to = format!("{user}@127.0.0.1");
            if program == "sftp" {
                command.arg("-b").arg(rest[0]).arg(to);
            } else {
                command.args(&rest[1..]).arg(to).args(if rest[0].is_empty() { None } else { Some(rest[0]) });
            }
            command.stdin(std::process::Stdio::null()).output().unwrap()
        };
        let orders = on.dir.join("orders");
        std::fs::write(&orders, "ls\n").unwrap();
        let orders_path = orders.display().to_string();
        assert!(!run("sftp", "sara", &[&orders_path]).status.success(), "nobody knows this key yet");
        let code = on.house.change(|b| b.invite(on.sara)).unwrap();
        let first = run("sftp", &code, &[&orders_path]);
        let shown = String::from_utf8_lossy(&first.stdout).into_owned();
        assert!(first.status.success() && shown.contains("Media") && shown.contains("Photos"), "{first:?}");
        assert!(!shown.contains("Secret"));
        assert!(!run("sftp", "amer", &[&orders_path]).status.success(), "the key is Sara's");

        let d = on.dir.display();
        std::fs::write(on.dir.join("small"), "hello").unwrap();
        std::fs::write(
            &orders,
            format!(
                "put {d}/small /Photos/hello.txt\nput {d}/small /Photos/hello.txt\nmkdir /Photos/new\n\
                 rename /Photos/hello.txt /Photos/new/hello.txt\nget /Media/films/one {d}/one\nls -l /Photos/new\n"
            ),
        )
        .unwrap();
        let all = run("sftp", "sara", &[&orders_path]);
        assert!(all.status.success(), "{all:?}");
        assert_eq!(std::fs::read(on.dir.join("photos/new/hello.txt")).unwrap(), b"hello");
        assert!(std::fs::read(on.dir.join("one")).unwrap() == different(3_000_000));
        for order in [
            "rm /Media/films/one",
            "put /etc/hostname /Media/x",
            "ln -s /etc /Photos/etc",
            "rmdir /Photos/new",
        ] {
            std::fs::write(&orders, format!("{order}\n")).unwrap();
            assert!(!run("sftp", "sara", &[&orders_path]).status.success(), "{order}");
        }
        // Nothing but files: no command, no shell, no way to other computers.
        assert!(!run("ssh", "sara", &["id"]).status.success());
        assert!(!run("ssh", "sara", &["", "-T"]).status.success());
        let through = run("ssh", "sara", &["", "-W", "127.0.0.1:22"]);
        assert!(!through.status.success() && through.stdout.is_empty(), "{through:?}");
    }
}
