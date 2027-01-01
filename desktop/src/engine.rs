//! The only place that knows who does the downloading. The window asks for the list and gives orders here.
use std::sync::Arc;

use zdm_protocol::{Download, Id, New, Probe, Settings, Twin};
use zdm_servers::Shelf;

#[cfg(test)]
use crate::sample::Sample;
use crate::{prefs, words};

#[derive(Clone)]
pub enum Engine {
    Real(Arc<zdm_core::Engine>),
    #[cfg(test)]
    Sample(Arc<Sample>),
    /// It couldn't be opened. The window is there all the same, and says so.
    Off,
}

/// The same call on whichever engine it is, or the last value when there is none.
macro_rules! each {
    ($self:ident, $engine:ident => $call:expr, $none:expr) => {
        match $self {
            Self::Real($engine) => $call,
            #[cfg(test)]
            Self::Sample($engine) => $call,
            Self::Off => $none,
        }
    };
}

fn said<T, E: std::fmt::Display>(answer: Result<T, E>) -> Result<T, String> {
    answer.map_err(|e| words::engine(&e.to_string()))
}

fn off<T>() -> Result<T, String> {
    Err(words::NO_ENGINE().into())
}

/// Called inside of tokio. The error is in words for a person.
pub fn open(servers: Shelf) -> Result<Engine, String> {
    let dir = prefs::folder().ok_or(words::NO_ENGINE())?;
    said(zdm_core::Engine::open(&dir, Arc::new(servers))).map(Engine::Real)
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

    pub fn like(&self, new: &New) -> Option<Id> {
        each!(self, e => e.like(new), None)
    }

    pub async fn twin(self, new: New) -> Option<Twin> {
        each!(self, e => e.twin(&new).await, None)
    }

    pub fn name_for(&self, new: &New) -> String {
        each!(self, e => e.name_for(new), new.name.clone())
    }

    pub fn again(&self, id: Id, new: New) -> Result<(), String> {
        each!(self, e => said(e.again(id, new)), off())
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

    pub fn put_in(&self, id: Id, queue: Option<u32>) {
        each!(self, e => e.put_in(id, queue), ());
    }

    pub fn start_queue(&self, id: u32) {
        each!(self, e => e.start_queue(id), ());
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
