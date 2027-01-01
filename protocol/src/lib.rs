//! What the parts of ZDM say to each other. No logic lives here.
use serde::{Deserialize, Serialize};

/// Names one download for as long as it is in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Id(pub u64);

/// What a site says about a link before anything is downloaded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Probe {
    pub name: String,
    pub size: Option<u64>,
    /// The site sends any part of the file, so it can be paused and split.
    pub resumable: bool,
}

/// A download in the list that a new link would only bring a second time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Twin {
    pub id: Id,
    /// The finished file is where it was put. Always false for an unfinished one.
    pub there: bool,
    /// What the site has now differs from the finished file.
    pub changed: bool,
    /// How big it is on the site, where the site says so.
    pub size: Option<u64>,
}

/// A download to be added.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct New {
    pub url: String,
    pub name: String,
    pub folder: String,
    /// 1 to 16.
    pub connections: u8,
    /// Seconds since 1970. None starts as soon as there is room.
    pub start_at: Option<i64>,
    /// The queue it waits in. None runs at any hour.
    #[serde(default)]
    pub queue: Option<u32>,
    /// 64 hex digits the finished file must have.
    pub sha256: Option<String>,
    /// What the browser would have told the site.
    #[serde(default)]
    pub visit: Visit,
}

/// How a browser came to a file. A site may refuse the file without it.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visit {
    pub referrer: Option<String>,
    pub user_agent: Option<String>,
    /// The sign-in for the site of the link. Never written to a file, a log or another site.
    #[serde(default, skip_serializing)]
    pub cookies: Option<String>,
}

impl std::fmt::Debug for Visit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cookies = self.cookies.as_ref().map(|_| "hidden");
        f.debug_struct("Visit").field("referrer", &self.referrer).field("cookies", &cookies).finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Running,
    Waiting,
    Scheduled,
    Paused,
    /// Stopped until the person does something. `Download::problem` says what.
    NeedsYou,
    Done,
}

/// Why a download can't go on by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind")]
pub enum Problem {
    /// The link no longer works. A new one for the same file helps.
    LinkExpired,
    /// The file is another one than when it began.
    Changed,
    NoSpace {
        needed: u64,
        free: u64,
    },
    WrongChecksum,
    /// Tried several times without an answer.
    Unreachable,
    /// The file is on a server nobody is signed in to now.
    SignIn,
    Other {
        message: String,
    },
}

/// One connection's share of the file: the bytes `start..end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub start: u64,
    pub end: u64,
    pub done: u64,
    /// Bytes per second.
    pub speed: u64,
}

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    pub id: Id,
    pub url: String,
    pub name: String,
    /// The whole path of the finished file.
    pub path: String,
    pub size: Option<u64>,
    pub done: u64,
    /// Bytes per second now, and on average while it ran.
    pub speed: u64,
    pub average: u64,
    pub parts: Vec<Part>,
    pub resumable: bool,
    pub state: State,
    pub problem: Option<Problem>,
    /// Seconds since 1970.
    pub added: i64,
    /// In a queue, when it opens next.
    pub start_at: Option<i64>,
    #[serde(default)]
    pub queue: Option<u32>,
    pub finished: Option<i64>,
    pub sha256: Option<String>,
}

/// Downloads that only run at some hours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queue {
    pub id: u32,
    pub name: String,
    /// Minutes since midnight. `until` may be earlier than `from`: then it goes on past midnight.
    pub from: u16,
    pub until: u16,
    /// One bit for each day it opens on, Monday first.
    pub days: u8,
    pub at_once: u8,
}

/// What always counts for the downloads of one site and the sites below it. None leaves it as usual.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub site: String,
    pub folder: Option<String>,
    pub connections: Option<u8>,
    pub queue: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: String,
    pub connections: u8,
    pub at_once: u8,
    /// Bytes per second for everything together. 0 means no limit.
    pub down_limit: u64,
    pub queues: Vec<Queue>,
    pub rules: Vec<Rule>,
}

impl Default for Settings {
    fn default() -> Self {
        let night =
            Queue { id: 1, name: "Night".into(), from: 2 * 60, until: 7 * 60, days: 0b111_1111, at_once: 2 };
        Self {
            folder: String::new(),
            connections: 8,
            at_once: 3,
            down_limit: 0,
            queues: vec![night],
            rules: Vec::new(),
        }
    }
}

/// What a second start, an installer and the browser may ask the ZDM that is running. The extension's part of it is in
/// `extension/src/protocol.ts`.
pub mod door {
    use serde::{Deserialize, Serialize};

    /// Never shown in a log.
    #[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(transparent)]
    pub struct Hidden(pub String);

    impl std::fmt::Debug for Hidden {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("hidden")
        }
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Link {
        pub url: String,
        pub name: Option<String>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "type")]
    pub enum Ask {
        /// Say the secret, so that the one who asks knows it is talking to this person's ZDM.
        Prove,
        /// End, for an installer.
        Quit,
        /// Show the window, or the page of one download.
        Open {
            download: Option<u64>,
        },
        Hello {
            browser: String,
        },
        Add {
            url: String,
            name: Option<String>,
            referrer: Option<String>,
            cookies: Option<Hidden>,
            user_agent: Option<String>,
            /// Where to, and in which queue, if not where the settings say.
            #[serde(default)]
            folder: Option<String>,
            #[serde(default)]
            queue: Option<String>,
        },
        /// Show the window for a new link with this one in it: the person says there where it goes.
        Choose {
            url: String,
        },
        AddMany {
            links: Vec<Link>,
            page: Option<String>,
        },
        /// All downloads, newest last.
        List,
        /// One of them, or all.
        Pause {
            download: Option<u64>,
        },
        Resume {
            download: Option<u64>,
        },
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", tag = "type")]
    pub enum Answer {
        Ok,
        /// Why not, in a word for programs and in words for a person.
        No {
            reason: String,
            message: String,
        },
        Secret {
            secret: String,
        },
        /// The version of ZDM.
        App {
            app: String,
        },
        Added {
            download: u64,
        },
        Count {
            count: usize,
        },
        Downloads {
            downloads: Vec<super::Download>,
        },
    }

    impl Answer {
        pub fn no(reason: &str, message: impl Into<String>) -> Self {
            Self::No { reason: reason.into(), message: message.into() }
        }
    }
}
