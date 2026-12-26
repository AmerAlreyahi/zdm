//! Signs in to servers and looks at their files.
//!
//! What a server says is untrusted: its key is checked before anything secret is sent, and names of files that could
//! lead out of a folder are left out.
mod cert;
mod change;
mod dav;
pub mod filezilla;
mod ftp;
pub mod health;
pub mod invite;
mod keys;
mod s3;
pub mod secret;
mod sftp;
pub mod shelf;
mod shell;
pub mod sync;
mod xml;

pub use change::Way;
use serde::{Deserialize, Serialize};
pub use sftp::Sftp;
pub use shelf::Shelf;
pub use shell::Shell;
use zdm_protocol::door::Hidden;

/// How a server speaks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    #[default]
    Sftp,
    /// WebDAV over https.
    Dav,
    /// WebDAV that everybody on the way can read, for a network at home.
    OpenDav,
    /// S3, always over https. The user is the access key.
    S3,
    /// FTP with TLS, never without.
    Ftps,
}

impl Protocol {
    /// The first word of its links.
    pub fn scheme(self) -> &'static str {
        match self {
            Self::Sftp => "sftp",
            Self::Dav => "davs",
            Self::OpenDav => "dav",
            Self::S3 => "s3",
            Self::Ftps => "ftps",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub kind: Protocol,
    pub host: String,
    pub port: u16,
    pub user: String,
    /// The folder a person starts in. Empty lets the server say.
    pub start: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignIn {
    Password(Hidden),
    /// A file with a private key, and the words that open it.
    Key {
        file: String,
        words: Option<Hidden>,
    },
    /// The program of the system that keeps keys.
    Agent,
}

/// Why there is no connection, or why something on the server didn't work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Never seen before. `key` is to be remembered once a person has compared the fingerprint.
    NewKey {
        key: String,
        fingerprint: String,
    },
    /// Another key than the one remembered: the server was set up again, or somebody stands in between.
    KeyChanged {
        before: String,
        key: String,
        fingerprint: String,
    },
    /// The server didn't accept the password, or none of the keys.
    Refused,
    /// The key file is locked. With `wrong`, the words given don't open it.
    KeyLocked {
        wrong: bool,
    },
    KeyUnreadable(String),
    NoAgent,
    /// It wants a code or another step after the password.
    SecondStep,
    Unreachable(String),
    NotFound,
    NotAllowed,
    /// Something with this name is already there.
    Exists,
    /// Something with the file on this computer.
    Here(String),
    /// The person didn't want it any more.
    Stopped,
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Folder,
    /// Leads to another place, which may be a folder.
    Link,
    File,
    Other,
}

impl Problem {
    /// The system says it in the words of its own programmers, with a number behind them.
    pub(crate) fn far(e: &std::io::Error) -> Self {
        use std::io::ErrorKind as Of;
        let why = match e.kind() {
            Of::TimedOut => "No answer.",
            Of::ConnectionRefused => "Nothing answers at this port.",
            Of::HostUnreachable | Of::NetworkUnreachable | Of::NetworkDown => {
                "There is no way to it from here."
            }
            Of::ConnectionReset | Of::ConnectionAborted | Of::BrokenPipe | Of::UnexpectedEof => {
                "The connection broke."
            }
            _ => return Self::Unreachable(e.to_string()),
        };
        Self::Unreachable(why.into())
    }
}

/// One line in a folder of a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// As the server has it, for asking the server. Never a path on this computer: `..\x` and `C:\x` are honest names
    /// on Linux and lead out of a folder on Windows. What is saved here goes through the engine, which cleans its name.
    pub name: String,
    pub kind: Kind,
    pub size: Option<u64>,
    /// Seconds since 1970.
    pub changed: Option<i64>,
    /// Who may read, write and run it, as in `chmod`.
    pub mode: Option<u32>,
}

/// Whether this can be the name of something inside of a folder on the server.
pub fn is_a_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z22_what_the_network_says_is_said_in_plain_words() {
        let timed_out = if cfg!(windows) { 10060 } else { timeout() };
        let Problem::Unreachable(why) = Problem::far(&std::io::Error::from_raw_os_error(timed_out)) else {
            panic!()
        };
        assert_eq!(why, "No answer.");
        let refused = Problem::far(&std::io::ErrorKind::ConnectionRefused.into());
        assert!(matches!(refused, Problem::Unreachable(why) if !why.contains("os error")));
    }

    fn timeout() -> i32 {
        if cfg!(target_os = "macos") { 60 } else { 110 }
    }
}
