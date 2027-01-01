//! The downloads of the design, in memory. For tests, pictures, and to look at the window without a network.
use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::{Local, TimeZone};
use zdm_protocol::{Download, Id, New, Part, Probe, Problem, Settings, State, Twin};

/// Has the same functions as the real engine.
pub struct Sample {
    list: Mutex<Vec<Download>>,
    settings: Mutex<Settings>,
    /// Removed downloads, and whether their file went too.
    #[cfg(test)]
    pub removed: Mutex<Vec<(Id, bool)>>,
    #[cfg(test)]
    stuck: std::sync::atomic::AtomicBool,
    /// Finished files that were deleted, and those that the site has changed since.
    #[cfg(test)]
    pub gone: Mutex<Vec<Id>>,
    #[cfg(test)]
    pub changed: Mutex<Vec<Id>>,
}

const MB: u64 = 1_000_000;
const FOLDER: &str = "C:/Users/me/Downloads";

/// The speeds of the last two minutes, in MB/s: one download, and everything together.
#[cfg(test)]
pub const ONE_SPEED: [f32; 70] = [
    29.1, 26.8, 27.3, 25.9, 24.3, 25.6, 30.2, 32.6, 34.1, 31.1, 31.4, 29.6, 27.7, 25.9, 25.3, 30.1, 32.7,
    34.4, 35.6, 32.0, 30.3, 31.4, 33.0, 34.9, 36.5, 31.9, 32.4, 33.2, 32.6, 29.8, 30.0, 27.3, 31.5, 34.0,
    33.5, 31.3, 34.1, 33.7, 35.7, 36.8, 35.1, 33.2, 33.3, 32.1, 29.3, 28.4, 31.5, 28.0, 25.7, 28.2, 27.4,
    28.8, 29.2, 28.6, 32.9, 30.1, 29.8, 28.0, 29.9, 28.6, 28.3, 30.9, 29.6, 30.5, 33.5, 29.9, 27.1, 26.3,
    29.6, 30.9,
];
#[cfg(test)]
pub const ALL_SPEED: [f32; 40] = [
    42.6, 36.9, 42.5, 35.4, 39.3, 38.7, 32.4, 36.6, 30.6, 33.9, 29.3, 26.4, 30.9, 41.7, 35.8, 33.5, 39.7,
    50.2, 50.4, 47.1, 55.9, 44.2, 51.6, 45.9, 39.1, 33.8, 33.8, 43.5, 38.1, 42.1, 45.9, 43.5, 45.2, 37.0,
    31.3, 30.0, 38.3, 39.2, 37.7, 41.8,
];

fn at(month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    Local.with_ymd_and_hms(2026, month, day, hour, minute, 0).earliest().map_or(0, |t| t.timestamp())
}

/// The moment the design shows.
pub fn now() -> i64 {
    at(12, 25, 15, 20)
}

/// A file cut in as many parts as `parts` has pairs of per cent and speed in 0.1 MB/s.
fn download(id: u64, url: &str, folder: &str, size: u64, parts: &[(u64, u64)], state: State) -> Download {
    let name = url.trim_end_matches('/').rsplit('/').next().unwrap_or(url);
    let slash = if url.ends_with('/') { "/" } else { "" };
    let count = parts.len() as u64;
    let parts: Vec<Part> = (0..)
        .zip(parts)
        .map(|(i, (percent, speed))| {
            let (start, end) = (size * i / count, size * (i + 1) / count);
            Part { start, end, done: (end - start) * percent / 100, speed: speed * MB / 10 }
        })
        .collect();
    let speed = parts.iter().map(|p| p.speed).sum();
    Download {
        id: Id(id),
        url: url.trim_end_matches('/').into(),
        name: name.into(),
        path: format!("{FOLDER}/{folder}/{name}{slash}"),
        size: Some(size),
        done: parts.iter().map(|p| p.done).sum(),
        speed,
        average: speed * 95 / 100,
        parts,
        resumable: true,
        state,
        problem: None,
        added: at(12, 25, 15, 17),
        start_at: None,
        queue: None,
        finished: None,
        sha256: None,
    }
}

fn unfinished() -> Vec<Download> {
    use State::{NeedsYou, Paused, Running, Scheduled};
    let ubuntu = [(92, 52), (71, 44), (64, 39), (88, 50), (59, 36), (73, 43), (47, 26), (50, 24)];
    let blender = [(52, 40), (38, 30), (44, 31), (30, 20)];
    let nasa = [(24, 0), (9, 0), (11, 0), (4, 0)];
    vec![
        Download {
            sha256: Some("0".repeat(64)),
            average: 29_800_000,
            ..download(
                1,
                "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso",
                "Programs",
                5_900 * MB,
                &ubuntu,
                Running,
            )
        },
        download(
            2,
            "https://download.blender.org/release/blender-5.0-linux-x64.tar.xz",
            "Archives",
            412 * MB,
            &blender,
            Running,
        ),
        download(
            3,
            "https://files.studio.example/site-backup-2026-12-24/",
            "Documents",
            2_290 * MB,
            &[(23, 47)],
            Running,
        ),
        download(
            4,
            "https://files.studio.example/release-build.zip",
            "Archives",
            640 * MB,
            &[(55, 31)],
            Running,
        ),
        download(5, "https://images.nasa.gov/nasa-earth-2026-8k.mp4", "Video", 3_400 * MB, &nasa, Paused),
        Download {
            problem: Some(Problem::LinkExpired),
            ..download(
                6,
                "https://docs.example.com/stm32h7-datasheet.pdf",
                "Documents",
                18 * MB,
                &[(37, 0)],
                NeedsYou,
            )
        },
        Download {
            start_at: Some(at(12, 26, 2, 0)),
            queue: Some(1),
            ..download(
                7,
                "https://gutenberg.org/gutenberg-audio-collection.zip",
                "Archives",
                1_800 * MB,
                &[(0, 0)],
                Scheduled,
            )
        },
    ]
}

/// Category, ending, how many, and MB of the first.
const FINISHED: [(&str, &[(&str, u64)]); 5] = [
    ("Programs", &[("krita-6.0-x64.appimage", 391), ("inkscape-1.5.msi", 118)]),
    ("Archives", &[("release-build-1.4.zip", 612), ("dataset-part-01.zip", 2_100)]),
    ("Video", &[("aurora-timelapse.mp4", 2_000), ("lecture-07.webm", 640), ("tram-ride-4k.mkv", 5_100)]),
    ("Music", &[("field-recordings-vol2.flac", 1_100)]),
    ("Documents", &[("vlsi-lecture-notes.pdf", 22), ("workshop-notes.docx", 4)]),
];

fn finished() -> Vec<Download> {
    let mut all = Vec::new();
    for ((folder, files), count) in FINISHED.iter().zip([13, 6, 5, 4, 10]) {
        for i in 0..count {
            let (name, size) = files[i % files.len()];
            let round = i / files.len();
            let name = if round == 0 { name.to_string() } else { format!("{}-{name}", round + 1) };
            let id = 100 + all.len() as u64;
            let url = format!("https://archive.example.org/{name}");
            let mut one = download(id, &url, folder, size * MB, &[(100, 0)], State::Done);
            let when = now() - 4_000 - 50_000 * all.len() as i64;
            (one.added, one.finished) = (when - 600, Some(when));
            one.sha256 = (i == 0).then(|| "0".repeat(64));
            all.push(one);
        }
    }
    all
}

impl Sample {
    pub fn new() -> Self {
        Self::with(unfinished().into_iter().chain(finished()).collect())
    }

    fn with(list: Vec<Download>) -> Self {
        Self {
            list: Mutex::new(list),
            settings: Mutex::new(Settings { folder: FOLDER.into(), ..Settings::default() }),
            #[cfg(test)]
            removed: Mutex::default(),
            #[cfg(test)]
            stuck: Default::default(),
            #[cfg(test)]
            gone: Mutex::default(),
            #[cfg(test)]
            changed: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub fn empty() -> Self {
        Self::with(Vec::new())
    }

    /// The first download after its parts were split: 18 of them, 8 at work.
    #[cfg(test)]
    pub fn split() -> Self {
        let sample = Self::new();
        let parts: Vec<(u64, u64)> =
            (0..18).map(|i| if i % 9 < 5 { (100, 0) } else { (10 + i * 4, 39) }).collect();
        let url = "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso";
        sample.open()[0] = download(1, url, "Programs", 5_900 * MB, &parts, State::Running);
        sample
    }

    /// Change one download from the outside, like the network does.
    #[cfg(test)]
    pub fn edit(&self, id: Id, change: impl FnOnce(&mut Download)) {
        if let Some(d) = self.open().iter_mut().find(|d| d.id == id) {
            change(d);
        }
    }

    fn open(&self) -> MutexGuard<'_, Vec<Download>> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, which: impl Fn(&Download) -> bool, to: State) {
        for d in self.open().iter_mut().filter(|d| d.state != State::Done && which(d)) {
            d.state = to;
            d.problem = None;
            if to == State::Paused {
                d.speed = 0;
                d.parts.iter_mut().for_each(|p| p.speed = 0);
            }
        }
    }

    pub fn list(&self) -> Vec<Download> {
        self.open().clone()
    }

    pub async fn probe(&self, url: &str) -> Result<Probe, String> {
        let name = url.rsplit('/').next().unwrap_or_default().to_string();
        Ok(Probe { name, size: Some(5_900 * MB), resumable: true })
    }

    pub async fn add(&self, new: New) -> Result<Id, String> {
        let mut list = self.open();
        let id = Id(list.iter().map(|d| d.id.0).max().unwrap_or(0) + 1);
        let parts = vec![(0, 0); usize::from(new.connections)];
        let state = if new.queue.is_some() { State::Scheduled } else { State::Running };
        let made = download(id.0, &new.url, "", 5_900 * MB, &parts, state);
        let path = format!("{}/{}", new.folder, new.name);
        list.push(Download {
            id,
            path,
            start_at: new.start_at,
            queue: new.queue,
            sha256: new.sha256,
            ..made
        });
        Ok(id)
    }

    pub fn like(&self, new: &New) -> Option<Id> {
        let list = self.open();
        let by = |same: &dyn Fn(&Download) -> bool| list.iter().rev().find(|d| same(d)).map(|d| d.id);
        by(&|d| d.url == new.url).or_else(|| by(&|d| d.name == new.name))
    }

    /// Here only the link makes a file the same.
    pub async fn twin(&self, new: &New) -> Option<Twin> {
        let d = self.open().iter().rev().find(|d| d.url == new.url).cloned()?;
        let (gone, changed) = (self.gone.lock().unwrap(), self.changed.lock().unwrap());
        let (there, changed) = (d.state == State::Done && !gone.contains(&d.id), changed.contains(&d.id));
        Some(Twin { id: d.id, there, changed, size: d.size.map(|s| if changed { s + 200 * MB } else { s }) })
    }

    pub fn name_for(&self, new: &New) -> String {
        let (stem, end) = new.name.rsplit_once('.').unwrap_or((&new.name, ""));
        format!("{stem} (2).{end}")
    }

    pub fn again(&self, id: Id, new: New) -> Result<(), String> {
        let mut list = self.open();
        let at = list.iter().position(|d| d.id == id).ok_or("gone")?;
        let mut d = list.remove(at);
        if d.state == State::Done {
            (d.done, d.finished, d.queue) = (0, None, new.queue);
        }
        (d.url, d.state, d.problem) = (new.url, State::Running, None);
        list.push(d);
        Ok(())
    }

    pub async fn new_link(&self, id: Id, url: &str) -> Result<(), String> {
        self.open().iter_mut().filter(|d| d.id == id).for_each(|d| d.url = url.into());
        self.resume(id);
        Ok(())
    }

    pub fn pause(&self, id: Id) {
        self.change(|d| d.id == id, State::Paused);
    }

    pub fn resume(&self, id: Id) {
        self.change(|d| d.id == id, State::Running);
    }

    pub fn pause_all(&self) {
        self.change(|d| matches!(d.state, State::Running | State::Waiting), State::Paused);
    }

    pub fn resume_all(&self) {
        self.change(|d| d.state == State::Paused, State::Running);
    }

    pub fn remove(&self, id: Id, delete_file: bool) {
        #[cfg(test)]
        self.removed.lock().unwrap().push((id, delete_file));
        let _ = delete_file;
        self.open().retain(|d| d.id != id);
    }

    pub fn put_in(&self, id: Id, queue: Option<u32>) {
        self.edit(id, |d| d.queue = queue);
    }

    pub fn start_queue(&self, id: u32) {
        let mut list = self.list.lock().unwrap_or_else(PoisonError::into_inner);
        list.iter_mut().filter(|d| d.queue == Some(id)).for_each(|d| d.state = State::Running);
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_settings(&self, settings: Settings) {
        *self.settings.lock().unwrap_or_else(PoisonError::into_inner) = settings;
    }

    /// An engine that never comes to an end.
    #[cfg(test)]
    pub fn stuck(&self) {
        self.stuck.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub async fn close(&self) {
        #[cfg(test)]
        if self.stuck.load(std::sync::atomic::Ordering::Relaxed) {
            std::future::pending::<()>().await;
        }
    }
}

/// A server without a network, for tests: it knows one password and has two folders.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct Server {
    /// Another one than remembered is a changed key.
    pub key: Mutex<String>,
    pub password: String,
    /// The password store.
    pub kept: Mutex<std::collections::HashMap<String, zdm_protocol::door::Hidden>>,
    /// Passwords it was told.
    pub heard: Mutex<Vec<String>>,
    /// How often it was asked how it is doing.
    pub asked: Mutex<u64>,
    /// What was typed in its terminal.
    pub typed: Mutex<Vec<u8>>,
    /// Orders, such as `delete /a`.
    pub did: Mutex<Vec<String>>,
    /// An order with these words in it doesn't work.
    pub fails: Mutex<Option<(String, zdm_servers::Problem)>>,
}

#[cfg(test)]
impl Server {
    pub fn connect(
        &self,
        known: Option<&str>,
        with: &zdm_servers::SignIn,
    ) -> Result<(), zdm_servers::Problem> {
        use zdm_servers::{Problem, SignIn};
        let key = self.key.lock().unwrap().clone();
        let fingerprint = format!("SHA256:{key}");
        match known {
            None => return Err(Problem::NewKey { key, fingerprint }),
            Some(known) if known != key => {
                return Err(Problem::KeyChanged { before: format!("SHA256:{known}"), key, fingerprint });
            }
            Some(_) => {}
        }
        match with {
            SignIn::Password(words) => {
                self.heard.lock().unwrap().push(words.0.clone());
                if words.0 == self.password { Ok(()) } else { Err(Problem::Refused) }
            }
            // One ZDM has made by itself.
            SignIn::Key { words: None, file } if std::fs::read(file).is_ok_and(|k| k == b"key") => Ok(()),
            SignIn::Key { words: None, .. } => Err(Problem::KeyLocked { wrong: false }),
            SignIn::Key { words: Some(words), .. } if words.0 != self.password => {
                Err(Problem::KeyLocked { wrong: true })
            }
            SignIn::Key { .. } => Ok(()),
            SignIn::Agent => Err(Problem::NoAgent),
        }
    }

    pub fn health(&self) -> Option<zdm_servers::health::Reading> {
        use zdm_servers::health::{Disk, Reading, Running};
        let round = {
            let mut asked = self.asked.lock().unwrap();
            *asked += 1;
            *asked
        };
        const GB: u64 = 1_000_000_000;
        let disk = |place: &str, used, size| Disk { place: place.into(), used, size };
        let task = |name: &str, user: &str, processor, memory| Running {
            name: name.into(),
            user: user.into(),
            processor,
            memory,
        };
        Some(Reading {
            up: 1_587_600.0 + 3.0 * round as f64,
            busy: 216 * round,
            ticks: 1_200 * round,
            cores: 4,
            load: 0.7,
            memory: 8 * GB,
            memory_used: 5_100 * MB,
            received: 7_200_000 * round,
            sent: 14_100_000 * round,
            system: "Ubuntu 24.04 LTS".into(),
            kernel: "6.8.0".into(),
            disks: vec![
                disk("/", 31 * GB, 80 * GB),
                disk("/var", 142 * GB, 200 * GB),
                disk("/backup", 1_900 * GB, 2_000 * GB),
            ],
            tasks: vec![
                task("postgres", "postgres", 6.1, 1_200 * MB),
                task("node", "user", 4.8, 640 * MB),
                task("nginx", "www-data", 2.2, 14 * MB),
                task("redis-server", "redis", 0.9, 88 * MB),
            ],
        })
    }

    pub fn space(&self, folder: &str) -> Result<zdm_servers::health::Space, zdm_servers::Problem> {
        if !folder.starts_with("/var/www") {
            return Err(zdm_servers::Problem::Other("not a folder".into()));
        }
        let of = |name: &str, size| (name.to_string(), size * MB);
        let parts = vec![
            of("content", 61_200),
            of("assets", 38_700),
            of("backups-old", 24_900),
            of("logs", 11_400),
            of("node_modules", 5_800),
        ];
        Ok(zdm_servers::health::Space { all: 142_000 * MB, parts, closed: 3 })
    }

    pub fn containers(&self) -> Vec<zdm_servers::health::Container> {
        use zdm_servers::health::Container;
        use zdm_servers::health::Standing::{self, Restarting, Running, Stopped};
        let one = |name: &str, image: &str, state: Standing, since: &str, ports: &str| Container {
            name: name.into(),
            image: image.into(),
            state,
            since: since.into(),
            ports: ports.into(),
        };
        vec![
            one("cache", "redis:8", Running, "Up 18 days", "6379/tcp"),
            one("db", "postgres:18", Running, "Up 18 days", "5432/tcp"),
            one("web", "studio/site:1.5", Running, "Up 6 days", "0.0.0.0:80->80/tcp"),
            one("worker", "studio/worker:1.5", Stopped, "Exited (137) 2 hours ago", ""),
            one("mailer", "studio/mail:1.2", Restarting, "Restarting (1) 9 seconds ago", ""),
        ]
    }

    pub fn does(&self, order: &[&str]) -> Result<(), zdm_servers::Problem> {
        let order = order.join(" ");
        let fails = self.fails.lock().unwrap().clone();
        if let Some((_, why)) = fails.filter(|(words, _)| order.contains(words.as_str())) {
            return Err(why);
        }
        self.did.lock().unwrap().push(order);
        Ok(())
    }

    pub fn look(
        &self,
        folder: Option<String>,
    ) -> Result<(String, Vec<zdm_servers::Entry>), zdm_servers::Problem> {
        use zdm_servers::{Entry, Kind, Problem};
        let one = |name: &str, kind, size, changed, mode| Entry {
            name: name.into(),
            kind,
            size,
            changed: Some(changed),
            mode: Some(mode),
        };
        let folder = folder.unwrap_or_else(|| "/var/www/studio-site".into());
        let all = match folder.as_str() {
            "/var/www/studio-site" => vec![
                one("assets", Kind::Folder, None, at(12, 22, 18, 10), 0o755),
                one("content", Kind::Folder, None, at(12, 23, 21, 30), 0o755),
                one("logs", Kind::Folder, None, at(12, 25, 15, 0), 0o750),
                one(".htaccess", Kind::File, Some(1_000), at(8, 14, 10, 12), 0o644),
                one("config.toml", Kind::File, Some(2_000), at(12, 20, 16, 45), 0o600),
                one("index.html", Kind::File, Some(13_000), at(12, 23, 21, 30), 0o644),
                one("latest", Kind::Link, None, at(12, 23, 21, 30), 0o777),
                one("styles.css", Kind::File, Some(48_000), at(12, 25, 13, 21), 0o644),
            ],
            "/var/www/studio-site/assets" => Vec::new(),
            "/var/www/studio-site/content" => vec![
                one("..\\news", Kind::Folder, None, at(12, 23, 21, 30), 0o755),
                one("private", Kind::Folder, None, at(12, 23, 21, 30), 0o700),
                one("round", Kind::Link, None, at(12, 23, 21, 30), 0o777),
                one("about.md", Kind::File, Some(3_000), at(12, 23, 21, 30), 0o644),
            ],
            "/var/www/studio-site/content/..\\news" => {
                vec![one("first post.md", Kind::File, Some(4_000), at(12, 23, 21, 30), 0o644)]
            }
            "/var/www/studio-site/content/private" => return Err(Problem::NotAllowed),
            "/var/www" => vec![one("studio-site", Kind::Folder, None, at(12, 25, 15, 0), 0o755)],
            "/var/www/studio-site/logs" => return Err(Problem::NotAllowed),
            _ => return Err(Problem::NotFound),
        };
        Ok((folder, all))
    }
}
