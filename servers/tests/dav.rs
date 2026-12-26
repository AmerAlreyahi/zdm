//! Against a real WebDAV server, that runs inside of the test and writes down who asked with what.
mod both;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dav_server::{DavHandler, body::Body, localfs::LocalFs};
use hyper::{Request, Response, body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use sha2::{Digest as _, Sha256};
use tokio_rustls::TlsAcceptor;
use zdm_core::{Engine, New, State, Visit};
use zdm_protocol::door::Hidden;
use zdm_servers::shelf::{self, On};
use zdm_servers::{Address, Kind, Problem, Protocol, Shelf, SignIn, Way};

/// "me" and "right".
const GOOD: &str = "Basic bWU6cmlnaHQ=";

struct Nas {
    dir: PathBuf,
    to: Address,
    /// The sign-in of each question.
    heard: Arc<Mutex<Vec<String>>>,
    /// So many answers with a file break off after 100 KB.
    cuts: Arc<AtomicUsize>,
}

impl Drop for Nas {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `elsewhere` sends everybody to another address.
async fn nas(elsewhere: Option<String>) -> Nas {
    nas_with(elsewhere, None).await
}

/// A certificate as a NAS makes it for itself.
fn own_certificate() -> (TlsAcceptor, String) {
    let made = rcgen::generate_simple_self_signed(["nas".to_string()]).unwrap();
    let print =
        Sha256::digest(made.cert.der()).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":");
    let key = made.signing_key.serialize_der().try_into().unwrap();
    let crypto = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let config = tokio_rustls::rustls::ServerConfig::builder_with_provider(crypto);
    let config = config.with_safe_default_protocol_versions().unwrap().with_no_client_auth();
    let config = config.with_single_cert(vec![made.cert.der().clone()], key).unwrap();
    (TlsAcceptor::from(Arc::new(config)), print)
}

async fn nas_with(elsewhere: Option<String>, tls: Option<TlsAcceptor>) -> Nas {
    let kind = if tls.is_some() { Protocol::Dav } else { Protocol::OpenDav };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("zdm-dav-{}-{n}", std::process::id()));
    std::fs::create_dir_all(dir.join("home/My films")).unwrap();
    std::fs::write(dir.join("home/hello & bye.txt"), "hello").unwrap();
    std::fs::write(dir.join("outside.txt"), "outside").unwrap();
    let dir = dir.canonicalize().unwrap();
    let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = door.local_addr().unwrap().port();
    let handler = DavHandler::builder()
        .filesystem(LocalFs::new(&dir, false, false, cfg!(target_os = "macos")))
        .strip_prefix("/dav")
        .build_handler();
    let (heard, cuts) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicUsize::new(0)));
    let (ears, scissors) = (heard.clone(), cuts.clone());
    tokio::spawn(async move {
        while let Ok((stream, _)) = door.accept().await {
            let (handler, ears, elsewhere, scissors, tls) =
                (handler.clone(), ears.clone(), elsewhere.clone(), scissors.clone(), tls.clone());
            let answer = service_fn(move |ask: Request<Incoming>| {
                let (handler, ears, elsewhere) = (handler.clone(), ears.clone(), elsewhere.clone());
                async move {
                    let word = ask.headers().get("authorization").and_then(|v| v.to_str().ok());
                    let word = word.unwrap_or_default().to_string();
                    ears.lock().unwrap().push(word.clone());
                    let short = |status| Response::builder().status(status);
                    if let Some(to) = elsewhere {
                        return short(302).header("location", to).body(Body::empty());
                    }
                    if word != GOOD {
                        return short(401).body(Body::empty());
                    }
                    Ok(handler.handle(ask).await)
                }
            });
            let cut = scissors.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_ok();
            tokio::spawn(async move {
                if let Some(tls) = tls {
                    if let Ok(stream) = tls.accept(stream).await {
                        let _ = http1::Builder::new().serve_connection(TokioIo::new(stream), answer).await;
                    }
                    return;
                }
                let work = http1::Builder::new().serve_connection(TokioIo::new(stream), answer);
                if cut {
                    let _ = tokio::time::timeout(Duration::from_millis(40), work).await;
                } else {
                    let _ = work.await;
                }
            });
        }
    });
    let to = Address { kind, host: "127.0.0.1".into(), port, user: "me".into(), start: "/dav/home/".into() };
    Nas { dir, to, heard, cuts }
}

fn password(words: &str) -> SignIn {
    SignIn::Password(Hidden(words.into()))
}

async fn open(nas: &Nas) -> Shelf {
    let shelf = Shelf::default();
    let on = shelf::connect(&nas.to, None, &password("right")).await.unwrap();
    assert!(matches!(on, On::Dav(_)));
    shelf.put(nas.to.clone(), None, password("right"), on);
    shelf
}

fn different(len: u32) -> Vec<u8> {
    (0..len).flat_map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn z27_signing_in_and_folders() {
    let on = nas(None).await;
    assert_eq!(shelf::connect(&on.to, None, &password("wrong")).await.unwrap_err(), Problem::Refused);
    let nowhere = Address { start: "/dav/no".into(), ..on.to.clone() };
    assert_eq!(shelf::connect(&nowhere, None, &password("right")).await.unwrap_err(), Problem::NotFound);
    let shelf = open(&on).await;
    let (folder, all) = shelf.clone().look(on.to.clone(), None).await.unwrap();
    let seen: Vec<_> = all.iter().map(|e| (e.name.as_str(), e.kind, e.size)).collect();
    assert_eq!(folder, "/dav/home/");
    assert_eq!(seen, [("My films", Kind::Folder, None), ("hello & bye.txt", Kind::File, Some(5))]);
    assert!(all[1].changed.is_some());
    assert_eq!(shelf.clone().look(on.to.clone(), Some("/dav/home/no".into())).await, Err(Problem::NotFound));
    // What only a server over SSH has.
    assert!(shelf.clone().shell(on.to.clone(), 80, 24).await.is_err());
    assert!(shelf.health(on.to.clone()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn z27_the_password_goes_to_nobody_else() {
    let thief = nas(None).await;
    let link = format!("http://127.0.0.1:{}/dav/home/", thief.to.port);
    let on = nas(Some(link)).await;
    let why = shelf::connect(&on.to, None, &password("right")).await.unwrap_err();
    assert!(matches!(&why, Problem::Other(words) if words.contains("another address")), "{why:?}");
    assert!(thief.heard.lock().unwrap().is_empty(), "{:?}", thief.heard);
}

#[tokio::test(flavor = "multi_thread")]
async fn z27_a_download_in_parts_through_cuts() {
    let on = nas(None).await;
    let file = different(5_000_000);
    std::fs::write(on.dir.join("home/My films/big ü.bin"), &file).unwrap();
    let shelf = open(&on).await;
    let engine = Engine::open(&on.dir.join("engine"), Arc::new(shelf.clone())).unwrap();
    engine.set_settings(zdm_core::Settings { down_limit: 40_000_000, ..engine.settings() });
    on.cuts.store(6, Ordering::Relaxed);
    let new = New {
        url: shelf::link(&on.to, "/dav/home/My films/big ü.bin"),
        name: String::new(),
        folder: on.dir.join("here").display().to_string(),
        connections: 8,
        start_at: None,
        queue: None,
        sha256: None,
        visit: Visit::default(),
    };
    assert!(!new.url.contains("right"), "{}", new.url);
    let id = engine.add(new).await.unwrap();
    let done = loop {
        let d = engine.list().into_iter().find(|d| d.id == id).unwrap();
        if matches!(d.state, State::Done | State::NeedsYou) {
            break d;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(
        (done.state, done.name.as_str(), done.resumable),
        (State::Done, "big ü.bin", true),
        "{:?}",
        done.problem
    );
    assert!(done.parts.len() >= 8);
    assert!(std::fs::read(&done.path).unwrap() == file, "the file differs");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z27_uploads_and_changes() {
    let on = nas(None).await;
    let shelf = open(&on).await;
    let home = on.dir.join("home");
    let big = different(3_000_000);
    let file = on.dir.join("big.bin");
    std::fs::write(&file, &big).unwrap();
    let up = |path: &str, replace, way: Arc<Way>| {
        let (shelf, to, file, path) =
            (shelf.clone(), on.to.clone(), file.clone(), format!("/dav/home/{path}"));
        async move { shelf.upload(to, &file, &path, replace, &way).await }
    };
    // Broken off once, and sent again.
    on.cuts.store(1, Ordering::Relaxed);
    let way = Arc::<Way>::default();
    up("My films/new ü.bin", false, way.clone()).await.unwrap();
    assert!(std::fs::read(home.join("My films/new ü.bin")).unwrap() == big, "the file differs");
    assert_eq!(way.sent.load(Ordering::Relaxed), big.len() as u64);
    // Never over another file unasked, never over a folder.
    assert_eq!(up("hello & bye.txt", false, Arc::default()).await, Err(Problem::Exists));
    assert_eq!(std::fs::read(home.join("hello & bye.txt")).unwrap(), b"hello");
    assert_eq!(up("My films", true, Arc::default()).await, Err(Problem::Exists));
    up("hello & bye.txt", true, Arc::default()).await.unwrap();
    assert!(std::fs::read(home.join("hello & bye.txt")).unwrap() == big);
    // Stopped: nothing half is left.
    let way = Arc::<Way>::default();
    way.stop.store(true, Ordering::Relaxed);
    assert_eq!(up("stopped", false, way).await, Err(Problem::Stopped));
    let left = std::fs::read_dir(&home).unwrap().count();
    assert_eq!(left, 2, "{:?}", std::fs::read_dir(&home).unwrap().collect::<Vec<_>>());

    up("only there", false, Arc::default()).await.unwrap();
    both::down_and_same(&shelf, &on.to, "/dav/home", &on.dir.join("down"), "only there").await;
    let (to, at) = (on.to.clone(), |path: &str| format!("/dav/home/{path}"));
    shelf.clone().make_new_folder(to.clone(), at("made")).await.unwrap();
    assert_eq!(shelf.clone().make_new_folder(to.clone(), at("made")).await, Err(Problem::Exists));
    shelf.clone().make_folder(to.clone(), at("made")).await.unwrap();
    assert_eq!(shelf.clone().make_folder(to.clone(), at("hello & bye.txt")).await, Err(Problem::Exists));
    assert_eq!(shelf.clone().rename(to.clone(), at("made"), at("My films")).await, Err(Problem::Exists));
    shelf.clone().rename(to.clone(), at("made"), at("moved")).await.unwrap();
    assert!(home.join("moved").is_dir() && !home.join("made").exists());
    shelf.clone().delete(to.clone(), at("moved")).await.unwrap();
    shelf.clone().delete(to.clone(), at("My films")).await.unwrap();
    assert_eq!(shelf.delete(to, at("My films")).await, Err(Problem::NotFound));
    assert!(!home.join("My films").exists() && on.dir.join("outside.txt").exists());
    // Every single question had the sign-in, and only the right one.
    assert!(on.heard.lock().unwrap().iter().all(|w| w == GOOD));
}

/// A name, unlike 127.0.0.1, may mean another computer in another network.
#[tokio::test(flavor = "multi_thread")]
async fn z27_in_the_open_nothing_is_said_again_after_a_break() {
    let mut on = nas(None).await;
    on.to.host = "localhost".into();
    std::fs::write(on.dir.join("home/big"), different(2_000_000)).unwrap();
    let shelf = open(&on).await;
    let engine = Engine::open(&on.dir.join("engine"), Arc::new(shelf.clone())).unwrap();
    engine.set_settings(zdm_core::Settings { down_limit: 4_000_000, ..engine.settings() });
    let new = New {
        url: shelf::link(&on.to, "/dav/home/big"),
        name: String::new(),
        folder: on.dir.join("here").display().to_string(),
        connections: 2,
        start_at: None,
        queue: None,
        sha256: None,
        visit: Visit::default(),
    };
    on.cuts.store(50, Ordering::Relaxed);
    let id = engine.add(new).await.unwrap();
    let stuck = loop {
        let d = engine.list().into_iter().find(|d| d.id == id).unwrap();
        if matches!(d.state, State::Done | State::NeedsYou) {
            break d;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(stuck.problem, Some(zdm_core::Problem::SignIn), "{:?}", stuck.state);
    on.cuts.store(0, Ordering::Relaxed);
    let asked = on.heard.lock().unwrap().len();
    assert!(matches!(shelf.clone().look(on.to.clone(), None).await, Err(Problem::Unreachable(_))));
    engine.resume(id);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(on.heard.lock().unwrap().len(), asked, "asked again without a person");
    // A person connects, and it goes on.
    let again = shelf::connect(&on.to, None, &password("right")).await.unwrap();
    shelf.put(on.to.clone(), None, password("right"), again);
    engine.set_settings(zdm_core::Settings { down_limit: 0, ..engine.settings() });
    engine.resume(id);
    let done = loop {
        let d = engine.list().into_iter().find(|d| d.id == id).unwrap();
        if d.state == State::Done {
            break d;
        }
        assert_ne!(d.state, State::NeedsYou, "{:?}", d.problem);
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(std::fs::read(&done.path).unwrap() == different(2_000_000));
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z27_a_certificate_nobody_vouches_for() {
    let (tls, print) = own_certificate();
    let on = nas_with(None, Some(tls)).await;
    let ask = |known: Option<String>| {
        let to = on.to.clone();
        async move { shelf::connect(&to, known.as_deref(), &password("right")).await }
    };
    let Problem::NewKey { key, fingerprint } = ask(None).await.unwrap_err() else { panic!("not asked") };
    assert_eq!((key.as_str(), fingerprint.as_str()), (print.as_str(), print.as_str()));
    let other = own_certificate().1;
    let changed = ask(Some(other.clone())).await.unwrap_err();
    assert_eq!(changed, Problem::KeyChanged { before: other, key: print.clone(), fingerprint: print });
    assert!(on.heard.lock().unwrap().is_empty(), "nothing is said before a person has");
    // What a person has said yes to is good, also for a name that isn't in it.
    let open = ask(Some(key.clone())).await.unwrap();
    let shelf = Shelf::default();
    shelf.put(on.to.clone(), Some(key), password("right"), open);
    assert_eq!(shelf.look(on.to.clone(), None).await.unwrap().1.len(), 2);
}
