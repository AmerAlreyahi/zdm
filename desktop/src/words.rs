//! Every word the window says, in one place, so that other languages can follow.
use zdm_protocol::Problem;
use zdm_servers::{Problem as ServerProblem, Protocol};

use crate::format;

pub const APP: &str = "ZDM";
pub const FULL_NAME: &str = "Zero Download Manager";

pub const KB: &str = "KB";
pub const MB: &str = "MB";
pub const GB: &str = "GB";
pub const TB: &str = "TB";
pub const KB_S: &str = "KB/s";
pub const MB_S: &str = "MB/s";
pub const GB_S: &str = "GB/s";
pub const SECONDS: &str = "s";
pub const MINUTES: &str = "min";
pub const HOURS: &str = "h";
pub const DAYS: &str = "days";
pub const TODAY: &str = "Today";
pub const YESTERDAY: &str = "Yesterday";
pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

// The window
pub const SEARCH: &str = "Search downloads";
pub const MINIMISE: &str = "Minimise";
pub const MAXIMISE: &str = "Maximise";
pub const CLOSE: &str = "Close";
pub const DOWNLOADS: &str = "Downloads";
pub const SETTINGS: &str = "Settings";
pub const NO_LIMIT: &str = "No speed limit";
pub const NOTHING_RUNS: &str = "Nothing is running";

// Kinds of file
pub const PROGRAMS: &str = "Programs";
pub const ARCHIVES: &str = "Archives";
pub const VIDEO: &str = "Video";
pub const MUSIC: &str = "Music";
pub const DOCUMENTS: &str = "Documents";
pub const PROGRAM: &str = "Program";
pub const ARCHIVE: &str = "Archive";
pub const DOCUMENT: &str = "Document";
pub const DISK_IMAGE: &str = "Disk image";
pub const FOLDER: &str = "Folder";

// Buttons
pub const ADD_LINK: &str = "Add a link";
pub const PAUSE: &str = "Pause";
pub const RESUME: &str = "Resume";
pub const PAUSE_ALL: &str = "Pause all";
pub const RESUME_ALL: &str = "Resume all";
pub const TRY_AGAIN: &str = "Try again";
pub const REMOVE: &str = "Remove";
pub const CANCEL: &str = "Cancel";
pub const DOWNLOAD: &str = "Download";
pub const OPEN: &str = "Open";
// To the browser and other starts
pub const IS_CLOSING: &str = "ZDM is closing.";
pub const NOT_UNDERSTOOD: &str = "ZDM didn’t understand that. Is it an older version?";
pub const NO_SUCH_DOWNLOAD: &str = "There is no download with this number.";
pub fn no_queue(name: &str) -> String {
    format!("There is no queue called “{name}”.")
}
pub const NOT_RUNNING: &str = "ZDM isn’t running.";
// Many links
pub const ADD_MANY_SHORT: &str = "Add many";
pub const ADD_MANY: &str = "Add many links";
pub const LINKS_LINES: &str = "Links, one on each line";
pub const LINKS_SERIES: &str = "[01-04] stands for 01, 02, 03 and 04.";
pub const MISSING: &str = "Missing";
pub const BY_KIND: &str = "Each to its own kind";
pub const QUEUE: &str = "Queue";
pub const NO_QUEUE: &str = "None, start now";
pub fn too_many(most: usize) -> String {
    format!("That is more than {most} links. Add them in parts.")
}
pub fn queue_from(name: &str, from: &str) -> String {
    format!("{name}, from {from}")
}
pub fn add_downloads(count: usize) -> String {
    if count == 0 { "Add".into() } else { format!("Add {}", downloads(count)) }
}
pub fn found_together(count: usize, size: &str) -> String {
    format!("{count} found, {size} together.")
}
pub fn not_added(failed: usize, all: usize) -> String {
    format!("{failed} of {all} couldn’t be added.")
}
// Queues
pub const WEEK: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub const WEEKDAYS: &str = "on weekdays";
pub const WEEKENDS: &str = "at weekends";
pub const START_NOW: &str = "Start now";
pub const ADD_QUEUE: &str = "Add a queue";
pub const NEW_QUEUE: &str = "New queue";
pub const EDIT_QUEUE: &str = "Change the queue";
pub const DELETE_QUEUE: &str = "Delete the queue";
pub const QUEUE_NAME: &str = "Night, for example";
pub const STARTS: &str = "Starts";
pub const STOPS: &str = "Stops";
pub const AT_ONCE: &str = "At the same time";
pub const DAYS_TITLE: &str = "Days";
pub const NO_DAY: &str = "Choose at least one day.";
pub const HOUR_BAD: &str = "Write it like 02:00.";
pub const SAVE: &str = "Save";
pub const OUT_OF_QUEUE: &str = "Take out of the queue";
pub fn hours(from: &str, until: &str) -> String {
    if from == until { "the whole day".into() } else { format!("from {from} to {until}") }
}
pub fn move_to(queue: &str) -> String {
    format!("Move to {queue}")
}
pub fn downloads(count: usize) -> String {
    if count == 1 { "1 download".into() } else { format!("{count} downloads") }
}
// Settings
pub const APPEARANCE: &str = "Appearance";
pub const BROWSER: &str = "Browser";
pub const BROWSER_SUB: &str = "The extension hands downloads and links to ZDM.";
pub const YOUR_BROWSERS: &str = "Your browsers";
pub const BROWSER_CALLED: &str = "Its extension has reached ZDM.";
pub const BROWSER_SILENT: &str = "Its extension has not called yet.";
pub const EXTENSION: &str = "The extension";
pub const ADD_EXTENSION: &str = "Add it to a browser";
pub const ADD_EXTENSION_SUB: &str = "The guide shows each step.";
pub const SHOW_ME: &str = "Show me how";
pub const DOWNLOADS_SUB: &str = "What a new download starts with.";
pub const SPEED_TITLE: &str = "Speed";
pub const SAVING: &str = "Saving";
pub const CONNECTIONS_EACH: &str = "Connections for each link";
pub const CONNECTIONS_SUB: &str = "ZDM uses fewer when a site allows fewer.";
pub const AT_ONCE_ALL: &str = "Downloads at the same time";
pub const AT_ONCE_SUB: &str = "The others wait for their turn.";
pub const SPEED_LIMIT: &str = "Speed limit";
pub const LIMIT_SUB: &str = "For everything together. Empty for none.";
pub const LIMIT_BAD: &str = "Write a number, such as 2.5.";
pub const NO_LIMIT_HINT: &str = "None";
pub const CHOOSE: &str = "Choose";
pub const SORT: &str = "Sort into categories";
pub const SORT_SUB: &str = "Programs, Archives, Video and so on, each in a folder of its own.";
// Rules for sites
pub const RULES: &str = "Rules for a site";
pub const ADD_RULE: &str = "Add a rule";
pub const NEW_RULE: &str = "New rule for a site";
pub const EDIT_RULE: &str = "Change the rule";
pub const DELETE_RULE: &str = "Delete the rule";
pub const RULE_SUB: &str = "Counts for new downloads. You can still choose something else for each one.";
pub const NO_RULES: &str =
    "None yet. With a rule, the files of a site always go to the same folder, for example.";
pub const RULE_EMPTY: &str = "Its queue is gone, so it changes nothing.";
pub const SITE: &str = "Site";
pub const SITE_SUB: &str = "Also counts for the sites below it: nasa.gov includes images.nasa.gov.";
pub const SITE_BAD: &str = "Write a site, such as images.nasa.gov, or paste a link from it.";
pub const AS_USUAL: &str = "As usual";
pub const RULE_FOLDER: &str = "A name alone is a folder inside of your download folder.";
pub fn always_to(folder: &str) -> String {
    format!("always to {folder}")
}
pub fn always_connections(count: u8) -> String {
    if count == 1 { "always 1 connection".into() } else { format!("always {count} connections") }
}
pub fn always_in(queue: &str) -> String {
    format!("always in {queue}")
}
// Updates
pub const UPDATES: &str = "Updates";
pub const RESTART_NOW: &str = "Restart now";
pub const SEE_IT: &str = "See it";
pub const LATER: &str = "Later";
pub const FETCHING_UPDATE: &str = "Fetching and checking it…";
pub const GO_ON_AFTER: &str = "Downloads go on by themselves after the restart.";
pub const HOW_TO_UPDATE: &str = "Its page says how to get it.";
pub const LOOKING_FOR_UPDATE: &str = "Looking…";
pub const NEWEST: &str = "You have the newest version.";
pub const LOOK_NOW: &str = "Look now";
pub const LOOK_FOR_UPDATES: &str = "Look for updates";
pub const ONCE_A_DAY: &str = "Once a day. Nothing about you is sent.";
pub fn version(number: &str) -> String {
    format!("ZDM {number}")
}
pub fn update_ready(number: &str) -> String {
    format!("ZDM {number} is ready")
}
pub fn looked(when: &str) -> String {
    format!("Looked: {when}")
}
// Beside the clock
pub const OPEN_ZDM: &str = "Open ZDM";
pub const ADD_COPIED: &str = "Add the copied link";
pub const QUIT: &str = "Quit ZDM";
pub fn tray(running: usize, speed: &str) -> String {
    format!("ZDM, {running} running, {speed}")
}
pub const SHOW_FOLDER: &str = "Show folder";
pub const OPEN_FOLDER: &str = "Open the folder";
pub const COPY: &str = "Copy";
pub const COPY_LINK: &str = "Copy link";
pub const MORE: &str = "More";
pub const PASTE_LINK: &str = "Paste a new link";

// The list
pub const ALL: &str = "All";
pub const RUNNING: &str = "Running";
pub const WAITING: &str = "Waiting";
pub const NEEDS_YOU: &str = "Needs you";
pub const FINISHED: &str = "Finished";
pub const FIND: &str = "Find";
pub const NAME: &str = "Name";
pub const PROGRESS: &str = "Progress";
pub const SPEED: &str = "Speed";
pub const LEFT: &str = "Left";
pub const SIZE: &str = "Size";
pub const STATE: &str = "State";
pub const ADDED: &str = "Added";
pub const PAUSED: &str = "Paused";
pub const HERE: &str = "Here";
pub const NOT_THERE: &str = "Moved or deleted";
pub const CHECKED: &str = "Checked";
pub const UNKNOWN_SIZE: &str = "Unknown size";
pub const EMPTY_TITLE: &str = "No downloads yet";
pub const EMPTY: &str = "Copy a link and press Ctrl V here, or press the button. ZDM takes it from there.";
pub const ALL_HERE: &str = "Everything is here";
pub const ALL_HERE_SUB: &str = "All your downloads have finished.";
pub const SHOW_FINISHED: &str = "Show finished";
pub const NONE_FOUND: &str = "Nothing here";
pub const NONE_FOUND_SUB: &str = "No download fits what you chose or wrote.";

// The summary
pub const SUMMARY: &str = "Summary";
pub const SHOW_SUMMARY: &str = "Show the summary";
pub const DOCK_SIDE: &str = "Show the summary on the side";
pub const DOCK_BOTTOM: &str = "Show the summary at the bottom";
pub const DOCK_OFF: &str = "Hide the summary";
pub const GENERAL: &str = "General";
pub const PIECES: &str = "Pieces";
pub const CONNECTIONS: &str = "Connections";
pub const TIME_LEFT: &str = "Time left";
pub const AVERAGE: &str = "Average";
pub const FILE_LINK: &str = "File link";
pub const CAN_RESUME: &str = "Can resume";
pub const CHECKSUM: &str = "Checksum";
pub const YES: &str = "Yes";
pub const NO: &str = "No, it starts again";
pub const CHECK_LATER: &str = "SHA-256, checked at the end";
pub const CHECK_GOOD: &str = "SHA-256, it matches";
pub const CHECK_NONE: &str = "None given";
pub const ARRIVING: &str = "Arriving now";
pub const TO_COME: &str = "To come";
pub const NO_PIECES: &str = "The site didn’t say how large the file is, so there are no pieces to show.";

// One download
pub const WHOLE_FILE: &str = "The whole file";
pub const DETAILS: &str = "Details";
pub const WHEN_IT_ARRIVES: &str = "When it arrives";
pub const CHECK_FILE: &str = "Check the file";
pub const CHECK_ON: &str = "With the SHA-256 you gave";
pub const CHECK_OFF: &str = "No checksum was given";
pub const ON: &str = "On";
pub const OFF: &str = "Off";
pub const TWO_MINUTES_AGO: &str = "2 min ago";
pub const NOW: &str = "Now";

pub const NOT_BEGUN: &str = "Not begun yet";
pub const NOT_BEGUN_SUB: &str =
    "When it begins, ZDM cuts the file in parts and fetches them at the same time.";

// When something goes wrong
pub const NO_FOLDER: &str = "The folder can’t be shown. It may have been moved or deleted.";
pub const NO_PAGE: &str = "The page can’t be opened. Copy the link and paste it in your browser.";
pub const NOT_SAVED: &str = "Your choice works now, but it can’t be saved for next time. Is the disk full?";
pub const NO_ENGINE: &str = "Your downloads can’t be shown right now";
pub const NO_ENGINE_SUB: &str =
    "ZDM couldn’t read its list. Your files are where they were. Close ZDM and start it again. The reason:";

// Dialogs
pub const LINK: &str = "Link";
pub const LINK_HINT: &str = "https://";
pub const LOOKING: &str = "Asking the site…";
pub const ANYWAY: &str = "You can add it all the same.";
pub const FOUND: &str = "Found";
pub const RESUMABLE: &str = "can be paused and resumed";
pub const NOT_RESUMABLE: &str = "can’t be resumed after a pause";
pub const CATEGORY: &str = "Category";
pub const SAVE_TO: &str = "Save to";
pub const CHOOSE_FOLDER: &str = "Choose a folder";
pub const START: &str = "Start";
pub const CHECKSUM_HINT: &str = "SHA-256, optional";
pub const CHECKSUM_BAD: &str = "A SHA-256 has 64 letters and digits, 0 to 9 and a to f.";
pub const ONE_CONNECTION: &str = "One connection. Slow but gentle.";
pub const NOT_SPLIT: &str = "This site sends the file in one piece.";
pub const REMOVE_ONE: &str = "Remove the download";
pub const NEW_LINK_TITLE: &str = "The link has expired";
pub const NEW_LINK_SUB: &str = "Sites often give links that work for a few hours only.";
pub const NEW_LINK: &str = "New link";
pub const GO_ON: &str = "Go on";

// Settings
pub const MODE: &str = "Mode";
pub const LIGHT_OR_DARK: &str = "Light or dark";
pub const LIGHT_OR_DARK_SUB: &str = "Follows the computer unless you choose.";
pub const AUTOMATIC: &str = "Automatic";
pub const DARK: &str = "Dark";
pub const LIGHT: &str = "Light";
pub const AT_NIGHT: &str = "At night";
pub const BY_DAY: &str = "By day";

pub fn of(part: &str, all: &str) -> String {
    format!("{part} of {all}")
}

pub fn from(size: &str, site: &str) -> String {
    format!("{size} from {site}")
}

pub fn counted(label: &str, count: usize) -> String {
    format!("{label}, {count}")
}

fn s(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// "4 running, all done in about 6 minutes. 1 needs you."
pub fn overview(running: usize, seconds: Option<u64>, needs_you: usize) -> String {
    let running = match (running, seconds) {
        (0, _) => format!("{NOTHING_RUNS}."),
        (n, Some(seconds)) => format!("{n} running, all done in about {}.", long_time(seconds)),
        (n, None) => format!("{n} running."),
    };
    match needs_you {
        0 => running,
        1 => format!("{running} 1 needs you."),
        n => format!("{running} {n} need you."),
    }
}

/// "6 minutes"
pub fn long_time(seconds: u64) -> String {
    let (value, unit) = format::left(seconds);
    let one = value == "1";
    match unit {
        SECONDS => format!("{value} second{}", if one { "" } else { "s" }),
        MINUTES if !value.contains(' ') => format!("{value} minute{}", if one { "" } else { "s" }),
        HOURS => format!("{value} hour{}", if one { "" } else { "s" }),
        _ => format!("{value} {unit}"),
    }
}

pub fn time_left(seconds: u64) -> String {
    format!("{} left", long_time(seconds))
}

pub fn ready_at(clock: &str) -> String {
    format!("Ready at {clock}")
}

pub fn ready_tomorrow(clock: &str) -> String {
    format!("Ready tomorrow, {clock}")
}

pub fn ready_on(day: &str, clock: &str) -> String {
    format!("Ready {day}, {clock}")
}

pub fn files(count: usize, size: &str) -> String {
    format!("{count} file{}, {size}.", s(count))
}

pub fn chosen(count: usize) -> String {
    format!("{count} chosen")
}

pub fn together(size: &str) -> String {
    format!("{size} together")
}

pub fn copy_links(count: usize) -> String {
    if count == 1 { COPY_LINK.into() } else { format!("Copy {count} links") }
}

/// "Pause", or "Pause 3" when several are chosen.
pub fn several(action: &str, count: usize) -> String {
    if count == 1 { action.into() } else { format!("{action} {count}") }
}

pub fn limit(speed: &str) -> String {
    format!("Limited to {speed}")
}

pub fn square_is(size: &str) -> String {
    format!("One square is {size}")
}

pub fn why_parts(count: usize) -> String {
    if count == 0 {
        return NOT_BEGUN_SUB.into();
    }
    format!(
        "ZDM cut this file in {count} part{} and fetches them at the same time, one connection each. A slow part gets help from one that is done.",
        s(count)
    )
}

pub fn parts(count: usize) -> String {
    if count == 0 {
        return NOT_BEGUN.into();
    }
    format!("{count} part{}", s(count))
}

pub fn each_over(parts: usize, site: &str) -> String {
    if parts == 0 {
        NOT_BEGUN_SUB.into()
    } else if parts == 1 {
        format!("Over one connection to {site}")
    } else {
        format!("Each over its own connection to {site}")
    }
}

pub fn at_work(working: usize, done: usize) -> String {
    format!("{working} at work, {done} done. Slow parts were split to go faster.")
}

pub fn fastest(fast: &str, slow: &str) -> String {
    format!("Fastest {fast}, slowest {slow}")
}

pub fn squares(here: usize, all: usize, two_rows: bool) -> String {
    let rows = if two_rows { " Two rows are one part." } else { "" };
    format!("{here} of {all} squares are here.{rows}")
}

pub fn range(from: &str, to: &str) -> String {
    format!("{from} to {to}")
}

pub fn on_average(speed: &str) -> String {
    format!("{speed} on average")
}

pub fn arrive_together(parts: u8, each: Option<String>) -> String {
    match (parts, each) {
        (1, _) => ONE_CONNECTION.into(),
        (n, Some(each)) => format!("{n} parts arrive together, about {each} each."),
        (n, None) => format!("{n} parts arrive together."),
    }
}

pub fn remove_title(name: &str) -> String {
    format!("Remove {name}?")
}

pub fn remove_many(count: usize) -> String {
    format!("{count} downloads")
}

pub fn remove_button(count: usize) -> String {
    if count == 1 { REMOVE_ONE.into() } else { format!("Remove {count} downloads") }
}

/// What removing takes away: unfinished ones, what of them is here, and whether there are finished ones too.
pub fn remove_sub(unfinished: usize, here: Option<&str>, finished: usize) -> String {
    let lost = match (unfinished, here) {
        (0, _) => String::new(),
        (1, _) if finished == 0 => "It isn’t finished.".to_string(),
        (1, _) => "One isn’t finished.".to_string(),
        (n, _) => format!("{n} aren’t finished."),
    };
    let lost = match here {
        Some(here) if unfinished > 0 => format!("{lost} The {here} that are here will be deleted."),
        _ => lost,
    };
    match finished {
        0 => lost,
        _ if unfinished > 0 => format!("{lost} Finished files stay unless you delete them too."),
        1 => "It leaves the list. The file stays where it is unless you delete it too.".into(),
        _ => "They leave the list. The files stay where they are unless you delete them too.".into(),
    }
}

pub const REMOVE_ARRIVED: &str = "It has just finished. It leaves the list, and the file stays where it is.";

/// The switch for finished files.
pub fn also_delete(files: usize, size: &str) -> String {
    if files == 1 {
        format!("Also delete the finished file, {size}")
    } else {
        format!("Also delete the {files} finished files, {size}")
    }
}

pub fn themes(count: usize) -> String {
    format!("One look for the night, one for the day. {count} to choose from.")
}

pub fn problem_short(problem: Option<&Problem>) -> &'static str {
    match problem {
        Some(Problem::LinkExpired) => "Link expired",
        Some(Problem::Changed) => "File changed",
        Some(Problem::NoSpace { .. }) => "Disk full",
        Some(Problem::WrongChecksum) => "Wrong file",
        Some(Problem::Unreachable) => "No answer",
        Some(Problem::SignIn) => "Not connected",
        Some(Problem::Other { .. }) | None => "Stopped",
    }
}

pub fn problem(problem: &Problem) -> String {
    match problem {
        Problem::LinkExpired => {
            "The link no longer works. Paste a new one for the same file to go on.".into()
        }
        Problem::Changed => "The file on the site is another one than when this began.".into(),
        Problem::NoSpace { needed, free } => {
            format!(
                "The disk is too full. It needs {}, and {} are free.",
                format::size(*needed),
                format::size(*free)
            )
        }
        Problem::WrongChecksum => "This file isn’t what the site promised. Don’t open it.".into(),
        Problem::Unreachable => "The site didn’t answer after several tries.".into(),
        Problem::SignIn => "Connect to its server under Servers, and it goes on by itself.".into(),
        Problem::Other { message } => message.clone(),
    }
}

// Servers
pub const ONLY_WEB: &str = "ZDM takes only links that begin with http:// or https:// from outside.";
pub const SERVERS: &str = "Servers";
pub const ADD_SERVER: &str = "Add a server";
pub const EDIT_SERVER: &str = "Edit the server";
pub const EDIT: &str = "Edit";
pub const REMOVE_SERVER: &str = "Remove the server";
pub const NO_SERVERS: &str = "No servers yet";
pub const NO_SERVERS_SUB: &str = "Add one of your own to see its files here, over SSH, WebDAV, S3 or FTPS.";
pub const CONNECT: &str = "Connect";
pub const DISCONNECT: &str = "Disconnect";
pub const CONNECTED: &str = "Connected";
pub const CONNECTING: &str = "Connecting…";
pub const NOT_CONNECTED: &str = "Not connected";
pub const NOT_OPEN: &str = "Not open";
pub const NOT_OPEN_SUB: &str = "Connect to see its files.";
pub const OPEN_FILES: &str = "Open files";
pub const KIND: &str = "Kind";
pub const SIGNS_IN_AS: &str = "Signs in as";
pub const OPEN_DAV: &str = "WebDAV, not encrypted";
pub const ADDRESS_BAD_FTP: &str = "An address like ftps://ftp.example.org. ZDM doesn’t speak FTP without encryption: everybody on the way could read your password.";
pub const SERVER_SUB_FTP: &str = "FTP with encryption (TLS), as most web hosts have it.";
pub const ACCESS_KEY: &str = "Access key";
pub const SECRET_KEY: &str = "Secret key";
pub const ADDRESS_BAD_S3: &str =
    "The address with https, like https://s3.example.org/bucket. Without a bucket it shows all of them.";
pub const SERVER_SUB_S3: &str =
    "For Amazon, Backblaze, Hetzner, MinIO and others. The secret key itself is never sent.";
pub const NOT_ENCRYPTED: &str =
    "Without https others on the network can read your password and files. Use it only at home.";
pub const ADDRESS_BAD_DAV: &str =
    "The whole address, like https://nas.example.org/dav, without name or password in it.";
pub const SERVER_SUB_DAV: &str = "For Nextcloud and storage boxes. They show this address in their settings.";
pub const CHANGED: &str = "Changed";
pub const MODE_COLUMN: &str = "Mode";
pub const OPENING: &str = "Opening…";
pub const EMPTY_FOLDER: &str = "Empty folder";
pub const EMPTY_FOLDER_SUB: &str = "There is nothing in here.";
pub const FOLDER_ABOVE: &str = "Folder above";
pub const LOOK_AGAIN: &str = "Refresh";
pub const OPTIONAL: &str = "Optional";
pub const ADDRESS: &str = "Address";
pub const ADDRESS_BAD: &str = "Only the name or number of the server, like files.example.org.";
pub const PORT: &str = "Port";
pub const SIGN_IN_WITH: &str = "Sign in with";
pub const PASSWORD: &str = "Password";
pub const KEY_FILE: &str = "Key file";
pub const KEY_AGENT: &str = "SSH agent";
pub const KEY_AGENT_SUB: &str = "Uses the keys that the SSH agent of this computer holds.";
pub const USER_NAME: &str = "User name";
pub const KEY_WORDS: &str = "Password of the key";
pub const ONLY_IF_LOCKED: &str = "Only if the key has one";
pub const AS_BEFORE: &str = "As before";
pub const CHOOSE_KEY: &str = "Choose the key file";
pub const REMEMBER: &str = "Remember it";
pub const REMEMBER_SUB: &str = "In this computer’s own password store, never in a file.";
pub const SERVER_SUB: &str = "Before it signs in, ZDM shows you the key of a new server.";
pub const SIGN_IN: &str = "Sign in";
pub const NOT_ACCEPTED: &str = "That one wasn’t accepted.";
pub const NEEDS_PASSWORD: &str = "Needs a password";
pub const NOT_KEPT: &str =
    "This computer has no password store that ZDM can use. You will be asked again next time.";
pub const NOT_FORGOTTEN: &str = "The password store didn’t answer. A password may still be in it.";
pub const SERVERS_LOST: &str =
    "The list of servers can’t be read. The old file was put aside, and the list begins empty.";
pub const TRUST: &str = "Is this the right server?";
pub const CERT_NEW: &str = "Is this your own server?";
pub const CERT_WHERE: &str = "Your NAS shows the SHA-256 fingerprint of its certificate in its settings. ZDM remembers it, and warns you if it ever changes. Nothing was sent.";
pub const CERT_YES: &str = "It is mine, and it matches";
pub const CERT_CHANGED: &str = "This server’s certificate has changed";
pub const TRUST_WHERE: &str = "Whoever runs the server can tell you its fingerprint. ZDM remembers it, and warns you if it ever changes.";
pub const IT_MATCHES: &str = "It matches, connect";
pub const KEY_CHANGED: &str = "This server’s key has changed";
pub const KEY_CHANGED_SUB: &str = "The server was set up again, or someone is standing between you and it. Ask whoever runs it first. Nothing was sent.";
pub const KEY_BEFORE: &str = "Before";
pub const KEY_NOW: &str = "Now";
pub const TRUST_NEW: &str = "I know why, trust the new one";
pub const DONT_CONNECT: &str = "Don’t connect";
pub const REMOVE_SERVER_SUB: &str =
    "Its address and password are forgotten here. Nothing on the server changes.";

pub fn servers_saved(all: usize, open: usize) -> String {
    format!("{all} saved, {open} open. Passwords stay in this computer’s own password store.")
}

pub fn connected_as(user: &str, host: &str) -> String {
    format!("{user} on {host}")
}

pub fn sign_in_to(name: &str) -> String {
    format!("Sign in to {name}")
}

pub fn cert_sub(host: &str) -> String {
    format!(
        "Nobody vouches for the certificate of {host}. That is usual for a NAS at home. On the internet it is a sign that somebody stands between you and it."
    )
}

pub fn trust_sub(host: &str) -> String {
    format!("{host} is new to this computer. Compare its fingerprint before you sign in.")
}

pub const FILES: &str = "Files";
pub const TERMINAL: &str = "Terminal";
pub const NEW_TERMINAL: &str = "New terminal";
pub const TERMINAL_OVER: &str = "This terminal has ended.";
#[cfg(target_os = "macos")]
pub const TERMINAL_KEYS: &str = "Copy with Cmd+C, paste with Cmd+V. Shift+Page Up shows what is past.";
#[cfg(not(target_os = "macos"))]
pub const TERMINAL_KEYS: &str =
    "Copy with Ctrl+Shift+C, paste with Ctrl+Shift+V. Shift+Page Up shows what is past.";
pub const STATUS: &str = "Status";
pub const DOCKER: &str = "Docker";
pub const READING: &str = "Reading…";
pub const NO_STATUS: &str = "No status here";
pub const NO_STATUS_SUB: &str = "ZDM can read it only on Linux servers.";
pub const PROCESSOR: &str = "Processor";
pub const PROCESSOR_AVERAGE: &str = "CPU, average";
pub const MEMORY: &str = "Memory";
pub const NETWORK: &str = "Network";
pub const RUNNING_FOR: &str = "Running for";
pub const DISKS: &str = "Disks";
pub const TASKS: &str = "Busiest tasks";
pub const TASK: &str = "Task";
pub const USER: &str = "User";
pub const DOCKER_CLOSED: &str = "Docker doesn’t answer";
pub const DOCKER_NOT_ALLOWED: &str = "Your user may not use Docker on this server.";
pub const NO_DOCKER: &str = "No Docker here";
pub const NO_DOCKER_SUB: &str = "This server doesn’t have it, or it isn’t where programs usually are.";
pub const NO_CONTAINERS: &str = "No containers";
pub const IMAGE: &str = "Image";
pub const SINCE: &str = "Since";
pub const PORTS: &str = "Ports";
pub const CONTAINER_RUNS: &str = "Running";
pub const CONTAINER_RESTARTS: &str = "Keeps restarting";
pub const CONTAINER_PAUSED: &str = "Paused";
pub const CONTAINER_STOPPED: &str = "Stopped";

pub fn cores(count: usize, load: f32) -> String {
    let cores = if count == 1 { "core" } else { "cores" };
    format!("{count} {cores}, load {load:.1}")
}

pub fn sent_speed(speed: &str) -> String {
    format!("Coming in. {speed} going out")
}

pub fn containers(all: usize, running: usize) -> String {
    let containers = if all == 1 { "container" } else { "containers" };
    format!("{all} {containers}, {running} running")
}

pub const SPACE_USED: &str = "Space used";
pub const COUNTING: &str = "Counting…";
pub const COUNT_AGAIN: &str = "Count again";
pub const SPACE_HINT: &str =
    "Double-click a folder to look into it. Other disks inside of a folder are not counted.";
pub const LOG: &str = "Log";
pub const START_IT: &str = "Start";
pub const STOP_SUB: &str = "What it does ends at once. You can start it again here.";

pub fn space_of(size: &str, closed: usize) -> String {
    match closed {
        0 => format!("{size} in here"),
        1 => format!("{size} in here. One folder is closed to you and isn’t counted"),
        n => format!("{size} in here. {n} folders are closed to you and aren’t counted"),
    }
}

pub fn log_of(name: &str) -> String {
    format!("Log of {name}")
}

pub fn stop_title(name: &str) -> String {
    format!("Stop {name}?")
}

pub const TONIGHT: &str = "Tonight";
pub const SENDING: &str = "Sending…";
pub const START_WHEN: &str = "Start";
pub const ADD_LINK_FAR: &str = "Add a link";
pub const FAR_SUB: &str = "The server gets the file by itself. Your computer can be off.";
pub const DOWNLOAD_TO: &str = "Download to";
pub const CHOOSE_ONE: &str = "Choose a folder of the server.";
pub const NO_FOLDERS: &str = "This server shows you no folder.";
pub const ANOTHER_DIALOG: &str = "Something else is open in ZDM. Finish that first.";
pub const SENT_FAR: &str = "Your server does the rest. Its page shows how far it is.";

pub fn far_title(name: &str) -> String {
    format!("Download to {name}")
}

pub fn goes_to(folder: &str) -> String {
    format!("Goes to {folder}")
}

pub const INVITATION: &str = "Invitation";
pub const INVITATION_SUB: &str = "This computer gets a key of its own for this server. You need no password, and the invitation works once.";
pub const INVITATION_USED: &str = "This invitation was used already, or it is too old. Ask for a new one.";

pub fn invited_to(host: &str, user: &str) -> String {
    format!("To {host}, as {user}")
}

pub const IMPORT: &str = "From FileZilla";
pub const IMPORT_TITLE: &str = "Bring in FileZilla’s sites";
pub const IMPORT_SUB: &str =
    "Passwords go to the password store of this computer. Nothing is changed in FileZilla.";
pub const CHOOSE_SITES: &str = "Choose sitemanager.xml, or what FileZilla has exported";
pub const FILEZILLA_FILES: &str = "FileZilla";
pub const NOT_FILEZILLA: &str = "This isn’t a file with FileZilla’s sites";
pub const NO_FILE: &str = "No file chosen";
pub const CHOOSE_FILE: &str = "Choose a file";
pub const ANOTHER_FILE: &str = "Another file";
pub const READY: &str = "Ready";
pub const SKIPPED: &str = "Skipped";
pub const NO_SITES: &str = "There are no sites in it.";
pub const SITES_READY_SUB: &str = "FTP only with encryption, also where FileZilla goes without";
pub const SITES_LOCKED_SUB: &str = "FileZilla locked it with a master password";
pub const SITES_ASK_SUB: &str = "FileZilla doesn’t have it either";
pub const SITES_KNOWN_SUB: &str = "The same address and user";
pub const SITES_SKIPPED_SUB: &str = "No encryption, no user, or a kind of server ZDM doesn’t know";

fn sites(count: usize, one: &str, many: &str) -> String {
    if count == 1 { format!("1 {one}") } else { format!("{count} {many}") }
}

pub fn sites_ready(count: usize) -> String {
    sites(count, "site can be added", "sites can be added")
}

pub fn sites_ask(count: usize) -> String {
    sites(count, "of these will ask for its password", "of these will ask for their password")
}

pub fn sites_known(count: usize) -> String {
    sites(count, "is here already", "are here already")
}

pub fn sites_skipped(count: usize) -> String {
    sites(count, "can’t be added", "can’t be added")
}

pub fn add_servers(count: usize) -> String {
    match count {
        0 => "Add".into(),
        count => format!("Add {}", sites(count, "server", "servers")),
    }
}

pub fn servers_added(count: usize) -> String {
    format!("{} added.", sites(count, "server", "servers"))
}

pub const SYNC: &str = "Sync";
pub const SYNC_SUB: &str = "Choose two folders and look first. Nothing is touched until you press Sync.";
pub const LOOK: &str = "Look";
pub const COMPARING: &str = "Comparing…";
pub const NOT_COMPARED: &str = "The folders couldn’t be compared";
pub const BOTH_SAME: &str = "Both folders are the same";
pub const THIS_COMPUTER: &str = "This computer";
pub const DIRECTION: &str = "Direction";
pub const TO_SERVER: &str = "To the server";
pub const FROM_SERVER: &str = "From the server";
pub const SYNC_HERE_HINT: &str = "A folder on this computer";
pub const SYNC_THERE_HINT: &str = "/folder/on/the/server";
pub const WHOLE_PATH: &str = "Write the whole path of the folder on this computer";
pub const DELETE_ONLY_THERE: &str = "Delete what is only on the server";
pub const BY_SIZE: &str = "Compare by size only";
pub const LEAVE_OUT: &str = "Leave out .git and node_modules";
pub const WOULD_CHANGE: &str = "What would change";
pub const FILE: &str = "File";
pub const DIFFERENCE: &str = "Difference";
pub const THERE_NOW: &str = "There now";
pub const HERE_NOW: &str = "Here now";
pub const AFTER: &str = "After";
pub const WHAT_HAPPENS: &str = "What happens";
pub const NONE: &str = "None";
pub const SEND: &str = "Send";
pub const GET: &str = "Get";
pub const KEEP: &str = "Keep";
pub const KEPT: &str = "Kept";
pub const SYNC_NEW: &str = "New";
pub const NEWER_HERE: &str = "Newer here";
pub const NEWER_THERE: &str = "Newer there";
pub const OLDER_HERE: &str = "Older here";
pub const OLDER_THERE: &str = "Older there";
pub const OTHER_SIZE: &str = "Another size";
pub const ONLY_THERE: &str = "Only on the server";
pub const IN_THE_WAY: &str = "A folder or link is in its place";
pub const NAME_NOT_HERE: &str = "Its name can’t be used here";
pub const DELETE_NOTHING: &str = "Go on, but delete nothing";
pub const NO_BIN: &str = "They are deleted on the server at once. Servers have no bin.";
pub const SYNC_STOPPED: &str = "The sync was stopped. What was done stays.";

fn count_files(count: usize) -> String {
    if count == 1 { "1 file".into() } else { format!("{count} files") }
}

pub fn same_files(count: usize) -> String {
    format!("{} compared. Nothing needs to be done.", count_files(count))
}

/// "4 files go up, 1 is deleted, 1 stays as it is"
pub fn sync_sum(send: usize, delete: usize, keep: usize, down: bool) -> String {
    let one =
        |count: usize, one: &str, many: &str| format!("{count} {}", if count == 1 { one } else { many });
    let go = if down { ("comes here", "come here") } else { ("goes up", "go up") };
    let mut all = Vec::new();
    if send > 0 {
        all.push(format!("{} {}", count_files(send), if send == 1 { go.0 } else { go.1 }));
    }
    if delete > 0 {
        all.push(one(delete, "is deleted", "are deleted"));
    }
    if keep > 0 {
        all.push(one(keep, "stays as it is", "stay as they are"));
    }
    all.join(", ")
}

pub fn sync_rest(size: Option<String>, same: usize) -> String {
    let same = if same == 1 { "1 file is".into() } else { format!("{same} files are") };
    let size = size.map_or(String::new(), |size| format!("{size} in total. "));
    format!("{size}{same} already the same.")
}

pub fn sync_title(send: usize, delete: usize) -> String {
    if send == 0 {
        format!("Delete {}?", count_files(delete))
    } else {
        format!("Send {} and delete {delete}?", count_files(send))
    }
}

pub fn sync_and_delete(count: usize) -> String {
    format!("Sync and delete {count}")
}

pub fn syncing(at: usize, count: usize) -> String {
    if count <= 1 { "Syncing".into() } else { format!("Syncing {at} of {count}") }
}

pub fn not_synced(name: &str, count: usize, why: &str) -> String {
    match count {
        1 => format!("{name} wasn’t synced. {why}."),
        count => format!("{count} things weren’t synced, {name} first. {why}."),
    }
}

pub const UPLOAD: &str = "Upload";
pub const CHOOSE_UPLOAD: &str = "Choose files to upload";
pub const NEW_FOLDER: &str = "New folder";
pub const MAKE_FOLDER: &str = "Make the folder";
pub const RENAME: &str = "Rename";
pub const NAME_BAD: &str = "A name can’t have a / in it.";
pub const DELETE_THERE: &str = "Delete";
pub const DELETE_SUB_FTP: &str =
    "It is deleted on the server at once. This can’t be undone. Over FTP only empty folders can go.";
pub const DELETE_SUB: &str =
    "It is deleted on the server at once, folders with everything in them. This can’t be undone.";
pub const REPLACE: &str = "Replace";
pub const LEAVE_THEM: &str = "Leave them, send the rest";
pub const ALREADY_SUB: &str = "Replacing writes over what is on the server. This can’t be undone.";
pub const STOP: &str = "Stop";
pub const STOPPING: &str = "Stopping…";
pub const UPLOAD_STOPPED: &str = "The upload was stopped. Files that had arrived stay on the server.";
pub const DISCONNECTED: &str = "Disconnected.";
pub const LET_GO: &str = "Let go to upload";

pub fn they_go_to(folder: &str) -> String {
    format!("They go to {folder}")
}

pub fn uploading(at: usize, count: usize) -> String {
    if count == 1 { "Uploading".into() } else { format!("Uploading {at} of {count}") }
}

pub fn things(count: usize) -> String {
    format!("{count} things")
}

pub fn delete_title(name: &str) -> String {
    format!("Delete {name}?")
}

pub fn already_there(count: usize) -> String {
    if count == 1 { "One file is already there".into() } else { format!("{count} files are already there") }
}

pub fn and_more(count: usize) -> String {
    format!("and {count} more")
}

pub fn not_sent(name: &str, count: usize, why: &str) -> String {
    match count {
        1 => format!("{name} wasn’t sent. {why}."),
        count => format!("{count} files weren’t sent, {name} first. {why}."),
    }
}

/// What an upload can't take along.
pub fn left_out(count: usize, more: bool) -> String {
    let mut says = match count {
        0 => String::new(),
        1 => "One thing is left out: a link, or something that can’t be read.".into(),
        count => format!("{count} things are left out: links, or what can’t be read."),
    };
    if more {
        says += if says.is_empty() { "" } else { " " };
        says += "There were more files than ZDM takes at once.";
    }
    says
}

pub fn kind_of(kind: Protocol) -> &'static str {
    match kind {
        Protocol::Sftp => "SFTP",
        Protocol::Dav | Protocol::OpenDav => "WebDAV",
        Protocol::S3 => "S3",
        Protocol::Ftps => "FTPS",
    }
}

pub fn encrypted(kind: Protocol) -> String {
    format!("{}, encrypted", kind_of(kind))
}

pub fn copy_paths(count: usize) -> String {
    if count == 1 { "Copy the path".into() } else { format!("Copy {count} paths") }
}

/// After files of a server were put in the list.
pub fn files_added(failed: usize, all: usize, closed: usize, more: bool) -> String {
    let good = all - failed;
    let mut says = match good {
        0 if failed == 0 => "There are no files in there.".to_string(),
        1 => "1 download added.".into(),
        good => format!("{good} downloads added."),
    };
    if failed > 0 {
        says += &format!(" {failed} can’t be saved here.");
    }
    match closed {
        0 => {}
        1 => says += " One folder can’t be read.",
        closed => says += &format!(" {closed} folders can’t be read."),
    }
    if more {
        says += " There were more than ZDM takes at once.";
    }
    says
}

pub fn more_files(count: usize) -> String {
    format!("And {count} more that are not shown.")
}

pub fn server_problem(problem: &ServerProblem) -> String {
    match problem {
        ServerProblem::NewKey { .. } => "New server: its key has to be checked".into(),
        ServerProblem::KeyChanged { .. } => "Its key has changed".into(),
        ServerProblem::Refused => "The server didn’t accept the sign-in".into(),
        ServerProblem::KeyLocked { .. } => "The key needs its password".into(),
        ServerProblem::KeyUnreadable(why) => format!("The key file can’t be used: {why}"),
        ServerProblem::NoAgent => "No SSH agent is running on this computer".into(),
        ServerProblem::SecondStep => "The server asks for a second step, which ZDM can’t do yet".into(),
        ServerProblem::Unreachable(why) => format!("The server can’t be reached: {why}"),
        ServerProblem::NotFound => "This folder is not there".into(),
        ServerProblem::NotAllowed => "You are not allowed to do this".into(),
        ServerProblem::Exists => "Something with this name is already there".into(),
        ServerProblem::Here(why) => format!("The file on this computer: {why}"),
        ServerProblem::Stopped => "Stopped".into(),
        ServerProblem::Other(why) => format!("The server said: {why}"),
    }
}
