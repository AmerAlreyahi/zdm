//! Every word the window says, in one place, so that other languages can follow.
use zdm_protocol::Problem;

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
        Problem::Other { message } => message.clone(),
    }
}
