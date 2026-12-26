//! Downloads that run here, while the computers of their people are off. The engine is the one of the app. A file comes into
//! a hidden place in the shared folder it is for, and gets its real one when it is whole: that takes no time and no space.
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use zdm_core::{Engine, Guard, Id, New, Problem, State, Tuning, Visit};

use crate::house::House;
use crate::people::now;
use crate::share::No;

/// Finished ones that are remembered.
const REMEMBERED: usize = 200;
/// Links at once.
const MOST: usize = 100;
/// The queue of the engine that opens at night.
const NIGHT: u32 = 1;

/// One download, as it is written down.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Line {
    number: u64,
    /// Its number in the engine. None once it is where it belongs.
    engine: Option<u64>,
    /// The shared folder, the way in there, and the hidden place in it.
    folder: u32,
    inside: String,
    place: String,
    link: String,
    name: String,
    size: u64,
    finished: Option<u64>,
    /// Why it can't get to its place.
    #[serde(default)]
    stuck: Option<String>,
}

/// One download, for the page.
#[derive(Clone, Debug, Serialize)]
pub struct Shown {
    pub number: u64,
    pub name: String,
    pub link: String,
    pub goes: String,
    pub state: &'static str,
    pub size: Option<u64>,
    pub done: u64,
    pub speed: u64,
    pub finished: Option<u64>,
    pub trouble: Option<String>,
}

pub struct Downloads {
    house: Arc<House>,
    engine: Arc<Engine>,
    file: PathBuf,
    lines: Mutex<Vec<Line>>,
    /// Hidden places nobody needs any more. The engine may still be writing there for a moment.
    leaving: Mutex<Vec<(u32, String)>>,
}

fn trouble(problem: &Problem) -> String {
    match problem {
        Problem::LinkExpired => "The link no longer works.".into(),
        Problem::Changed => "The file on the site is another one now.".into(),
        Problem::NoSpace { .. } => "There isn’t enough room on the disk.".into(),
        Problem::WrongChecksum => "The file isn’t what it should be.".into(),
        Problem::Unreachable => "The site doesn’t answer.".into(),
        Problem::SignIn => "The site wants somebody to sign in.".into(),
        Problem::Other { message } => message.clone(),
    }
}

fn why(no: No) -> String {
    match no {
        No::NotFound => "The folder it should go to is gone.",
        No::NotAllowed => "ZDM Server may not write in this folder.",
        No::Full => "The disk is full.",
        _ => "It can’t be put in its folder.",
    }
    .into()
}

impl Downloads {
    /// Goes on with what was running. Call inside of a tokio runtime.
    pub fn open(house: Arc<House>) -> std::io::Result<Arc<Self>> {
        let dir = house.own().join("downloads");
        // Links can hold somebody's sign-in.
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        let guard = if cfg!(test) { Guard::Test } else { Guard::On };
        let engine =
            Engine::open_with(&dir, Tuning { guard, ..Tuning::default() }).map_err(std::io::Error::other)?;
        let file = dir.join("places.json");
        let lines: Vec<Line> = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        // One nobody has written down would lie in its hidden place forever.
        for one in engine.list() {
            if !lines.iter().any(|l| l.engine == Some(one.id.0)) {
                engine.remove(one.id, true);
            }
        }
        // What a crash has left behind.
        let known = |place: &(u32, String)| lines.iter().any(|l| l.engine.is_some() && l.place == place.1);
        let leaving = house.places().into_iter().filter(|p| !known(p)).collect();
        Ok(Arc::new(Self { house, engine, file, lines: Mutex::new(lines), leaving: Mutex::new(leaving) }))
    }

    fn lines(&self) -> MutexGuard<'_, Vec<Line>> {
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn save(&self, lines: &[Line]) -> std::io::Result<()> {
        let new = self.file.with_extension("new");
        let _ = std::fs::remove_file(&new);
        let open = std::fs::File::options().write(true).create_new(true).mode(0o600).open(&new)?;
        serde_json::to_writer(&open, lines)?;
        open.sync_all()?;
        std::fs::rename(new, &self.file)
    }

    /// Adds links, one on each line.
    pub async fn add(
        self: &Arc<Self>,
        links: &str,
        folder: u32,
        inside: &str,
        tonight: bool,
    ) -> Result<(), String> {
        let links: Vec<&str> = links.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if links.is_empty() || links.len() > MOST {
            return Err(format!("Write one to {MOST} links, each on its own line."));
        }
        let inside = inside.trim_matches('/');
        for link in links {
            let (place, path) = self.house.place_for(folder, inside).map_err(why)?;
            let new = New {
                url: link.into(),
                name: String::new(),
                folder: path.display().to_string(),
                connections: 0,
                start_at: None,
                queue: tonight.then_some(NIGHT),
                sha256: None,
                visit: Visit::default(),
            };
            let id = match self.engine.add(new).await {
                Ok(id) => id,
                Err(e) => {
                    self.leave(folder, &place);
                    return Err(e.to_string());
                }
            };
            let mut lines = self.lines();
            let number = lines.iter().map(|l| l.number).max().unwrap_or(0) + 1;
            lines.push(Line {
                number,
                engine: Some(id.0),
                folder,
                inside: inside.into(),
                place: place.clone(),
                link: link.into(),
                name: String::new(),
                size: 0,
                finished: None,
                stuck: None,
            });
            if self.save(&lines).is_err() {
                lines.pop();
                self.engine.remove(id, true);
                self.leave(folder, &place);
                return Err("It couldn’t be saved. Is the disk full?".into());
            }
        }
        Ok(())
    }

    fn leave(&self, folder: u32, place: &str) {
        if !self.house.leave_place(folder, place) {
            self.leaving.lock().unwrap_or_else(PoisonError::into_inner).push((folder, place.into()));
        }
    }

    /// Puts what is whole in its place. Called again and again. Whether something new is there.
    pub fn tidy(&self) -> bool {
        let mut leaving = self.leaving.lock().unwrap_or_else(PoisonError::into_inner);
        leaving.retain(|(folder, place)| !self.house.leave_place(*folder, place));
        drop(leaving);
        let whole: Vec<_> = self.engine.list().into_iter().filter(|d| d.state == State::Done).collect();
        if whole.is_empty() {
            return false;
        }
        let mut lines = self.lines();
        let (mut changed, mut new) = (false, false);
        for one in whole {
            let Some(line) = lines.iter_mut().find(|l| l.engine == Some(one.id.0)) else { continue };
            match self.house.deliver(line.folder, &line.place, &one.name, &line.inside) {
                Ok(name) => {
                    (line.engine, line.stuck, line.finished) = (None, None, Some(now()));
                    (line.name, line.size) = (name, one.done);
                    (changed, new) = (true, true);
                    self.engine.remove(one.id, false);
                    self.leave(line.folder, &line.place);
                }
                Err(no) => {
                    let says = Some(why(no));
                    changed |= line.stuck != says;
                    line.stuck = says;
                }
            }
        }
        let old = lines.iter().filter(|l| l.finished.is_some()).count().saturating_sub(REMEMBERED);
        let mut left = old;
        lines.retain(|l| {
            let goes = left > 0 && l.finished.is_some();
            left -= usize::from(goes);
            !goes
        });
        if changed && let Err(why) = self.save(&lines) {
            eprintln!("The list of downloads can't be saved: {why}");
        }
        new
    }

    /// The newest first.
    pub fn list(&self) -> Vec<Shown> {
        let (now, book) = (self.engine.list(), self.house.book());
        let show = |line: &Line| {
            let folder = book
                .folders
                .iter()
                .find(|f| f.id == line.folder)
                .map_or("a folder that is gone", |f| &f.name);
            let goes =
                if line.inside.is_empty() { folder.into() } else { format!("{folder} / {}", line.inside) };
            let mut shown = Shown {
                number: line.number,
                name: line.name.clone(),
                link: line.link.clone(),
                goes,
                state: "done",
                size: Some(line.size),
                done: line.size,
                speed: 0,
                finished: line.finished,
                trouble: line.stuck.clone(),
            };
            let one = line.engine.and_then(|id| now.iter().find(|d| d.id.0 == id));
            if let Some(one) = one {
                shown.name.clone_from(&one.name);
                (shown.size, shown.done, shown.speed) = (one.size, one.done, one.speed);
                shown.trouble = shown.trouble.or(one.problem.as_ref().map(trouble));
                shown.state = match one.state {
                    State::Running => "running",
                    State::Waiting => "waiting",
                    State::Scheduled => "tonight",
                    State::Paused => "paused",
                    State::NeedsYou => "stuck",
                    State::Done if line.stuck.is_some() => "stuck",
                    // It is on its way to its place.
                    State::Done => "running",
                };
            }
            shown
        };
        self.lines().iter().rev().map(show).collect()
    }

    /// Bytes per second of all together.
    pub fn speed(&self) -> u64 {
        self.engine.list().iter().filter(|d| d.state == State::Running).map(|d| d.speed).sum()
    }

    fn engine_id(&self, number: u64) -> Option<Id> {
        self.lines().iter().find(|l| l.number == number)?.engine.map(Id)
    }

    pub fn pause(&self, number: u64, on: bool) {
        if let Some(id) = self.engine_id(number) {
            if on { self.engine.pause(id) } else { self.engine.resume(id) }
        }
    }

    pub fn pause_all(&self, on: bool) {
        if on { self.engine.pause_all() } else { self.engine.resume_all() }
    }

    /// Takes one off the list. What is only half here goes, a finished file stays where it is.
    pub fn remove(&self, number: u64) -> Result<(), String> {
        let mut lines = self.lines();
        let Some(at) = lines.iter().position(|l| l.number == number) else { return Ok(()) };
        let line = lines.remove(at);
        self.save(&lines).map_err(|_| "It couldn’t be saved. Is the disk full?")?;
        if let Some(id) = line.engine {
            self.engine.remove(Id(id), true);
            self.leave(line.folder, &line.place);
        }
        Ok(())
    }

    /// Bytes per second, 0 for no limit, and how many run at the same time.
    pub fn limits(&self) -> (u64, u8) {
        let settings = self.engine.settings();
        (settings.down_limit, settings.at_once)
    }

    pub fn set_limits(&self, down: u64, at_once: u8) {
        let mut settings = self.engine.settings();
        (settings.down_limit, settings.at_once) = (down, at_once.clamp(1, 20));
        self.engine.set_settings(settings);
    }

    /// What runs goes on after the next start.
    pub async fn close(&self) {
        self.engine.close().await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;

    use super::*;

    struct Place(PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A site that gives the same film for each address, slowly if it is called so.
    async fn site() -> String {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut line, _)) = door.accept().await {
                tokio::spawn(async move {
                    let mut asked = vec![0; 4096];
                    let n = line.read(&mut asked).await.unwrap_or(0);
                    let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
                    let slow = asked.contains("slow");
                    if asked.contains("home") {
                        // It sends whoever asks to the router.
                        let to = "HTTP/1.1 302 Found\r\nLocation: http://192.168.1.1/secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = line.write_all(to.as_bytes()).await;
                        return;
                    }
                    let _ = line
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 200000\r\nConnection: close\r\n\r\n")
                        .await;
                    for _ in 0..20 {
                        if line.write_all(&[7; 10_000]).await.is_err() {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(if slow { 500 } else { 1 })).await;
                    }
                });
            }
        });
        at
    }

    async fn until(downloads: &Downloads, is: impl Fn(&[Shown]) -> bool) -> Vec<Shown> {
        for _ in 0..400 {
            downloads.tidy();
            let list = downloads.list();
            if is(&list) {
                return list;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("{:?}", downloads.list());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z38_a_film_comes_while_the_computer_is_off() {
        let dir = std::env::temp_dir().join(format!("zdm-coming-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("media/films")).unwrap();
        let on = Place(dir.clone());
        let house = House::open(&dir.join("own")).unwrap();
        house.change(|b| b.add_person("amer", "Amer")).unwrap();
        let media = house.share("Media", &dir.join("media")).unwrap();
        let downloads = Downloads::open(house.clone()).unwrap();
        let site = site().await;
        let add = async |link: &str, inside: &str| downloads.add(link, media, inside, false).await;

        add(&format!("{site}/one.mkv\n\n{site}/one.mkv\n"), "films").await.unwrap();
        let all = until(&downloads, |l| l.iter().all(|d| d.state == "done")).await;
        assert_eq!(
            all.iter().map(|d| (d.goes.as_str(), d.done)).collect::<Vec<_>>(),
            [("Media / films", 200_000); 2]
        );
        let mut names: Vec<_> = all.iter().map(|d| d.name.clone()).collect();
        names.sort();
        assert_eq!(names, ["one (2).mkv", "one.mkv"], "never over another");
        for name in &names {
            assert_eq!(std::fs::read(on.0.join("media/films").join(name)).unwrap(), vec![7; 200_000]);
        }
        let log = std::fs::read_to_string(on.0.join("own/log.jsonl")).unwrap();
        assert!(log.contains("\"Media/films/one.mkv\""), "{log}");
        // Nothing is left in the hidden place, and nobody sees it.
        assert_eq!(std::fs::read_dir(on.0.join("media/.zdm-incoming")).unwrap().count(), 0);

        // What can't be: other kinds of links, folders that lead out or aren't there.
        for (link, inside) in [
            ("file:///etc/passwd", ""),
            ("sftp://x/y", ""),
            ("nonsense", ""),
            ("http://x/y", "../own"),
            ("http://x/y", "gone"),
            ("http://x/y", ".zdm-bin"),
            ("", ""),
        ] {
            assert!(add(link, inside).await.is_err(), "{link} {inside}");
        }
        assert_eq!(std::fs::read_dir(on.0.join("media/.zdm-incoming")).unwrap().count(), 0);

        // A site can't send this server into its own network, and nobody can send it to itself in earnest.
        add(&format!("{site}/home"), "").await.unwrap();
        let list = until(&downloads, |l| l[0].state == "stuck").await;
        assert!(list[0].trouble.as_ref().unwrap().contains("network of the server"), "{list:?}");
        downloads.remove(list[0].number).unwrap();
        for file in ["own/downloads", "own/downloads/places.json"] {
            let mode = std::fs::metadata(on.0.join(file)).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "{file}");
        }

        // Half a film: hidden, gone on with after a restart, and gone when it is taken off the list.
        add(&format!("{site}/slow.mkv"), "").await.unwrap();
        until(&downloads, |l| l[0].done > 0).await;
        assert!(!on.0.join("media/slow.mkv").exists());
        downloads.close().await;
        drop(downloads);
        let downloads = Downloads::open(house.clone()).unwrap();
        let list = downloads.list();
        assert!(list.len() == 3 && list[0].name == "slow.mkv" && list[0].state != "done", "{list:?}");
        downloads.remove(list[0].number).unwrap();
        let hidden = || std::fs::read_dir(on.0.join("media/.zdm-incoming")).unwrap().count();
        until(&downloads, |l| l.len() == 2 && hidden() == 0).await;
        // Also what a crash has left behind.
        downloads.close().await;
        drop(downloads);
        std::fs::create_dir_all(on.0.join("media/.zdm-incoming/left")).unwrap();
        std::fs::write(on.0.join("media/.zdm-incoming/left/half"), "x").unwrap();
        let downloads = Downloads::open(house.clone()).unwrap();
        until(&downloads, |_| hidden() == 0).await;
    }
}
