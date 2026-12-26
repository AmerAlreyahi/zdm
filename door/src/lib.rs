//! The private way to the ZDM that is running: a socket, or a named pipe on Windows. Only this person can use it, and
//! nothing listens on the network. One line of JSON in, one line out, as in `protocol/`.
//!
//! The first question is always for the secret: it lies in a file only this person can read, so a program of somebody
//! else on the computer can't pretend to be ZDM.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use zdm_protocol::door::{Answer, Ask};

pub use place::Door;

/// The folder for ZDM's own files, by the custom of each system.
pub fn folder() -> Option<PathBuf> {
    Some(dirs::config_local_dir()?.join("zdm"))
}

/// What the running ZDM writes down for those who want to ask it.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Note {
    /// The name of the pipe. New at every start, so that nobody can take it beforehand.
    name: String,
    pub secret: String,
}

impl Default for Note {
    fn default() -> Self {
        Self::new()
    }
}

impl Note {
    pub fn new() -> Self {
        use std::hash::{BuildHasher, RandomState};
        // Each state is made from the random numbers of the system.
        let random = || (0..4).map(|i| format!("{:016x}", RandomState::new().hash_one(i))).collect();
        Self { name: random(), secret: random() }
    }

    pub fn file(folder: &Path) -> PathBuf {
        folder.join("door.json")
    }

    fn read(folder: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(Self::file(folder)).ok()?).ok()
    }

    pub fn write(&self, folder: &Path) -> Option<()> {
        let file = Self::file(folder);
        let _ = std::fs::remove_file(&file);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(file).ok()?.write_all(&serde_json::to_vec(self).ok()?).ok()
    }
}

/// A page can have thousands of links.
pub const LONGEST: u64 = 8 << 20;

#[cfg(unix)]
mod place {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};
    use tokio::net::UnixListener;

    /// In the folder the system keeps for this person, else in one of our own that nobody else can enter.
    fn path(own: &Path) -> Option<PathBuf> {
        let folder = dirs::runtime_dir().or_else(|| {
            let folder = own.join("door");
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).ok()?;
            Some(folder)
        })?;
        let private = std::fs::metadata(&folder).is_ok_and(|m| m.is_dir() && m.mode() & 0o077 == 0);
        private.then(|| folder.join("zdm.sock"))
    }

    pub fn knock(_: &super::Note, own: &Path) -> Option<UnixStream> {
        UnixStream::connect(path(own)?).ok()
    }

    pub struct Door(UnixListener);

    impl Door {
        /// Only for the ZDM that holds the list: what is there belongs to one that is gone.
        pub fn open(_: &super::Note, own: &Path) -> Option<Self> {
            let path = path(own)?;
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
    use std::path::Path;
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    fn name(note: &super::Note) -> String {
        format!(r"\\.\pipe\zdm-{}", note.name)
    }

    pub fn knock(note: &super::Note, _: &Path) -> Option<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt as _;
        // SECURITY_IDENTIFICATION: whoever answers can't act in this person's name.
        const IDENTIFICATION: u32 = 0x0001_0000;
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).security_qos_flags(IDENTIFICATION).open(name(note)).ok()
    }

    pub struct Door(NamedPipeServer, String);

    impl Door {
        pub fn open(note: &super::Note, _: &Path) -> Option<Self> {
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

/// The answer of the running ZDM, or nothing when there is none.
pub fn tell(folder: &Path, what: Ask, patience: Duration) -> Option<Answer> {
    let (tx, rx) = mpsc::channel();
    let folder = folder.to_owned();
    // In a thread, because a stuck ZDM must not hold this program.
    std::thread::spawn(move || {
        let answer = Note::read(&folder)
            .and_then(|note| place::knock(&note, &folder).and_then(|door| prove(door, &note.secret, &what)));
        let _ = tx.send(answer);
    });
    rx.recv_timeout(patience).ok().flatten()
}

/// Whether a ZDM is there to be asked.
pub fn is_open(folder: &Path) -> bool {
    Note::read(folder).is_some_and(|note| place::knock(&note, folder).is_some())
}

/// Asks for nothing before the other side has proved to be ZDM.
fn prove(door: impl Read + Write, secret: &str, what: &Ask) -> Option<Answer> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
            prove(says(r#"{"type":"secret","secret":"right"}"#), "right", &Ask::Quit),
            Some(Answer::Ok)
        );
        assert_eq!(prove(says(r#"{"type":"secret","secret":"wrong"}"#), "right", &Ask::Quit), None);
        assert_eq!(prove(says(r#"{"type":"ok"}"#), "right", &Ask::Quit), None);
        assert_ne!(Note::new().secret, Note::new().secret);
    }
}
