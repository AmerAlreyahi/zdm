//! Against the real OpenSSH, where it is installed. It runs as this person, on a port of its own, for a moment.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use zdm_core::{Engine, New, State, Visit};
use zdm_protocol::door::Hidden;
use zdm_servers::{Address, Kind, Problem, Sftp, Shelf, SignIn, shelf};

const SSHD: &str = "/usr/sbin/sshd";

struct Running {
    sshd: Child,
    dir: PathBuf,
    to: Address,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.sshd.kill();
        let _ = self.sshd.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn make_key(file: &Path, kind: &str, words: &str) {
    let made = Command::new("ssh-keygen").args(["-q", "-t", kind, "-N", words, "-f"]).arg(file).status();
    assert!(made.unwrap().success());
}

async fn start(name: &str) -> Option<Running> {
    if !Path::new(SSHD).exists() {
        eprintln!("no {SSHD} here: not tested");
        return None;
    }
    let dir = std::env::temp_dir().join(format!("zdm-sshd-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("files/inside")).unwrap();
    std::fs::write(dir.join("files/hello.txt"), "hello").unwrap();
    std::os::unix::fs::symlink("inside", dir.join("files/link")).unwrap();
    // Two keys of its own, as servers have.
    make_key(&dir.join("host_ed25519"), "ed25519", "");
    make_key(&dir.join("host_rsa"), "rsa", "");
    make_key(&dir.join("mine"), "ed25519", "");
    make_key(&dir.join("mine_rsa"), "rsa", "");
    make_key(&dir.join("locked"), "ed25519", "open sesame");
    make_key(&dir.join("stranger"), "ed25519", "");
    let public = |name: &str| std::fs::read_to_string(dir.join(format!("{name}.pub"))).unwrap();
    std::fs::write(dir.join("allowed"), ["mine", "mine_rsa", "locked"].map(public).concat()).unwrap();
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let d = dir.display();
    let config = format!(
        "ListenAddress 127.0.0.1\nPort {port}\nHostKey {d}/host_ed25519\nHostKey {d}/host_rsa\nPidFile none\n\
         AuthorizedKeysFile {d}/allowed\nStrictModes no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n\
         Subsystem sftp internal-sftp\n"
    );
    std::fs::write(dir.join("config"), config).unwrap();
    let sshd = run(&dir);
    let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout).unwrap();
    let to = Address { host: "localhost".into(), port, user: user.trim().into() };
    let running = Running { sshd, dir, to };
    running.answers().await;
    Some(running)
}

fn run(dir: &Path) -> Child {
    let mut sshd = Command::new(SSHD);
    sshd.args(["-D", "-e", "-f"]).arg(dir.join("config")).stderr(Stdio::null()).spawn().unwrap()
}

impl Running {
    async fn answers(&self) {
        for _ in 0..100 {
            if tokio::net::TcpStream::connect(("127.0.0.1", self.to.port)).await.is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("sshd did not start");
    }

    /// The server with everything it runs goes away for a moment and comes back.
    async fn falls_over(&mut self) {
        // Each connection is a process of its own; they are found by the folder of this test in their parent.
        let children = Command::new("pkill").args(["-KILL", "-P", &self.sshd.id().to_string()]).status();
        assert!(children.unwrap().success(), "nobody was connected");
        let _ = self.sshd.kill();
        let _ = self.sshd.wait();
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.sshd = run(&self.dir);
        self.answers().await;
    }

    fn key(&self, name: &str, words: Option<&str>) -> SignIn {
        let file = self.dir.join(name).display().to_string();
        SignIn::Key { file, words: words.map(|w| Hidden(w.into())) }
    }

    fn host(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(format!("{name}.pub"))).unwrap()
    }

    async fn problem(&self, with: &SignIn) -> Problem {
        Sftp::connect(&self.to, Some(&self.host("host_ed25519")), with).await.expect_err("signed in")
    }
}

#[tokio::test]
async fn z22_key_files_and_folders() {
    let Some(on) = start("keys").await else { return };
    // The one shown first is the one ssh-keygen speaks of.
    let print = Command::new("ssh-keygen").arg("-lf").arg(on.dir.join("host_ed25519.pub")).output().unwrap();
    let Some(Problem::NewKey { fingerprint, .. }) =
        Sftp::connect(&on.to, None, &on.key("mine", None)).await.err()
    else {
        panic!("not asked")
    };
    assert!(String::from_utf8_lossy(&print.stdout).contains(&fingerprint));
    // Whichever of its keys is remembered, the server is known.
    for host in ["host_ed25519", "host_rsa"] {
        for (key, words) in [("mine", None), ("mine_rsa", None), ("locked", Some("open sesame"))] {
            let open = Sftp::connect(&on.to, Some(&on.host(host)), &on.key(key, words)).await;
            open.unwrap_or_else(|e| panic!("{host} {key}: {e:?}")).close().await;
        }
    }
    assert_eq!(on.problem(&on.key("stranger", None)).await, Problem::Refused);
    assert_eq!(on.problem(&on.key("locked", None)).await, Problem::KeyLocked { wrong: false });
    assert_eq!(on.problem(&on.key("locked", Some("no"))).await, Problem::KeyLocked { wrong: true });
    assert!(matches!(on.problem(&on.key("missing", None)).await, Problem::KeyUnreadable(_)));

    let open = Sftp::connect(&on.to, Some(&on.host("host_rsa")), &on.key("mine", None)).await.unwrap();
    assert!(open.home().await.unwrap().starts_with('/'));
    let all = open.list(&on.dir.join("files").display().to_string()).await.unwrap();
    let seen: Vec<_> = all.iter().map(|e| (e.name.as_str(), e.kind, e.size)).collect();
    let is = [("inside", Kind::Folder, None), ("hello.txt", Kind::File, Some(5)), ("link", Kind::Link, None)];
    assert_eq!(seen, is);
    assert_eq!(open.list("/no/such/folder").await, Err(Problem::NotFound));
}

/// `ssh-agent cargo test -p zdm-servers agent -- --ignored`
#[tokio::test]
#[ignore = "needs an ssh-agent of its own"]
async fn z22_agent() {
    let Some(on) = start("agent").await else { return };
    let add = |name: &str| {
        assert!(Command::new("ssh-add").arg("-q").arg(on.dir.join(name)).status().unwrap().success());
    };
    assert_eq!(on.problem(&SignIn::Agent).await, Problem::Refused, "an empty one");
    add("stranger");
    add("mine_rsa");
    Sftp::connect(&on.to, Some(&on.host("host_rsa")), &SignIn::Agent).await.unwrap().close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn z23_a_download_survives_a_server_that_falls_over() {
    let Some(mut on) = start("fall").await else { return };
    // Different everywhere, so that a piece in the wrong place shows.
    let file: Vec<u8> =
        (0u32..12_000_000).flat_map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()).collect();
    std::fs::write(on.dir.join("files/big ü.bin"), &file).unwrap();
    let (shelf, key, with) = (Shelf::default(), on.host("host_ed25519"), on.key("mine", None));
    let open = Sftp::connect(&on.to, Some(&key), &with).await.unwrap();
    shelf.put(on.to.clone(), key, with, std::sync::Arc::new(open));

    let engine = Engine::open(&on.dir.join("engine"), std::sync::Arc::new(shelf.clone())).unwrap();
    // Slow enough to be in the middle when the server goes.
    let settings = zdm_core::Settings { down_limit: 24_000_000, ..engine.settings() };
    engine.set_settings(settings);
    let new = New {
        url: shelf::link(&on.to, &on.dir.join("files/big ü.bin").display().to_string()),
        name: String::new(),
        folder: on.dir.join("here").display().to_string(),
        connections: 8,
        start_at: None,
        queue: None,
        sha256: None,
        visit: Visit::default(),
    };
    let id = engine.add(new).await.unwrap();
    let mut fell = false;
    let done = loop {
        let d = engine.list().into_iter().find(|d| d.id == id).unwrap();
        if matches!(d.state, State::Done | State::NeedsYou) {
            break d;
        }
        if d.done > 10_000_000 && !fell {
            fell = true;
            on.falls_over().await;
            engine.set_settings(zdm_core::Settings { down_limit: 0, ..engine.settings() });
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(fell && done.state == State::Done, "{:?}", done.problem);
    assert!(done.name == "big ü.bin" && done.parts.len() >= 8, "{} {}", done.name, done.parts.len());
    assert!(std::fs::read(&done.path).unwrap() == file, "the file differs");
    // Looking works again as well, until somebody disconnects.
    assert!(shelf.clone().look(on.to.clone(), None).await.is_ok());
    shelf.clone().take(on.to.clone()).await;
    assert!(matches!(shelf.look(on.to.clone(), None).await, Err(Problem::Unreachable(_))));
    engine.close().await;
}
