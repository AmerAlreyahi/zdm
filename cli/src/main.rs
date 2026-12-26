//! ZDM on the command line. It asks the ZDM that is running, and starts it if there is none.
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use zdm_protocol::door::{Answer, Ask};
use zdm_protocol::{Download, Problem, State};

const HELP: &str = "\
Zero Download Manager on the command line.

  zdm add <link>...  [--to <folder>] [--queue <name>] [--wait]
  zdm list           [--json]
  zdm pause          [<number>]     all without a number
  zdm resume         [<number>]
  zdm open                          show the window

  --wait   ends when the files are here
  --json   for programs

Ends with 0 when it worked, 1 when a download failed or was refused, 2 when the
command isn't right, and 3 when ZDM can't be reached.";

const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Debug, PartialEq)]
enum Order {
    Help,
    Version,
    Add { links: Vec<String>, folder: Option<String>, queue: Option<String>, wait: bool },
    List { json: bool },
    Pause(Option<u64>),
    Resume(Option<u64>),
    Open,
}

/// What went wrong, and with which number the program ends.
#[derive(Debug, PartialEq)]
struct Trouble(u8, String);

fn wrong(words: impl Into<String>) -> Trouble {
    Trouble(2, words.into())
}

fn read(args: &[String]) -> Result<Order, Trouble> {
    let Some((order, rest)) = args.split_first() else { return Ok(Order::Help) };
    let number = || match rest {
        [] => Ok(None),
        [number] => number
            .parse()
            .map(Some)
            .map_err(|_| wrong(format!("\u{201c}{number}\u{201d} isn\u{2019}t a number of the list."))),
        _ => Err(wrong("One number at a time, please.")),
    };
    match order.as_str() {
        "help" | "--help" | "-h" => Ok(Order::Help),
        "version" | "--version" | "-V" => Ok(Order::Version),
        "open" if rest.is_empty() => Ok(Order::Open),
        "pause" => number().map(Order::Pause),
        "resume" => number().map(Order::Resume),
        "list" => match rest {
            [] => Ok(Order::List { json: false }),
            [json] if json == "--json" => Ok(Order::List { json: true }),
            _ => Err(wrong("zdm list takes only --json.")),
        },
        "add" => {
            let (mut links, mut folder, mut queue, mut wait) = (Vec::new(), None, None, false);
            let mut rest = rest.iter();
            while let Some(word) = rest.next() {
                let mut next =
                    || rest.next().cloned().ok_or_else(|| wrong(format!("{word} needs a word after it.")));
                match word.as_str() {
                    "--to" => folder = Some(next()?),
                    "--queue" => queue = Some(next()?),
                    "--wait" => wait = true,
                    option if option.starts_with('-') => {
                        return Err(wrong(format!("{option} isn\u{2019}t known here.")));
                    }
                    link => links.push(link.to_string()),
                }
            }
            if links.is_empty() {
                return Err(wrong("zdm add needs a link."));
            }
            Ok(Order::Add { links, folder, queue, wait })
        }
        other => {
            Err(wrong(format!("\u{201c}{other}\u{201d} isn\u{2019}t known here. zdm help shows what is.")))
        }
    }
}

/// Asks the ZDM that runs, and starts it first if there is none.
fn ask(what: Ask) -> Result<Answer, Trouble> {
    let away = || Trouble(3, "ZDM can\u{2019}t be reached.".into());
    let folder = zdm_door::folder().ok_or_else(away)?;
    if !zdm_door::is_open(&folder) {
        start().ok_or_else(away)?;
        let until = Instant::now() + PATIENCE;
        while !zdm_door::is_open(&folder) {
            if Instant::now() > until {
                return Err(away());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    match zdm_door::tell(&folder, what, PATIENCE).ok_or_else(away)? {
        Answer::No { message, .. } => Err(Trouble(1, message)),
        answer => Ok(answer),
    }
}

/// The window lies beside this program.
fn start() -> Option<()> {
    let window =
        std::env::current_exe().ok()?.with_file_name(format!("zdm-desktop{}", std::env::consts::EXE_SUFFIX));
    let mut command = Command::new(window);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().ok().map(drop)
}

fn all() -> Result<Vec<Download>, Trouble> {
    match ask(Ask::List)? {
        Answer::Downloads { downloads } => Ok(downloads),
        _ => Err(Trouble(1, "This ZDM is of another version.".into())),
    }
}

fn part(d: &Download) -> String {
    match d.size {
        _ if d.state == State::Done => "100%".into(),
        Some(all) if all > 0 => format!("{}%", (u128::from(d.done) * 100 / u128::from(all)).min(99)),
        _ => "-".into(),
    }
}

fn state(d: &Download) -> &'static str {
    match (d.state, &d.problem) {
        (State::Running, _) => "running",
        (State::Waiting, _) => "waiting",
        (State::Scheduled, _) => "scheduled",
        (State::Paused, _) => "paused",
        (State::Done, _) => "done",
        (State::NeedsYou, Some(Problem::LinkExpired)) => "link expired",
        (State::NeedsYou, Some(Problem::NoSpace { .. })) => "disk full",
        (State::NeedsYou, Some(Problem::WrongChecksum)) => "wrong checksum",
        (State::NeedsYou, Some(Problem::SignIn)) => "not connected",
        (State::NeedsYou, Some(Problem::Changed)) => "file changed",
        (State::NeedsYou, _) => "needs you",
    }
}

/// A name comes from a site. It must not steer the terminal.
fn plain(words: &str) -> String {
    words.chars().map(|c| if c.is_control() { '\u{fffd}' } else { c }).collect()
}

fn wait_for(ids: &[u64]) -> Result<(), Trouble> {
    loop {
        let list = all()?;
        let mine: Vec<&Download> = list.iter().filter(|d| ids.contains(&d.id.0)).collect();
        if mine.iter().all(|d| matches!(d.state, State::Done | State::NeedsYou)) {
            mine.iter().filter(|d| d.state == State::Done).for_each(|d| println!("{}", plain(&d.path)));
            // One that was taken off the list isn't here either.
            let failed = ids.len() - mine.iter().filter(|d| d.state == State::Done).count();
            for d in mine.iter().filter(|d| d.state != State::Done) {
                eprintln!("{}: {}", plain(&d.name), state(d));
            }
            return if failed == 0 {
                Ok(())
            } else {
                Err(Trouble(1, format!("{failed} of {} didn\u{2019}t arrive.", ids.len())))
            };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn run(order: Order) -> Result<(), Trouble> {
    match order {
        Order::Help => println!("{HELP}"),
        Order::Version => println!("zdm {}", env!("CARGO_PKG_VERSION")),
        Order::Open => drop(ask(Ask::Open { download: None })?),
        Order::Pause(download) => drop(ask(Ask::Pause { download })?),
        Order::Resume(download) => drop(ask(Ask::Resume { download })?),
        Order::List { json: true } => {
            let list = serde_json::to_string_pretty(&all()?).map_err(|e| Trouble(1, e.to_string()))?;
            println!("{list}");
        }
        Order::List { json: false } => {
            for d in all()? {
                println!("{:>5}  {:>4}  {:<14}  {}", d.id.0, part(&d), state(&d), plain(&d.name));
            }
        }
        Order::Add { links, folder, queue, wait } => {
            // The ZDM that runs has another folder to start from.
            let folder =
                folder.map(|f| std::path::absolute(PathBuf::from(f)).map(|f| f.display().to_string()));
            let folder = folder.transpose().map_err(|e| wrong(e.to_string()))?;
            let mut ids = Vec::new();
            for url in links {
                let (folder, queue) = (folder.clone(), queue.clone());
                let last =
                    url.split(['?', '#']).next().and_then(|u| u.rsplit('/').next()).unwrap_or_default();
                let name = (!last.is_empty()).then(|| last.to_string());
                let add =
                    Ask::Add { url, name, referrer: None, cookies: None, user_agent: None, folder, queue };
                if let Answer::Added { download } = ask(add)? {
                    if !wait {
                        println!("{download}");
                    }
                    ids.push(download);
                }
            }
            if wait {
                wait_for(&ids)?;
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match read(&args).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Trouble(code, words)) => {
            eprintln!("zdm: {}", plain(&words));
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(line: &str) -> Result<Order, Trouble> {
        read(&line.split_whitespace().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn z20_orders_are_understood() {
        assert_eq!(order(""), Ok(Order::Help));
        assert_eq!(order("list --json"), Ok(Order::List { json: true }));
        assert_eq!(order("pause"), Ok(Order::Pause(None)));
        assert_eq!(order("resume 7"), Ok(Order::Resume(Some(7))));
        let some = |s: &str| Some(s.to_string());
        let add = Order::Add {
            links: vec!["a".into(), "b".into()],
            folder: some("x"),
            queue: some("Night"),
            wait: true,
        };
        assert_eq!(order("add a --to x b --queue Night --wait"), Ok(add));
        for bad in ["add", "add a --to", "add --fast a", "pause x", "pause 1 2", "list all", "fly", "open x"]
        {
            assert_eq!(order(bad).unwrap_err().0, 2, "{bad}");
        }
    }

    #[test]
    fn z20_a_name_does_not_steer_the_terminal() {
        assert_eq!(plain("a\u{1b}[2Jb\n"), "a\u{fffd}[2Jb\u{fffd}");
    }
}
