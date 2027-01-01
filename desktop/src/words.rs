//! Every word the window says, in one place, so that other languages can follow.
use zdm_protocol::Problem;
use zdm_servers::{Problem as ServerProblem, Protocol};

use crate::format::Left;
use crate::{format, lang};

/// A text of `lang/en.ftl` with something to fill in: `say!("goes-to-folder", folder)`.
macro_rules! say {
    ($id:expr $(, $name:ident $(= $value:expr)?)* $(,)?) => {{
        #[allow(unused_mut, reason = "some have nothing to fill in")]
        let mut args = fluent_bundle::FluentArgs::new();
        $(args.set(stringify!($name), say!(@ $name $(= $value)?));)*
        lang::filled($id, &args)
    }};
    (@ $name:ident) => { $name };
    (@ $name:ident = $value:expr) => { $value };
}

/// Each is a text of `lang/en.ftl`, where `ADD_LINK` is called `add-link`.
macro_rules! words {
    ($($(#[$about:meta])* $name:ident,)*) => {$(
        $(#[$about])*
        #[allow(non_snake_case, reason = "it stands for one text, as a constant would")]
        pub fn $name() -> &'static str {
            lang::text(stringify!($name))
        }
    )*};
}

words! {
    APP,
    LANGUAGE,
    LANGUAGE_SUB,
    LANGUAGE_OF_COMPUTER,
    LINK_EXPIRED,
    FILE_CHANGED,
    DISK_FULL,
    WRONG_FILE,
    NO_ANSWER,
    STOPPED,
    ADD,
    COMMA,

    FULL_NAME,
    KB,
    MB,
    GB,
    TB,
    KB_S,
    MB_S,
    GB_S,
    SECONDS,
    MINUTES,
    HOURS,
    DAYS,
    TODAY,
    YESTERDAY,
}

/// "Today, 14:02". The comma isn't the same everywhere.
pub fn both(first: &str, second: &str) -> String {
    say!("both", first = first, second = second)
}

/// One after another. Chinese and Japanese put no space between them.
fn sentences(says: Vec<String>) -> String {
    says.join(" ").replace("。 ", "。")
}

/// "Black and gold"
pub fn theme(key: &str) -> String {
    lang::filled(&format!("theme-{key}"), &Default::default())
}

/// 0 is January.
fn month(n: u32) -> String {
    say!(&format!("month-{}", n + 1))
}

/// "25 December". Each language has its own order.
pub fn date_this_year(day: u32, month0: u32) -> String {
    say!("date-this-year", day = day, month = month(month0))
}

/// "25 December 2026". The year is text: some languages would write it with a comma in it.
pub fn date(day: u32, month0: u32, year: i32) -> String {
    say!("date", day = day, month = month(month0), year = year.to_string())
}

// The window

words! {
    SEARCH,
    MINIMISE,
    MAXIMISE,
    CLOSE,
    DOWNLOADS,
    SETTINGS,
    FOLD,
    UNFOLD,
    NO_LIMIT,
    NOTHING_RUNS,
    // Kinds of file
    PROGRAMS,
    ARCHIVES,
    VIDEO,
    MUSIC,
    DOCUMENTS,
    PROGRAM,
    ARCHIVE,
    DOCUMENT,
    DISK_IMAGE,
    FOLDER,
    // Buttons
    ADD_LINK,
    PAUSE,
    RESUME,
    PAUSE_ALL,
    RESUME_ALL,
    TRY_AGAIN,
    REMOVE,
    CANCEL,
    DOWNLOAD,
    OPEN,
    // To the browser and other starts
    IS_CLOSING,
    NOT_UNDERSTOOD,
    NO_SUCH_DOWNLOAD,
}

pub fn no_queue(name: &str) -> String {
    say!("no-queue-called", name)
}

words! {
    NOT_RUNNING,
    // Many links
    ADD_MANY_SHORT,
    ADD_MANY,
    LINKS_LINES,
    LINKS_SERIES,
    MISSING,
    BY_KIND,
    QUEUE,
    QUEUES,
    QUEUE_EMPTY,
    QUEUE_EMPTY_SUB,
    NO_QUEUE,
}

pub fn too_many(most: usize) -> String {
    say!("too-many", most)
}
pub fn queue_from(name: &str, from: &str) -> String {
    say!("queue-from", name, from)
}
pub fn add_downloads(count: usize) -> String {
    if count == 0 { ADD().into() } else { say!("add-count", count) }
}
pub fn found_together(count: usize, size: &str) -> String {
    say!("found-together", count, size)
}
pub fn not_added(failed: usize, all: usize) -> String {
    say!("not-added", failed, all)
}
// Queues
/// 0 is Monday.
pub fn weekday(n: usize) -> String {
    say!(&format!("weekday-{}", n + 1))
}

words! {
    WEEKDAYS,
    WEEKENDS,
    START_NOW,
    ADD_QUEUE,
    NEW_QUEUE,
    EDIT_QUEUE,
    DELETE_QUEUE,
    QUEUE_NAME,
    STARTS,
    STOPS,
    AT_ONCE,
    DAYS_TITLE,
    NO_DAY,
    HOUR_BAD,
    SAVE,
    OUT_OF_QUEUE,
}

pub fn hours(from: &str, until: &str) -> String {
    if from == until { say!("whole-day") } else { say!("from-to", from, until) }
}
pub fn move_to(queue: &str) -> String {
    say!("move-to", queue)
}
pub fn downloads(count: usize) -> String {
    say!("downloads-count", count)
}
// Settings

words! {
    APPEARANCE,
    BROWSER,
    BROWSER_SUB,
    YOUR_BROWSERS,
    YOUR_BROWSERS_SUB,
    BROWSER_CALLED,
    EXTENSION,
    EXTENSION_SUB,
    NOT_WORKING,
    ADD_EXTENSION_SUB,
    OPEN_GUIDE,
    DOWNLOADS_SUB,
    SPEED_TITLE,
    SPEED_TITLE_SUB,
    SAVING,
    SAVING_SUB,
    APPEARANCE_SUB,
    GENERAL_SUB,
    LESS_MOVEMENT,
    LESS_MOVEMENT_SUB,
    GRADIENT,
    GRADIENT_SUB,
    THEMES,
    CONNECTIONS_EACH,
    CONNECTIONS_SUB,
    AT_ONCE_ALL,
    AT_ONCE_SUB,
    SPEED_LIMIT,
    LIMIT_SUB,
    LIMIT_BAD,
    NO_LIMIT_HINT,
    CHOOSE,
    SORT,
    SORT_SUB,
    // Rules for sites
    RULES,
    RULES_SUB,
    ADD_RULE,
    NEW_RULE,
    EDIT_RULE,
    DELETE_RULE,
    RULE_SUB,
    NO_RULES,
    RULE_EMPTY,
    SITE,
    SITE_SUB,
    SITE_BAD,
    AS_USUAL,
    RULE_FOLDER,
}

pub fn always_to(folder: &str) -> String {
    say!("always-to", folder)
}
pub fn always_connections(count: u8) -> String {
    say!("always-connections", count)
}
pub fn always_in(queue: &str) -> String {
    say!("always-in", queue)
}
// Updates

words! {
    UPDATES,
    RESTART_NOW,
    SEE_IT,
    LATER,
    FETCHING_UPDATE,
    GO_ON_AFTER,
    HOW_TO_UPDATE,
    LOOKING_FOR_UPDATE,
    NEWEST,
    LOOK_NOW,
    LOOK_FOR_UPDATES,
    ONCE_A_DAY,
    EVERY_DAY,
    NEWER_ZDM,
}

pub fn version(number: &str) -> String {
    format!("ZDM {number}")
}
pub fn update_ready(number: &str) -> String {
    say!("update-ready", number)
}
pub fn looked(when: &str) -> String {
    say!("looked", when)
}
// Beside the clock

words! {
    OPEN_ZDM,
    ADD_COPIED,
    QUIT,
}

pub fn tray(running: usize, speed: &str) -> String {
    say!("tray-says", running, speed)
}

words! {
    SHOW_FOLDER,
    OPEN_FOLDER,
    COPY,
    COPY_LINK,
    MORE,
    PASTE_LINK,
    // The list
    ALL,
    RUNNING,
    WAITING,
    NEEDS_YOU,
    FINISHED,
    FIND,
    NAME,
    PROGRESS,
    SPEED,
    LEFT,
    SIZE,
    STATE,
    ADDED,
    PAUSED,
    HERE,
    NOT_THERE,
    CHECKED,
    UNKNOWN_SIZE,
    EMPTY_TITLE,
    EMPTY,
    ALL_HERE,
    ALL_HERE_SUB,
    SHOW_FINISHED,
    NONE_FOUND,
    NONE_FOUND_SUB,
    // The summary
    SUMMARY,
    SHOW_SUMMARY,
    DOCK_SIDE,
    DOCK_BOTTOM,
    DOCK_OFF,
    GENERAL,
    PIECES,
    CONNECTIONS,
    TIME_LEFT,
    AVERAGE,
    FILE_LINK,
    CAN_RESUME,
    CHECKSUM,
    YES,
    NO,
    CHECK_LATER,
    CHECK_GOOD,
    CHECK_NONE,
    ARRIVING,
    TO_COME,
    NO_PIECES,
    // One download
    WHOLE_FILE,
    DETAILS,
    WHEN_IT_ARRIVES,
    CHECK_FILE,
    CHECK_ON,
    CHECK_OFF,
    ON,
    OFF,
    TWO_MINUTES_AGO,
    NOW,
    NOT_BEGUN,
    NOT_BEGUN_SUB,
    // When something goes wrong
    NO_FOLDER,
    NO_PAGE,
    NOT_SAVED,
    NO_ENGINE,
    NO_ENGINE_SUB,
    // Dialogs
    LINK,
    LINK_HINT,
    LOOKING,
    ANYWAY,
    FOUND,
    RESUMABLE,
    NOT_RESUMABLE,
    CATEGORY,
    SAVE_TO,
    CHOOSE_FOLDER,
    START,
    CHECKSUM_HINT,
    CHECKSUM_BAD,
    ONE_CONNECTION,
    NOT_SPLIT,
    REMOVE_ONE,
    NEW_LINK_TITLE,
    NEW_LINK_SUB,
    NEW_LINK,
    GO_ON,
    // Settings
    LIGHT_OR_DARK,
    LIGHT_OR_DARK_SUB,
    AUTOMATIC,
    DARK,
    LIGHT,
    AT_NIGHT,
    BY_DAY,
}

pub fn of(part: &str, all: &str) -> String {
    say!("part-of", part, all)
}

pub fn from(size: &str, site: &str) -> String {
    say!("size-from", size, site)
}

pub fn counted(label: &str, count: usize) -> String {
    say!("counted", label, count)
}

/// "4 running, all done in about 6 minutes. 1 needs you."
pub fn overview(running: usize, seconds: Option<u64>, needs_you: usize) -> String {
    let running = match (running, seconds) {
        (0, _) => say!("nothing-running"),
        (count, Some(seconds)) => say!("running-done", count, time = long_time(seconds)),
        (count, None) => say!("running-count", count),
    };
    if needs_you == 0 { running } else { format!("{running} {}", say!("need-you", count = needs_you)) }
}

/// "6 minutes"
pub fn long_time(seconds: u64) -> String {
    match format::left(seconds) {
        Left::Seconds(count) => say!("seconds-long", count),
        Left::Minutes(count) => say!("minutes-long", count),
        Left::Hours(count, 0) => say!("hours-long", count),
        Left::Hours(hours, minutes) => say!("hours-minutes", hours, minutes),
        Left::Days(count) => say!("days-long", count),
    }
}

pub fn time_left(seconds: u64) -> String {
    say!("time-is-left", time = long_time(seconds))
}

pub fn ready_at(clock: &str) -> String {
    say!("ready-at", clock)
}

pub fn ready_tomorrow(clock: &str) -> String {
    say!("ready-tomorrow", clock)
}

pub fn ready_on(day: &str, clock: &str) -> String {
    say!("ready-on", day, clock)
}

pub fn files(count: usize, size: &str) -> String {
    say!("files-size", count, size)
}

pub fn chosen(count: usize) -> String {
    say!("chosen-count", count)
}

pub fn together(size: &str) -> String {
    say!("size-together", size)
}

pub fn copy_links(count: usize) -> String {
    if count == 1 { COPY_LINK().into() } else { say!("copy-links", count) }
}

/// "Pause", or "Pause 3" when several are chosen.
pub fn several(action: &str, count: usize) -> String {
    if count == 1 { action.into() } else { say!("action-count", action, count) }
}

pub fn limit(speed: &str) -> String {
    say!("limited-to", speed)
}

pub fn square_is(size: &str) -> String {
    say!("square-is", size)
}

pub fn why_parts(count: usize) -> String {
    if count == 0 { NOT_BEGUN_SUB().into() } else { say!("why-parts", count) }
}

pub fn parts(count: usize) -> String {
    if count == 0 { NOT_BEGUN().into() } else { say!("parts-count", count) }
}

pub fn each_over(parts: usize, site: &str) -> String {
    match parts {
        0 => NOT_BEGUN_SUB().into(),
        1 => say!("over-one", site),
        _ => say!("over-own", site),
    }
}

pub fn at_work(working: usize, done: usize) -> String {
    say!("at-work", working, done)
}

pub fn fastest(fast: &str, slow: &str) -> String {
    say!("fastest", fast, slow)
}

pub fn squares(here: usize, all: usize, two_rows: bool) -> String {
    if two_rows { say!("squares-two-rows", here, all) } else { say!("squares-here", here, all) }
}

pub fn range(from: &str, to: &str) -> String {
    say!("range", from, to)
}

pub fn on_average(speed: &str) -> String {
    say!("on-average", speed)
}

pub fn arrive_together(parts: u8, each: Option<String>) -> String {
    match (parts, each) {
        (1, _) => ONE_CONNECTION().into(),
        (count, Some(each)) => say!("arrive-each", count, each),
        (count, None) => say!("arrive", count),
    }
}

pub fn remove_title(name: &str) -> String {
    say!("remove-title", name)
}

pub fn remove_many(count: usize) -> String {
    downloads(count)
}

pub fn remove_button(count: usize) -> String {
    if count == 1 { REMOVE_ONE().into() } else { say!("remove-count", count) }
}

/// What removing takes away: unfinished ones, what of them is here, and whether there are finished ones too.
pub fn remove_sub(unfinished: usize, here: Option<&str>, finished: usize) -> String {
    let mut says = match unfinished {
        0 => Vec::new(),
        1 if finished == 0 => vec![say!("unfinished-only")],
        1 => vec![say!("unfinished-one")],
        count => vec![say!("unfinished-count", count)],
    };
    if let Some(size) = here.filter(|_| unfinished > 0) {
        says.push(say!("unfinished-lost", size));
    }
    match finished {
        0 => {}
        _ if unfinished > 0 => says.push(say!("finished-stay")),
        1 => says.push(say!("leaves-one")),
        _ => says.push(say!("leaves-several")),
    }
    sentences(says)
}

words! {
    REMOVE_ARRIVED,
}

/// The switch for finished files.
pub fn also_delete(files: usize, size: &str) -> String {
    say!("also-delete", files, size)
}

pub fn add_to(browser: &str) -> String {
    say!("add-to", browser)
}

pub fn store_page(store: &str) -> String {
    say!("store-page", store)
}

pub fn themes(count: usize) -> String {
    say!("themes-count", count)
}

pub fn problem_short(problem: Option<&Problem>) -> &'static str {
    match problem {
        Some(Problem::LinkExpired) => LINK_EXPIRED(),
        Some(Problem::Changed) => FILE_CHANGED(),
        Some(Problem::NoSpace { .. }) => DISK_FULL(),
        Some(Problem::WrongChecksum) => WRONG_FILE(),
        Some(Problem::Unreachable) => NO_ANSWER(),
        Some(Problem::SignIn) => NOT_CONNECTED(),
        Some(Problem::Other { .. }) | None => STOPPED(),
    }
}

pub fn problem(problem: &Problem) -> String {
    match problem {
        Problem::LinkExpired => say!("expired-why"),
        Problem::Changed => say!("changed-why"),
        Problem::NoSpace { needed, free } => {
            say!("no-space-why", needed = format::size(*needed), free = format::size(*free))
        }
        Problem::WrongChecksum => say!("checksum-why"),
        Problem::Unreachable => say!("unreachable-why"),
        Problem::SignIn => say!("sign-in-why"),
        Problem::Other { message } => engine(message),
    }
}

// Servers, on or off

words! {
    SERVERS_TAB_SUB,
    SERVERS_AND_PCS,
    TURN_ON,
    TURN_OFF,
    KEEP_ON,
    YOUR_SERVERS,
    YOUR_SERVERS_SUB,
    SERVERS_OFF_SUB,
    WHEN_ON,
    ON_OPEN,
    ON_OPEN_SUB,
    ON_SYNC,
    ON_SYNC_SUB,
    ON_FAR,
    ON_FAR_SUB,
    SERVERS_STILL_SUB,
    SERVERS_OFF_TITLE,
    TERMINAL_ENDS,
    FINISH_FIRST,
    FINISH_FIRST_SUB,
    STOP_NOW,
    STOPS_DOWNLOADS,
    STOPS_UPLOADS,
    STOPS_BOTH,
    NOTHING_CHANGED_THERE,
    SITES_GO_ON,
    OFF_WHEN_DONE,
    SERVERS_ARE_OFF,
}

pub fn servers_here(all: usize, open: usize) -> String {
    say!("servers-here", all, open)
}

pub fn servers_ending(count: usize) -> String {
    say!("servers-ending", count)
}

pub fn servers_still(count: usize) -> String {
    say!("servers-still", count)
}

pub fn servers_stay(count: usize) -> String {
    say!("servers-stay", count)
}

pub fn still_moving(count: usize, name: &str) -> String {
    say!("still-moving", count, name)
}

pub fn still_moving_many(count: usize, servers: usize) -> String {
    say!("still-moving-many", count, servers)
}

// Servers

words! {
    ONLY_WEB,
    SERVERS,
    ADD_SERVER,
    EDIT_SERVER,
    EDIT,
    REMOVE_SERVER,
    NO_SERVERS,
    NO_SERVERS_SUB,
    CONNECT,
    DISCONNECT,
    CONNECTED,
    CONNECTING,
    NOT_CONNECTED,
    NOT_OPEN,
    NOT_OPEN_SUB,
    OPEN_FILES,
    KIND,
    SIGNS_IN_AS,
    OPEN_DAV,
    ADDRESS_BAD_FTP,
    SERVER_SUB_FTP,
    ACCESS_KEY,
    SECRET_KEY,
    ADDRESS_BAD_S3,
    SERVER_SUB_S3,
    NOT_ENCRYPTED,
    ADDRESS_BAD_DAV,
    SERVER_SUB_DAV,
    CHANGED,
    MODE_COLUMN,
    OPENING,
    EMPTY_FOLDER,
    EMPTY_FOLDER_SUB,
    FOLDER_ABOVE,
    LOOK_AGAIN,
    OPTIONAL,
    ADDRESS,
    ADDRESS_BAD,
    PORT,
    SIGN_IN_WITH,
    PASSWORD,
    KEY_FILE,
    KEY_AGENT,
    KEY_AGENT_SUB,
    USER_NAME,
    KEY_WORDS,
    ONLY_IF_LOCKED,
    AS_BEFORE,
    CHOOSE_KEY,
    REMEMBER,
    REMEMBER_SUB,
    SERVER_SUB,
    SIGN_IN,
    NOT_ACCEPTED,
    NEEDS_PASSWORD,
    NOT_KEPT,
    NOT_FORGOTTEN,
    SERVERS_LOST,
    TRUST,
    CERT_NEW,
    CERT_WHERE,
    CERT_YES,
    CERT_CHANGED,
    TRUST_WHERE,
    IT_MATCHES,
    KEY_CHANGED,
    KEY_CHANGED_SUB,
    KEY_BEFORE,
    KEY_NOW,
    TRUST_NEW,
    DONT_CONNECT,
    REMOVE_SERVER_SUB,
}

pub fn servers_saved(all: usize, open: usize) -> String {
    say!("servers-saved", all, open)
}

pub fn connected_as(user: &str, host: &str) -> String {
    say!("connected-as", user, host)
}

pub fn sign_in_to(name: &str) -> String {
    say!("sign-in-to", name)
}

/// An address in a sentence: it may go on in the next line behind a dot or a dash, and not in the middle of a word. One
/// that no real name reaches loses its middle. Its end stays, because that says whose it is.
fn with_ends(host: &str) -> String {
    const FIRST: usize = 20;
    const LAST: usize = 40;
    let letters: Vec<char> = host.chars().collect();
    let host = if letters.len() > FIRST + LAST {
        let (first, last) = (&letters[..FIRST], &letters[letters.len() - LAST..]);
        first.iter().chain(&['…']).chain(last).collect()
    } else {
        host.to_string()
    };
    host.replace('.', ".\u{200b}").replace('-', "-\u{200b}")
}

pub fn cert_sub(host: &str) -> String {
    say!("cert-sub", host = with_ends(host))
}

pub fn trust_sub(host: &str) -> String {
    say!("trust-sub", host = with_ends(host))
}

words! {
    FILES,
    TERMINAL,
    NEW_TERMINAL,
    TERMINAL_OVER,
}

/// The keys for copying are others on a Mac.
pub fn terminal_keys() -> &'static str {
    if cfg!(target_os = "macos") { TERMINAL_KEYS_MAC() } else { TERMINAL_KEYS() }
}

words! {
    TERMINAL_KEYS,
    TERMINAL_KEYS_MAC,
    STATUS,
    DOCKER,
    READING,
    NO_STATUS,
    NO_STATUS_SUB,
    PROCESSOR,
    PROCESSOR_AVERAGE,
    MEMORY,
    NETWORK,
    RUNNING_FOR,
    DISKS,
    TASKS,
    TASK,
    USER,
    DOCKER_CLOSED,
    DOCKER_NOT_ALLOWED,
    NO_DOCKER,
    NO_DOCKER_SUB,
    NO_CONTAINERS,
    IMAGE,
    SINCE,
    PORTS,
    CONTAINER_RUNS,
    CONTAINER_RESTARTS,
    CONTAINER_PAUSED,
    CONTAINER_STOPPED,
}

pub fn cores(count: usize, load: f32) -> String {
    say!("cores-load", count, load = format!("{load:.1}"))
}

pub fn sent_speed(speed: &str) -> String {
    say!("sent-speed", speed)
}

pub fn containers(all: usize, running: usize) -> String {
    say!("containers-count", all, running)
}

words! {
    SPACE_USED,
    COUNTING,
    COUNT_AGAIN,
    SPACE_HINT,
    LOG,
    START_IT,
    STOP_SUB,
}

pub fn space_of(size: &str, closed: usize) -> String {
    if closed == 0 { say!("space-in", size) } else { say!("space-closed", size, count = closed) }
}

pub fn log_of(name: &str) -> String {
    say!("log-of", name)
}

pub fn stop_title(name: &str) -> String {
    say!("stop-title", name)
}

words! {
    TONIGHT,
    SENDING,
    START_WHEN,
    ADD_LINK_FAR,
    FAR_SUB,
    DOWNLOAD_TO,
    CHOOSE_ONE,
    NO_FOLDERS,
    ANOTHER_DIALOG,
    SENT_FAR,
}

pub fn far_title(name: &str) -> String {
    say!("far-title", name)
}

pub fn goes_to(folder: &str) -> String {
    say!("goes-to-folder", folder)
}

words! {
    INVITATION,
    INVITATION_SUB,
    INVITATION_USED,
}

pub fn invited_to(host: &str, user: &str) -> String {
    say!("invited-to", host, user)
}

words! {
    IMPORT,
    IMPORT_TITLE,
    IMPORT_SUB,
    CHOOSE_SITES,
    FILEZILLA_FILES,
    NOT_FILEZILLA,
    NO_FILE,
    CHOOSE_FILE,
    ANOTHER_FILE,
    READY,
    SKIPPED,
    NO_SITES,
    SITES_READY_SUB,
    SITES_LOCKED_SUB,
    SITES_ASK_SUB,
    SITES_KNOWN_SUB,
    SITES_SKIPPED_SUB,
}

pub fn sites_ready(count: usize) -> String {
    say!("sites-ready", count)
}

pub fn sites_ask(count: usize) -> String {
    say!("sites-ask", count)
}

pub fn sites_known(count: usize) -> String {
    say!("sites-known", count)
}

pub fn sites_skipped(count: usize) -> String {
    say!("sites-skipped", count)
}

pub fn add_servers(count: usize) -> String {
    if count == 0 { ADD().into() } else { say!("add-servers", count) }
}

pub fn servers_added(count: usize) -> String {
    say!("servers-added-count", count)
}

words! {
    SYNC,
    SYNC_SUB,
    LOOK,
    COMPARING,
    NOT_COMPARED,
    BOTH_SAME,
    THIS_COMPUTER,
    DIRECTION,
    TO_SERVER,
    FROM_SERVER,
    SYNC_HERE_HINT,
    SYNC_THERE_HINT,
    WHOLE_PATH,
    DELETE_ONLY_THERE,
    BY_SIZE,
    LEAVE_OUT,
    WOULD_CHANGE,
    FILE,
    DIFFERENCE,
    THERE_NOW,
    HERE_NOW,
    AFTER,
    WHAT_HAPPENS,
    NONE,
    SEND,
    GET,
    KEEP,
    KEPT,
    SYNC_NEW,
    NEWER_HERE,
    NEWER_THERE,
    OLDER_HERE,
    OLDER_THERE,
    OTHER_SIZE,
    ONLY_THERE,
    IN_THE_WAY,
    NAME_NOT_HERE,
    DELETE_NOTHING,
    NO_BIN,
    SYNC_STOPPED,
}

pub fn same_files(count: usize) -> String {
    say!("same-files", count)
}

/// "4 files go up, 1 is deleted, 1 stays as it is"
pub fn sync_sum(send: usize, delete: usize, keep: usize, down: bool) -> String {
    let go = if down { "sync-down" } else { "sync-up" };
    let all = [(send, go), (delete, "sync-gone"), (keep, "sync-kept")];
    let all: Vec<String> = all.into_iter().filter(|a| a.0 > 0).map(|(count, id)| say!(id, count)).collect();
    all.join(COMMA())
}

pub fn sync_rest(size: Option<String>, same: usize) -> String {
    let same = say!("sync-same", count = same);
    size.map_or(same.clone(), |size| format!("{} {same}", say!("sync-total", size)))
}

pub fn sync_title(send: usize, delete: usize) -> String {
    if send == 0 { say!("sync-delete", count = delete) } else { say!("sync-send", count = send, delete) }
}

pub fn sync_and_delete(count: usize) -> String {
    say!("sync-and-delete", count)
}

pub fn syncing(at: usize, count: usize) -> String {
    if count <= 1 { say!("syncing") } else { say!("syncing-at", at, count) }
}

pub fn not_synced(name: &str, count: usize, why: &str) -> String {
    if count == 1 { say!("not-synced-one", name, why) } else { say!("not-synced", count, name, why) }
}

words! {
    UPLOAD,
    CHOOSE_UPLOAD,
    NEW_FOLDER,
    MAKE_FOLDER,
    RENAME,
    NAME_BAD,
    DELETE_THERE,
    DELETE_SUB_FTP,
    DELETE_SUB,
    REPLACE,
    LEAVE_THEM,
    ALREADY_SUB,
    STOP,
    STOPPING,
    UPLOAD_STOPPED,
    DISCONNECTED,
    LET_GO,
}

pub fn they_go_to(folder: &str) -> String {
    say!("they-go-to", folder)
}

pub fn uploading(at: usize, count: usize) -> String {
    if count == 1 { say!("uploading") } else { say!("uploading-at", at, count) }
}

pub fn things(count: usize) -> String {
    say!("things-count", count)
}

pub fn delete_title(name: &str) -> String {
    say!("delete-title", name)
}

pub fn already_there(count: usize) -> String {
    say!("already-there-count", count)
}

pub fn and_more(count: usize) -> String {
    say!("and-more", count)
}

pub fn not_sent(name: &str, count: usize, why: &str) -> String {
    if count == 1 { say!("not-sent-one", name, why) } else { say!("not-sent", count, name, why) }
}

/// What an upload can't take along.
pub fn left_out(count: usize, more: bool) -> String {
    let count = (count > 0).then(|| say!("left-out", count));
    let more = more.then(|| say!("more-than-once"));
    sentences(count.into_iter().chain(more).collect::<Vec<_>>())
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
    say!("kind-encrypted", kind = kind_of(kind))
}

pub fn copy_paths(count: usize) -> String {
    say!("copy-paths", count)
}

/// After files of a server were put in the list.
pub fn files_added(failed: usize, all: usize, closed: usize, more: bool) -> String {
    let good = all - failed;
    let mut says = vec![if all == 0 { say!("added-none") } else { say!("added-count", count = good) }];
    if failed > 0 {
        says.push(say!("added-failed", count = failed));
    }
    if closed > 0 {
        says.push(say!("added-closed", count = closed));
    }
    if more {
        says.push(say!("added-more"));
    }
    sentences(says)
}

pub fn more_files(count: usize) -> String {
    say!("more-files", count)
}

/// What the engine says. Some of it has something of its own in it.
pub fn engine(said: &str) -> String {
    if let Some(name) = said.strip_prefix("It broke off. The file from before may now be called ") {
        say!("broke-off", name)
    } else if let Some(why) = said.strip_prefix("The server said: ") {
        say!("server-other", why = lang::known(why))
    } else if let Some(why) = said.strip_prefix("The update couldn't be saved: ") {
        say!("update-not-saved", why)
    } else {
        lang::known(said)
    }
}

pub fn server_problem(problem: &ServerProblem) -> String {
    match problem {
        ServerProblem::NewKey { .. } => say!("server-new-key"),
        ServerProblem::KeyChanged { .. } => say!("server-key-changed"),
        ServerProblem::Refused => say!("server-refused"),
        ServerProblem::KeyLocked { .. } => say!("server-key-locked"),
        ServerProblem::KeyUnreadable(why) => say!("server-key-unreadable", why = engine(why)),
        ServerProblem::NoAgent => say!("server-no-agent"),
        ServerProblem::SecondStep => say!("server-second-step"),
        ServerProblem::Unreachable(why) => say!("server-unreachable", why = engine(why)),
        ServerProblem::NotFound => say!("server-not-found"),
        ServerProblem::NotAllowed => say!("server-not-allowed"),
        ServerProblem::Exists => say!("server-exists"),
        ServerProblem::Here(why) => say!("server-here", why = engine(why)),
        ServerProblem::Stopped => say!("server-stopped"),
        ServerProblem::Other(why) => say!("server-other", why = engine(why)),
    }
}
