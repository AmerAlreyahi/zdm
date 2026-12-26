//! How a Linux server is doing, and the containers on it. Only reads: the commands are fixed and hold nothing a person or
//! a server has written.
use russh::ChannelMsg;

use crate::sftp::in_time;
use crate::{Address, Problem, Sftp, Shelf};

/// More than this no honest answer is long.
const LONGEST: usize = 1 << 20;
const MOST_DISKS: usize = 8;
const MOST_TASKS: usize = 6;
const MOST_CONTAINERS: usize = 500;

/// Without single quotes, because it stands in some: the shell of the person may be any, so `sh` reads it.
const LOOK: &str = "LC_ALL=C; export LC_ALL; \
    for f in stat loadavg meminfo net/dev uptime; do echo \"@$f\"; cat /proc/$f; done 2>/dev/null; \
    echo @system; (. /etc/os-release; echo \"$PRETTY_NAME\") 2>/dev/null; echo @kernel; uname -r; \
    echo @disks; df -Pk 2>/dev/null; \
    echo @tasks; ps -eo pcpu,rss,user,comm --sort=-pcpu 2>/dev/null | head -n 7; echo @end";
const DOCKER: &str = "docker ps -a --format \
    \"{{.Names}}\\t{{.Image}}\\t{{.State}}\\t{{.Status}}\\t{{.Ports}}\" 2>&1";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// Seconds since it was started.
    pub up: f64,
    /// Ticks of the processor since then: at work, and all.
    pub busy: u64,
    pub ticks: u64,
    pub cores: usize,
    pub load: f32,
    /// Bytes.
    pub memory: u64,
    pub memory_used: u64,
    /// Bytes since it was started.
    pub received: u64,
    pub sent: u64,
    pub system: String,
    pub kernel: String,
    pub disks: Vec<Disk>,
    pub tasks: Vec<Running>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub place: String,
    pub used: u64,
    pub size: u64,
}

/// A program, with its share of one core since it began.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub name: String,
    pub user: String,
    pub processor: f32,
    pub memory: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container {
    pub name: String,
    pub image: String,
    pub running: bool,
    /// "Up 6 days", in Docker's words.
    pub since: String,
    pub ports: String,
}

/// Words of a server for a line in the window: nothing that hides, turns or breaks it.
fn clean(words: &str) -> String {
    let odd = |c: &char| {
        !c.is_control()
            && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    words.trim().chars().filter(odd).take(200).collect()
}

fn numbers(line: &str) -> Vec<u64> {
    line.split_whitespace().filter_map(|n| n.parse().ok()).collect()
}

/// A number that can be reckoned with: `parse` also takes `inf`, `NaN` and what is below nothing.
fn amount(words: &str) -> Option<f64> {
    words.parse::<f64>().ok().filter(|n| (0.0..=1e12).contains(n))
}

/// None if it isn't Linux.
fn read(answer: &str) -> Option<Reading> {
    let part = |name: &str| {
        let begin = format!("@{name}");
        answer.lines().skip_while(move |l| *l != begin).skip(1).take_while(|l| !l.starts_with('@'))
    };
    let mut r = Reading::default();
    for line in part("stat").filter(|l| l.starts_with("cpu")) {
        if let Some(all) = line.strip_prefix("cpu ") {
            // user nice system idle iowait irq softirq steal; the rest is counted in them already.
            let all: Vec<u64> = numbers(all).into_iter().take(8).collect();
            r.ticks = all.iter().fold(0, |sum, n| sum.saturating_add(*n));
            let idle = all.iter().skip(3).take(2).fold(0u64, |sum, n| sum.saturating_add(*n));
            r.busy = r.ticks.saturating_sub(idle);
        } else {
            r.cores += 1;
        }
    }
    if r.ticks == 0 {
        return None;
    }
    let first = |name| part(name).next().and_then(|l| amount(l.split_whitespace().next()?));
    (r.up, r.load) = (first("uptime")?, first("loadavg").unwrap_or(0.0) as f32);
    let memory = |name: &str| {
        let line = part("meminfo").find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
        numbers(line).first().map(|kb| kb.saturating_mul(1024))
    };
    r.memory = memory("MemTotal").unwrap_or(0);
    // Old kernels don't say what is available.
    let free = memory("MemAvailable").or_else(|| memory("MemFree")).unwrap_or(0);
    r.memory_used = r.memory.saturating_sub(free);
    for line in part("net/dev") {
        let Some((name, counts)) = line.split_once(':') else { continue };
        // What only goes round inside of the server.
        let inside = ["lo", "docker", "veth", "br-", "virbr"].iter().any(|i| name.trim().starts_with(i));
        let counts = numbers(counts);
        if let (false, Some(down), Some(up)) = (inside, counts.first(), counts.get(8)) {
            r.received = r.received.saturating_add(*down);
            r.sent = r.sent.saturating_add(*up);
        }
    }
    r.system = part("system").next().map(clean).unwrap_or_default();
    r.kernel = part("kernel").next().map(clean).unwrap_or_default();
    let mut seen = Vec::new();
    for line in part("disks").skip(1) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [source, size, used, free, _, place, ..] = words.as_slice() else { continue };
        let real = (source.starts_with("/dev/") && !source.starts_with("/dev/loop"))
            || source.contains(':')
            || (source.contains('/') && !source.starts_with('/'));
        let (Ok(size), Ok(used)) = (size.parse::<u64>(), used.parse::<u64>()) else { continue };
        // Small and full to the last byte: a picture of files that only gets read, not a disk that needs help.
        let image = *free == "0" && used == size && size < 1 << 20;
        // One disk may be shown in many places.
        if !real || image || size == 0 || seen.contains(source) || r.disks.len() >= MOST_DISKS {
            continue;
        }
        seen.push(source);
        // A place may have spaces in its name.
        let place = line.find(&format!(" {place}")).map_or(*place, |at| &line[at + 1..]);
        let (used, size) = (used.saturating_mul(1024), size.saturating_mul(1024));
        r.disks.push(Disk { place: clean(place), used, size });
    }
    for line in part("tasks").skip(1).take(MOST_TASKS) {
        let mut words = line.split_whitespace();
        let (Some(processor), Some(memory), Some(user)) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        let name = clean(&words.collect::<Vec<_>>().join(" "));
        let (Some(processor), Ok(memory)) = (amount(processor), memory.parse::<u64>()) else { continue };
        let processor = processor as f32;
        r.tasks.push(Running { name, user: clean(user), processor, memory: memory.saturating_mul(1024) });
    }
    Some(r)
}

fn containers(answer: &str) -> Vec<Container> {
    let one = |line: &str| {
        let mut words = line.split('\t').map(clean);
        let mut next = || words.next();
        let (name, image, state, since) = (next()?, next()?, next()?, next()?);
        let running = state == "running";
        Some(Container { name, image, running, since, ports: next().unwrap_or_default() })
    };
    answer.lines().filter_map(one).take(MOST_CONTAINERS).collect()
}

impl Sftp {
    /// What a command writes, and whether it was content with itself.
    async fn ask(&self, command: &str) -> Result<(String, bool), Problem> {
        debug_assert!(!command.contains('\''));
        in_time(async {
            let mut channel = self.ssh.channel_open_session().await?;
            channel.exec(true, format!("exec /bin/sh -c '{command}'")).await?;
            let (mut all, mut good) = (Vec::new(), false);
            while let Some(message) = channel.wait().await {
                match message {
                    ChannelMsg::Data { data } => all.extend_from_slice(&data),
                    ChannelMsg::ExitStatus { exit_status } => good = exit_status == 0,
                    ChannelMsg::Failure => return Err(Problem::NotAllowed),
                    ChannelMsg::Close => break,
                    _ => {}
                }
                if all.len() > LONGEST {
                    return Err(Problem::Other("Its answer is too long.".into()));
                }
            }
            Ok((String::from_utf8_lossy(&all).into_owned(), good))
        })
        .await
    }
}

impl Shelf {
    /// None if the server isn't Linux.
    pub async fn health(self, to: Address) -> Result<Option<Reading>, Problem> {
        let (answer, _) = self.on(&to).await?.ask(LOOK).await?;
        Ok(read(&answer))
    }

    /// The containers, running ones first. None if there is no Docker.
    pub async fn containers(self, to: Address) -> Result<Option<Vec<Container>>, Problem> {
        let (answer, good) = self.on(&to).await?.ask(DOCKER).await?;
        if good {
            let mut all = containers(&answer);
            all.sort_by_key(|c| (!c.running, c.name.to_lowercase()));
            return Ok(Some(all));
        }
        let says = answer.to_lowercase();
        if says.contains("not found") {
            return Ok(None);
        }
        if says.contains("permission denied") {
            return Err(Problem::NotAllowed);
        }
        Err(Problem::Other(clean(answer.lines().next().unwrap_or("Docker doesn’t answer."))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "@stat\ncpu  100 5 45 800 50 0 0 0 7 7\ncpu0 1 1\ncpu1 1 1\nintr 5\n@loadavg\n0.71 0.5 0.4 1/200 99\n\
        @meminfo\nMemTotal: 8000 kB\nMemFree: 100 kB\nMemAvailable: 3000 kB\n@net/dev\nInter-| Receive\n lo: 9 0 0 0 0 0 0 0 9 0\n\
        \x20eth0: 1000 1 0 0 0 0 0 0 400 1\n veth1: 5 0 0 0 0 0 0 0 5\n@uptime\n1555200.5 9.9\n@system\nUbuntu 24.04 LTS\n\
        @kernel\n6.8.0-generic\n@disks\nFilesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 80 31 49 39% /\n\
        tmpfs 9 1 8 1% /run\n/dev/sda1 80 31 49 39% /again\n/dev/loop3 1 1 0 100% /snap/x\n/dev/sdb 9 9 0 100% /image\nnas:/vol 200 142 58 71% /mnt/my films\n\
        @tasks\n%CPU RSS USER COMMAND\n 6.1 1200 postgres postgres\n 0.2 10 me tmux: \x1b[31mserver\n@end\n";

    #[test]
    fn z25_a_reading_of_linux() {
        let r = read(ANSWER).unwrap();
        assert_eq!((r.busy, r.ticks, r.cores, r.load), (150, 1000, 2, 0.71));
        assert_eq!((r.memory, r.memory_used), (8000 * 1024, 5000 * 1024));
        assert_eq!((r.received, r.sent, r.up), (1000, 400, 1_555_200.5));
        assert_eq!((r.system.as_str(), r.kernel.as_str()), ("Ubuntu 24.04 LTS", "6.8.0-generic"));
        let disks: Vec<_> = r.disks.iter().map(|d| (d.place.as_str(), d.used / 1024)).collect();
        assert_eq!(disks, [("/", 31), ("/mnt/my films", 142)]);
        assert_eq!(r.tasks.len(), 2);
        assert_eq!(r.tasks[1].name, "tmux: [31mserver", "nothing hidden");
        assert_eq!(read("@stat\n@uptime\nDarwin"), None);
        // Nonsense does no harm, and no number is too large.
        let huge = ANSWER
            .replace("100 5 45", "18446744073709551615 18446744073709551615 1")
            .replace("8000 kB", "18446744073709551615 kB");
        assert!(read(&huge).is_some());
        for odd in ["inf", "NaN", "-1", "1e300"] {
            assert_eq!(read(&ANSWER.replace("1555200.5", odd)), None, "{odd}");
            let r = read(&ANSWER.replace("0.71", odd).replace(" 6.1", odd)).unwrap();
            assert!(r.load == 0.0 && r.tasks.iter().all(|t| t.processor.is_finite()), "{odd}");
        }
        for cut in 0..ANSWER.len() {
            if let Some(half) = ANSWER.get(..cut) {
                let _ = read(half);
            }
        }
    }

    #[test]
    fn z25_containers() {
        let all = containers(
            "web\tstudio/site:1.5\trunning\tUp 6 days\t80/tcp\nold\tx\texited\tExited (137)\t\nbroken line\n",
        );
        assert_eq!(all.len(), 2);
        assert!(all[0].running && all[0].ports == "80/tcp" && !all[1].running);
        assert!(!LOOK.contains('\'') && !DOCKER.contains('\''));
    }
}
