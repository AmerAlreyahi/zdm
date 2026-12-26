//! A server without a network, that breaks off, changes its file or forgets who is signed in.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use zdm_core::remote::{Body, Bytes, Found, Refused, Remote, Soon};

pub struct Now {
    pub signed_in: bool,
    pub version: u32,
    pub slow: bool,
    /// Break off after so many bytes, so many times.
    pub cut_after: usize,
    pub cuts: usize,
    /// Bytes it has sent.
    pub given: usize,
}

pub struct Nas {
    file: Arc<Vec<u8>>,
    now: Arc<Mutex<Now>>,
}

impl Nas {
    pub fn new(len: usize) -> Self {
        let now = Now { signed_in: true, version: 1, slow: false, cut_after: 0, cuts: 0, given: 0 };
        Self { file: Arc::new(crate::server::data(len)), now: Arc::new(Mutex::new(now)) }
    }

    pub fn set(&self, change: impl FnOnce(&mut Now)) {
        change(&mut self.now.lock().unwrap());
    }

    pub fn file(&self) -> Vec<u8> {
        self.file.to_vec()
    }
}

struct Reading {
    file: Arc<Vec<u8>>,
    now: Arc<Mutex<Now>>,
    at: usize,
    left: Option<usize>,
}

impl Remote for Nas {
    fn open<'a>(&'a self, link: &'a str, from: u64) -> Soon<'a, Result<Found, Refused>> {
        Box::pin(async move {
            let mut now = self.now.lock().unwrap();
            if !now.signed_in {
                return Err(Refused::SignIn);
            }
            if !link.ends_with(".mkv") {
                return Err(Refused::Said("Not there.".into()));
            }
            // The first look reads nothing and is not worth a cut.
            let left = (now.cuts > 0 && from > 0).then(|| {
                now.cuts -= 1;
                now.cut_after
            });
            let body = Reading { file: self.file.clone(), now: self.now.clone(), at: from as usize, left };
            Ok(Found {
                size: Some(self.file.len() as u64),
                version: Some(format!("v{}", now.version)),
                body: Box::new(body),
            })
        })
    }
}

impl Body for Reading {
    fn next(&mut self) -> Soon<'_, Result<Option<Bytes>, Refused>> {
        Box::pin(async move {
            let (slow, signed_in) = {
                let now = self.now.lock().unwrap();
                (now.slow, now.signed_in)
            };
            if slow {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            if !signed_in || self.left == Some(0) {
                return Err(Refused::Unreachable);
            }
            let end = (self.at + self.left.unwrap_or(usize::MAX).min(32 * 1024)).min(self.file.len());
            let piece = Bytes::copy_from_slice(&self.file[self.at..end]);
            self.left = self.left.map(|left| left - piece.len());
            self.now.lock().unwrap().given += piece.len();
            self.at = end;
            Ok((!piece.is_empty()).then_some(piece))
        })
    }
}
