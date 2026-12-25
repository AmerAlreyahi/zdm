//! The private door of the running ZDM: a socket, or a named pipe on Windows. Only this person can open it, and
//! nothing listens on the network. A second start knocks here instead of opening a second ZDM.
//!
//! One line of JSON in, one line out, as in `protocol/`.
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc;
use std::time::Duration;

use iced::futures::SinkExt as _;
use iced::futures::channel::mpsc::Sender;
use iced::{Subscription, stream};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use zdm_protocol::door::{Answer, Ask};

use crate::app::Message;

const LONGEST: u64 = 1 << 20;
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

    pub fn knock() -> Option<UnixStream> {
        UnixStream::connect(path()?).ok()
    }

    pub struct Door(UnixListener);

    impl Door {
        /// Only for the ZDM that holds the list: what is there belongs to one that is gone.
        pub fn open() -> Option<Self> {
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

    fn name() -> Option<String> {
        Some(format!(r"\\.\pipe\zdm-{}", std::env::var("USERNAME").ok()?))
    }

    pub fn knock() -> Option<std::fs::File> {
        std::fs::OpenOptions::new().read(true).write(true).open(name()?).ok()
    }

    pub struct Door(NamedPipeServer);

    impl Door {
        pub fn open() -> Option<Self> {
            // Fails if somebody else already has a pipe of this name.
            ServerOptions::new().first_pipe_instance(true).create(name()?).ok().map(Self)
        }

        pub async fn guest(&mut self) -> Option<NamedPipeServer> {
            self.0.connect().await.ok()?;
            let next = ServerOptions::new().create(name()?).ok()?;
            Some(std::mem::replace(&mut self.0, next))
        }
    }
}

/// Asks the running ZDM to show itself. False when none answers.
pub fn show_the_open_one() -> bool {
    let (tx, rx) = mpsc::channel();
    // In a thread, because a stuck ZDM must not hold this one.
    std::thread::spawn(move || {
        let answer = place::knock().and_then(|door| ask(door, &Ask::Open));
        let _ = tx.send(matches!(answer, Some(Answer::Ok)));
    });
    rx.recv_timeout(PATIENCE).unwrap_or(false)
}

fn ask(mut door: impl Read + Write, what: &Ask) -> Option<Answer> {
    let mut line = serde_json::to_vec(what).ok()?;
    line.push(b'\n');
    door.write_all(&line).ok()?;
    let mut answer = String::new();
    BufReader::new(door.take(LONGEST)).read_line(&mut answer).ok()?;
    serde_json::from_str(&answer).ok()
}

pub fn guests() -> Subscription<Message> {
    Subscription::run(|| {
        stream::channel(16, async |window: Sender<Message>| {
            let Some(mut door) = place::Door::open() else { return };
            loop {
                match door.guest().await {
                    Some(guest) => drop(tokio::spawn(serve(guest, window.clone()))),
                    None => tokio::time::sleep(PATIENCE).await,
                }
            }
        })
    })
}

async fn serve(
    guest: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    mut window: Sender<Message>,
) {
    let (read, mut write) = tokio::io::split(guest);
    let mut line = String::new();
    let mut read = tokio::io::BufReader::new(read.take(LONGEST));
    if !matches!(tokio::time::timeout(PATIENCE, read.read_line(&mut line)).await, Ok(Ok(1..))) {
        return;
    }
    let answer = match serde_json::from_str(&line) {
        Ok(Ask::Open) if window.send(Message::Show).await.is_ok() => Answer::Ok,
        _ => Answer::No,
    };
    if let Ok(mut answer) = serde_json::to_vec(&answer) {
        answer.push(b'\n');
        let _ = write.write_all(&answer).await;
        let _ = write.flush().await;
        // On Windows an answer nobody has read yet is lost when the pipe closes.
        let _ = tokio::time::timeout(PATIENCE, read.read_line(&mut line)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_what_it_knows_is_done() {
        for (says, answer, shown) in [
            ("{\"type\":\"open\"}\n", "{\"type\":\"ok\"}\n", true),
            ("{\"type\":\"format\"}\n", "{\"type\":\"no\"}\n", false),
            ("nonsense\n", "{\"type\":\"no\"}\n", false),
        ] {
            let (mut guest, door) = tokio::io::duplex(1024);
            let (tx, mut rx) = iced::futures::channel::mpsc::channel(4);
            let serving = tokio::spawn(serve(door, tx));
            guest.write_all(says.as_bytes()).await.unwrap();
            let mut got = String::new();
            tokio::io::BufReader::new(&mut guest).read_line(&mut got).await.unwrap();
            assert_eq!(got, answer);
            drop(guest);
            serving.await.unwrap();
            assert_eq!(matches!(rx.try_recv(), Ok(Message::Show)), shown);
        }
    }
}
