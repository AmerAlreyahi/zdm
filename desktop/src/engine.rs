//! The only place that knows who does the downloading. The window asks for the list and gives orders here.
//!
//! To plug in the real engine: add `Real(Arc<zdm_core::Engine>)`, an arm in `each!`, and open it in `open`.
use std::sync::Arc;

use zdm_protocol::{Download, Id, New, Probe, Settings};

use crate::sample::Sample;
use crate::words;

#[derive(Clone)]
pub enum Engine {
    Sample(Arc<Sample>),
    /// It couldn't be opened. The window is there all the same, and says so.
    Off,
}

/// The same call on whichever engine it is, or the last value when there is none.
macro_rules! each {
    ($self:ident, $engine:ident => $call:expr, $none:expr) => {
        match $self {
            Self::Sample($engine) => $call,
            Self::Off => $none,
        }
    };
}

fn said<T, E: std::fmt::Display>(answer: Result<T, E>) -> Result<T, String> {
    answer.map_err(|e| e.to_string())
}

fn off<T>() -> Result<T, String> {
    Err(words::NO_ENGINE.into())
}

/// Called inside of tokio. The error is in words for a person.
pub fn open() -> Result<Engine, String> {
    Ok(Engine::Sample(Arc::new(Sample::new())))
}

impl Engine {
    pub fn list(&self) -> Vec<Download> {
        each!(self, e => e.list(), Vec::new())
    }

    pub async fn probe(self, url: String) -> Result<Probe, String> {
        each!(self, e => said(e.probe(&url).await), off())
    }

    pub async fn add(self, new: New) -> Result<Id, String> {
        each!(self, e => said(e.add(new).await), off())
    }

    pub async fn new_link(self, id: Id, url: String) -> Result<(), String> {
        each!(self, e => said(e.new_link(id, &url).await), off())
    }

    pub fn pause(&self, id: Id) {
        each!(self, e => e.pause(id), ());
    }

    pub fn resume(&self, id: Id) {
        each!(self, e => e.resume(id), ());
    }

    pub fn pause_all(&self) {
        each!(self, e => e.pause_all(), ());
    }

    pub fn resume_all(&self) {
        each!(self, e => e.resume_all(), ());
    }

    pub fn remove(&self, id: Id, delete_file: bool) {
        each!(self, e => e.remove(id, delete_file), ());
    }

    pub fn settings(&self) -> Settings {
        each!(self, e => e.settings(), Settings::default())
    }

    pub fn set_settings(&self, settings: Settings) {
        each!(self, e => e.set_settings(settings), ());
    }

    pub async fn close(self) {
        each!(self, e => e.close().await, ());
    }
}
