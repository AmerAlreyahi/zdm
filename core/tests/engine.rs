//! The engine against a site that misbehaves on request. Names say which Z-04 behaviour they prove.
mod nas;
mod server;

use nas::Nas;
use server::Server;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zdm_core::{Download, Engine, Id, Moment, New, Problem, Settings, State, Tuning, Twin, Visit};

const MIB: usize = 1 << 20;

/// A folder that goes when the test does.
struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("zdm-test-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn files(&self) -> PathBuf {
        self.0.join("files")
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn quick() -> Tuning {
    Tuning { retry_wait: Duration::from_millis(5), retries: 4, ..Tuning::default() }
}

fn engine(temp: &Temp) -> Arc<Engine> {
    Engine::open_with(&temp.0, quick()).unwrap()
}

fn new(temp: &Temp, url: String, connections: u8) -> New {
    let folder = temp.files().to_string_lossy().into_owned();
    New {
        url,
        name: String::new(),
        folder,
        connections,
        start_at: None,
        queue: None,
        sha256: None,
        visit: Visit::default(),
    }
}

fn get(engine: &Engine, id: Id) -> Download {
    engine.list().into_iter().find(|d| d.id == id).expect("in the list")
}

async fn until(engine: &Engine, id: Id, what: impl Fn(&Download) -> bool) -> Download {
    let began = Instant::now();
    loop {
        let d = get(engine, id);
        if what(&d) {
            return d;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "stuck: {d:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

async fn ended(engine: &Engine, id: Id) -> Download {
    until(engine, id, |d| matches!(d.state, State::Done | State::NeedsYou)).await
}

#[track_caller]
fn identical(d: &Download, server: &Server) {
    assert_eq!(d.state, State::Done, "{:?}", d.problem);
    let got = std::fs::read(&d.path).unwrap();
    // Not assert_eq: a failure would print megabytes.
    assert!(got.len() == server.file().len() && got == *server.file(), "the file differs");
    assert!(!Path::new(&format!("{}.zdmpart", d.path)).exists());
}

/// The parts cover the file once each and all are full.
#[track_caller]
fn covered(d: &Download) {
    let mut at = 0;
    for p in &d.parts {
        assert_eq!((p.start, p.done), (at, p.end - p.start), "{:?}", d.parts);
        at = p.end;
    }
    assert_eq!(Some(at), d.size);
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_eight_parts_give_an_identical_file() {
    let (temp, server) = (Temp::new(), Server::start(64 * MIB).await);
    let engine = engine(&temp);
    let probe = engine.probe(&server.url()).await.unwrap();
    assert_eq!((probe.name.as_str(), probe.size, probe.resumable), ("big file.bin", Some(64 << 20), true));
    let id = engine.add(new(&temp, server.url(), 8)).await.unwrap();
    let d = ended(&engine, id).await;
    identical(&d, &server);
    covered(&d);
    assert!(d.parts.len() >= 8 && d.average > 0);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_ten_cuts_still_give_an_identical_file() {
    let (temp, server) = (Temp::new(), Server::start(16 * MIB).await);
    (server.site().cuts, server.site().cut_after) = (10, 300_000);
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 4)).await.unwrap();
    let d = ended(&engine, id).await;
    identical(&d, &server);
    covered(&d);
    assert_eq!(server.site().cuts, 0);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_pause_reopen_and_finish() {
    let (temp, server) = (Temp::new(), Server::start(8 * MIB).await);
    server.site().slow = Some(Duration::from_millis(10));
    let first = engine(&temp);
    let id = first.add(new(&temp, server.url(), 4)).await.unwrap();
    until(&first, id, |d| d.done > MIB as u64).await;
    first.pause(id);
    assert_eq!(get(&first, id).state, State::Paused);
    first.close().await;
    let paused = get(&first, id);
    drop(first);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(temp.0.join("downloads.json")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "links can hold tokens");
    }

    server.site().slow = None;
    server.site().asked.clear();
    let second = engine(&temp);
    let back = get(&second, id);
    assert_eq!((back.state, back.done), (State::Paused, paused.done));
    second.resume(id);
    let d = ended(&second, id).await;
    identical(&d, &server);
    // Only what was missing is asked for again.
    let starts: Vec<u64> = server.site().asked.iter().map(|a| a.0).collect();
    for p in &paused.parts {
        assert!(p.done == p.end - p.start || starts.contains(&(p.start + p.done)), "{starts:?}");
    }
    second.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_running_downloads_come_back_after_a_restart() {
    let (temp, server) = (Temp::new(), Server::start(8 * MIB).await);
    server.site().slow = Some(Duration::from_millis(10));
    let first = engine(&temp);
    let id = first.add(new(&temp, server.url(), 4)).await.unwrap();
    until(&first, id, |d| d.done > MIB as u64).await;
    first.close().await;
    drop(first);
    server.site().slow = None;
    let second = engine(&temp);
    assert!(get(&second, id).done > 0);
    identical(&ended(&second, id).await, &server);
    second.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_slow_part_gets_help() {
    let (temp, server) = (Temp::new(), Server::start(16 * MIB).await);
    // The second of four parts takes 2.5 s on its own if nobody helps.
    (server.site().slow, server.site().slow_from) = (Some(Duration::from_millis(10)), Some(4 << 20));
    let engine = engine(&temp);
    let began = Instant::now();
    let id = engine.add(new(&temp, server.url(), 4)).await.unwrap();
    let d = ended(&engine, id).await;
    // Everything a failure needs to be understood.
    let seen = {
        let site = server.site();
        let parts: Vec<_> = d.parts.iter().map(|p| (p.start, p.end, p.done)).collect();
        format!("took {:?}, sent {}, asked {:?}, parts {parts:?}", began.elapsed(), site.sent, site.asked)
    };
    identical(&d, &server);
    covered(&d);
    // Help shows in who fetched what, not in the time taken or in the bytes the server pushed into
    // buffers before a cut: both depend on how busy the machine is.
    let slow = d.parts.iter().find(|p| p.start == 4 << 20).unwrap_or_else(|| panic!("{seen}"));
    assert!(slow.end < 8 << 20, "nobody took over the end of the slow part: {seen}");
    // Every part was asked for from its own start, once, so nothing was fetched again.
    let mut starts: Vec<u64> = server.site().asked.iter().map(|a| a.0).collect();
    starts.sort_unstable();
    assert_eq!(starts, d.parts.iter().map(|p| p.start).collect::<Vec<_>>(), "{seen}");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_changed_file_is_never_mixed() {
    let (temp, server) = (Temp::new(), Server::start(8 * MIB).await);
    server.site().slow = Some(Duration::from_millis(10));
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 4)).await.unwrap();
    until(&engine, id, |d| d.done > MIB as u64).await;
    engine.pause(id);
    server.site().etag = "\"two\"".into();
    server.site().slow = None;
    engine.resume(id);
    let d = ended(&engine, id).await;
    assert_eq!(d.problem, Some(Problem::Changed));
    assert!(!Path::new(&d.path).exists());
    // Resuming then starts again from nothing.
    engine.resume(id);
    identical(&ended(&engine, id).await, &server);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_file_that_changes_under_a_connection_is_noticed() {
    let (temp, server) = (Temp::new(), Server::start(8 * MIB).await);
    (server.site().slow, server.site().cuts, server.site().cut_after) =
        (Some(Duration::from_millis(5)), 4, MIB);
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 4)).await.unwrap();
    until(&engine, id, |d| d.done > 0).await;
    server.site().etag = "\"two\"".into();
    let d = ended(&engine, id).await;
    assert_eq!(d.problem, Some(Problem::Changed));
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_checksum_right_and_wrong() {
    let (temp, server) = (Temp::new(), Server::start(MIB / 2).await);
    let right: String = Sha256::digest(server.file().as_slice()).iter().map(|b| format!("{b:02X}")).collect();
    let engine = engine(&temp);
    let id = engine.add(New { sha256: Some(right), ..new(&temp, server.url(), 2) }).await.unwrap();
    identical(&ended(&engine, id).await, &server);

    let id = engine.add(New { sha256: Some("0".repeat(64)), ..new(&temp, server.url(), 2) }).await.unwrap();
    let d = ended(&engine, id).await;
    assert_eq!(d.problem, Some(Problem::WrongChecksum));
    assert!(!Path::new(&d.path).exists(), "a wrong file never gets its name");
    let wrong = New { sha256: Some("abc".into()), ..new(&temp, server.url(), 2) };
    assert!(engine.add(wrong).await.is_err());
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_sites_without_ranges_or_length() {
    for (no_ranges, no_length) in [(true, false), (true, true)] {
        let (temp, server) = (Temp::new(), Server::start(3 * MIB).await);
        (server.site().no_ranges, server.site().no_length) = (no_ranges, no_length);
        // A cut means starting over; with no length a cut can't be seen, so none then.
        if !no_length {
            (server.site().cuts, server.site().cut_after) = (2, MIB);
        }
        let engine = engine(&temp);
        assert!(!engine.probe(&server.url()).await.unwrap().resumable);
        let id = engine.add(new(&temp, server.url(), 8)).await.unwrap();
        let d = ended(&engine, id).await;
        identical(&d, &server);
        assert_eq!((d.parts.len(), d.resumable, d.size), (1, false, Some(3 << 20)));
        engine.close().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_an_empty_file() {
    let (temp, server) = (Temp::new(), Server::start(0).await);
    server.site().no_ranges = true;
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 8)).await.unwrap();
    identical(&ended(&engine, id).await, &server);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_busy_sites_and_refused_connections() {
    let (temp, server) = (Temp::new(), Server::start(8 * MIB).await);
    (server.site().busy, server.site().max_connections) = (1, Some(2));
    server.site().slow = Some(Duration::from_millis(1));
    let engine = engine(&temp);
    let began = Instant::now();
    // Named, so that adding asks the site nothing and the download meets the 429.
    let id = engine.add(New { name: "busy.bin".into(), ..new(&temp, server.url(), 8) }).await.unwrap();
    identical(&ended(&engine, id).await, &server);
    assert!(began.elapsed() >= Duration::from_secs(1), "Retry-After was ignored");
    assert!(server.site().refused > 1);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_wrong_content_range_is_retried_then_reported() {
    let (temp, server) = (Temp::new(), Server::start(4 * MIB).await);
    server.site().wrong_range = 3;
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 2)).await.unwrap();
    identical(&ended(&engine, id).await, &server);

    server.site().wrong_range = 1000;
    let id = engine.add(new(&temp, server.url(), 2)).await.unwrap();
    let d = ended(&engine, id).await;
    assert!(matches!(d.problem, Some(Problem::Other { .. })), "{:?}", d.problem);
    assert_eq!(d.done, 0, "nothing wrong was written");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_an_expired_link_takes_a_new_one() {
    let (temp, server) = (Temp::new(), Server::start(8 * MIB).await);
    server.site().slow = Some(Duration::from_millis(10));
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 4)).await.unwrap();
    until(&engine, id, |d| d.done > MIB as u64).await;
    engine.pause(id);
    server.site().expired = Some("/files/big%20file.bin");
    server.site().slow = None;
    engine.resume(id);
    let d = ended(&engine, id).await;
    assert_eq!(d.problem, Some(Problem::LinkExpired));
    let had = d.done;
    let error = engine.probe(&server.url()).await.unwrap_err();
    assert!(error.to_string().contains("no longer works"), "{error}");

    let other = Server::start(MIB).await;
    assert!(engine.new_link(id, &other.url()).await.is_err(), "a different file");
    server.site().asked.clear();
    engine.new_link(id, &format!("{}/fresh", server.address)).await.unwrap();
    let d = ended(&engine, id).await;
    identical(&d, &server);
    let again: u64 = server.site().asked.iter().map(|a| a.1 - a.0).sum();
    assert!(again <= (8 * MIB) as u64 - had + (4 * MIB) as u64, "started over");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_site_that_never_answers_is_unreachable() {
    let temp = Temp::new();
    // Hangs up on everyone. The port stays ours: a freed one can go to another test's server.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { while listener.accept().await.is_ok() {} });
    let engine = engine(&temp);
    let id = engine.add(new(&temp, format!("http://127.0.0.1:{port}/x.bin"), 4)).await.unwrap();
    let d = ended(&engine, id).await;
    assert_eq!((d.state, d.problem, d.name.as_str()), (State::NeedsYou, Some(Problem::Unreachable), "x.bin"));
    assert!(engine.add(new(&temp, "ftp://example.com/x".into(), 1)).await.is_err());
    engine.close().await;
}

/// Downloads `count` files of `len` at `limit` and returns the seconds taken.
async fn timed(temp: &Temp, server: &Server, count: usize, limit: u64) -> f64 {
    let engine = engine(temp);
    engine.set_settings(Settings { down_limit: limit, ..Settings::default() });
    let began = Instant::now();
    let mut ids = Vec::new();
    for _ in 0..count {
        ids.push(engine.add(new(temp, server.url(), 4)).await.unwrap());
    }
    for &id in &ids {
        identical(&ended(&engine, id).await, server);
    }
    let took = began.elapsed().as_secs_f64();
    engine.close().await;
    took
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_one_limit_holds_for_everything() {
    let (temp, server) = (Temp::new(), Server::start(4 * MIB).await);
    // 8 MiB in all at 4 MiB/s.
    let took = timed(&temp, &server, 2, 4 << 20).await;
    // Never faster is the promise. Slower only means a busy computer, unless it is far off.
    assert!((1.7..=5.0).contains(&took), "{took} s for 2 s of data");
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_at_once_holds_and_the_rest_wait_in_order() {
    let (temp, server) = (Temp::new(), Server::start(2 * MIB).await);
    server.site().slow = Some(Duration::from_millis(5));
    let engine = engine(&temp);
    engine.set_settings(Settings { at_once: 2, ..Settings::default() });
    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(engine.add(new(&temp, server.url(), 1)).await.unwrap());
    }
    let mut most = 0;
    let mut finished = Vec::new();
    let began = Instant::now();
    while finished.len() < 5 {
        assert!(began.elapsed() < Duration::from_secs(20), "stuck: {finished:?}");
        let list = engine.list();
        most = most.max(list.iter().filter(|d| d.state == State::Running).count());
        for d in &list {
            if d.state == State::Done && !finished.contains(&d.id) {
                finished.push(d.id);
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(most, 2);
    assert_eq!(finished.last(), Some(&ids[4]));
    engine.close().await;
    let again = Engine::open_with(&temp.0, Tuning::default()).unwrap();
    assert_eq!(again.settings().at_once, 2);
    assert_eq!(again.list().iter().map(|d| d.id).collect::<Vec<_>>(), ids);
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_scheduled_downloads_wait_and_resume_starts_them() {
    let (temp, server) = (Temp::new(), Server::start(MIB).await);
    let engine = engine(&temp);
    let later = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 3600;
    let id = engine.add(New { start_at: Some(later as i64), ..new(&temp, server.url(), 1) }).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(get(&engine, id).state, State::Scheduled);
    engine.pause_all();
    assert_eq!(get(&engine, id).state, State::Paused);
    engine.resume_all();
    assert_eq!(get(&engine, id).state, State::Scheduled);
    engine.resume(id);
    identical(&ended(&engine, id).await, &server);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_no_space_before_and_while_downloading() {
    let (temp, server) = (Temp::new(), Server::start(4 * MIB).await);
    let free = Arc::new(AtomicU64::new(1000));
    let probe = free.clone();
    let tuning = Tuning { free_space: Arc::new(move |_| Ok(probe.load(Ordering::Relaxed))), ..quick() };
    let engine = Engine::open_with(&temp.0, tuning).unwrap();
    let id = engine.add(new(&temp, server.url(), 2)).await.unwrap();
    let d = ended(&engine, id).await;
    assert_eq!(d.problem, Some(Problem::NoSpace { needed: 4 << 20, free: 1000 }));
    assert!(server.site().asked.is_empty());

    free.store(u64::MAX, Ordering::Relaxed);
    server.site().slow = Some(Duration::from_millis(20));
    engine.resume(id);
    until(&engine, id, |d| d.done > 0).await;
    free.store(1000, Ordering::Relaxed);
    let d = ended(&engine, id).await;
    assert!(matches!(d.problem, Some(Problem::NoSpace { free: 1000, .. })), "{:?}", d.problem);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_existing_files_are_never_overwritten() {
    let (temp, server) = (Temp::new(), Server::start(MIB).await);
    std::fs::create_dir_all(temp.files()).unwrap();
    let mine = temp.files().join("big file.bin");
    std::fs::write(&mine, b"mine").unwrap();
    server.site().slow = Some(Duration::from_millis(5));
    let engine = engine(&temp);
    let first = engine.add(new(&temp, server.url(), 1)).await.unwrap();
    let second = engine.add(new(&temp, server.url(), 1)).await.unwrap();
    assert_eq!(get(&engine, first).name, "big file (2).bin");
    assert_eq!(get(&engine, second).name, "big file (3).bin");
    // Somebody takes the name while it downloads.
    let taken = temp.files().join("big file (2).bin");
    std::fs::write(&taken, b"theirs").unwrap();
    let d = ended(&engine, first).await;
    identical(&d, &server);
    assert_ne!(Path::new(&d.path), taken);
    assert_eq!(std::fs::read(&taken).unwrap(), b"theirs");
    assert_eq!(std::fs::read(&mine).unwrap(), b"mine");
    engine.close().await;
}

/// What the browser hands over: a link and the name it would have given the file.
fn named(temp: &Temp, url: String, name: &str) -> New {
    New { name: name.into(), ..new(temp, url, 2) }
}

#[tokio::test(flavor = "multi_thread")]
async fn z70_a_file_that_is_here_is_known_again() {
    let (temp, server) = (Temp::new(), Server::start(MIB).await);
    let engine = engine(&temp);
    let same = named(&temp, server.url(), "big file.bin");
    assert_eq!((engine.like(&same), engine.twin(&same).await), (None, None), "an empty list");
    let id = engine.add(same.clone()).await.unwrap();
    let d = ended(&engine, id).await;
    let known = Twin { id, there: true, changed: false, size: Some(MIB as u64) };
    assert_eq!((engine.like(&same), engine.twin(&same).await), (Some(id), Some(known)));
    // The same file from another address, as sites that make a new link for every click do.
    let other = server.url() + "?ticket=2";
    assert_eq!(engine.twin(&named(&temp, other.clone(), "big file.bin")).await, Some(known));
    assert_eq!(engine.twin(&named(&temp, other.clone(), "else.bin")).await, None);
    // The same name, and another file.
    server.site().file = Arc::new(server::data(MIB / 2));
    server.site().etag = "\"two\"".into();
    assert_eq!(engine.twin(&named(&temp, other, "big file.bin")).await, None);
    let changed = Twin { changed: true, size: Some(MIB as u64 / 2), ..known };
    assert_eq!(engine.twin(&same).await, Some(changed), "the same link, and another file");
    std::fs::remove_file(&d.path).unwrap();
    assert!(engine.twin(&same).await.is_some_and(|t| t.id == id && !t.there), "deleted since");
    engine.remove(id, false);
    assert_eq!(engine.like(&same), None, "nothing is known of what left the list");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z70_replacing_keeps_the_old_file_until_the_new_one_is_complete() {
    let (temp, server) = (Temp::new(), Server::start(2 * MIB).await);
    let old = server.file();
    let id = {
        let engine = engine(&temp);
        let id = engine.add(new(&temp, server.url(), 2)).await.unwrap();
        ended(&engine, id).await;
        server.site().file = Arc::new(server::data(3 * MIB));
        (server.site().etag, server.site().slow) = ("\"two\"".into(), Some(Duration::from_millis(10)));
        engine.again(id, new(&temp, server.url(), 2)).unwrap();
        let d = until(&engine, id, |d| d.done > 0 && d.state == State::Running).await;
        assert!(std::fs::read(&d.path).unwrap() == *old, "the old file is still whole");
        engine.close().await;
        id
    };
    // Closed in the middle: it goes on, and still knows what it is for.
    let engine = engine(&temp);
    assert!(std::fs::read(&get(&engine, id).path).unwrap() == *old);
    server.site().slow = None;
    engine.resume(id);
    let d = ended(&engine, id).await;
    identical(&d, &server);
    assert_eq!(d.name, "big file.bin");
    assert_eq!(engine.list().len(), 1);
    assert_eq!(std::fs::read_dir(temp.files()).unwrap().count(), 1, "no second file");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z70_a_replacement_that_fails_or_leaves_takes_nothing_with_it() {
    let (temp, server) = (Temp::new(), Server::start(2 * MIB).await);
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 2)).await.unwrap();
    let path = ended(&engine, id).await.path;
    let old = server.file();
    server.site().slow = Some(Duration::from_millis(10));
    engine.again(id, new(&temp, server.url(), 2)).unwrap();
    until(&engine, id, |d| d.done > 0).await;
    // Changed while it came: it stops, and the old one stays.
    server.site().etag = "\"two\"".into();
    engine.pause(id);
    engine.resume(id);
    assert_eq!(ended(&engine, id).await.problem, Some(Problem::Changed));
    assert!(std::fs::read(&path).unwrap() == *old);
    engine.remove(id, true);
    until_gone(&temp, 1).await;
    assert!(std::fs::read(&path).unwrap() == *old, "only what was unfinished went");
    engine.close().await;
}

/// Waits until the folder holds this many files.
async fn until_gone(temp: &Temp, files: usize) {
    let began = Instant::now();
    while std::fs::read_dir(temp.files()).unwrap().count() != files {
        assert!(began.elapsed() < Duration::from_secs(20), "still there");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn z70_an_unfinished_file_goes_on_instead_of_coming_twice() {
    let (temp, server) = (Temp::new(), Server::start(4 * MIB).await);
    server.site().slow = Some(Duration::from_millis(10));
    let engine = engine(&temp);
    let first = named(&temp, server.url(), "big file.bin");
    let id = engine.add(first.clone()).await.unwrap();
    until(&engine, id, |d| d.done > MIB as u64).await;
    // It runs: nothing happens.
    engine.again(id, first).unwrap();
    assert_eq!(get(&engine, id).state, State::Running);
    engine.pause(id);
    let done = until(&engine, id, |d| d.speed == 0).await.done;
    server.site().slow = None;
    // The browser comes with a new link, and the old one has run out.
    let fresh = named(&temp, server.url() + "?ticket=2", "big file.bin");
    server.site().expired = Some("/files/big%20file.bin");
    let twin = engine.twin(&fresh).await.expect("the same file");
    assert_eq!((twin.id, twin.there), (id, false));
    engine.again(id, fresh).unwrap();
    let d = ended(&engine, id).await;
    identical(&d, &server);
    assert!(d.url.ends_with("ticket=2") && d.done >= done);
    assert_eq!(engine.list().len(), 1);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_names_from_the_site_stay_in_the_folder() {
    let (temp, server) = (Temp::new(), Server::start(1000).await);
    server.site().disposition = Some("attachment; filename=\"../../evil.sh\"");
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 1)).await.unwrap();
    let d = ended(&engine, id).await;
    identical(&d, &server);
    assert_eq!(Path::new(&d.path).parent(), Some(temp.files().as_path()));
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_remove_takes_the_data_with_it() {
    let (temp, server) = (Temp::new(), Server::start(4 * MIB).await);
    let engine = engine(&temp);
    let done = engine.add(new(&temp, server.url(), 2)).await.unwrap();
    let kept = ended(&engine, done).await.path;
    server.site().slow = Some(Duration::from_millis(20));
    let running = engine.add(new(&temp, server.url(), 2)).await.unwrap();
    until(&engine, running, |d| d.done > 0).await;
    engine.remove(running, true);
    engine.remove(done, false);
    assert!(engine.list().is_empty());
    engine.close().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let left: Vec<_> = std::fs::read_dir(temp.files()).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(left, [PathBuf::from(kept)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_damaged_list_is_kept_aside() {
    let temp = Temp::new();
    std::fs::write(temp.0.join("downloads.json"), b"{ half").unwrap();
    std::fs::write(temp.0.join("settings.json"), b"nonsense").unwrap();
    let engine = engine(&temp);
    assert!(engine.list().is_empty());
    assert_eq!(engine.settings(), Settings::default());
    engine.close().await;
    let aside = |name: &str| {
        let found = std::fs::read_dir(&temp.0)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.file_name().unwrap().to_string_lossy().starts_with(&format!("{name}.damaged")));
        std::fs::read(found.expect("kept aside")).unwrap()
    };
    assert_eq!(aside("downloads.json"), b"{ half");
    assert_eq!(aside("settings.json"), b"nonsense");
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_parts_stay_on_the_mirror_a_redirect_chose() {
    let (temp, server) = (Temp::new(), Server::start(4 * MIB).await);
    let engine = engine(&temp);
    let link = New { name: "x.bin".into(), ..new(&temp, format!("{}/go", server.address), 4) };
    let id = engine.add(link).await.unwrap();
    identical(&ended(&engine, id).await, &server);
    assert_eq!(server.site().redirects, 1);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_new_link_before_any_byte_and_remove_from_another_thread() {
    let (temp, server) = (Temp::new(), Server::start(2 * MIB).await);
    server.site().expired = Some("/old");
    let engine = engine(&temp);
    let id = engine.add(new(&temp, format!("{}/old", server.address), 2)).await.unwrap();
    assert_eq!(ended(&engine, id).await.problem, Some(Problem::LinkExpired));
    engine.new_link(id, &server.url()).await.unwrap();
    identical(&ended(&engine, id).await, &server);
    // A window calls from its own thread, outside the runtime.
    let window = engine.clone();
    std::thread::spawn(move || window.remove(id, true)).join().unwrap();
    engine.close().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(std::fs::read_dir(temp.files()).unwrap().count(), 0);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn z04_a_swapped_part_file_is_neither_written_nor_taken() {
    for link in [true, false] {
        let (temp, server) = (Temp::new(), Server::start(8 * MIB).await);
        // The first answers break off after the swap, so every connection asks again.
        server.site().slow = Some(Duration::from_millis(10));
        (server.site().cuts, server.site().cut_after) = (4, MIB);
        let engine = engine(&temp);
        let id = engine.add(new(&temp, server.url(), 4)).await.unwrap();
        let path = until(&engine, id, |d| d.done > 0).await.path;
        let part = format!("{path}.zdmpart");
        let victim = temp.0.join("victim");
        std::fs::write(&victim, b"mine").unwrap();
        std::fs::remove_file(&part).unwrap();
        let theirs = if link {
            std::os::unix::fs::symlink(&victim, &part).unwrap();
            &victim
        } else {
            std::fs::write(&part, b"mine").unwrap();
            Path::new(&part)
        };
        let d = ended(&engine, id).await;
        assert_eq!(std::fs::read(theirs).unwrap(), b"mine", "link: {link}");
        assert!(matches!(d.problem, Some(Problem::Other { .. })), "link: {link}, {:?}", d.problem);
        assert!(Path::new(&path).symlink_metadata().is_err(), "took the other file's place");
        engine.close().await;
    }
}

/// Stalls the engine's file making until released, and says when it got there.
fn stalling(when: impl Fn(&Path) -> bool + Send + Sync + 'static) -> (Tuning, Receiver<()>, Sender<()>) {
    let (arrived, arrivals) = channel();
    let (release, released) = channel::<()>();
    let released = Mutex::new(released);
    let before_create = Arc::new(move |path: &Path| {
        if when(path) {
            arrived.send(()).unwrap();
            // Ends when told to, or when the test drops the sender.
            let _ = released.lock().unwrap().recv_timeout(Duration::from_secs(20));
        }
    });
    (Tuning { before_create, ..quick() }, arrivals, release)
}

/// `list()` as the window calls it, from its own thread: it must not wait for the disk.
#[track_caller]
fn list_at_once(engine: &Arc<Engine>) -> Vec<Download> {
    let (engine, (send, got)) = (engine.clone(), channel());
    std::thread::spawn(move || send.send(engine.list()));
    got.recv_timeout(Duration::from_secs(5)).expect("list() waited for a slow folder")
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_slow_folder_doesnt_stop_the_list_and_names_stay_apart() {
    let (temp, server) = (Temp::new(), Server::start(1000).await);
    let (tuning, arrivals, release) = stalling(|_| true);
    let engine = Engine::open_with(&temp.0, tuning).unwrap();
    let later = Some(i64::MAX);
    let add = || {
        let (engine, new) = (engine.clone(), New { start_at: later, ..new(&temp, server.url(), 1) });
        tokio::spawn(async move { engine.add(new).await })
    };
    let (one, two) = (add(), add());
    // Both are now between choosing a name and making the file.
    for _ in 0..2 {
        arrivals.recv_timeout(Duration::from_secs(5)).expect("the other add waited for this one");
    }
    assert!(list_at_once(&engine).is_empty());
    release.send(()).unwrap();
    release.send(()).unwrap();
    one.await.unwrap().unwrap();
    two.await.unwrap().unwrap();
    let mut names: Vec<String> = engine.list().into_iter().map(|d| d.name).collect();
    names.sort();
    assert_eq!(names, ["big file (2).bin", "big file.bin"]);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_slow_rename_doesnt_stop_the_list_and_remove_waits_for_it() {
    for delete_file in [false, true] {
        let (temp, server) = (Temp::new(), Server::start(MIB).await);
        // Only the finished file's name, not the part file made by `add`.
        let made = Arc::new(AtomicU64::new(0));
        let (tuning, arrivals, release) = stalling(move |_| made.fetch_add(1, Ordering::Relaxed) == 1);
        let engine = Engine::open_with(&temp.0, tuning).unwrap();
        let id = engine.add(new(&temp, server.url(), 1)).await.unwrap();
        arrivals.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(list_at_once(&engine).len(), 1);
        // A second download of the same name can't take it meanwhile.
        let paused = New { start_at: Some(i64::MAX), ..new(&temp, server.url(), 1) };
        let other = engine.add(paused).await.unwrap();
        assert_eq!(get(&engine, other).name, "big file (2).bin");
        engine.remove(id, delete_file);
        engine.remove(other, false);
        assert!(list_at_once(&engine).is_empty());
        release.send(()).unwrap();
        engine.close().await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        // It was as good as finished: whole or gone, never half.
        let left: Vec<Vec<u8>> = std::fs::read_dir(temp.files())
            .unwrap()
            .map(|e| std::fs::read(e.unwrap().path()).unwrap())
            .collect();
        assert_eq!(left.len(), usize::from(!delete_file));
        assert!(left.iter().all(|got| *got == *server.file()));
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn z04_a_part_file_that_is_a_hard_link_is_left_alone() {
    let (temp, server) = (Temp::new(), Server::start(2 * MIB).await);
    let engine = engine(&temp);
    let later = New { start_at: Some(i64::MAX), ..new(&temp, server.url(), 2) };
    let id = engine.add(later).await.unwrap();
    let part = format!("{}.zdmpart", get(&engine, id).path);
    let victim = temp.0.join("victim");
    std::fs::write(&victim, b"mine").unwrap();
    std::fs::remove_file(&part).unwrap();
    std::fs::hard_link(&victim, &part).unwrap();
    engine.resume(id);
    let d = ended(&engine, id).await;
    assert_eq!(std::fs::read(&victim).unwrap(), b"mine");
    assert!(matches!(d.problem, Some(Problem::Other { .. })), "{:?}", d.problem);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_second_engine_on_the_same_list_is_refused() {
    let temp = Temp::new();
    let first = engine(&temp);
    let refused = Engine::open_with(&temp.0, quick()).err().map(|e| e.to_string());
    assert_eq!(refused.as_deref(), Some("ZDM is already open."));
    first.close().await;
    engine(&temp).close().await;
}

fn visit() -> Visit {
    let some = |s: &str| Some(s.to_string());
    Visit {
        referrer: some("http://a.example/inbox?token=1"),
        user_agent: some("Browser/1"),
        cookies: some("id=secret-7"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn z12_a_sign_in_opens_the_file_and_is_never_kept() {
    let (temp, server) = (Temp::new(), Server::start(4 * MIB).await);
    server.site().wants = Some("id=secret-7");
    let engine = engine(&temp);
    let without = engine.add(new(&temp, server.url(), 2)).await.unwrap();
    assert_eq!(ended(&engine, without).await.problem, Some(Problem::LinkExpired));

    let with = New { visit: visit(), ..new(&temp, server.url(), 2) };
    assert!(!format!("{with:?}").contains("secret-7"), "not in a log either");
    let id = engine.add(with).await.unwrap();
    identical(&ended(&engine, id).await, &server);
    let told = server.site().told.last().unwrap().clone();
    assert_eq!(
        told,
        ["id=secret-7", "http://a.example/inbox?token=1", "Browser/1"].map(|s| Some(s.to_string()))
    );
    engine.close().await;
    for file in std::fs::read_dir(&temp.0).unwrap().flatten().filter(|f| f.path().is_file()) {
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(!text.contains("secret-7"), "{:?}", file.path());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn z12_another_site_never_gets_the_sign_in() {
    let (temp, first, other) = (Temp::new(), Server::start(2 * MIB).await, Server::start(2 * MIB).await);
    // Two steps: a library that only looks at the last one would send the sign-in again at the second.
    first.site().elsewhere = Some(format!("{}/hop", other.address));
    let engine = engine(&temp);
    let link = format!("{}/go", first.address);
    let id = engine.add(New { visit: visit(), ..new(&temp, link, 2) }).await.unwrap();
    identical(&ended(&engine, id).await, &other);
    assert!(first.site().told.iter().all(|t| t[0].is_some()));
    let heard = other.site().told.clone();
    assert!(heard.len() > 2 && heard.iter().all(|t| t[0].is_none()), "{heard:?}");
    // It learns which site sent the person, not which page.
    assert!(heard.iter().all(|t| t[1].as_deref() == Some("http://a.example/")), "{heard:?}");

    // Nor does the site of a new link.
    let later = New { start_at: Some(i64::MAX), visit: visit(), ..new(&temp, first.url(), 2) };
    let id = engine.add(later).await.unwrap();
    other.site().told.clear();
    engine.new_link(id, &other.url()).await.unwrap();
    engine.resume(id);
    identical(&ended(&engine, id).await, &other);
    assert!(other.site().told.iter().all(|t| t[0].is_none() && t[1].is_none()));
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z04_a_link_that_leads_round_in_circles_ends() {
    let (temp, server) = (Temp::new(), Server::start(MIB).await);
    server.site().elsewhere = Some("/go".into());
    let engine = engine(&temp);
    let error = engine.probe(&format!("{}/go", server.address)).await.unwrap_err();
    assert_eq!(error.to_string(), "The site didn't answer. Check the link and your connection.");
    assert_eq!(server.site().redirects, 11);
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z12_who_was_away_doesnt_get_the_sign_in_again() {
    let (temp, home, away) = (Temp::new(), Server::start(4 * MIB).await, Server::start(MIB).await);
    home.site().elsewhere = Some(format!("{}/hop", away.address));
    away.site().back = Some(home.url());
    let engine = engine(&temp);
    let link = format!("{}/go", home.address);
    let id = engine.add(New { visit: visit(), ..new(&temp, link, 2) }).await.unwrap();
    identical(&ended(&engine, id).await, &home);
    // Only the first question of all went there straight from the person.
    let told = home.site().told.clone();
    let with = told.iter().filter(|t| t[0].is_some()).count();
    assert!(told.len() > 3 && with == home.site().redirects, "{told:?}");
    engine.close().await;
}

#[cfg(any(windows, target_os = "macos"))]
#[tokio::test(flavor = "multi_thread")]
async fn z04_a_finished_file_is_marked_as_from_the_internet() {
    let (temp, server) = (Temp::new(), Server::start(MIB).await);
    let engine = engine(&temp);
    let id = engine.add(new(&temp, server.url(), 1)).await.unwrap();
    let path = ended(&engine, id).await.path;
    #[cfg(windows)]
    assert!(std::fs::read_to_string(format!("{path}:Zone.Identifier")).unwrap().contains("ZoneId=3"));
    #[cfg(target_os = "macos")]
    {
        let mut xattr = std::process::Command::new("/usr/bin/xattr");
        let mark = xattr.args(["-p", "com.apple.quarantine"]).arg(&path).output().unwrap();
        assert!(String::from_utf8_lossy(&mark.stdout).contains("Zero Download Manager"));
    }
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z15_a_queue_runs_only_in_its_hours() {
    let (temp, server) = (Temp::new(), Server::start(2 * MIB).await);
    server.site().slow = Some(Duration::from_millis(4));
    // The hour on the wall; the night queue is open from 2 to 7.
    let hour = Arc::new(AtomicU64::new(1));
    let wall = hour.clone();
    let clock = Arc::new(move || Moment { weekday: 2, minute: wall.load(Ordering::Relaxed) as u16 * 60 });
    let engine = Engine::open_with(&temp.0, Tuning { clock, ..quick() }).unwrap();
    let night = |temp: &Temp| New { queue: Some(1), ..new(temp, server.url(), 1) };
    let (a, b, c) = (
        engine.add(night(&temp)).await.unwrap(),
        engine.add(night(&temp)).await.unwrap(),
        engine.add(night(&temp)).await.unwrap(),
    );
    let state = |id| get(&engine, id).state;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!([a, b, c].iter().all(|id| state(*id) == State::Scheduled));
    let opens = get(&engine, a).start_at.unwrap() - std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
    assert!((3480..=3600).contains(&opens), "in an hour: {opens}");

    // Two at once, as the queue says, though three may run in all.
    hour.store(2, Ordering::Relaxed);
    until(&engine, b, |d| d.done > 0).await;
    assert_eq!([a, b, c].map(state), [State::Running, State::Running, State::Waiting]);
    // Morning: what is here stays, and goes on the next night.
    hour.store(7, Ordering::Relaxed);
    until(&engine, a, |d| d.state == State::Scheduled).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let kept = get(&engine, a).done;
    assert!(kept > 0 && [a, b, c].iter().all(|id| state(*id) == State::Scheduled));
    // One is wanted now, the others when somebody starts the queue.
    engine.resume(a);
    identical(&ended(&engine, a).await, &server);
    assert_eq!((get(&engine, a).queue, state(b)), (None, State::Scheduled));
    engine.start_queue(1);
    identical(&ended(&engine, b).await, &server);
    identical(&ended(&engine, c).await, &server);

    // Without its queue a download runs at any hour. The push is over once the queue was empty.
    let d = engine.add(night(&temp)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(state(d), State::Scheduled);
    engine.set_settings(Settings { queues: Vec::new(), ..engine.settings() });
    identical(&ended(&engine, d).await, &server);
    engine.close().await;
}

const FILE: &str = "sftp://me@nas:22/films/My%20film.mkv";

fn engine_with(temp: &Temp, nas: &Arc<Nas>) -> Arc<Engine> {
    Engine::open_with(&temp.0, Tuning { remote: Some(nas.clone()), ..quick() }).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn z23_a_file_of_a_server_comes_in_parts_through_cuts() {
    let (temp, nas) = (Temp::new(), Arc::new(Nas::new(24 * MIB)));
    // Each time it is opened it breaks off after 700 KB, for a while.
    nas.set(|n| (n.cut_after, n.cuts) = (700_000, 12));
    let engine = engine_with(&temp, &nas);
    let id = engine.add(new(&temp, FILE.into(), 8)).await.unwrap();
    let d = ended(&engine, id).await;
    assert_eq!(
        (d.state, d.name.as_str(), d.resumable),
        (State::Done, "My film.mkv", true),
        "{:?}",
        d.problem
    );
    // A free connection helps a slow one, which makes more of them.
    assert!(d.parts.len() >= 8);
    covered(&d);
    assert!(std::fs::read(&d.path).unwrap() == nas.file(), "the file differs");
}

#[tokio::test(flavor = "multi_thread")]
async fn z23_without_a_sign_in_it_waits_and_goes_on_where_it_was() {
    let (temp, nas) = (Temp::new(), Arc::new(Nas::new(8 * MIB)));
    nas.set(|n| n.slow = true);
    let engine = engine_with(&temp, &nas);
    let id = engine.add(new(&temp, FILE.into(), 4)).await.unwrap();
    until(&engine, id, |d| d.done > 0).await;
    nas.set(|n| n.signed_in = false);
    let d = ended(&engine, id).await;
    assert_eq!((d.state, &d.problem), (State::NeedsYou, &Some(Problem::SignIn)));
    let here = d.done;
    assert!(here > 0);
    nas.set(|n| (n.signed_in, n.slow, n.given) = (true, false, 0));
    engine.resume(id);
    let d = ended(&engine, id).await;
    assert_eq!(d.state, State::Done, "{:?}", d.problem);
    assert!(std::fs::read(&d.path).unwrap() == nas.file(), "the file differs");
}

#[tokio::test(flavor = "multi_thread")]
async fn z23_a_file_changed_on_the_server_is_never_mixed() {
    let (temp, nas) = (Temp::new(), Arc::new(Nas::new(8 * MIB)));
    nas.set(|n| n.slow = true);
    let engine = engine_with(&temp, &nas);
    let id = engine.add(new(&temp, FILE.into(), 4)).await.unwrap();
    until(&engine, id, |d| d.done > 0).await;
    engine.pause(id);
    nas.set(|n| (n.version, n.slow) = (2, false));
    tokio::time::sleep(Duration::from_millis(100)).await;
    engine.resume(id);
    assert_eq!(ended(&engine, id).await.problem, Some(Problem::Changed));
}

#[tokio::test(flavor = "multi_thread")]
async fn z23_links_of_servers_need_somebody_who_can_fetch_them() {
    let temp = Temp::new();
    let engine = engine(&temp);
    assert!(engine.add(new(&temp, FILE.into(), 4)).await.is_err());
    // What the server says is said to the person, and not tried again and again.
    let (temp, nas) = (Temp::new(), Arc::new(Nas::new(MIB)));
    let engine = engine_with(&temp, &nas);
    let id = engine.add(new(&temp, "sftp://me@nas:22/gone".into(), 4)).await.unwrap();
    let d = ended(&engine, id).await;
    assert_eq!(d.problem, Some(Problem::Other { message: "Not there.".into() }));
}
