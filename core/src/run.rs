//! One download from the first question to the finished file.
use crate::engine::{self, Job, Meter, Shared, part_path};
use crate::link::{self, Fail};
use crate::parts::{self, UNKNOWN};
use crate::remote::{Body, Bytes, Remote};
use crate::{Id, Problem, State, Visit, mark, names};
use reqwest::header;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::Instant;

/// Bytes gathered before they are written and counted.
const BUFFER: usize = 256 * 1024;
const FLUSH_EVERY: Duration = Duration::from_millis(250);
/// The most the speed limit hands out at once.
const PIECE: usize = 16 * 1024;
/// Room to ask for when the size of the file isn't known.
const UNKNOWN_ROOM: u64 = 16 << 20;

/// Why a run ends before the file is whole.
enum Stop {
    /// Somebody else already set the download's state.
    Cancelled,
    Problem(Problem),
}

/// Why a connection leaves.
enum Leave {
    Stopped,
    /// The other connections can't help with this, so they stop too.
    All(Problem),
    /// This one gave up; the others may still finish.
    One(Problem),
}

/// Waits for `work`, unless the run is told to stop.
async fn unless<T>(stop: &mut watch::Receiver<bool>, work: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        _ = stop.wait_for(|s| *s) => None,
        done = work => Some(done),
    }
}

fn disk(error: &io::Error, needed: u64) -> Problem {
    if matches!(error.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded) {
        return Problem::NoSpace { needed, free: 0 };
    }
    Problem::Other { message: "The file couldn't be written to its folder.".into() }
}

/// Twice as long each time, plus up to half again so connections don't come back together.
fn backoff(shared: &Shared, tries: u32, asked: Option<Duration>) -> Duration {
    use std::hash::{BuildHasher, RandomState};
    let wait = shared.tuning.retry_wait.saturating_mul(1 << (tries.min(6) - 1)).min(Duration::from_secs(30));
    let jitter = wait.mul_f64((RandomState::new().hash_one(tries) % 1000) as f64 / 2000.0);
    asked.unwrap_or(wait) + jitter
}

/// Runs `change` on the download, unless it was removed.
fn with<T>(shared: &Shared, id: Id, change: impl FnOnce(&mut Job) -> T) -> Option<T> {
    shared.list().job(id).map(change)
}

pub(crate) async fn run(shared: Arc<Shared>, id: Id, stopped: watch::Receiver<bool>) {
    // A task of its own, so that even a panic leaves the download in an honest state.
    let outcome = tokio::spawn(drive(shared.clone(), id, stopped)).await.unwrap_or_else(|_| {
        Err(Stop::Problem(Problem::Other { message: "Something went wrong inside ZDM.".into() }))
    });
    let mut list = shared.list();
    if let Some(at) = list.jobs.iter().position(|j| j.rec.d.id == id) {
        let job = &mut list.jobs[at];
        job.count_time();
        job.run = None;
        job.still();
        match outcome {
            Ok(()) => {
                job.rec.d.state = State::Done;
                job.rec.d.problem = None;
                job.rec.d.finished = Some(engine::now());
                // The file is here; its sign-in isn't needed any more.
                job.rec.visit.cookies = None;
            }
            // Paused or queued again meanwhile: that wins.
            Err(Stop::Problem(problem)) if job.rec.d.state == State::Running => {
                job.rec.d.state = State::NeedsYou;
                job.rec.d.problem = Some(problem);
            }
            Err(_) => {}
        }
        if let Some(delete_file) = job.gone {
            let job = list.jobs.remove(at);
            engine::delete(&shared, job.rec.d.path, job.rec.d.state == State::Done, delete_file);
        }
        list.dirty = true;
    }
    drop(list);
    shared.ended.notify_waiters();
    shared.wake.notify_one();
}

async fn drive(shared: Arc<Shared>, id: Id, mut stop: watch::Receiver<bool>) -> Result<(), Stop> {
    let (url, path, complete, visit) = with(&shared, id, |job| {
        let d = &job.rec.d;
        let complete = d.size.is_some_and(|size| d.done == size && !d.parts.is_empty());
        (d.url.clone(), d.path.clone(), complete.then_some(d.done), job.rec.visit.clone())
    })
    .ok_or(Stop::Cancelled)?;
    // Closed between renaming the finished file and saving that it was done.
    if let Some(size) = complete
        && !part_path(&path).exists()
        && fs::metadata(&path).is_ok_and(|m| m.len() == size)
    {
        return Ok(());
    }
    let remote = shared.tuning.remote.clone().filter(|_| link::on_a_server(&url).is_some());
    let url = if remote.is_some() { link::on_a_server(&url) } else { link::web(&url) };
    let url = url.ok_or(Stop::Problem(Problem::Other { message: "This link isn't valid.".into() }))?;

    // Ask about the file, trying again while the site doesn't answer.
    let mut tries = 0;
    let info = loop {
        let asking = async {
            match &remote {
                Some(remote) => link::probe_server(remote.as_ref(), url.clone()).await,
                None => link::probe(&shared.http, url.clone(), &visit).await,
            }
        };
        let answer = unless(&mut stop, asking).await;
        let fail = match answer.ok_or(Stop::Cancelled)? {
            Ok(info) => break info,
            Err(fail) => fail,
        };
        tries += 1;
        if fail.hopeless() || tries > shared.tuning.retries {
            return Err(Stop::Problem(fail.problem()));
        }
        let wait = backoff(&shared, tries, fail.wait());
        unless(&mut stop, tokio::time::sleep(wait)).await.ok_or(Stop::Cancelled)?;
    };

    let part = part_path(&path);
    let opening = part.clone();
    let (file, length) = on_disk(move || {
        let file = open_part(&opening)?;
        let length = file.metadata()?.len();
        Ok((file, length))
    })
    .await?;
    let file = Arc::new(file);

    // Decide what of the earlier work still counts.
    let (connections, remaining, fresh) = {
        let mut list = shared.list();
        let job = list.job(id).ok_or(Stop::Cancelled)?;
        if job.rec.d.state != State::Running {
            return Err(Stop::Cancelled);
        }
        let rec = &job.rec;
        let started = rec.d.done > 0;
        let other_size = rec.d.size.is_some() && rec.d.size != info.size;
        let other_tag = rec.validator.is_some() && rec.validator != info.validator;
        if started && (other_size || other_tag) {
            return Err(Stop::Problem(Problem::Changed));
        }
        // Without a validator or ranges, old bytes can't be trusted to fit new ones.
        let usable = started
            && info.ranges
            && rec.validator.is_some()
            && parts::whole(&rec.d.parts, info.size)
            && rec.d.parts.iter().all(|p| p.done == 0 || p.start + p.done <= length);
        if !usable {
            job.restart();
            let connections = if info.ranges { job.rec.connections } else { 1 };
            job.rec.d.parts = parts::plan(info.size, connections);
        }
        job.meter = Meter::new(job.rec.d.done);
        job.rec.d.size = info.size;
        job.rec.d.resumable = info.ranges && info.validator.is_some();
        job.rec.validator = info.validator.clone();
        let remaining = info.size.map(|size| size.saturating_sub(job.rec.d.done));
        let connections = if info.ranges { job.rec.connections } else { 1 };
        if let Some(run) = &mut job.run {
            run.file = Some(file.clone());
            run.counted = Instant::now();
        }
        list.dirty = true;
        (connections, remaining, !usable)
    };
    if fresh {
        let emptied = file.clone();
        on_disk(move || emptied.set_len(0)).await?;
    }
    let folder = Path::new(&path).parent().unwrap_or(Path::new("."));
    check_space(&shared, folder, remaining)?;

    let stopper =
        with(&shared, id, |job| job.run.as_ref().map(|r| r.stop.clone())).flatten().ok_or(Stop::Cancelled)?;
    let mut workers = JoinSet::new();
    if info.size != Some(0) {
        for _ in 0..connections {
            let worker = Worker {
                shared: shared.clone(),
                id,
                remote: remote.clone(),
                // Every part asks the same mirror, or their validators may differ.
                url: info.url.clone(),
                at_home: info.at_home,
                origin: url.clone(),
                visit: visit.clone(),
                file: file.clone(),
                ranges: info.ranges,
                stop: stop.clone(),
            };
            workers.spawn(worker.work());
        }
    }

    let (mut fatal, mut last) = (None, None);
    let mut space = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            left = workers.join_next() => match left {
                None => break,
                Some(Ok(Leave::All(problem))) => {
                    fatal.get_or_insert(problem);
                    let _ = stopper.send(true);
                }
                Some(Ok(Leave::One(problem))) => last = Some(problem),
                Some(Ok(Leave::Stopped)) => {}
                Some(Err(_)) => {
                    last = Some(Problem::Other { message: "Something went wrong inside ZDM.".into() });
                }
            },
            _ = space.tick(), if fatal.is_none() => {
                let remaining =
                    with(&shared, id, |job| job.rec.d.size.map(|s| s.saturating_sub(job.rec.d.done))).flatten();
                if let Err(Stop::Problem(problem)) = check_space(&shared, folder, remaining) {
                    fatal = Some(problem);
                    let _ = stopper.send(true);
                }
            }
        }
    }
    if let Some(problem) = fatal {
        return Err(Stop::Problem(problem));
    }

    let (size, whole) = with(&shared, id, |job| {
        let d = &job.rec.d;
        (d.done, d.size == Some(d.done))
    })
    .ok_or(Stop::Cancelled)?;
    if !whole {
        // What is saved as here must still be here after a power cut.
        let _ = tokio::task::spawn_blocking(move || file.sync_data()).await;
        return Err(match last {
            Some(problem) if !*stop.borrow() => Stop::Problem(problem),
            _ => Stop::Cancelled,
        });
    }
    finish(shared, id, file, size).await
}

/// Disk work, away from the async threads.
async fn on_disk<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Result<T, Stop> {
    let done = tokio::task::spawn_blocking(work).await.map_err(|_| Stop::Cancelled)?;
    done.map_err(|e| Stop::Problem(disk(&e, 0)))
}

fn check_space(shared: &Shared, folder: &Path, remaining: Option<u64>) -> Result<(), Stop> {
    let needed = remaining.unwrap_or(UNKNOWN_ROOM);
    // A folder whose free space can't be read is left to the writes to judge.
    // ponytail: asked on the async thread; it is one quick system call.
    match (shared.tuning.free_space)(folder) {
        Ok(free) if free < needed => Err(Stop::Problem(Problem::NoSpace { needed, free })),
        _ => Ok(()),
    }
}

fn part_options() -> fs::OpenOptions {
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE, without FILE_SHARE_DELETE: while we hold the file nobody
        // can rename it, swap it or delete it.
        options.share_mode(0x1 | 0x2);
        // FILE_FLAG_OPEN_REPARSE_POINT: a link is opened itself, not followed, and then refused.
        options.custom_flags(0x0020_0000);
    }
    options
}

/// Opens the part file, never through a link someone else put in its place.
fn open_part(path: &Path) -> io::Result<fs::File> {
    match path.symlink_metadata() {
        Ok(checked) if !checked.is_file() => Err(io::ErrorKind::InvalidInput.into()),
        Ok(checked) => {
            let file = part_options().open(path)?;
            // It may have been swapped between the look and the open.
            let opened = file.metadata()?;
            if ours_alone(&opened) && same_file(&checked, &opened) {
                Ok(file)
            } else {
                Err(io::ErrorKind::InvalidInput.into())
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            part_options().create_new(true).open(path)
        }
        Err(e) => Err(e),
    }
}

/// A plain file with this one name: writing into a hard link would change the other file too.
#[cfg(unix)]
fn ours_alone(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.is_file() && meta.nlink() == 1
}

// ponytail: stable std can't count hard links on Windows (`number_of_links` is unstable), so a hard
// link put in place of a part file isn't noticed there. Making one needs write access to the folder.
#[cfg(windows)]
fn ours_alone(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // FILE_ATTRIBUTE_REPARSE_POINT
    meta.is_file() && meta.file_attributes() & 0x400 == 0
}

/// Whether the name `path` still means the open `file`, and not a link or another file.
fn still_named(path: &Path, file: &fs::File) -> bool {
    matches!((path.symlink_metadata(), file.metadata()), (Ok(named), Ok(open)) if same_file(&named, &open))
}

#[cfg(unix)]
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.is_file() && b.is_file() && (a.dev(), a.ino()) == (b.dev(), b.ino())
}

/// Windows gives no file number in stable std. The share mode of the held handle is what keeps the name
/// on this file.
#[cfg(windows)]
fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    a.is_file() && b.is_file()
}

#[cfg(unix)]
fn write_at(file: &fs::File, data: &[u8], at: u64) -> io::Result<()> {
    // Goes on after short writes and interruptions.
    std::os::unix::fs::FileExt::write_all_at(file, data, at)
}

#[cfg(windows)]
fn write_at(file: &fs::File, mut data: &[u8], mut at: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !data.is_empty() {
        match file.seek_write(data, at) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => (data, at) = (&data[n..], at + n as u64),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Checks the whole file and gives it its real name.
async fn finish(shared: Arc<Shared>, id: Id, file: Arc<fs::File>, size: u64) -> Result<(), Stop> {
    let (path, sha256) =
        with(&shared, id, |job| (job.rec.d.path.clone(), job.rec.d.sha256.clone())).ok_or(Stop::Cancelled)?;
    let part = part_path(&path);
    let held = file.clone();
    let checked = tokio::task::spawn_blocking(move || {
        // A restart may have left a longer file.
        held.set_len(size)?;
        held.sync_all()?;
        let Some(want) = sha256 else { return Ok(true) };
        let mut hash = Sha256::new();
        let mut reader = &*held;
        reader.rewind()?;
        let mut buffer = vec![0; BUFFER];
        loop {
            match reader.read(&mut buffer)? {
                0 => break,
                n => hash.update(&buffer[..n]),
            }
        }
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Ok::<_, io::Error>(got == want)
    })
    .await;
    match checked {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => return Err(Stop::Problem(Problem::WrongChecksum)),
        Ok(Err(e)) => return Err(Stop::Problem(disk(&e, 0))),
        Err(_) => return Err(Stop::Cancelled),
    }

    let renamed = tokio::task::spawn_blocking(move || rename(&shared, id, &part, file)).await;
    match renamed {
        Ok(Ok(true)) => Ok(()),
        // Our own words, not the system's.
        Ok(Err(e)) if e.get_ref().is_some() => Err(Stop::Problem(Problem::Other { message: e.to_string() })),
        Ok(Err(e)) => Err(Stop::Problem(disk(&e, 0))),
        Ok(Ok(false)) | Err(_) => Err(Stop::Cancelled),
    }
}

/// Gives the part file its real name. The list isn't held while the disk works; removing the download
/// meanwhile only marks it, and the run deletes what was made as it ends. False if already removed.
fn rename(shared: &Shared, id: Id, part: &Path, written: Arc<fs::File>) -> io::Result<bool> {
    let Some((path, name)) = with(shared, id, |job| (job.rec.d.path.clone(), job.rec.d.name.clone())) else {
        return Ok(false);
    };
    let mut target = PathBuf::from(path);
    (shared.tuning.before_create)(&target);
    // Somebody said that the new one takes the place of the old one. A link or a folder there is none of ours.
    let replace = with(shared, id, |job| job.rec.replace).unwrap_or(false);
    if replace && target.symlink_metadata().is_ok_and(|m| m.is_file()) {
        move_over(shared, id, part, written, &target).map_err(|e| match e.kind() {
            // Windows doesn't let go of a file that a program has open.
            io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy => io::Error::other(
                "The old file couldn't be replaced. Close the program that has it open, then try again.",
            ),
            _ => e,
        })?;
        with(shared, id, |job| job.rec.replace = false);
        return Ok(true);
    }
    let mut held = Vec::new();
    let made = loop {
        // create_new takes the name only if nobody has it: nothing is ever overwritten.
        match fs::File::create_new(&target) {
            Ok(_) => break Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let folder = target.parent().unwrap_or(Path::new(".")).to_owned();
                let name = names::unique(&folder, &names::safe(&name), |p| !shared.reserve(p));
                target = folder.join(name);
                held.push(engine::key(&target));
            }
            Err(e) => break Err(e),
        }
    };
    let made = made.and_then(|()| {
        move_over(shared, id, part, written, &target).inspect_err(|_| drop(fs::remove_file(&target)))
    });
    let mut list = shared.list();
    for key in held {
        list.reserved.remove(&key);
    }
    made?;
    // Removed or not: the run's end needs to know where the file went.
    if let Some(job) = list.jobs.iter_mut().find(|j| j.rec.d.id == id) {
        job.rec.d.name = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
        job.rec.d.path = target.to_string_lossy().into_owned();
    }
    Ok(true)
}

/// Renames the part file over the name just taken for it.
fn move_over(shared: &Shared, id: Id, part: &Path, written: Arc<fs::File>, target: &Path) -> io::Result<()> {
    // A save syncs the file through this handle; none may still be holding it when it is closed.
    let _no_save = shared.saving.blocking_lock();
    // Before the real name exists, so that nobody can open it unmarked, and before the check: after that only the
    // rename may follow.
    mark::from_the_internet(part);
    if !still_named(part, &written) {
        // What is here now isn't what was downloaded; a next try starts over.
        with(shared, id, Job::restart);
        return Err(io::Error::other("The unfinished file was moved or replaced, so ZDM didn't use it."));
    }
    // Also when it was removed meanwhile, which `with` would skip: a handle left open stops the rename on Windows.
    if let Some(job) = shared.list().jobs.iter_mut().find(|j| j.rec.d.id == id) {
        job.count_time();
        if let Some(run) = &mut job.run {
            run.file = None;
        }
    }
    // Windows refuses to rename a file held without delete sharing, so it is closed here and no
    // earlier: only the rename itself happens while its name is free to be swapped.
    drop(written);
    fs::rename(part, target)
}

/// One connection.
struct Worker {
    shared: Arc<Shared>,
    id: Id,
    /// Who fetches it, if it is not on the web.
    remote: Option<Arc<dyn Remote>>,
    url: reqwest::Url,
    origin: reqwest::Url,
    /// Whether `url` was reached without leaving the site of `origin`.
    at_home: bool,
    visit: Visit,
    /// The part file as opened once; its name is never followed again.
    file: Arc<fs::File>,
    ranges: bool,
    stop: watch::Receiver<bool>,
}

/// How one request ended, when it didn't end the connection's work.
enum Reply {
    Ended,
    Failed(Fail),
}

/// Where the bytes come from.
enum Source {
    Web(reqwest::Response),
    Server(Box<dyn Body>),
}

impl Source {
    async fn next(&mut self) -> Result<Option<Bytes>, Fail> {
        match self {
            Self::Web(response) => response.chunk().await.map_err(|_| Fail::Network),
            Self::Server(body) => Ok(body.next().await?),
        }
    }
}

impl Worker {
    /// Takes parts until none is left worth taking.
    async fn work(mut self) -> Leave {
        loop {
            if *self.stop.borrow() {
                return Leave::Stopped;
            }
            let claimed = with(&self.shared, self.id, |job| {
                let run = job.run.as_mut()?;
                let i = parts::claim(&mut job.rec.d.parts, &run.owned, self.ranges)?;
                run.owned.insert(i);
                Some(i)
            });
            let Some(Some(i)) = claimed else { return Leave::Stopped };
            let left = self.fetch(i).await;
            with(&self.shared, self.id, |job| job.run.as_mut().map(|r| r.owned.remove(&i)));
            if let Some(left) = left {
                return left;
            }
        }
    }

    fn part(&self, i: usize) -> Option<(u64, u64)> {
        with(&self.shared, self.id, |job| job.rec.d.parts.get(i).map(|p| (p.start + p.done, p.end))).flatten()
    }

    /// Fetches part `i`, trying again as needed. None when it is complete.
    async fn fetch(&mut self, i: usize) -> Option<Leave> {
        let mut tries = 0;
        // The furthest this part has come; only going further counts as progress.
        let mut furthest = self.part(i)?.0;
        loop {
            let (at, end) = self.part(i)?;
            if at >= end {
                return None;
            }
            let reply = match self.request(i, at, end).await {
                Ok(reply) => reply,
                Err(leave) => return Some(leave),
            };
            let (at, end) = self.part(i)?;
            if at >= end || (end == UNKNOWN && matches!(reply, Reply::Ended)) {
                if end == UNKNOWN {
                    with(&self.shared, self.id, |job| {
                        job.rec.d.parts[i].end = at;
                        job.rec.d.size = Some(at);
                    });
                }
                return None;
            }
            if at > furthest {
                furthest = at;
                tries = 0;
                // A site may send less than asked; just ask for the rest.
                if self.ranges && matches!(reply, Reply::Ended) {
                    continue;
                }
            }
            let fail = match reply {
                Reply::Ended => Fail::Network,
                Reply::Failed(fail) => fail,
            };
            // Refused while others receive: the site wants fewer connections, so this one goes.
            let others = with(&self.shared, self.id, |job| job.run.as_ref().is_some_and(|r| r.streaming > 0));
            if matches!(fail, Fail::Status(..)) && others == Some(true) {
                return Some(Leave::Stopped);
            }
            // The address a redirect led to may be short-lived; the link itself can give a new one.
            if fail.expired() && self.url != self.origin {
                (self.url, self.at_home) = (self.origin.clone(), true);
                continue;
            }
            if fail.hopeless() {
                return Some(Leave::One(fail.problem()));
            }
            tries += 1;
            if tries > self.shared.tuning.retries {
                return Some(Leave::One(fail.problem()));
            }
            // Without ranges the site can only start over.
            if !self.ranges {
                with(&self.shared, self.id, |job| {
                    job.rec.d.done -= job.rec.d.parts[i].done;
                    job.rec.d.parts[i].done = 0;
                    if let Some(meter) = job.part_meters.get_mut(i) {
                        *meter = Meter::default();
                    }
                    job.meter = Meter::new(job.rec.d.done);
                });
            }
            let wait = backoff(&self.shared, tries, fail.wait());
            if unless(&mut self.stop, tokio::time::sleep(wait)).await.is_none() {
                return Some(Leave::Stopped);
            }
        }
    }

    /// Opens the file on its server at `at`, if it is still the same one.
    async fn ask_server(
        &mut self,
        remote: &dyn Remote,
        at: u64,
        size: Option<u64>,
        validator: Option<String>,
    ) -> Result<Result<Source, Fail>, Leave> {
        let found = unless(&mut self.stop, remote.open(self.url.as_str(), at)).await.ok_or(Leave::Stopped)?;
        Ok(match found {
            Ok(found) if found.size != size || found.version != validator => {
                return Err(Leave::All(Problem::Changed));
            }
            Ok(found) => Ok(Source::Server(found.body)),
            Err(why) => Err(why.into()),
        })
    }

    /// Asks the site for the bytes from `at` to `end`.
    async fn ask_site(
        &mut self,
        at: u64,
        end: u64,
        size: Option<u64>,
        validator: Option<String>,
    ) -> Result<Result<Source, Fail>, Leave> {
        let mut headers = header::HeaderMap::new();
        if self.ranges {
            headers.extend(format!("bytes={at}-{}", end - 1).parse().map(|range| (header::RANGE, range)));
            // A changed file then comes whole, with 200, instead of as a piece of the new one.
            if let Some(validator) = validator.as_ref().and_then(|v| v.parse().ok()) {
                headers.insert(header::IF_RANGE, validator);
            }
        }
        let asking = link::fetch(
            &self.shared.http,
            self.url.clone(),
            &self.origin,
            &self.visit,
            &headers,
            self.at_home,
        );
        let response = match unless(&mut self.stop, asking).await.ok_or(Leave::Stopped)? {
            Ok((response, _)) => response,
            Err(fail) => return Ok(Err(fail)),
        };

        let changed = validator.as_deref().is_some_and(|v| !link::same_file(v, response.headers()));
        let status = response.status().as_u16();
        let fail = match (self.ranges, status) {
            (true, 206) => match link::content_range(response.headers()) {
                _ if changed => Some(Fail::Changed),
                Some((_, total)) if total.is_some() && total != size => Some(Fail::Changed),
                Some((Some((from, _)), _)) if from == at => None,
                _ => Some(Fail::BadReply),
            },
            (false, 200)
                if changed || response.content_length().is_some_and(|l| size.is_some_and(|s| l != s)) =>
            {
                Some(Fail::Changed)
            }
            (false, 200) => None,
            (true, 200) if changed => Some(Fail::Changed),
            (true, 416) => match link::content_range(response.headers()) {
                Some((_, total)) if total.is_some() && total != size => Some(Fail::Changed),
                _ => Some(Fail::BadReply),
            },
            (_, 200..=299) => Some(Fail::BadReply),
            _ => Some(Fail::of(&response)),
        };
        match fail {
            Some(Fail::Changed) => Err(Leave::All(Problem::Changed)),
            Some(fail) => Ok(Err(fail)),
            None => Ok(Ok(Source::Web(response))),
        }
    }

    /// One request for part `i` from `at`, written as it arrives.
    async fn request(&mut self, i: usize, at: u64, end: u64) -> Result<Reply, Leave> {
        let (size, validator) =
            with(&self.shared, self.id, |job| (job.rec.d.size, job.rec.validator.clone()))
                .ok_or(Leave::Stopped)?;
        let answer = match self.remote.clone() {
            Some(remote) => self.ask_server(remote.as_ref(), at, size, validator).await?,
            None => self.ask_site(at, end, size, validator).await?,
        };
        let mut source = match answer {
            Ok(source) => source,
            Err(fail) => return Ok(Reply::Failed(fail)),
        };

        let needed = if end == UNKNOWN { 0 } else { end - at };
        let broken = |e: io::Error| Leave::All(disk(&e, needed));
        with(&self.shared, self.id, |job| job.run.as_mut().map(|r| r.streaming += 1));

        let mut buffer = Vec::with_capacity(BUFFER + PIECE);
        let mut written = Instant::now();
        let mut position = at;
        let outcome = 'receive: loop {
            let chunk = match unless(&mut self.stop, source.next()).await {
                None => break Err(Leave::Stopped),
                Some(Ok(Some(chunk))) => chunk,
                Some(Ok(None)) => break Ok(Reply::Ended),
                Some(Err(fail)) => break Ok(Reply::Failed(fail)),
            };
            for piece in chunk.chunks(PIECE) {
                if unless(&mut self.stop, self.shared.limit.take(piece.len())).await.is_none() {
                    break 'receive Err(Leave::Stopped);
                }
                buffer.extend_from_slice(piece);
                // Another connection may have taken the end of this part meanwhile.
                let end = self.part(i).map_or(0, |p| p.1);
                let reached = position + buffer.len() as u64 >= end;
                if reached || buffer.len() >= BUFFER || written.elapsed() >= FLUSH_EVERY {
                    written = Instant::now();
                    match self.write(&mut buffer, i).await {
                        Ok(n) => position += n,
                        Err(e) => break 'receive Err(broken(e)),
                    }
                    if reached {
                        break 'receive Ok(Reply::Ended);
                    }
                }
            }
        };
        // Keep what arrived before the break.
        let last = self.write(&mut buffer, i).await;
        with(&self.shared, self.id, |job| job.run.as_mut().map(|r| r.streaming -= 1));
        last.map_err(broken)?;
        outcome
    }

    /// Writes what still belongs to part `i`, and only then counts it.
    async fn write(&self, buffer: &mut Vec<u8>, i: usize) -> io::Result<u64> {
        let Some((at, end)) = self.part(i) else { return Ok(0) };
        let n = (buffer.len() as u64).min(end.saturating_sub(at));
        if n > 0 {
            let (file, data) = (self.file.clone(), std::mem::take(buffer));
            let written =
                tokio::task::spawn_blocking(move || write_at(&file, &data[..n as usize], at).map(|()| data));
            *buffer = written.await.map_err(io::Error::other)??;
            let mut list = self.shared.list();
            if let Some(job) = list.job(self.id) {
                job.rec.d.parts[i].done += n;
                job.rec.d.done += n;
                job.rec.fetched += n;
                list.dirty = true;
            }
        }
        buffer.clear();
        Ok(n)
    }
}
