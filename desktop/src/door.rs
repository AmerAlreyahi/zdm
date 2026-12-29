//! The door of this ZDM: who comes is served here, and a second start knocks instead of opening a second ZDM. How the
//! door is kept private: `door/`.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use iced::futures::SinkExt as _;
use iced::futures::channel::mpsc::Sender;
use iced::{Subscription, stream};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;
use zdm_door::{Door, LONGEST, Note};
use zdm_protocol::door::{Answer, Ask};

use crate::app::Message;
use crate::words;

const PATIENCE: Duration = Duration::from_secs(3);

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
    zdm_door::tell(&crate::prefs::folder()?, what, patience)
}

pub fn is_open() -> bool {
    crate::prefs::folder().is_some_and(|folder| zdm_door::is_open(&folder))
}

/// Nobody finds this ZDM any more.
pub fn shut() {
    let _ = crate::prefs::folder().map(|folder| std::fs::remove_file(Note::file(&folder)));
}

pub fn guests() -> Subscription<Message> {
    Subscription::run(|| {
        stream::channel(16, async |window: Sender<Message>| {
            let note = Note::new();
            let Some(folder) = crate::prefs::folder() else { return };
            let Some(mut door) = Door::open(&note, &folder) else { return };
            if note.write(&folder).is_none() {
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
                answer.unwrap_or_else(|| Answer::no("closing", words::IS_CLOSING()))
            }
            Err(_) => Answer::no("unknown", words::NOT_UNDERSTOOD()),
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
}
