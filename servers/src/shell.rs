//! A terminal on a server: what is typed goes there, what it writes comes back.
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use russh::ChannelMsg;
use tokio::sync::mpsc;

use crate::sftp::in_time;
use crate::{Address, Problem, Sftp, Shelf};

/// Pieces that may wait here. When nobody takes them the server has to wait too, instead of filling the memory.
const WAITING: usize = 64;
/// Bytes of answers that may wait for a server to take them.
const ANSWERS: usize = 64 * 1024;

enum Order {
    Write(Vec<u8>),
    Size(u32, u32),
}

/// The way to a running terminal. It ends when the last of these is dropped.
#[derive(Clone)]
pub struct Shell {
    orders: mpsc::UnboundedSender<Order>,
    /// Bytes the server hasn't taken yet.
    left: Arc<AtomicUsize>,
}

impl std::fmt::Debug for Shell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shell")
    }
}

impl Shell {
    /// What is typed after the end is lost, as in every terminal.
    pub fn write(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            self.left.fetch_add(bytes.len(), Ordering::Relaxed);
            let _ = self.orders.send(Order::Write(bytes));
        }
    }

    /// What the terminal says by itself when a program asks. A server that asks and asks without listening gets no more
    /// answers, or they would fill the memory.
    pub fn answer(&self, bytes: Vec<u8>) {
        if self.left.load(Ordering::Relaxed) + bytes.len() <= ANSWERS {
            self.write(bytes);
        }
    }

    pub fn resize(&self, columns: usize, lines: usize) {
        let _ = self.orders.send(Order::Size(columns as u32, lines as u32));
    }
}

impl Sftp {
    /// Opens a terminal of this size. What it writes comes out of the second one, until it ends.
    async fn shell(
        self: Arc<Self>,
        columns: usize,
        lines: usize,
    ) -> Result<(Shell, mpsc::Receiver<Vec<u8>>), Problem> {
        let channel = in_time(async {
            let mut channel = self.ssh.channel_open_session().await?;
            channel.request_pty(true, "xterm-256color", columns as u32, lines as u32, 0, 0, &[]).await?;
            channel.request_shell(true).await?;
            // Two questions, two answers.
            for _ in 0..2 {
                match channel.wait().await {
                    Some(ChannelMsg::Success) => {}
                    Some(ChannelMsg::Failure) => return Err(Problem::NotAllowed),
                    // Something else may come in between; the answer follows.
                    Some(ChannelMsg::WindowAdjusted { .. }) => {}
                    _ => return Err(Problem::Other("It has no terminal.".into())),
                }
            }
            Ok(channel)
        })
        .await?;
        let (mut from, to) = channel.split();
        let (orders, mut ordered) = mpsc::unbounded_channel();
        let (written, writes) = mpsc::channel(WAITING);
        let left = Arc::new(AtomicUsize::new(0));
        let taken = left.clone();
        let held = self.clone();
        // Dropped with the way to the terminal. A server may take its time to say goodbye, and nobody waits for that.
        let (open, mut over) = tokio::sync::oneshot::channel::<()>();
        tokio::spawn(async move {
            loop {
                let message = tokio::select! {
                    message = from.wait() => message,
                    _ = &mut over => break,
                };
                let Some(message) = message else { break };
                let bytes = match message {
                    ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => data,
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => continue,
                };
                if written.send(bytes.to_vec()).await.is_err() {
                    break;
                }
            }
            drop(held);
        });
        // Apart from reading: a server that takes nothing more must still be heard.
        tokio::spawn(async move {
            while let Some(order) = ordered.recv().await {
                let done = match order {
                    Order::Write(bytes) => {
                        let size = bytes.len();
                        let done = to.data_bytes(bytes).await;
                        taken.fetch_sub(size, Ordering::Relaxed);
                        done
                    }
                    Order::Size(columns, lines) => to.window_change(columns, lines, 0, 0).await,
                };
                if done.is_err() {
                    break;
                }
            }
            let _ = to.close().await;
            drop((open, self));
        });
        Ok((Shell { orders, left }, writes))
    }
}

impl Shelf {
    pub async fn shell(
        self,
        to: Address,
        columns: usize,
        lines: usize,
    ) -> Result<(Shell, mpsc::Receiver<Vec<u8>>), Problem> {
        self.ssh(&to).await?.shell(columns, lines).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z25_answers_nobody_takes_do_not_pile_up() {
        let (orders, mut ordered) = mpsc::unbounded_channel();
        let shell = Shell { orders, left: Arc::default() };
        (0..100_000).for_each(|_| shell.answer(b"\x1b[1;1R".to_vec()));
        assert!(shell.left.load(Ordering::Relaxed) <= ANSWERS);
        // What a person types is never lost.
        shell.write(b"typed".to_vec());
        let mut last = Vec::new();
        while let Ok(Order::Write(bytes)) = ordered.try_recv() {
            last = bytes;
        }
        assert_eq!(last, b"typed");
    }
}
