//! The private door of the running ZDM: a socket, or a named pipe on Windows. Only this person can open it, and
//! nothing listens on the network. A second start knocks here instead of opening a second ZDM.
//!
//! One line of JSON in, one line out, as in `protocol/`. The first question is always for the secret: it lies in a file
//! only this person can read, so a program of somebody else on the computer can't pretend to be ZDM.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::time::Duration;

use iced::futures::SinkExt as _;
use iced::futures::channel::mpsc::Sender;
use iced::{Subscription, stream};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;
use zdm_protocol::door::{Answer, Ask};

use crate::app::Message;
use crate::words;

/// What the running ZDM writes down for those who want to ask it.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Note {
    /// The name of the pipe. New at every start, so that nobody can take it beforehand.
    name: String,
    secret: String,
}

impl Note {
    fn new() -> Self {
        use std::hash::{BuildHasher, RandomState};
        // Each state is made from the random numbers of the system.
        let random = || (0..4).map(|i| format!("{:016x}", RandomState::new().hash_one(i))).collect();
        Self { name: random(), secret: random() }
    }

    fn file() -> Option<PathBuf> {
        Some(crate::prefs::folder()?.join("door.json"))
    }

    fn read() -> Option<Self> {
        serde_json::from_slice(&std::fs::read(Self::file()?).ok()?).ok()
    }

    fn write(&self) -> Option<()> {
        let file = Self::file()?;
        let _ = std::fs::remove_file(&file);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(file).ok()?.write_all(&serde_json::to_vec(self).ok()?).ok()
    }
}

/// A page can have thousands of links.
const LONGEST: u64 = 8 << 20;
const PATIENCE: Duration = Duration::from_secs(3);

#[cfg(unix)]
mod place {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use tokio::net::UnixListener;

    /// In the folder the system keeps for this person, else in one of our own that nobody else can enter.
    fn path() -> Option<PathBuf> {
        let folder = dirs::runtime_dir().or_else(|| {
            let folder = crate::prefs::folder()?.join("door");
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
            Some(folder)
        })?;
        let private = std::fs::metadata(&folder).is_ok_and(|m| m.is_dir() && m.mode() & 0o077 == 0);
        private.then(|| folder.join("zdm.sock"))
    }

    pub fn knock(_: &super::Note) -> Option<UnixStream> {
        UnixStream::connect(path()?).ok()
    }

    pub struct Door(UnixListener);

    impl Door {
        /// Only for the ZDM that holds the list: what is there belongs to one that is gone.
        pub fn open(_: &super::Note) -> Option<Self> {
            let path = path()?;
            let _ = std::fs::remove_file(&path);
            UnixListener::bind(path).ok().map(Self)
        }

        pub async fn guest(&mut self) -> Option<tokio::net::UnixStream> {
            self.0.accept().await.ok().map(|(stream, _)| stream)
        }
    }
}

#[cfg(windows)]
mod place {
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    fn name(note: &super::Note) -> String {
        format!(r"\\.\pipe\zdm-{}", note.name)
    }

    pub fn knock(note: &super::Note) -> Option<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt as _;
        // SECURITY_IDENTIFICATION: whoever answers can't act in this person's name.
        const IDENTIFICATION: u32 = 0x0001_0000;
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).security_qos_flags(IDENTIFICATION).open(name(note)).ok()
    }

    pub struct Door(NamedPipeServer, String);

    impl Door {
        pub fn open(note: &super::Note) -> Option<Self> {
            let name = name(note);
            // Fails if somebody else already has a pipe of this name.
            let first = ServerOptions::new().first_pipe_instance(true).create(&name).ok()?;
            Some(Self(first, name))
        }

        pub async fn guest(&mut self) -> Option<NamedPipeServer> {
            self.0.connect().await.ok()?;
            let next = ServerOptions::new().create(&self.1).ok()?;
            Some(std::mem::replace(&mut self.0, next))
        }
    }
}

/// Asks the running ZDM to show itself. False when none answers.
pub fn show_the_open_one() -> bool {
    matches!(tell_the_open_one(Ask::Open { download: None }, PATIENCE), Some(Answer::Ok))
}

fn alive() -> Option<PathBuf> {
    Some(crate::prefs::folder()?.join("alive"))
}

/// Says that this program runs, until the system has ended it. The lock of the list is free a little earlier, while
/// Windows still holds the file of the program.
pub fn live() {
    static ALIVE: OnceLock<Option<std::fs::File>> = OnceLock::new();
    ALIVE.get_or_init(|| {
        let file = std::fs::File::create(alive()?).ok()?;
        file.try_lock_shared().ok()?;
        Some(file)
    });
}

/// Asks the running ZDM to end, and waits until it has. True when none runs any more.
pub fn end_the_open_one() -> bool {
    tell_the_open_one(Ask::Quit, PATIENCE);
    let ended = || {
        let file = alive().and_then(|file| std::fs::File::open(file).ok());
        file.is_none_or(|file| !matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
    };
    let gone = (0..100).any(|_| {
        ended() || {
            std::thread::sleep(Duration::from_millis(100));
            false
        }
    });
    // Its files are closed first, the program itself a moment later.
    std::thread::sleep(Duration::from_millis(500));
    gone
}

/// The answer of the running ZDM, or nothing when there is none.
pub fn tell_the_open_one(what: Ask, patience: Duration) -> Option<Answer> {
    let (tx, rx) = mpsc::channel();
    // In a thread, because a stuck ZDM must not hold this one.
    std::thread::spawn(move || {
        let answer = Note::read()
            .and_then(|note| place::knock(&note).and_then(|door| tell(door, &note.secret, &what)));
        let _ = tx.send(answer);
    });
    rx.recv_timeout(patience).ok().flatten()
}

/// Asks for nothing before the other side has proved to be ZDM.
fn tell(door: impl Read + Write, secret: &str, what: &Ask) -> Option<Answer> {
    let mut door = BufReader::new(door);
    match ask(&mut door, &Ask::Prove)? {
        Answer::Secret { secret: said } if said == secret => ask(&mut door, what),
        _ => None,
    }
}

fn ask(door: &mut BufReader<impl Read + Write>, what: &Ask) -> Option<Answer> {
    let mut line = serde_json::to_vec(what).ok()?;
    line.push(b'\n');
    door.get_mut().write_all(&line).ok()?;
    let mut answer = String::new();
    door.take(LONGEST).read_line(&mut answer).ok()?;
    serde_json::from_str(&answer).ok()
}

/// Whether a ZDM is there to be asked.
pub fn is_open() -> bool {
    Note::read().is_some_and(|note| place::knock(&note).is_some())
}

/// Nobody finds this ZDM any more.
pub fn shut() {
    let _ = Note::file().map(std::fs::remove_file);
}

pub fn guests() -> Subscription<Message> {
    Subscription::run(|| {
        stream::channel(16, async |window: Sender<Message>| {
            let note = Note::new();
            let Some(mut door) = place::Door::open(&note) else { return };
            if note.write().is_none() {
                return;
            }
            loop {
                match door.guest().await {
                    Some(guest) => drop(tokio::spawn(serve(guest, window.clone(), note.secret.clone()))),
                    None => tokio::time::sleep(PATIENCE).await,
                }
            }
        })
    })
}

/// Where the answer to one question goes. It can be given once.
#[derive(Clone)]
pub struct Reply(Arc<Mutex<Option<oneshot::Sender<Answer>>>>);

impl std::fmt::Debug for Reply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reply")
    }
}

impl Reply {
    pub fn say(&self, answer: Answer) {
        if let Some(reply) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = reply.send(answer);
        }
    }

    #[cfg(test)]
    pub fn new() -> (Self, oneshot::Receiver<Answer>) {
        let (tx, rx) = oneshot::channel();
        (Self(Arc::new(Mutex::new(Some(tx)))), rx)
    }
}

async fn serve(
    guest: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    mut window: Sender<Message>,
    secret: String,
) {
    let (read, mut write) = tokio::io::split(guest);
    let mut read = tokio::io::BufReader::new(read.take(LONGEST));
    // Until the guest leaves, says nothing for a while, or has said too much.
    loop {
        let mut line = String::new();
        if !matches!(tokio::time::timeout(PATIENCE, read.read_line(&mut line)).await, Ok(Ok(1..))) {
            return;
        }
        let answer = match serde_json::from_str(&line) {
            Ok(Ask::Prove) => Answer::Secret { secret: secret.clone() },
            Ok(what) => {
                let (tx, rx) = oneshot::channel();
                let sent = window.send(Message::Asked(what, Reply(Arc::new(Mutex::new(Some(tx)))))).await;
                let answer = if sent.is_ok() { rx.await.ok() } else { None };
                answer.unwrap_or_else(|| Answer::no("closing", words::IS_CLOSING))
            }
            Err(_) => Answer::no("unknown", words::NOT_UNDERSTOOD),
        };
        let Ok(mut answer) = serde_json::to_vec(&answer) else { return };
        answer.push(b'\n');
        if write.write_all(&answer).await.is_err() || write.flush().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn questions_reach_the_window_and_answers_come_back() {
        let (guest, door) = tokio::io::duplex(1024);
        let (tx, mut rx) = iced::futures::channel::mpsc::channel(4);
        tokio::spawn(serve(door, tx, "s".into()));
        tokio::spawn(async move {
            use iced::futures::StreamExt as _;
            while let Some(Message::Asked(what, reply)) = rx.next().await {
                assert_eq!(what, Ask::Open { download: None });
                reply.say(Answer::Ok);
            }
        });
        let mut guest = tokio::io::BufReader::new(guest);
        for (says, answer) in [
            (r#"{"type":"prove"}"#, r#"{"type":"secret","secret":"s"}"#),
            (r#"{"type":"open","what":"app"}"#, r#"{"type":"ok"}"#),
            (r#"{"type":"format"}"#, r#"{"type":"no","reason":"unknown""#),
            ("nonsense", r#"{"type":"no","reason":"unknown""#),
        ] {
            guest.get_mut().write_all(format!("{says}\n").as_bytes()).await.unwrap();
            let mut got = String::new();
            guest.read_line(&mut got).await.unwrap();
            assert!(got.starts_with(answer), "{got}");
        }
    }

    /// Says the same thing to everything, and keeps what it heard.
    struct Stranger(std::io::Cursor<Vec<u8>>, Vec<u8>);

    impl Read for Stranger {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            Read::read(&mut self.0, buffer)
        }
    }

    impl Write for Stranger {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            Write::write(&mut self.1, bytes)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_stranger_is_not_believed() {
        let says = |answer: &str| {
            Stranger(std::io::Cursor::new(format!("{answer}\n{{\"type\":\"ok\"}}\n").into()), Vec::new())
        };
        assert_eq!(
            tell(says(r#"{"type":"secret","secret":"right"}"#), "right", &Ask::Quit),
            Some(Answer::Ok)
        );
        assert_eq!(tell(says(r#"{"type":"secret","secret":"wrong"}"#), "right", &Ask::Quit), None);
        assert_eq!(tell(says(r#"{"type":"ok"}"#), "right", &Ask::Quit), None);
        assert_ne!(Note::new().secret, Note::new().secret);
    }
}
