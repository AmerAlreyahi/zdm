//! Between the browser and ZDM. The browser starts this same program for each message of the extension, hands it one
//! message on the standard input and reads one answer. It passes the question on through the private door.
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use zdm_protocol::door::{Answer, Ask};

use crate::{door, words};

/// The extension in Chrome and Edge, and in Firefox. Only these may ask.
/// The extension as Chrome and Edge know it. Each store gives it an ID of its own: they come here before it is published there.
pub const CHROME: &[&str] = &[
    "linolggjchnegjdfjekapfifhnappnin",
    "gcpganeamoaamckajfnokpnfmdjmpepc",
    "fcbebdhoafdmehjcndagkhdlncocabaj",
];
pub const FIREFOX: &str = "zero-download-manager@ameralreyahi.github.io";

/// ZDM was woken by a download, not by a person: it stays beside the clock and opens no window.
pub const QUIETLY: &str = "--quietly";

const LONGEST: u32 = 4 << 20;
/// The extension waits five seconds, then lets the browser go on. An answer after that would mean two copies.
const PATIENCE: Duration = Duration::from_millis(4000);

#[derive(Deserialize)]
struct Request {
    v: u8,
    id: String,
    #[serde(flatten)]
    ask: Ask,
}

/// Whether a browser started this program for our extension.
pub fn called(args: &[String]) -> bool {
    let chrome = |a: &String| CHROME.iter().any(|id| *a == format!("chrome-extension://{id}/"));
    // Chrome gives the address of the extension first, Firefox a file and then the name of the extension.
    args.first().is_some_and(chrome) || args.get(1).is_some_and(|a| a == FIREFOX)
}

/// Whether some browser started it, ours or not.
pub fn from_a_browser(args: &[String]) -> bool {
    called(args) || args.first().is_some_and(|a| a.starts_with("chrome-extension://"))
}

pub fn run() -> io::Result<()> {
    answer_all(&mut io::stdin().lock(), &mut io::stdout().lock(), ask_zdm)
}

/// Each message has its length in front, in the order of the bytes of this computer.
fn answer_all(input: &mut impl Read, output: &mut impl Write, ask: impl Fn(Ask) -> Answer) -> io::Result<()> {
    loop {
        let mut length = [0; 4];
        match input.read_exact(&mut length) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            other => other?,
        }
        let length = u32::from_ne_bytes(length);
        if length > LONGEST {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut message = vec![0; length as usize];
        input.read_exact(&mut message)?;
        let (id, answer) = match serde_json::from_slice::<Request>(&message) {
            Ok(Request { v: 1, id, ask: what }) if for_a_browser(&what) => (id, ask(what)),
            Ok(Request { id, .. }) => (id, Answer::no("unknown", words::NOT_UNDERSTOOD())),
            Err(_) => (String::new(), Answer::no("unknown", words::NOT_UNDERSTOOD())),
        };
        let reply = in_words_of_the_extension(&id, answer).to_string();
        output.write_all(&(reply.len() as u32).to_ne_bytes())?;
        output.write_all(reply.as_bytes())?;
        output.flush()?;
    }
}

/// It may not end ZDM, hear the secret of the door, or read what else was downloaded.
fn for_a_browser(what: &Ask) -> bool {
    match what {
        Ask::Hello { .. } | Ask::Open { .. } | Ask::AddMany { .. } | Ask::Choose { .. } => true,
        // Where files go is the person's choice, not one of a page.
        Ask::Add { folder, queue, .. } => folder.is_none() && queue.is_none(),
        Ask::Prove | Ask::Quit | Ask::List | Ask::Pause { .. } | Ask::Resume { .. } => false,
    }
}

fn in_words_of_the_extension(id: &str, answer: Answer) -> serde_json::Value {
    use serde_json::json;
    match answer {
        Answer::Ok => json!({ "v": 1, "id": id, "ok": true }),
        Answer::App { app } => json!({ "v": 1, "id": id, "ok": true, "app": app }),
        Answer::Added { download } => json!({ "v": 1, "id": id, "ok": true, "download": download }),
        Answer::Count { count } => json!({ "v": 1, "id": id, "ok": true, "count": count }),
        Answer::No { reason, message } => {
            json!({ "v": 1, "id": id, "ok": false, "reason": reason, "message": message })
        }
        // Never passed on.
        Answer::Secret { .. } | Answer::Downloads { .. } => {
            json!({ "v": 1, "id": id, "ok": false, "reason": "unknown", "message": "" })
        }
    }
}

fn ask_zdm(what: Ask) -> Answer {
    let until = Instant::now() + PATIENCE;
    let not_running = || Answer::no("not-running", words::NOT_RUNNING());
    let may_start = !matches!(what, Ask::Hello { .. });
    if let Some(answer) = door::tell_the_open_one(what.clone(), PATIENCE) {
        return answer;
    }
    // Only looking whether ZDM is there must not start it. And no answer in time is no reason to ask twice.
    if !may_start || Instant::now() >= until || !start() {
        return not_running();
    }
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
        if door::is_open() {
            return door::tell_the_open_one(what, until - Instant::now()).unwrap_or_else(not_running);
        }
    }
    not_running()
}

/// Starts ZDM so that it stays when the browser closes this program.
fn start() -> bool {
    let Ok(program) = std::env::current_exe() else { return false };
    let command = || {
        let mut command = Command::new(&program);
        command.arg(QUIETLY);
        // The pipes of the browser aren't for ZDM: it would wait for them to close.
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // Browsers end everything their helpers started, unless it broke away.
        const BREAK_AWAY: u32 = 0x0100_0000;
        if command().creation_flags(BREAK_AWAY).spawn().is_ok() {
            return true;
        }
    }
    let mut command = command();
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exchange(message: &str) -> String {
        let mut input = (message.len() as u32).to_ne_bytes().to_vec();
        input.extend(message.as_bytes());
        let mut output = Vec::new();
        answer_all(&mut &input[..], &mut output, |what| match what {
            Ask::Hello { .. } => Answer::App { app: "0.1.0".into() },
            Ask::Add { url, cookies, user_agent, .. } => {
                assert_eq!((url.as_str(), user_agent.as_deref()), ("https://a.example/f", Some("B")));
                assert_eq!(cookies.unwrap().0, "id=1");
                Answer::Added { download: 7 }
            }
            Ask::AddMany { links, .. } => Answer::Count { count: links.len() },
            _ => Answer::Ok,
        })
        .unwrap();
        assert_eq!(u32::from_ne_bytes(output[..4].try_into().unwrap()) as usize, output.len() - 4);
        String::from_utf8(output[4..].into()).unwrap()
    }

    #[test]
    fn it_speaks_the_language_of_the_extension() {
        let ok = |message: &str| {
            let answer: serde_json::Value = serde_json::from_str(&exchange(message)).unwrap();
            assert_eq!((&answer["v"], &answer["id"]), (&1.into(), &"x".into()), "{message}");
            answer
        };
        assert_eq!(ok(r#"{"v":1,"id":"x","type":"hello","browser":"Edge","version":"1"}"#)["app"], "0.1.0");
        let add = r#"{"v":1,"id":"x","type":"add","url":"https://a.example/f","size":9,"cookies":"id=1","userAgent":"B","page":"p"}"#;
        assert_eq!(ok(add)["download"], 7);
        let many =
            r#"{"v":1,"id":"x","type":"addMany","links":[{"url":"a"},{"url":"b","name":"n"}],"page":"p"}"#;
        assert_eq!(ok(many)["count"], 2);
        assert_eq!(ok(r#"{"v":1,"id":"x","type":"open","what":"download","download":3}"#)["ok"], true);
        assert_eq!(ok(r#"{"v":1,"id":"x","type":"choose","url":"https://a.example/f"}"#)["ok"], true);
        for bad in [
            r#"{"v":1,"id":"x","type":"quit"}"#,
            r#"{"v":1,"id":"x","type":"prove"}"#,
            r#"{"v":1,"id":"x","type":"list"}"#,
            r#"{"v":1,"id":"x","type":"pause"}"#,
            r#"{"v":1,"id":"x","type":"add","url":"https://a.example/f","folder":"/etc"}"#,
            r#"{"v":2,"id":"x","type":"open"}"#,
        ] {
            assert_eq!(ok(bad)["ok"], false, "{bad}");
        }
        assert!(exchange("nonsense").contains("\"ok\":false"));
        assert!(answer_all(&mut &u32::MAX.to_ne_bytes()[..], &mut Vec::new(), |_| Answer::Ok).is_err());
    }

    #[test]
    fn only_our_extension_is_served() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for id in CHROME {
            assert!(called(&args(&[&format!("chrome-extension://{id}/"), "--parent-window=0"])), "{id}");
        }
        assert!(called(&args(&["/home/me/zdm.json", FIREFOX])));
        let other = args(&["chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"]);
        assert!(!called(&other) && from_a_browser(&other));
        assert!(!from_a_browser(&args(&["--quit"])) && !from_a_browser(&[]));
    }
}
