//! Against a real S3 server, that runs inside of the test and checks the signature of every question.
mod both;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use hyper::server::conn::http1;
use hyper_util::rt::TokioIo;
use s3s::auth::SimpleAuth;
use s3s::service::S3ServiceBuilder;
use sha2::{Digest as _, Sha256};
use tokio_rustls::TlsAcceptor;
use zdm_core::{Engine, New, State, Tuning, Visit};
use zdm_protocol::door::Hidden;
use zdm_servers::shelf;
use zdm_servers::{Address, Kind, Problem, Protocol, Shelf, SignIn, Way};

struct Shop {
    dir: PathBuf,
    to: Address,
    print: String,
    /// So many connections end after a moment.
    cuts: Arc<AtomicUsize>,
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn shop() -> Shop {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("zdm-s3-{}-{n}", std::process::id()));
    std::fs::create_dir_all(dir.join("shop/photos/My films")).unwrap();
    std::fs::create_dir_all(dir.join("shop/other")).unwrap();
    std::fs::write(dir.join("shop/photos/hello & bye.txt"), "hello").unwrap();
    std::fs::write(dir.join("shop/photos/My films/a.txt"), "a").unwrap();
    let dir = dir.canonicalize().unwrap();
    let made = rcgen::generate_simple_self_signed(["s3".to_string()]).unwrap();
    let print =
        Sha256::digest(made.cert.der()).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":");
    let key = made.signing_key.serialize_der().try_into().unwrap();
    let crypto = Arc::new(tokio_rustls::rustls::crypto::aws_lc_rs::default_provider());
    let config = tokio_rustls::rustls::ServerConfig::builder_with_provider(crypto);
    let config = config.with_safe_default_protocol_versions().unwrap().with_no_client_auth();
    let tls =
        TlsAcceptor::from(Arc::new(config.with_single_cert(vec![made.cert.der().clone()], key).unwrap()));

    let service = {
        let mut builder = S3ServiceBuilder::new(s3s_fs::FileSystem::new(dir.join("shop")).unwrap());
        builder.set_auth(SimpleAuth::from_single("me", "right"));
        builder.build()
    };
    let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = door.local_addr().unwrap().port();
    let cuts = Arc::new(AtomicUsize::new(0));
    let scissors = cuts.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = door.accept().await {
            let (service, tls) = (service.clone(), tls.clone());
            let cut = scissors.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_ok();
            tokio::spawn(async move {
                let Ok(stream) = tls.accept(stream).await else { return };
                let work = http1::Builder::new().serve_connection(TokioIo::new(stream), service);
                if cut {
                    let _ = tokio::time::timeout(Duration::from_millis(60), work).await;
                } else {
                    let _ = work.await;
                }
            });
        }
    });
    let to = Address {
        kind: Protocol::S3,
        host: "127.0.0.1".into(),
        port,
        user: "me".into(),
        start: "/photos".into(),
    };
    Shop { dir, to, print, cuts }
}

fn secret(words: &str) -> SignIn {
    SignIn::Password(Hidden(words.into()))
}

async fn open(on: &Shop) -> Shelf {
    let shelf = Shelf::default();
    let open = shelf::connect(&on.to, Some(&on.print), &secret("right")).await.unwrap();
    shelf.put(on.to.clone(), Some(on.print.clone()), secret("right"), open);
    shelf
}

fn different(len: u32) -> Vec<u8> {
    (0..len).flat_map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn z28_signing_in_buckets_and_folders() {
    let on = shop().await;
    let ask = |to: Address, words: &'static str| {
        let print = on.print.clone();
        async move { shelf::connect(&to, Some(&print), &secret(words)).await.map(drop) }
    };
    assert_eq!(ask(on.to.clone(), "wrong").await, Err(Problem::Refused));
    let stranger = ask(Address { user: "you".into(), ..on.to.clone() }, "right").await;
    assert!(matches!(stranger, Err(Problem::Refused | Problem::NotAllowed)), "{stranger:?}");
    let nowhere = Address { start: "/nothing".into(), ..on.to.clone() };
    assert_eq!(ask(nowhere, "right").await, Err(Problem::NotFound));
    let shelf = open(&on).await;
    let look = |folder: Option<&str>| {
        let (shelf, to, folder) = (shelf.clone(), on.to.clone(), folder.map(str::to_string));
        async move {
            let (_, all) = shelf.look(to, folder).await?;
            Ok::<_, Problem>(all.into_iter().map(|e| (e.name, e.kind, e.size)).collect::<Vec<_>>())
        }
    };
    let is = |name: &str, kind, size| (name.to_string(), kind, size);
    let buckets = look(Some("/")).await.unwrap();
    assert_eq!(buckets, [is("other", Kind::Folder, None), is("photos", Kind::Folder, None)]);
    let photos = look(None).await.unwrap();
    assert_eq!(photos, [is("My films", Kind::Folder, None), is("hello & bye.txt", Kind::File, Some(5))]);
    assert_eq!(look(Some("/photos/My films/")).await.unwrap(), [is("a.txt", Kind::File, Some(1))]);
    assert_eq!(look(Some("/photos/nothing")).await, Err(Problem::NotFound));
}

#[tokio::test(flavor = "multi_thread")]
async fn z28_a_download_in_parts_through_cuts() {
    let on = shop().await;
    let file = different(4_000_000);
    std::fs::write(on.dir.join("shop/photos/My films/big ü.bin"), &file).unwrap();
    // Many cuts in a row, without the long waits between them.
    let remote: Arc<dyn zdm_core::remote::Remote> = Arc::new(open(&on).await);
    let tuning = Tuning { retry_wait: Duration::from_millis(50), remote: Some(remote), ..Tuning::default() };
    let engine = Engine::open_with(&on.dir.join("engine"), tuning).unwrap();
    engine.set_settings(zdm_core::Settings { down_limit: 40_000_000, ..engine.settings() });
    on.cuts.store(5, Ordering::Relaxed);
    let new = New {
        url: shelf::link(&on.to, "/photos/My films/big ü.bin"),
        name: String::new(),
        folder: on.dir.join("here").display().to_string(),
        connections: 8,
        start_at: None,
        queue: None,
        sha256: None,
        visit: Visit::default(),
    };
    let id = engine.add(new).await.unwrap();
    let done = loop {
        let d = engine.list().into_iter().find(|d| d.id == id).unwrap();
        if matches!(d.state, State::Done | State::NeedsYou) {
            break d;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!((done.state, done.name.as_str()), (State::Done, "big ü.bin"), "{:?}", done.problem);
    assert!(done.parts.len() >= 8);
    assert!(std::fs::read(&done.path).unwrap() == file, "the file differs");
    engine.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z28_a_cut_while_looking_and_deleting() {
    let on = shop().await;
    let photos = on.dir.join("shop/photos");
    for _ in 0..5 {
        for n in 0..40 {
            std::fs::write(photos.join(format!("My films/{n}")), "x").unwrap();
        }
        // Its first connection is cut in the middle of the work.
        on.cuts.store(1, Ordering::Relaxed);
        let shelf = open(&on).await;
        let until = std::time::Instant::now() + Duration::from_millis(100);
        while std::time::Instant::now() < until {
            shelf.clone().look(on.to.clone(), None).await.unwrap();
        }
        shelf.delete(on.to.clone(), "/photos/My films".into()).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn z28_uploads_and_changes() {
    let on = shop().await;
    let shelf = open(&on).await;
    let photos = on.dir.join("shop/photos");
    let file = on.dir.join("send.bin");
    let up = |path: &str, replace, way: Arc<Way>| {
        let (shelf, to, file, path) = (shelf.clone(), on.to.clone(), file.clone(), format!("/photos/{path}"));
        async move { shelf.upload(to, &file, &path, replace, &way).await }
    };
    // Small, empty, and one that goes in two parts through cuts.
    for (name, len, cuts) in [("small", 1000, 0), ("empty", 0, 0), ("My films/large ü", 5_000_000, 3)] {
        let bytes = different(len);
        std::fs::write(&file, &bytes).unwrap();
        on.cuts.store(cuts, Ordering::Relaxed);
        let way = Arc::<Way>::default();
        up(name, false, way.clone()).await.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert!(std::fs::read(photos.join(name)).unwrap() == bytes, "{name} differs");
        assert_eq!(way.sent.load(Ordering::Relaxed), bytes.len() as u64);
    }
    // The upload may have needed fewer connections. A cut that is left over doesn't belong to what follows.
    on.cuts.store(0, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(up("hello & bye.txt", false, Arc::default()).await, Err(Problem::Exists));
    assert_eq!(std::fs::read(photos.join("hello & bye.txt")).unwrap(), b"hello");
    assert_eq!(up("My films", true, Arc::default()).await, Err(Problem::Exists));
    up("hello & bye.txt", true, Arc::default()).await.unwrap();
    assert_eq!(std::fs::metadata(photos.join("hello & bye.txt")).unwrap().len(), 20_000_000);
    let way = Arc::<Way>::default();
    way.stop.store(true, Ordering::Relaxed);
    assert_eq!(up("stopped", false, way).await, Err(Problem::Stopped));
    assert!(!photos.join("stopped").exists());

    up("only there", false, Arc::default()).await.unwrap();
    both::down_and_same(&shelf, &on.to, "/photos", &on.dir.join("down"), "only there").await;
    let (to, at) = (on.to.clone(), |path: &str| format!("/photos/{path}"));
    assert_eq!(shelf.clone().rename(to.clone(), at("small"), at("empty")).await, Err(Problem::Exists));
    shelf.clone().rename(to.clone(), at("small"), at("My films/moved & new")).await.unwrap();
    assert!(!photos.join("small").exists());
    assert!(std::fs::read(photos.join("My films/moved & new")).unwrap() == different(1000));
    assert!(shelf.clone().rename(to.clone(), at("My films"), at("Films")).await.is_err());
    shelf.clone().delete(to.clone(), at("empty")).await.unwrap();
    shelf.clone().delete(to.clone(), at("My films")).await.unwrap();
    assert!(!photos.join("My films/a.txt").exists() && photos.join("hello & bye.txt").exists());
    assert_eq!(shelf.clone().delete(to.clone(), at("gone")).await, Err(Problem::NotFound));
    // Never a whole bucket.
    assert!(shelf.clone().delete(to.clone(), "/photos".into()).await.is_err());
    assert!(shelf.clone().delete(to.clone(), "/photos/".into()).await.is_err());
    assert!(shelf.make_new_folder(to, "/new-bucket".into()).await.is_err());
    assert!(photos.join("hello & bye.txt").exists() && !on.dir.join("shop/new-bucket").exists());
}

/// S3 shows a file under its name at once, so these two have to be noticed before.
#[tokio::test(flavor = "multi_thread")]
async fn z28_what_happens_meanwhile() {
    let on = shop().await;
    let shelf = open(&on).await;
    let photos = on.dir.join("shop/photos");
    let file = on.dir.join("send.bin");
    // Sends it, and does something as soon as the first part is there.
    let up = |name: &'static str, replace, meanwhile: Box<dyn FnOnce() + Send>| {
        std::fs::write(&file, different(12_000_000)).unwrap();
        let (shelf, to, file) = (shelf.clone(), on.to.clone(), file.clone());
        async move {
            let way = Arc::<Way>::default();
            let its = way.clone();
            let path = format!("/photos/{name}");
            let work = tokio::spawn(async move { shelf.upload(to, &file, &path, replace, &its).await });
            while way.sent.load(Ordering::Relaxed) == 0 && !work.is_finished() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            assert!(!work.is_finished(), "too quick for this test");
            meanwhile();
            work.await.unwrap()
        }
    };
    // Somebody else puts one there.
    let theirs = photos.join("both");
    let put = theirs.clone();
    let sent = up("both", false, Box::new(move || std::fs::write(put, "theirs").unwrap())).await;
    assert_eq!(sent, Err(Problem::Exists));
    assert_eq!(std::fs::read(theirs).unwrap(), b"theirs");
    // It changes here. Nobody ever sees the mixture, also not in the place of the one before.
    for (name, replace) in [("changed", false), ("hello & bye.txt", true)] {
        let here = file.clone();
        let sent = up(name, replace, Box::new(move || std::fs::write(here, "other").unwrap())).await;
        assert!(matches!(sent, Err(Problem::Here(_))), "{sent:?}");
    }
    assert!(!photos.join("changed").exists());
    assert_eq!(std::fs::read(photos.join("hello & bye.txt")).unwrap(), b"hello");
}
