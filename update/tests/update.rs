//! Updates from a small website of our own, signed with a key made for the test.
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zdm_update::{Error, PUBLIC_KEY, Release, SignedList, Source, describe, public_key, sign};

const PRIVATE: &str = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("zdm-update-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Serves these pages and returns the address.
async fn site(pages: HashMap<String, Vec<u8>>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let place = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let Ok(byte) = stream.read_u8().await else { break };
                head.push(byte);
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            let path = head.split(' ').nth(1).unwrap_or_default().trim_start_matches('/');
            let (status, body) = pages.get(path).map_or(("404 Not Found", &[][..]), |b| ("200 OK", &b[..]));
            let answer =
                format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(answer.as_bytes()).await;
            let _ = stream.write_all(body).await;
        }
    });
    place
}

fn release(version: &str, temp: &Temp, content: &[u8]) -> Release {
    let path = temp.0.join("zdm.bin");
    std::fs::write(&path, content).unwrap();
    Release { version: version.into(), files: BTreeMap::from([("test".into(), describe(&path).unwrap())]) }
}

async fn source(release: &Release, served: &[u8]) -> Source {
    let list = sign(release, PRIVATE).unwrap().into_bytes();
    let pages = HashMap::from([
        ("latest/download/latest.json".into(), list),
        (format!("download/v{}/zdm.bin", release.version), served.to_vec()),
    ]);
    Source::new(&site(pages).await, &public_key(PRIVATE).unwrap(), true)
}

#[test]
fn z06_only_our_signature_counts() {
    let temp = Temp::new();
    let ours = public_key(PRIVATE).unwrap();
    let good = release("0.2.0", &temp, b"new");
    let text = sign(&good, PRIVATE).unwrap();
    assert_eq!(SignedList::read(text.as_bytes(), &ours), Some(good));
    assert_eq!(SignedList::read(text.as_bytes(), PUBLIC_KEY), None, "another key");
    for bad in
        [text.replace("0.2.0", "0.3.0"), text.replace("zdm.bin", "bad.bin"), "{}".into(), String::new()]
    {
        assert_eq!(SignedList::read(bad.as_bytes(), &ours), None, "{bad}");
    }
}

#[test]
fn z06_later_lists_may_say_more() {
    // Signed by the program of a later version, which knows a field this one doesn't.
    #[derive(serde::Serialize)]
    struct Later {
        version: &'static str,
        files: BTreeMap<String, String>,
        needs: &'static str,
    }
    let text =
        serde_json::to_string(&Later { version: "9.0.0", files: BTreeMap::new(), needs: "x" }).unwrap();
    assert!(serde_json::from_str::<Release>(&text).is_ok());
}

#[test]
fn z06_only_forwards_and_only_finished_versions() {
    let newer =
        |new: &str, old: &str| Release { version: new.into(), files: BTreeMap::new() }.is_newer_than(old);
    assert!(newer("0.2.0", "0.1.9") && newer("0.10.0", "0.9.0") && newer("1.0.0", "0.99.99"));
    for (new, old) in [
        ("0.1.0", "0.1.0"),
        ("0.1.0", "0.2.0"),
        ("0.3.0-rc1", "0.2.0"),
        ("9.9", "0.1.0"),
        ("../9.0.0", "0.1.0"),
        ("+1.0.0", "0.1.0"),
    ] {
        assert!(!newer(new, old), "{new} over {old}");
    }
}

#[test]
fn z06_the_built_in_key_is_a_real_one() {
    assert_eq!(PUBLIC_KEY.len(), 64);
    assert!(PUBLIC_KEY.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[tokio::test]
async fn z06_finds_downloads_and_replaces() {
    let temp = Temp::new();
    let content = vec![7; 300_000];
    let new = release("0.2.0", &temp, &content);
    let source = source(&new, &content).await;
    assert_eq!(source.look("0.2.0").await, Ok(None));
    let found = source.look("0.1.0").await.unwrap().unwrap();
    let mut seen = 0;
    let ready = source.download(&found, "test", &temp.0.join("updates"), |n| seen = n).await.unwrap();
    assert_eq!(seen, content.len() as u64);

    let old = temp.0.join("ZDM.AppImage");
    std::fs::write(&old, b"old").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&old, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    ready.replace_file(&old).unwrap();
    assert_eq!(std::fs::read(&old).unwrap(), content);
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&old).unwrap().permissions()) & 0o777,
        0o755
    );
    assert_eq!(
        source.download(&found, "elsewhere", &temp.0, |_| ()).await.err(),
        Some(Error::NotForThisSystem)
    );
}

#[tokio::test]
async fn z06_a_changed_file_is_refused_and_removed() {
    let temp = Temp::new();
    let new = release("0.2.0", &temp, b"good");
    for served in [&b"evil"[..], b"good and more", b"goo", b""] {
        let source = source(&new, served).await;
        let dir = temp.0.join("updates");
        assert_eq!(
            source.download(&new, "test", &dir, |_| ()).await.err(),
            Some(Error::NotOurs),
            "{served:?}"
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing stays");
    }
    // Changed after it was downloaded by an earlier try.
    let source = source(&new, b"good").await;
    let dir = temp.0.join("updates");
    std::fs::write(dir.join("zdm.bin"), b"evil").unwrap();
    source.download(&new, "test", &dir, |_| ()).await.unwrap();
    assert_eq!(std::fs::read(dir.join("zdm.bin")).unwrap(), b"good");
}

#[tokio::test]
async fn z06_a_name_can_not_leave_the_folder() {
    let temp = Temp::new();
    let mut bad = release("0.2.0", &temp, b"new");
    bad.files.get_mut("test").unwrap().name = "../zdm.bin".into();
    let source = source(&bad, b"new").await;
    assert_eq!(
        source.download(&bad, "test", &temp.0.join("updates"), |_| ()).await.err(),
        Some(Error::NotOurs)
    );
}

#[tokio::test]
async fn z06_plain_http_is_refused() {
    let temp = Temp::new();
    let new = release("0.2.0", &temp, b"new");
    let list = sign(&new, PRIVATE).unwrap().into_bytes();
    let place = site(HashMap::from([("latest/download/latest.json".into(), list)])).await;
    let source = Source::new(&place, &public_key(PRIVATE).unwrap(), false);
    assert_eq!(source.look("0.1.0").await, Err(Error::Offline));
}

#[cfg(unix)]
#[tokio::test]
async fn z06_a_mac_app_is_swapped_whole_or_not_at_all() {
    let temp = Temp::new();
    let made = temp.0.join("made");
    std::fs::create_dir_all(made.join("ZDM.app")).unwrap();
    std::fs::write(made.join("ZDM.app/new"), b"new").unwrap();
    let archive = temp.0.join("made.tar.gz");
    let tar = |what: &str| {
        let done = std::process::Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&made)
            .arg(what)
            .status();
        assert!(done.unwrap().success());
        std::fs::read(&archive).unwrap()
    };
    let app = temp.0.join("Applications/My downloads.app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("old"), b"old").unwrap();

    std::fs::write(made.join("other"), b"no app in here").unwrap();
    for (packed, works) in [(tar("other"), false), (tar("ZDM.app"), true)] {
        let new = release("0.2.0", &temp, &packed);
        let ready = source(&new, &packed).await.download(&new, "test", &temp.0.join("updates"), |_| ()).await;
        assert_eq!(ready.unwrap().replace_app(&app).is_ok(), works);
        assert_eq!((app.join("old").exists(), app.join("new").exists()), (!works, works));
        assert_eq!(std::fs::read_dir(app.parent().unwrap()).unwrap().count(), 1, "no leftovers");
    }
}
