//! The list of downloads: what the window asks for, and the clock that starts them.
use crate::guard::Guard;
use crate::limit::Limiter;
use crate::names::{self, PART_SUFFIX};
use crate::parts::UNKNOWN;
use crate::queue::{self, Moment};
use crate::remote::Remote;
use crate::store::{self, DOWNLOADS, Record, SETTINGS};
use crate::{Download, Error, Id, New, Probe, Problem, Settings, State, Twin, Visit, link, run};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Handle;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;

/// How long speeds are smoothed over, in seconds.
const SMOOTH: f64 = 3.0;
const TICK: Duration = Duration::from_millis(200);
/// How long a site may take to say whether a file is still the same.
const ASK_FOR: Duration = Duration::from_secs(10);

type FreeSpace = Arc<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;

/// Waits and checks the tests replace. [`Engine::open`] uses the defaults.
#[doc(hidden)]
#[derive(Clone)]
pub struct Tuning {
    /// The first wait before trying again; each next one is twice as long.
    pub retry_wait: Duration,
    /// Tries in a row without a byte before giving up.
    pub retries: u32,
    pub read_timeout: Duration,
    pub free_space: FreeSpace,
    /// Called just before a file is made in a download's folder; the tests stall here, as a slow
    /// network folder would.
    pub before_create: Arc<dyn Fn(&Path) + Send + Sync>,
    /// What the clock on the wall says.
    pub clock: Arc<dyn Fn() -> Moment + Send + Sync>,
    /// Fetches files from servers. Without it only links of the web are taken.
    pub remote: Option<Arc<dyn Remote>>,
    /// On a server sites must not lead into its network.
    pub guard: Guard,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            retry_wait: Duration::from_secs(1),
            retries: 8,
            read_timeout: Duration::from_secs(30),
            free_space: Arc::new(|folder| fs4::available_space(folder)),
            before_create: Arc::new(|_| {}),
            clock: Arc::new(queue::here_and_now),
            remote: None,
            guard: Guard::Off,
        }
    }
}

/// Bytes per second of a counter that grows, over the last few seconds.
#[derive(Default)]
pub(crate) struct Meter {
    last: u64,
    /// Bytes and seconds, of which the older ones count less and less. Both begin at nothing, so the first readings
    /// are neither too low nor, when the first bytes come in one lump, much too high for long.
    bytes: f64,
    seconds: f64,
}

impl Meter {
    pub fn new(done: u64) -> Self {
        Self { last: done, ..Self::default() }
    }

    fn tick(&mut self, done: u64, seconds: f64) -> u64 {
        let keep = (-seconds / SMOOTH).exp();
        self.bytes = self.bytes * keep + done.saturating_sub(self.last) as f64;
        self.seconds = self.seconds * keep + seconds;
        self.last = done;
        (self.bytes / self.seconds) as u64
    }
}

/// What exists only while a download is being fetched.
pub(crate) struct Run {
    pub stop: watch::Sender<bool>,
    /// The part file, synced before progress is saved.
    pub file: Option<Arc<fs::File>>,
    /// Parts a connection is working on.
    pub owned: HashSet<usize>,
    /// Connections receiving the file right now.
    pub streaming: usize,
    /// Up to when the running time has been counted.
    pub counted: Instant,
}

pub(crate) struct Job {
    pub rec: Record,
    pub run: Option<Run>,
    pub meter: Meter,
    pub part_meters: Vec<Meter>,
    /// Removed while running; the run deletes its files as it ends.
    pub gone: Option<bool>,
}

impl Job {
    fn new(rec: Record) -> Self {
        Self { rec, run: None, meter: Meter::default(), part_meters: Vec::new(), gone: None }
    }

    pub fn stop(&self) {
        if let Some(run) = &self.run {
            let _ = run.stop.send(true);
        }
    }

    pub fn still(&mut self) {
        self.rec.d.speed = 0;
        for part in &mut self.rec.d.parts {
            part.speed = 0;
        }
    }

    /// Adds the time since the last count, for the average.
    pub fn count_time(&mut self) {
        let Some(run) = self.run.as_mut().filter(|r| r.file.is_some()) else { return };
        let passed = run.counted.elapsed().as_millis() as u64;
        run.counted += Duration::from_millis(passed);
        let rec = &mut self.rec;
        rec.ran_ms += passed;
        rec.d.average = (u128::from(rec.fetched) * 1000 / u128::from(rec.ran_ms.max(1))) as u64;
    }

    /// Forgets all progress, to fetch the file from its start.
    pub fn restart(&mut self) {
        self.rec.d.parts.clear();
        self.rec.d.done = 0;
        self.rec.validator = None;
        (self.rec.ran_ms, self.rec.fetched, self.rec.d.average) = (0, 0, 0);
        self.meter = Meter::default();
    }

    /// Ready to start, now or at its time.
    fn queue(&mut self) {
        // The clock lets it in when its queue is open.
        let later = self.rec.d.queue.is_some() || self.rec.d.start_at.is_some_and(|at| at > now());
        self.rec.d.state = if later { State::Scheduled } else { State::Waiting };
        self.rec.d.problem = None;
    }
}

/// A path as `reserved` keeps it.
pub(crate) fn key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

pub(crate) fn part_path(path: &str) -> PathBuf {
    PathBuf::from(format!("{path}{PART_SUFFIX}"))
}

pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Deletes what a removed download left.
pub(crate) fn delete(shared: &Arc<Shared>, path: String, finished: bool, delete_file: bool) {
    let part = part_path(&path);
    let shared = shared.clone();
    shared.runtime.clone().spawn_blocking(move || {
        // A save may still hold the part file open, and Windows won't delete it then.
        let _no_save = shared.saving.blocking_lock();
        let _ = fs::remove_file(part);
        // Only a file this download made.
        if finished && delete_file {
            let _ = fs::remove_file(path);
        }
    });
}

pub(crate) struct List {
    pub jobs: Vec<Job>,
    /// Paths (lower case) a file is being made at, so the disk can be waited for without the lock.
    pub reserved: HashSet<String>,
    /// Queues somebody started before their time, until they are empty.
    pushed: HashSet<u32>,
    settings: Settings,
    next_id: u64,
    pub dirty: bool,
    settings_dirty: bool,
    closed: bool,
}

impl List {
    pub fn job(&mut self, id: Id) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.rec.d.id == id && j.gone.is_none())
    }
}

pub(crate) struct Shared {
    list: Mutex<List>,
    /// Wakes the clock when there may be something to start.
    pub wake: Notify,
    /// Told when a run ends.
    pub ended: Notify,
    /// The window may call from a thread of its own.
    pub runtime: Handle,
    pub http: crate::guard::Http,
    pub limit: Limiter,
    pub tuning: Tuning,
    dir: PathBuf,
    /// Locked until the engine is closed.
    only: Mutex<Option<fs::File>>,
    /// Held while saving, which keeps part files open.
    pub saving: tokio::sync::Mutex<()>,
}

impl Shared {
    pub fn list(&self) -> MutexGuard<'_, List> {
        // A panic elsewhere must not take the whole list with it.
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Holds `path` if no download has it or is making it. Freed by taking it from `reserved`.
    pub fn reserve(&self, path: &Path) -> bool {
        // Windows and macOS don't tell capitals apart.
        let key = key(path);
        let mut list = self.list();
        !list.jobs.iter().any(|j| j.rec.d.path.to_lowercase() == key) && list.reserved.insert(key)
    }

    async fn save(self: &Arc<Self>) {
        let _turn = self.saving.lock().await;
        let (records, files, settings) = {
            let mut list = self.list();
            let records = std::mem::take(&mut list.dirty).then(|| {
                list.jobs.iter().filter(|j| j.gone.is_none()).map(|j| j.rec.clone()).collect::<Vec<_>>()
            });
            let files: Vec<_> = list.jobs.iter().filter_map(|j| j.run.as_ref()?.file.clone()).collect();
            let settings = std::mem::take(&mut list.settings_dirty).then(|| list.settings.clone());
            (records, files, settings)
        };
        let dir = self.dir.clone();
        let written = tokio::task::spawn_blocking(move || {
            let records = records.map(|r| {
                // The progress about to be claimed must survive a power cut.
                for file in files {
                    let _ = file.sync_data();
                }
                store::save(&dir, DOWNLOADS, &r)
            });
            let settings = settings.map(|s| store::save(&dir, SETTINGS, &s));
            (records.is_some_and(|r| r.is_err()), settings.is_some_and(|r| r.is_err()))
        })
        .await;
        // Try again at the next turn.
        let (records, settings) = written.unwrap_or((true, true));
        let mut list = self.list();
        list.dirty |= records;
        list.settings_dirty |= settings;
    }
}

pub struct Engine {
    shared: Arc<Shared>,
}

impl Engine {
    /// Loads the list and settings kept in `dir`. Call inside a tokio runtime.
    pub fn open(dir: &Path, remote: Arc<dyn Remote>) -> Result<Arc<Engine>, Error> {
        Self::open_with(dir, Tuning { remote: Some(remote), ..Tuning::default() })
    }

    #[doc(hidden)]
    pub fn open_with(dir: &Path, tuning: Tuning) -> Result<Arc<Engine>, Error> {
        let folder = |_| Error::new("ZDM can't use the folder where it keeps its list.");
        fs::create_dir_all(dir).map_err(folder)?;
        let only = fs::File::create(dir.join("lock")).map_err(folder)?;
        // Two engines would write over each other's list. The system frees the lock if ZDM crashes.
        match only.try_lock() {
            Err(fs::TryLockError::WouldBlock) => return Err(Error::new("ZDM is already open.")),
            // Some network drives have no locks; the list is still worth opening.
            Ok(()) | Err(fs::TryLockError::Error(_)) => {}
        }
        let settings: Settings = store::load(dir, SETTINGS).map_err(folder)?;
        let records: Vec<Record> = store::load(dir, DOWNLOADS).map_err(folder)?;
        let http = link::client(tuning.read_timeout, tuning.guard)
            .map_err(|_| Error::new("ZDM couldn't set up secure connections on this computer."))?;
        let next_id = records.iter().map(|r| r.d.id.0).max().unwrap_or(0) + 1;
        let mut jobs: Vec<Job> = records.into_iter().map(Job::new).collect();
        jobs.iter_mut().for_each(Job::still);
        let shared = Arc::new(Shared {
            limit: Limiter::new(settings.down_limit),
            list: Mutex::new(List {
                jobs,
                reserved: HashSet::new(),
                pushed: HashSet::new(),
                settings,
                next_id,
                dirty: false,
                settings_dirty: false,
                closed: false,
            }),
            wake: Notify::new(),
            ended: Notify::new(),
            runtime: Handle::current(),
            http,
            tuning,
            dir: dir.to_owned(),
            only: Mutex::new(Some(only)),
            saving: tokio::sync::Mutex::new(()),
        });
        tokio::spawn(clock(shared.clone()));
        Ok(Arc::new(Engine { shared }))
    }

    /// What the site says about a link.
    pub async fn probe(&self, url: &str) -> Result<Probe, Error> {
        let info = self.info(url, &Visit::default()).await?;
        let resumable = info.ranges && info.validator.is_some();
        Ok(Probe { name: info.name, size: info.size, resumable })
    }

    async fn info(&self, url: &str, visit: &Visit) -> Result<link::Info, Error> {
        if let Some((remote, url)) = self.shared.tuning.remote.as_ref().zip(link::on_a_server(url)) {
            let info = link::probe_server(remote.as_ref(), url).await;
            return info.map_err(|fail| Error::new(fail.message()));
        }
        let url = web(url)?;
        link::probe(&self.shared.http, url, visit).await.map_err(|fail| Error::new(fail.message()))
    }

    /// Puts a download in the list. It starts when there is room, or at `start_at`.
    pub async fn add(&self, new: New) -> Result<Id, Error> {
        let server = link::on_a_server(&new.url).filter(|_| self.shared.tuning.remote.is_some());
        let url = server.map_or_else(|| web(&new.url), Ok)?;
        let sha256 = match new.sha256.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) => {
                Some(s.to_ascii_lowercase())
            }
            Some(_) => return Err(Error::new("A SHA-256 checksum has 64 letters and digits, 0-9 and a-f.")),
            None => None,
        };
        let name = if new.name.trim().is_empty() {
            // Without an answer the address still gives a name; the download itself reports the trouble.
            match self.info(url.as_str(), &new.visit).await {
                Ok(info) => info.name,
                Err(_) => names::safe(&link::name_in(&url)),
            }
        } else {
            names::safe(&new.name)
        };
        let shared = self.shared.clone();
        let added = tokio::task::spawn_blocking(move || {
            let (folder, connections) = {
                let list = shared.list();
                let folder =
                    if new.folder.is_empty() { list.settings.folder.clone() } else { new.folder.clone() };
                let connections =
                    if new.connections == 0 { list.settings.connections } else { new.connections };
                (PathBuf::from(folder), connections.clamp(1, 16))
            };
            if !folder.is_absolute() {
                return Err(Error::new("Choose a folder to save the file in."));
            }
            let unusable = |_| Error::new("The file can't be saved in that folder.");
            fs::create_dir_all(&folder).map_err(unusable)?;
            // The disk may be slow: only the name is held while waiting for it, never the list,
            // which the window reads as it draws.
            let name = names::unique(&folder, &name, |p| !shared.reserve(p));
            let target = folder.join(&name);
            (shared.tuning.before_create)(&target);
            let path = target.to_string_lossy().into_owned();
            // Holds the name on disk from now on.
            let made = fs::File::create_new(part_path(&path));
            let mut list = shared.list();
            list.reserved.remove(&key(&target));
            made.map_err(unusable)?;
            let id = Id(list.next_id);
            list.next_id += 1;
            let d = Download {
                id,
                url: url.into(),
                name,
                path,
                size: None,
                done: 0,
                speed: 0,
                average: 0,
                parts: Vec::new(),
                resumable: false,
                state: State::Waiting,
                problem: None,
                added: now(),
                start_at: new.start_at,
                queue: new.queue,
                finished: None,
                sha256,
            };
            let mut job = Job::new(Record {
                d,
                connections,
                validator: None,
                ran_ms: 0,
                fetched: 0,
                visit: new.visit,
                replace: false,
            });
            job.queue();
            list.jobs.push(job);
            list.dirty = true;
            Ok(id)
        })
        .await;
        let id = added.map_err(|_| Error::new("The download couldn't be added."))??;
        self.shared.wake.notify_one();
        Ok(id)
    }

    /// The download this could be the same as, newest first: by its link, else by its name. Asks nobody.
    pub fn like(&self, new: &New) -> Option<Id> {
        let url: String = web(&new.url).ok()?.into();
        let list = self.shared.list();
        let here = || list.jobs.iter().rev().filter(|j| j.gone.is_none()).map(|j| &j.rec.d);
        let named = |d: &&Download| {
            !new.name.trim().is_empty()
                && d.size.is_some()
                && names::is_or_follows(&d.name, &names::safe(&new.name))
        };
        here().find(|d| d.url == url).or_else(|| here().find(named)).map(|d| d.id)
    }

    /// The same as [`Engine::like`], but sure of it: where it takes a question to the site, that is asked.
    pub async fn twin(&self, new: &New) -> Option<Twin> {
        let id = self.like(new)?;
        let (d, validator) = {
            let mut list = self.shared.list();
            let rec = &list.job(id)?.rec;
            (rec.d.clone(), rec.validator.clone())
        };
        let linked = web(&new.url).is_ok_and(|url| url.as_str() == d.url);
        let twin = Twin { id, there: false, changed: false, size: d.size };
        if linked && d.state != State::Done {
            return Some(twin);
        }
        let path = d.path.clone();
        let there = d.state == State::Done
            && tokio::task::spawn_blocking(move || fs::metadata(path).is_ok_and(|m| m.is_file()))
                .await
                .unwrap_or(false);
        if d.state == State::Done && !there {
            return linked.then_some(twin);
        }
        // A site that takes its time must not keep a download from starting.
        let asked = tokio::time::timeout(ASK_FOR, self.info(&new.url, &new.visit)).await;
        let Some(info) = asked.ok().and_then(Result::ok) else {
            return linked.then_some(Twin { there, ..twin });
        };
        let other_size = info.size.is_some() && d.size.is_some() && info.size != d.size;
        let other_tag = info.validator.is_some() && validator.is_some() && info.validator != validator;
        if linked {
            return Some(Twin { there, changed: other_size || other_tag, size: info.size, ..twin });
        }
        // Another link: the same size says enough of a whole file, but what is unfinished may not be mixed.
        let same = info.size.is_some() && info.size == d.size && (there || !other_tag);
        same.then_some(Twin { there, ..twin })
    }

    /// What the file would be called if it were added now.
    pub fn name_for(&self, new: &New) -> String {
        let list = self.shared.list();
        let folder = if new.folder.is_empty() { list.settings.folder.clone() } else { new.folder.clone() };
        let taken: Vec<PathBuf> = list.jobs.iter().map(|j| PathBuf::from(&j.rec.d.path)).collect();
        // The disk may be slow.
        drop(list);
        names::unique(Path::new(&folder), &names::safe(&new.name), |p| taken.iter().any(|t| key(t) == key(p)))
    }

    /// Downloads this one once more in its own place, or goes on with it where it stopped. The finished file stays
    /// until the new one is complete.
    pub fn again(&self, id: Id, new: New) -> Result<(), Error> {
        let url: String = web(&new.url)?.into();
        let mut list = self.shared.list();
        let at = list.jobs.iter().position(|j| j.rec.d.id == id && j.gone.is_none());
        let at = at.ok_or_else(|| Error::new("That download is no longer in the list."))?;
        match list.jobs[at].rec.d.state {
            // It is on its way.
            State::Running | State::Waiting | State::Scheduled => return Ok(()),
            State::Done => {
                let mut job = list.jobs.remove(at);
                job.restart();
                let d = &mut job.rec.d;
                // What was known of the old file isn't true of the new one.
                (d.size, d.sha256, d.finished) = (None, None, None);
                (d.start_at, d.queue, d.added) = (new.start_at, new.queue, now());
                (d.url, job.rec.visit, job.rec.replace) = (url, new.visit, true);
                job.queue();
                // As new as any other.
                list.jobs.push(job);
            }
            State::Paused | State::NeedsYou => {
                let job = &mut list.jobs[at];
                // The old link or its sign-in may have run out.
                (job.rec.d.url, job.rec.visit) = (url, new.visit);
                resume(job);
            }
        }
        list.dirty = true;
        drop(list);
        self.shared.wake.notify_one();
        Ok(())
    }

    /// The downloads, newest last.
    pub fn list(&self) -> Vec<Download> {
        let list = self.shared.list();
        let shown = list.jobs.iter().filter(|j| j.gone.is_none());
        let (moment, time) = ((self.shared.tuning.clock)(), now());
        let opens = |id: u32| {
            let queue = list.settings.queues.iter().find(|q| q.id == id)?;
            Some(time - time % 60 + i64::from(queue::opens_in(queue, moment)?) * 60)
        };
        shown
            .map(|job| {
                let mut d = job.rec.d.clone();
                for part in &mut d.parts {
                    if part.end == UNKNOWN {
                        part.end = part.start + part.done;
                    }
                }
                d.parts.sort_by_key(|p| p.start);
                if d.state == State::Scheduled
                    && let Some(id) = d.queue
                {
                    d.start_at = opens(id);
                }
                d
            })
            .collect()
    }

    fn change(&self, change: impl FnOnce(&mut List)) {
        let mut list = self.shared.list();
        change(&mut list);
        list.dirty = true;
        drop(list);
        self.shared.wake.notify_one();
    }

    pub fn pause(&self, id: Id) {
        self.change(|list| list.job(id).into_iter().for_each(pause));
    }

    pub fn pause_all(&self) {
        self.change(|list| list.jobs.iter_mut().for_each(pause));
    }

    /// Goes on with a paused or stopped download. A scheduled one starts now.
    pub fn resume(&self, id: Id) {
        self.change(|list| {
            if let Some(job) = list.job(id) {
                if job.rec.d.state == State::Scheduled {
                    (job.rec.d.start_at, job.rec.d.queue) = (None, None);
                }
                resume(job);
            }
        });
    }

    /// Puts a download in a queue, or takes it out of all.
    pub fn put_in(&self, id: Id, queue: Option<u32>) {
        self.change(|list| {
            let there = queue.is_none_or(|id| list.settings.queues.iter().any(|q| q.id == id));
            if let Some(job) = list.job(id).filter(|_| there) {
                (job.rec.d.queue, job.rec.d.start_at) = (queue, None);
                if job.rec.d.state == State::Scheduled {
                    job.queue();
                }
            }
        });
    }

    /// Lets a queue run before its time, until nothing in it waits any more.
    pub fn start_queue(&self, id: u32) {
        self.change(|list| {
            list.pushed.insert(id);
        });
    }

    pub fn resume_all(&self) {
        self.change(|list| {
            list.jobs.iter_mut().filter(|j| j.rec.d.state == State::Paused).for_each(resume);
        });
    }

    /// Takes a download off the list with its unfinished data, and the finished file if asked.
    pub fn remove(&self, id: Id, delete_file: bool) {
        self.change(|list| {
            let Some(at) = list.jobs.iter().position(|j| j.rec.d.id == id && j.gone.is_none()) else {
                return;
            };
            let job = &mut list.jobs[at];
            if job.run.is_some() {
                job.gone = Some(delete_file);
                job.stop();
            } else {
                let job = list.jobs.remove(at);
                delete(&self.shared, job.rec.d.path, job.rec.d.state == State::Done, delete_file);
            }
        });
    }

    /// Replaces a link that stopped working, keeping what is here if it is the same file.
    pub async fn new_link(&self, id: Id, url: &str) -> Result<(), Error> {
        let info = self.info(url, &Visit::default()).await?;
        let url: String = web(url)?.into();
        let mut list = self.shared.list();
        let gone = || Error::new("That download is no longer in the list.");
        let job = list.job(id).ok_or_else(gone)?;
        let rec = &mut job.rec;
        if rec.d.state == State::Done {
            return Err(Error::new("This download is already finished."));
        }
        if rec.d.done > 0 {
            let other_size = rec.d.size.is_some() && info.size != rec.d.size;
            let other_tag = rec.validator.is_some() && info.validator != rec.validator;
            if other_size || other_tag {
                return Err(Error::new(
                    "That link is for a different file. Add it as a new download instead.",
                ));
            }
        } else {
            // The next run looks at the file afresh. Parts stay: a run may still be on them.
            rec.d.size = None;
            rec.validator = None;
        }
        job.rec.d.url = url;
        // They were for the old link, which may have been another site.
        (job.rec.visit.cookies, job.rec.visit.referrer) = (None, None);
        job.stop();
        job.queue();
        list.dirty = true;
        drop(list);
        self.shared.wake.notify_one();
        Ok(())
    }

    pub fn settings(&self) -> Settings {
        self.shared.list().settings.clone()
    }

    pub fn set_settings(&self, mut settings: Settings) {
        settings.connections = settings.connections.clamp(1, 16);
        settings.at_once = settings.at_once.max(1);
        self.shared.limit.set(settings.down_limit);
        let mut list = self.shared.list();
        list.settings = settings;
        list.settings_dirty = true;
        drop(list);
        self.shared.wake.notify_one();
    }

    /// Stops everything and saves. What was running goes on at the next `open`.
    pub async fn close(&self) {
        self.stop();
        loop {
            let ended = self.shared.ended.notified();
            tokio::pin!(ended);
            // Listen before looking, so a run ending in between isn't missed.
            ended.as_mut().enable();
            if self.shared.list().jobs.iter().all(|j| j.run.is_none()) {
                break;
            }
            ended.await;
        }
        self.shared.list().dirty = true;
        self.shared.save().await;
        self.shared.only.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    fn stop(&self) {
        let mut list = self.shared.list();
        list.closed = true;
        list.jobs.iter().for_each(Job::stop);
        drop(list);
        self.shared.wake.notify_one();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn web(url: &str) -> Result<reqwest::Url, Error> {
    link::web(url).ok_or_else(|| Error::new("ZDM downloads links that start with http:// or https://."))
}

fn pause(job: &mut Job) {
    if matches!(job.rec.d.state, State::Running | State::Waiting | State::Scheduled) {
        job.rec.d.state = State::Paused;
        job.still();
        job.stop();
    }
}

fn resume(job: &mut Job) {
    if matches!(job.rec.d.state, State::Running | State::Done) {
        return;
    }
    // What is here can't be completed, so begin again.
    if matches!(job.rec.d.problem, Some(Problem::Changed | Problem::WrongChecksum)) {
        job.rec.d.size = None;
        job.restart();
    }
    job.queue();
}

/// Starts what is due, keeps the speeds current and saves about once a second.
async fn clock(shared: Arc<Shared>) {
    let mut tick = tokio::time::interval(TICK);
    let (mut measured, mut saved) = (Instant::now(), Instant::now());
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = shared.wake.notified() => {}
        }
        {
            let mut list = shared.list();
            if list.closed {
                return;
            }
            start(&shared, &mut list);
            let passed = measured.elapsed();
            if passed >= TICK {
                measured = Instant::now();
                measure(&mut list, passed);
            }
        }
        if saved.elapsed() >= Duration::from_secs(1) {
            saved = Instant::now();
            shared.save().await;
        }
    }
}

/// Lets the downloads of open queues in, and stops those whose hours are over.
fn mind_the_hours(list: &mut List, now: Moment) {
    let List { jobs, settings, pushed, .. } = list;
    pushed.retain(|id| {
        let of_it = |j: &&Job| j.rec.d.queue == Some(*id);
        jobs.iter()
            .filter(of_it)
            .any(|j| matches!(j.rec.d.state, State::Scheduled | State::Waiting | State::Running))
    });
    for job in jobs {
        let Some(id) = job.rec.d.queue else { continue };
        let Some(queue) = settings.queues.iter().find(|q| q.id == id) else {
            // Its queue was taken away.
            job.rec.d.queue = None;
            continue;
        };
        if !queue::is_open(queue, now) && !pushed.contains(&id) {
            if matches!(job.rec.d.state, State::Running | State::Waiting) {
                job.rec.d.state = State::Scheduled;
                job.still();
                job.stop();
            }
        } else if job.rec.d.state == State::Scheduled {
            job.rec.d.state = State::Waiting;
        }
    }
}

fn start(shared: &Arc<Shared>, list: &mut List) {
    mind_the_hours(list, (shared.tuning.clock)());
    let mut room = usize::from(list.settings.at_once.max(1));
    let mut in_queue: HashMap<u32, usize> =
        list.settings.queues.iter().map(|q| (q.id, usize::from(q.at_once.max(1)))).collect();
    let time = now();
    for job in &mut list.jobs {
        match job.rec.d.state {
            State::Scheduled
                if job.rec.d.queue.is_none() && job.rec.d.start_at.is_none_or(|at| at <= time) =>
            {
                job.rec.d.state = State::Waiting;
            }
            State::Running if job.run.is_some() => {
                let own = job.rec.d.queue.and_then(|id| in_queue.get_mut(&id));
                // Fewer may run at once than before.
                if room == 0 || own.as_ref().is_some_and(|own| **own == 0) {
                    job.rec.d.state = State::Waiting;
                    job.still();
                    job.stop();
                } else if let Some(own) = own {
                    *own -= 1;
                }
                room = room.saturating_sub(1);
            }
            _ => {}
        }
    }
    // What was running when the engine closed goes first, then the rest in order.
    for wanted in [State::Running, State::Waiting] {
        for job in &mut list.jobs {
            if job.rec.d.state != wanted || job.run.is_some() || job.gone.is_some() {
                continue;
            }
            let own = job.rec.d.queue.and_then(|id| in_queue.get_mut(&id));
            if room == 0 || own.as_ref().is_some_and(|own| **own == 0) {
                job.rec.d.state = State::Waiting;
                continue;
            }
            room -= 1;
            if let Some(own) = own {
                *own -= 1;
            }
            job.rec.d.state = State::Running;
            job.meter = Meter::new(job.rec.d.done);
            job.part_meters.clear();
            let (stop, stopped) = watch::channel(false);
            let counted = Instant::now();
            job.run = Some(Run { stop, file: None, owned: HashSet::new(), streaming: 0, counted });
            list.dirty = true;
            tokio::spawn(run::run(shared.clone(), job.rec.d.id, stopped));
        }
    }
}

fn measure(list: &mut List, passed: Duration) {
    let seconds = passed.as_secs_f64();
    for job in &mut list.jobs {
        // Nothing is being received while the site is first asked about the file.
        if job.rec.d.state != State::Running || job.run.as_ref().is_none_or(|r| r.file.is_none()) {
            continue;
        }
        job.count_time();
        let rec = &mut job.rec;
        rec.d.speed = job.meter.tick(rec.d.done, seconds);
        for (i, part) in rec.d.parts.iter_mut().enumerate() {
            if job.part_meters.len() == i {
                job.part_meters.push(Meter::new(part.done));
            }
            part.speed = job.part_meters[i].tick(part.done, seconds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Meter;

    #[test]
    fn z04_the_speed_is_right_soon_and_calm() {
        // 1 MB a second, that comes in lumps of half a MB, and the first one at once.
        let mut meter = Meter::new(0);
        let mut done = 0;
        for tick in 0..50 {
            if tick % 5 < 1 || tick % 5 == 2 {
                done += 500_000;
            }
            let speed = meter.tick(done, 0.2);
            if tick >= 14 {
                assert!((880_000..=1_150_000).contains(&speed), "{speed} at {tick}");
            }
        }
        // Nothing comes any more: it falls, and is almost gone after ten seconds.
        let after = (0..50).map(|_| meter.tick(done, 0.2)).last().unwrap();
        assert!(after < 50_000, "{after}");
    }
}
