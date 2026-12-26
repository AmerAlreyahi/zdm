//! Against a real FTP server, that runs inside of the test and takes nobody without encryption.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sha2::{Digest as _, Sha256};
use unftp_core::auth::{AuthenticationError, Authenticator, Credentials, Principal};
use zdm_core::{Engine, New, State, Tuning, Visit};
use zdm_protocol::door::Hidden;
use zdm_servers::shelf;
use zdm_servers::{Address, Kind, Problem, Protocol, Shelf, SignIn, Way};

#[derive(Debug)]
struct OnlyMe;

#[async_trait::async_trait]
impl Authenticator for OnlyMe {
    async fn authenticate(&self, user: &str, with: &Credentials) -> Result<Principal, AuthenticationError> {
        if user == "me" && with.password.as_deref() == Some("right") {
            return Ok(Principal { username: user.into() });
        }
        Err(AuthenticationError::BadPassword)
    }
}

struct Host {
    dir: PathBuf,
    to: Address,
    print: String,
    running: tokio::task::JoinHandle<()>,
}

impl Drop for Host {
    fn drop(&mut self) {
        self.running.abort();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn host(encrypted: bool) -> Host {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("zdm-ftp-{}-{n}", std::process::id()));
    std::fs::create_dir_all(dir.join("ftp/home/My films")).unwrap();
    std::fs::write(dir.join("ftp/home/hello & bye.txt"), "hello").unwrap();
    std::fs::write(dir.join("ftp/outside.txt"), "outside").unwrap();
    let dir = dir.canonicalize().unwrap();
    let made = rcgen::generate_simple_self_signed(["ftp".to_string()]).unwrap();
    let print =
        Sha256::digest(made.cert.der()).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":");
    let (cert, key) = (dir.join("cert.pem"), dir.join("key.pem"));
    std::fs::write(&cert, made.cert.pem()).unwrap();
    std::fs::write(&key, made.signing_key.serialize_pem()).unwrap();
    let root = dir.join("ftp");
    let files = Box::new(move || unftp_sbe_fs::Filesystem::new(root.clone()).unwrap());
    let mut server = libunftp::ServerBuilder::new(files).authenticator(Arc::new(OnlyMe));
    if encrypted {
        server = server.ftps(cert, key).ftps_required(true, true);
    }
    let server = server.build().unwrap();
    let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = door.local_addr().unwrap().port();
    let running = tokio::spawn(async move { server.listen_with_listener(door).await.unwrap() });
    let to = Address {
        kind: Protocol::Ftps,
        host: "127.0.0.1".into(),
        port,
        user: "me".into(),
        start: "/home".into(),
    };
    Host { dir, to, print, running }
}

fn password(words: &str) -> SignIn {
    SignIn::Password(Hidden(words.into()))
}

async fn open(on: &Host) -> Shelf {
    let shelf = Shelf::default();
    let open = shelf::connect(&on.to, Some(&on.print), &password("right")).await.unwrap();
    shelf.put(on.to.clone(), Some(on.print.clone()), password("right"), open);
    shelf
}

fn different(len: u32) -> Vec<u8> {
    (0..len).flat_map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn z29_signing_in_and_folders() {
    let on = host(true).await;
    let ask = |to: Address, known: Option<String>, words: &'static str| async move {
        shelf::connect(&to, known.as_deref(), &password(words)).await.map(drop)
    };
    let known = || Some(on.print.clone());
    // Its own certificate is asked about, as with the others.
    let asks = ask(on.to.clone(), None, "right").await;
    assert!(matches!(&asks, Err(Problem::NewKey { key, .. }) if *key == on.print), "{asks:?}");
    assert_eq!(ask(on.to.clone(), known(), "wrong").await, Err(Problem::Refused));
    // A user or a password that begins a command of its own.
    let evil = Address { user: "me\r\nDELE /outside.txt".into(), ..on.to.clone() };
    assert!(ask(evil, known(), "right").await.is_err());
    assert!(ask(on.to.clone(), known(), "right\r\nDELE /outside.txt").await.is_err());

    let shelf = open(&on).await;
    let (folder, all) = shelf.clone().look(on.to.clone(), None).await.unwrap();
    let seen: Vec<_> = all.iter().map(|e| (e.name.as_str(), e.kind, e.size)).collect();
    assert_eq!(folder, "/home");
    assert_eq!(seen, [("My films", Kind::Folder, None), ("hello & bye.txt", Kind::File, Some(5))]);
    assert!(shelf.clone().look(on.to.clone(), Some("/nothing".into())).await.is_err());
    for path in ["/home/x\r\nDELE /outside.txt", "/home/x\nDELE /outside.txt"] {
        assert!(shelf.clone().look(on.to.clone(), Some(path.into())).await.is_err());
        assert!(shelf.clone().delete(on.to.clone(), path.into()).await.is_err());
        assert!(shelf.clone().make_new_folder(on.to.clone(), path.into()).await.is_err());
    }
    assert!(on.dir.join("ftp/outside.txt").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn z29_never_without_encryption() {
    let on = host(false).await;
    let why = shelf::connect(&on.to, None, &password("right")).await.unwrap_err();
    assert!(matches!(&why, Problem::Other(words) if words.contains("no encryption")), "{why:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn z29_a_download_in_parts() {
    let on = host(true).await;
    let file = different(6_000_000);
    std::fs::write(on.dir.join("ftp/home/My films/big ü.bin"), &file).unwrap();
    let remote: Arc<dyn zdm_core::remote::Remote> = Arc::new(open(&on).await);
    let tuning = Tuning { retry_wait: Duration::from_millis(50), remote: Some(remote), ..Tuning::default() };
    let engine = Engine::open_with(&on.dir.join("engine"), tuning).unwrap();
    engine.set_settings(zdm_core::Settings { down_limit: 30_000_000, ..engine.settings() });
    let new = New {
        url: shelf::link(&on.to, "/home/My films/big ü.bin"),
        name: String::new(),
        folder: on.dir.join("here").display().to_string(),
        connections: 8,
        start_at: None,
        queue: None,
        sha256: None,
        visit: Visit::default(),
    };
    let id = engine.add(new).await.unwrap();
    let look = || engine.list().into_iter().find(|d| d.id == id).unwrap();
    // Paused in the middle, and on where it was.
    while look().done < 5_000_000 {
        assert_ne!(look().state, State::NeedsYou, "{:?}", look().problem);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    engine.pause(id);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let here = look().done;
    assert!(here >= 5_000_000 && here < file.len() as u64);
    engine.set_settings(zdm_core::Settings { down_limit: 0, ..engine.settings() });
    engine.resume(id);
    let done = loop {
        let d = look();
        if matches!(d.state, State::Done | State::NeedsYou) {
            break d;
        }
        assert!(d.done >= here, "it began again");
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    assert_eq!(
        (done.state, done.name.as_str(), done.resumable),
        (State::Done, "big ü.bin", true),
        "{:?}",
        done.problem
    );
    assert!(std::fs::read(&done.path).unwrap() == file, "the file differs");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z29_uploads_and_changes() {
    let on = host(true).await;
    let shelf = open(&on).await;
    let home = on.dir.join("ftp/home");
    let (big, file) = (different(3_000_000), on.dir.join("send.bin"));
    std::fs::write(&file, &big).unwrap();
    let up = |path: &str, replace, way: Arc<Way>| {
        let (shelf, to, file, path) = (shelf.clone(), on.to.clone(), file.clone(), format!("/home/{path}"));
        async move { shelf.upload(to, &file, &path, replace, &way).await }
    };
    up("My films/new ü.bin", false, Arc::default()).await.unwrap();
    assert!(std::fs::read(home.join("My films/new ü.bin")).unwrap() == big, "the file differs");
    assert_eq!(up("hello & bye.txt", false, Arc::default()).await, Err(Problem::Exists));
    assert_eq!(std::fs::read(home.join("hello & bye.txt")).unwrap(), b"hello");
    assert_eq!(up("My films", true, Arc::default()).await, Err(Problem::Exists));
    up("hello & bye.txt", true, Arc::default()).await.unwrap();
    assert!(std::fs::read(home.join("hello & bye.txt")).unwrap() == big);
    let way = Arc::<Way>::default();
    way.stop.store(true, Ordering::Relaxed);
    assert_eq!(up("stopped", false, way).await, Err(Problem::Stopped));
    let left: Vec<_> = std::fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 2, "{left:?}");

    let (to, at) = (on.to.clone(), |path: &str| format!("/home/{path}"));
    shelf.clone().make_new_folder(to.clone(), at("made")).await.unwrap();
    assert_eq!(shelf.clone().make_new_folder(to.clone(), at("made")).await, Err(Problem::Exists));
    shelf.clone().make_folder(to.clone(), at("made")).await.unwrap();
    assert_eq!(shelf.clone().rename(to.clone(), at("made"), at("My films")).await, Err(Problem::Exists));
    shelf.clone().rename(to.clone(), at("made"), at("My films/deep")).await.unwrap();
    // Deep, with files at each step and names that look like others.
    std::fs::create_dir_all(home.join("My films/deep/deeper/deep")).unwrap();
    std::fs::create_dir_all(home.join("My films/other one")).unwrap();
    // One whose name looks like an option, with a namesake of ours in it, and a hidden one.
    std::fs::create_dir_all(home.join("My films/deep/-a/deeper")).unwrap();
    std::fs::create_dir_all(home.join("My films/deep/.hidden/x")).unwrap();
    for file in ["My films/a", "My films/deep/b c", "My films/deep/deeper/deep/d", "My films/other one/e"] {
        std::fs::write(home.join(file), "x").unwrap();
    }
    // A link in it, and one by itself: they go, and what they lead to stays.
    #[cfg(unix)]
    {
        std::fs::create_dir(on.dir.join("ftp/precious")).unwrap();
        std::fs::write(on.dir.join("ftp/precious/keep"), "keep").unwrap();
        std::os::unix::fs::symlink("../../precious", home.join("My films/link")).unwrap();
        std::os::unix::fs::symlink("../precious", home.join("alone")).unwrap();
        shelf.clone().delete(to.clone(), at("alone")).await.unwrap();
        assert!(home.join("alone").symlink_metadata().is_err());
    }
    shelf.clone().delete(to.clone(), at("My films")).await.unwrap();
    assert!(!home.join("My films").exists() && on.dir.join("ftp/outside.txt").exists());
    #[cfg(unix)]
    assert!(on.dir.join("ftp/precious/keep").exists(), "deleted through a link");
    assert_eq!(shelf.clone().delete(to.clone(), at("My films")).await, Err(Problem::NotFound));
    shelf.clone().take(to.clone()).await;
    assert!(matches!(shelf.look(to, None).await, Err(Problem::Unreachable(_))));
}
