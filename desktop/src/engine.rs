//! The only place that knows who does the downloading. The window asks for the list and gives orders here.
//!
//! To plug in the real engine: add `Real(Arc<zdm_core::Engine>)`, an arm in `each!`, and open it in `main`.
use std::sync::Arc;

use zdm_protocol::{Download, Id, New, Probe, Settings};

use crate::sample::Sample;

#[derive(Clone)]
pub enum Engine {
    Sample(Arc<Sample>),
}

/// The same call on whichever engine it is.
macro_rules! each {
    ($self:ident, $engine:ident => $call:expr) => {
        match $self {
            Self::Sample($engine) => $call,
        }
    };
}

fn words<T, E: std::fmt::Display>(answer: Result<T, E>) -> Result<T, String> {
    answer.map_err(|e| e.to_string())
}

impl Engine {
    pub fn list(&self) -> Vec<Download> {
        each!(self, e => e.list())
    }

    pub async fn probe(self, url: String) -> Result<Probe, String> {
        each!(self, e => words(e.probe(&url).await))
    }

    pub async fn add(self, new: New) -> Result<Id, String> {
        each!(self, e => words(e.add(new).await))
    }

    pub async fn new_link(self, id: Id, url: String) -> Result<(), String> {
        each!(self, e => words(e.new_link(id, &url).await))
    }

    pub fn pause(&self, id: Id) {
        each!(self, e => e.pause(id));
    }

    pub fn resume(&self, id: Id) {
        each!(self, e => e.resume(id));
    }

    pub fn pause_all(&self) {
        each!(self, e => e.pause_all());
    }

    pub fn resume_all(&self) {
        each!(self, e => e.resume_all());
    }

    pub fn remove(&self, id: Id, delete_file: bool) {
        each!(self, e => e.remove(id, delete_file));
    }

    pub fn settings(&self) -> Settings {
        each!(self, e => e.settings())
    }

    pub async fn close(self) {
        each!(self, e => e.close().await);
    }
}
