//! One speed limit shared by every connection.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

/// Unused time that may be made up, so a short pause doesn't lower the average.
const BURST: Duration = Duration::from_millis(100);

pub(crate) struct Limiter {
    rate: AtomicU64,
    /// When the next bytes may pass.
    next: Mutex<Instant>,
    /// Ends waits that were worked out for another rate.
    changed: Notify,
}

impl Limiter {
    pub fn new(rate: u64) -> Self {
        Self { rate: AtomicU64::new(rate), next: Mutex::new(Instant::now()), changed: Notify::new() }
    }

    /// Bytes per second, 0 for no limit.
    pub fn set(&self, rate: u64) {
        if self.rate.swap(rate, Ordering::Relaxed) != rate {
            *self.next.lock().unwrap() = Instant::now();
            self.changed.notify_waiters();
        }
    }

    /// Waits for `n` bytes' turn. Turns are given in the order asked, so no connection is starved.
    pub async fn take(&self, n: usize) {
        let changed = self.changed.notified();
        let rate = self.rate.load(Ordering::Relaxed);
        if rate == 0 {
            return;
        }
        let turn = {
            let mut next = self.next.lock().unwrap();
            let now = Instant::now();
            let turn = (*next).max(now.checked_sub(BURST).unwrap_or(now));
            *next = turn + Duration::from_secs_f64(n as f64 / rate as f64);
            *next
        };
        tokio::select! {
            _ = tokio::time::sleep_until(turn) => {}
            _ = changed => {}
        }
    }
}
