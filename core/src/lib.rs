//! The engine: downloads links. It knows nothing about windows.
//!
//! [`Engine::open`] inside a tokio runtime, then [`Engine::add`] and watch [`Engine::list`].
mod engine;
mod guard;
mod limit;
mod link;
mod mark;
mod names;
mod parts;
mod queue;
pub mod remote;
mod run;
mod store;

pub use engine::{Engine, Tuning};
#[doc(hidden)]
pub use guard::Guard;
pub use guard::leads_home;
/// Marks a file that ZDM brought here without the engine.
pub use mark::from_the_internet;
/// One plain file name out of whatever a server sent.
pub use names::safe as safe_name;
#[doc(hidden)]
pub use queue::Moment;
pub use zdm_protocol::{Download, Id, New, Part, Probe, Problem, Queue, Settings, State, Twin, Visit};

/// Why something couldn't be done, in words for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
