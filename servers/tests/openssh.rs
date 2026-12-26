//! Against the real OpenSSH, where it is installed. It runs as this person, on a port of its own, for a moment.
#![cfg(unix)]
mod both;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use zdm_core::{Engine, New, State, Visit};
use zdm_protocol::door::Hidden;
use zdm_servers::shelf::On;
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
    // On a Mac the folder for such things is behind a link.
    let dir = dir.canonicalize().unwrap();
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
    let to = Address { host: "localhost".into(), port, user: user.trim().into(), ..Address::default() };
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
    shelf.put(on.to.clone(), Some(key), with, On::Ssh(std::sync::Arc::new(open)));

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

#[tokio::test(flavor = "multi_thread")]
async fn z23_uploads_arrive_whole_or_not_at_all() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use zdm_servers::Way;
    let Some(mut on) = start("up").await else { return };
    let (shelf, key, with) = (Shelf::default(), on.host("host_ed25519"), on.key("mine", None));
    let open = Sftp::connect(&on.to, Some(&key), &with).await.unwrap();
    shelf.put(on.to.clone(), Some(key), with, On::Ssh(Arc::new(open)));
    let there = on.dir.join("files");
    let at = |name: &str| there.join(name).display().to_string();
    let names = || {
        let mut all: Vec<_> = std::fs::read_dir(&there)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        all.sort();
        all
    };
    let before = names();

    // A large one, with the server falling over in the middle.
    let big: Vec<u8> = (0u32..40_000_000).flat_map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()).collect();
    let file = on.dir.join("big.bin");
    std::fs::write(&file, &big).unwrap();
    let way = Arc::new(Way::default());
    let work = tokio::spawn({
        let (shelf, to, file, path, way) =
            (shelf.clone(), on.to.clone(), file.clone(), at("big ü.bin"), way.clone());
        async move { shelf.upload(to, &file, &path, false, &way).await }
    });
    while way.sent.load(Ordering::Relaxed) < 20_000_000 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    assert!(!there.join("big ü.bin").exists(), "not under its name before it is whole");
    on.falls_over().await;
    work.await.unwrap().unwrap();
    assert!(std::fs::read(there.join("big ü.bin")).unwrap() == big, "the file differs");

    // Nothing is replaced unasked, and a replaced one keeps who may read it.
    let small = on.dir.join("small");
    std::fs::write(&small, "new").unwrap();
    std::fs::set_permissions(there.join("hello.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
    let up = |path: String, replace| {
        let (shelf, to, small) = (shelf.clone(), on.to.clone(), small.clone());
        async move { shelf.upload(to, &small, &path, replace, &std::sync::Arc::default()).await }
    };
    assert_eq!(up(at("hello.txt"), false).await, Err(Problem::Exists));
    assert_eq!(std::fs::read(there.join("hello.txt")).unwrap(), b"hello");
    up(at("hello.txt"), true).await.unwrap();
    assert_eq!(std::fs::read(there.join("hello.txt")).unwrap(), b"new");
    assert_eq!(std::fs::metadata(there.join("hello.txt")).unwrap().permissions().mode() & 0o777, 0o600);
    // A new one is as private as it is here, and never open for others to write.
    for (here, there_is) in [(0o600, 0o600), (0o777, 0o755), (0o644, 0o644)] {
        std::fs::set_permissions(&small, std::fs::Permissions::from_mode(here)).unwrap();
        up(at("fresh"), false).await.unwrap();
        assert_eq!(std::fs::metadata(there.join("fresh")).unwrap().permissions().mode() & 0o777, there_is);
        std::fs::remove_file(there.join("fresh")).unwrap();
    }
    // A link that was put in the place of a file, or of a folder on the way, is not followed.
    std::fs::create_dir(on.dir.join("real")).unwrap();
    std::fs::write(on.dir.join("real/secret"), "secret").unwrap();
    std::os::unix::fs::symlink("real", on.dir.join("swapped")).unwrap();
    std::os::unix::fs::symlink("real/secret", on.dir.join("swapped-file")).unwrap();
    for file in ["swapped/secret", "swapped-file"] {
        let way = std::sync::Arc::new(Way::default());
        let sent = shelf.clone().upload(on.to.clone(), &on.dir.join(file), &at("got"), false, &way).await;
        assert!(matches!(sent, Err(Problem::Here(_))) && !there.join("got").exists(), "{file} {sent:?}");
    }
    // A link stays a link; a folder is never replaced by a file.
    std::os::unix::fs::symlink("hello.txt", there.join("to-hello")).unwrap();
    std::fs::write(&small, "newer").unwrap();
    up(at("to-hello"), true).await.unwrap();
    assert!(there.join("to-hello").is_symlink());
    assert_eq!(std::fs::read(there.join("hello.txt")).unwrap(), b"newer");
    assert_eq!(up(at("inside"), true).await, Err(Problem::Exists));

    // Stopped in the middle: nothing half is left.
    let way = Arc::new(Way::default());
    way.stop.store(true, Ordering::Relaxed);
    let stopped = shelf.clone().upload(on.to.clone(), &file, &at("stopped"), false, &way).await;
    assert_eq!(stopped, Err(Problem::Stopped));
    let mut now = before.clone();
    now.extend(["big ü.bin".to_string(), "to-hello".into()]);
    now.sort();
    assert_eq!(names(), now, "and no part file either");

    // Folders, names and deleting. What a link leads to is never deleted with it.
    let (to, folder) = (on.to.clone(), at("made"));
    shelf.clone().make_folder(to.clone(), folder.clone()).await.unwrap();
    shelf.clone().make_folder(to.clone(), folder.clone()).await.unwrap();
    assert_eq!(shelf.clone().make_folder(to.clone(), at("hello.txt")).await, Err(Problem::Exists));
    shelf.clone().make_folder(to.clone(), at("made/deep")).await.unwrap();
    up(at("made/deep/file"), false).await.unwrap();
    std::fs::write(there.join("inside/keep"), "keep").unwrap();
    std::os::unix::fs::symlink(there.join("inside"), there.join("made/way-out")).unwrap();
    assert_eq!(shelf.clone().rename(to.clone(), folder, at("inside")).await, Err(Problem::Exists));
    shelf.clone().rename(to.clone(), at("made"), at("moved")).await.unwrap();
    shelf.clone().delete(to.clone(), at("moved")).await.unwrap();
    assert!(!there.join("moved").exists() && there.join("inside/keep").exists());
    // Deleted through a link on the way there, which is honest: only the folder itself goes.
    shelf.clone().make_folder(to.clone(), at("inside/old")).await.unwrap();
    shelf.clone().delete(to.clone(), at("link/old")).await.unwrap();
    assert!(!there.join("inside/old").exists() && there.join("inside/keep").exists());
    shelf.delete(to, at("hello.txt")).await.unwrap();
    assert!(!there.join("hello.txt").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn z25_a_terminal() {
    let Some(on) = start("shell").await else { return };
    let (shelf, key, with) = (Shelf::default(), on.host("host_ed25519"), on.key("mine", None));
    let open = Sftp::connect(&on.to, Some(&key), &with).await.unwrap();
    shelf.put(on.to.clone(), Some(key), with, On::Ssh(std::sync::Arc::new(open)));
    let (shell, mut writes) = shelf.clone().shell(on.to.clone(), 97, 31).await.unwrap();
    // Until these words come, or it ends.
    async fn until(writes: &mut tokio::sync::mpsc::Receiver<Vec<u8>>, words: &str) -> String {
        let mut all = String::new();
        while !all.contains(words) {
            let next = tokio::time::timeout(Duration::from_secs(20), writes.recv()).await;
            let Some(bytes) = next.unwrap_or_else(|_| panic!("no {words:?} in {all:?}")) else { return all };
            all += &String::from_utf8_lossy(&bytes);
        }
        all
    }
    // The sum is only in the answer, not in what is typed.
    shell.write(b"stty size; echo sum-$((20+22)); echo $TERM\n".to_vec());
    let said = until(&mut writes, "sum-42").await;
    assert!(said.contains("31 97"), "{said:?}");
    shell.resize(120, 40);
    shell.write(b"stty size; echo sum-$((40+3))\n".to_vec());
    let said = until(&mut writes, "sum-43").await;
    assert!(said.contains("40 120"), "{said:?}");
    // Much at once arrives whole and in order.
    shell.write(b"seq 1 200000; echo sum-$((40+4))\n".to_vec());
    let said = until(&mut writes, "sum-44").await;
    assert!(said.contains("\r\n199999\r\n200000\r\n"), "{} letters", said.len());
    shell.write(b"exit\n".to_vec());
    until(&mut writes, "never said").await;
    assert!(writes.recv().await.is_none(), "over");
    // Files work beside it, and one that is dropped ends.
    let (shell, mut writes) = shelf.clone().shell(on.to.clone(), 80, 24).await.unwrap();
    assert!(shelf.look(on.to.clone(), None).await.is_ok());
    drop(shell);
    until(&mut writes, "never said").await;
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn z25_how_a_server_is_doing() {
    let Some(on) = start("health").await else { return };
    let (shelf, key, with) = (Shelf::default(), on.host("host_ed25519"), on.key("mine", None));
    let open = Sftp::connect(&on.to, Some(&key), &with).await.unwrap();
    shelf.put(on.to.clone(), Some(key), with, On::Ssh(std::sync::Arc::new(open)));
    let one = shelf.clone().health(on.to.clone()).await.unwrap().expect("this is Linux");
    let two = shelf.clone().health(on.to.clone()).await.unwrap().unwrap();
    assert!(one.cores > 0 && one.memory_used > 0 && one.memory_used < one.memory, "{one:?}");
    assert!(two.up >= one.up && two.ticks >= one.ticks && !one.kernel.is_empty());
    assert!(!one.disks.is_empty() && !one.tasks.is_empty(), "{one:?}");
    // A folder whose name would be an order, if it ever became a part of the command.
    let evil = "files/a'; touch hacked; $(touch hacked2) `touch hacked3` \\' \"b";
    std::fs::create_dir_all(on.dir.join(evil)).unwrap();
    std::fs::write(on.dir.join(evil).join("big one"), vec![1; 300_000]).unwrap();
    std::fs::write(on.dir.join(evil).join("small"), "x").unwrap();
    let space = shelf.clone().space(on.to.clone(), on.dir.join(evil).display().to_string()).await.unwrap();
    assert!(space.parts[0].0 == "big one" && space.parts[0].1 >= 300_000 && space.all >= space.parts[0].1);
    assert_eq!(space.parts.len(), 2);
    let home = PathBuf::from(shelf.clone().look(on.to.clone(), None).await.unwrap().0);
    for name in ["hacked", "hacked2", "hacked3"] {
        assert!(!on.dir.join(evil).join(name).exists() && !home.join(name).exists(), "{name}");
    }
    assert!(shelf.clone().space(on.to.clone(), "/no/such/folder".into()).await.is_err());
    assert!(shelf.clone().log(on.to.clone(), "x; id".into()).await.is_err());
    // There may be no Docker, or one for others; it must only not hang or crash.
    let docker = shelf.containers(on.to.clone()).await;
    assert!(!matches!(docker, Err(Problem::Unreachable(_))), "{docker:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn z24_a_folder_becomes_like_another() {
    use std::sync::Arc;
    use zdm_servers::sync::{Act, Rules, Stamp, Wanted, Why, compare, here, there};
    let Some(on) = start("sync").await else { return };
    let (shelf, key, with) = (Shelf::default(), on.host("host_ed25519"), on.key("mine", None));
    let open = Sftp::connect(&on.to, Some(&key), &with).await.unwrap();
    shelf.put(on.to.clone(), Some(key), with, On::Ssh(Arc::new(open)));
    let (site, mine) = (on.dir.join("site"), on.dir.join("mine-site"));
    for folder in [&site, &mine] {
        std::fs::create_dir_all(folder.join("old")).unwrap();
        std::fs::write(folder.join("index.html"), "same").unwrap();
    }
    std::fs::write(site.join("old/page"), "old").unwrap();
    std::fs::write(mine.join("new"), "new").unwrap();
    std::fs::create_dir(on.dir.join("precious")).unwrap();
    std::fs::write(on.dir.join("precious/page"), "old").unwrap();
    std::os::unix::fs::symlink("../precious", site.join("way-out")).unwrap();
    // Long ago, to see that the time goes along.
    let long_ago = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for file in ["index.html", "new"] {
        std::fs::File::options().write(true).open(mine.join(file)).unwrap().set_modified(long_ago).unwrap();
    }
    std::fs::File::options()
        .write(true)
        .open(site.join("index.html"))
        .unwrap()
        .set_modified(long_ago)
        .unwrap();

    // The way there leads through a link: the real one is used.
    std::os::unix::fs::symlink("site", on.dir.join("www")).unwrap();
    let root = shelf.clone().root(on.to.clone(), on.dir.join("www").display().to_string()).await.unwrap();
    assert_eq!(root, site.display().to_string());
    let look = |folder: String| shelf.clone().look(on.to.clone(), Some(folder));
    let rules = Rules { up: true, delete: true, by_size: false, dated: true };
    let far = there(root.clone(), true, look).await.unwrap();
    let (all, same) = compare(&here(&mine, true).unwrap(), &far, rules);
    let acts: Vec<_> = all.iter().map(|c| (c.path.as_str(), c.why, c.act)).collect();
    assert_eq!(acts, [("new", Why::New, Act::Send), ("old/page", Why::Only, Act::Delete)]);
    assert_eq!(same, 1);

    // Somebody puts a link in the place of the folder before it is emptied.
    let page = all[1].to.unwrap();
    let delete = |seen: Stamp| {
        let files = vec![("page".to_string(), seen)];
        shelf.clone().delete_seen(on.to.clone(), format!("{root}/old"), files, Arc::default())
    };
    let (old, aside) = (site.join("old"), site.join("aside"));
    std::fs::rename(&old, &aside).unwrap();
    std::os::unix::fs::symlink("../precious", &old).unwrap();
    std::fs::File::options()
        .write(true)
        .open(on.dir.join("precious/page"))
        .unwrap()
        .set_modified(std::fs::metadata(aside.join("page")).unwrap().modified().unwrap())
        .unwrap();
    assert!(delete(page).await.is_err());
    // Nothing is sent through it either.
    for (name, seen) in [("page", Some(page)), ("fresh", None)] {
        let (file, path) = (mine.join("new"), format!("{root}/old/{name}"));
        let sent = shelf.clone().upload_seen(on.to.clone(), &file, &path, seen, &Arc::default()).await;
        assert!(matches!(sent, Err(Problem::Other(_))), "{sent:?}");
    }
    assert_eq!(std::fs::read(on.dir.join("precious/page")).unwrap(), b"old");
    assert_eq!(std::fs::read_dir(on.dir.join("precious")).unwrap().count(), 1);
    assert!(on.dir.join("precious/page").exists(), "deleted through a link");
    std::fs::remove_file(&old).unwrap();
    std::fs::rename(&aside, &old).unwrap();
    delete(page).await.unwrap();
    let (file, path) = (mine.join("new"), format!("{root}/new"));
    shelf.clone().upload(on.to.clone(), &file, &path, false, &Arc::default()).await.unwrap();
    let far = there(root.clone(), true, look).await.unwrap();
    let (left, same) = compare(&here(&mine, true).unwrap(), &far, rules);
    assert!(left.is_empty() && same == 2, "the same afterwards: {left:?}");

    // And back: the newer one comes, with its time and its rights here.
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(site.join("index.html"), "newer").unwrap();
    std::fs::set_permissions(mine.join("index.html"), std::fs::Permissions::from_mode(0o600)).unwrap();
    let far = there(root.clone(), true, look).await.unwrap();
    let (all, _) = compare(&far, &here(&mine, true).unwrap(), Rules { up: false, ..rules });
    let [one] = all.as_slice() else { panic!("{all:?}") };
    assert_eq!((one.path.as_str(), one.why), ("index.html", Why::Newer));
    let wanted = |to: Option<Stamp>| Wanted {
        path: format!("{root}/index.html"),
        root: mine.clone(),
        inside: "index.html".into(),
        from: one.from.unwrap(),
        to,
    };
    let get = |file: Wanted| shelf.clone().fetch(on.to.clone(), file, Arc::default());
    assert!(get(wanted(None)).await.is_err(), "it isn't replaced unseen");
    get(wanted(one.to)).await.unwrap();
    assert_eq!(std::fs::read(mine.join("index.html")).unwrap(), b"newer");
    assert_eq!(std::fs::metadata(mine.join("index.html")).unwrap().permissions().mode() & 0o777, 0o600);
    let (left, _) = compare(&far, &here(&mine, true).unwrap(), Rules { up: false, delete: false, ..rules });
    assert!(left.is_empty(), "{left:?}");
    // Another size than the one that was seen: nothing half stays.
    std::fs::write(site.join("index.html"), "changed again").unwrap();
    let seen = zdm_servers::sync::Node::File(one.from.unwrap());
    assert_eq!(here(&mine, true).unwrap().nodes["index.html"], seen);
    assert!(get(wanted(one.from)).await.is_err());
    assert_eq!(std::fs::read_dir(&mine).unwrap().count(), 3);
    std::fs::create_dir_all(on.dir.join("small")).unwrap();
    std::fs::write(on.dir.join("small/a"), "a").unwrap();
    let small = on.dir.join("small").display().to_string();
    both::down_and_same(&shelf, &on.to, &small, &on.dir.join("down"), "a").await;
}
