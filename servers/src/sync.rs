//! Makes one folder like another, on this computer and on a server. First both are looked at and compared; nothing is
//! touched. What isn't clear is left alone: links, folders that can't be read, names that can't be used.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::io::AsyncWriteExt as _;
use zdm_core::remote::Refused;

use crate::change::{PART, TRIES, Way, local, part_name};
use crate::shelf::On;
use crate::{Address, Entry, Kind, Problem, Shelf, is_a_name};

/// Folders inside of folders inside of folders.
const DEEPEST: usize = 64;
/// More than this are not compared.
const MOST: usize = 100_000;
/// Some disks count time in steps of two seconds.
const NEAR: i64 = 2;
/// What programs make by themselves, and nobody wants on a server.
const LEFT_OUT: [&str; 2] = [".git", "node_modules"];

/// A file as it was when ZDM looked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    /// Seconds since 1970.
    pub changed: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    File(Stamp),
    /// `whole` when everything in it is known.
    Folder {
        whole: bool,
    },
    /// A link, a device, or something that can't be read. Nobody knows what is behind it.
    Closed,
}

/// Everything in a folder, by its way from there: `a/b.txt`. The folder itself has none.
#[derive(Clone, Debug)]
pub struct Tree {
    /// Its real path, without a link in it where that can be known.
    pub root: String,
    pub nodes: BTreeMap<String, Node>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Send,
    Delete,
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    New,
    /// The one that would be sent is newer.
    Newer,
    /// The same time, or none that is known.
    Size,
    /// The one that would be replaced is newer.
    Older,
    /// Only where the files go to.
    Only,
    /// Something else with this name is there: a folder, a link.
    InTheWay,
    /// This name can't be used on this computer.
    Name,
}

impl Why {
    /// Whether a person can decide otherwise.
    pub fn is_open(self) -> bool {
        !matches!(self, Self::InTheWay | Self::Name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub why: Why,
    pub act: Act,
    /// Where the files come from, and where they go to.
    pub from: Option<Stamp>,
    pub to: Option<Stamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Files go to the server.
    pub up: bool,
    pub delete: bool,
    pub by_size: bool,
    /// The server says when a file was changed. Others only know when it arrived there.
    pub dated: bool,
}

fn has_name(name: &str, skip: bool) -> bool {
    // Files that are on their way right now.
    let part = name.starts_with('.') && name.ends_with(PART);
    // Windows and macOS don't tell .GIT from .git.
    !part && !(skip && LEFT_OUT.iter().any(|out| out.eq_ignore_ascii_case(name)))
}

fn too_many() -> Problem {
    Problem::Other("These are more than 100,000 files. Choose a smaller folder.".into())
}

fn seconds(at: SystemTime) -> Option<i64> {
    at.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}

fn stamp(about: &std::fs::Metadata) -> Stamp {
    Stamp { size: about.len(), changed: about.modified().ok().and_then(seconds) }
}

fn inside(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.into() } else { format!("{folder}/{name}") }
}

/// A folder on this computer. Links are never followed.
pub fn here(folder: &Path, skip: bool) -> Result<Tree, Problem> {
    let root = std::fs::canonicalize(folder).map_err(|e| local(&e))?;
    let name = root.to_str().ok_or_else(|| Problem::Here("This folder has a name ZDM can’t read.".into()))?;
    let mut tree = Tree { root: name.into(), nodes: BTreeMap::new() };
    let mut open = vec![(root.clone(), String::new(), 0)];
    while let Some((folder, path, deep)) = open.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) if deep < DEEPEST => entries,
            Err(e) if path.is_empty() => return Err(local(&e)),
            _ => {
                tree.nodes.insert(path, Node::Closed);
                continue;
            }
        };
        let mut whole = true;
        for entry in entries {
            let known = entry.ok().and_then(|e| {
                let name = e.file_name().into_string().ok().filter(|n| is_a_name(n))?;
                Some((name, e))
            });
            let Some((name, entry)) = known else {
                whole = false;
                continue;
            };
            if !has_name(&name, skip) {
                continue;
            }
            let at = inside(&path, &name);
            match entry.metadata() {
                Ok(about) if about.is_file() => drop(tree.nodes.insert(at, Node::File(stamp(&about)))),
                Ok(about) if about.is_dir() => open.push((entry.path(), at, deep + 1)),
                _ => drop(tree.nodes.insert(at, Node::Closed)),
            }
            if tree.nodes.len() + open.len() > MOST {
                return Err(too_many());
            }
        }
        tree.nodes.insert(path, Node::Folder { whole });
    }
    Ok(tree)
}

/// A folder on a server. `look` lists one.
// ponytail: one folder after the other; several at once if large folders far away are too slow.
pub async fn there<F>(root: String, skip: bool, look: impl Fn(String) -> F) -> Result<Tree, Problem>
where
    F: Future<Output = Result<(String, Vec<Entry>), Problem>>,
{
    let mut tree = Tree { root: root.clone(), nodes: BTreeMap::new() };
    let mut open = vec![(String::new(), 0)];
    while let Some((path, deep)) = open.pop() {
        if deep >= DEEPEST {
            tree.nodes.insert(path, Node::Closed);
            continue;
        }
        let folder = if path.is_empty() { root.clone() } else { inside(root.trim_end_matches('/'), &path) };
        let entries = match look(folder).await {
            Ok((_, entries)) => entries,
            Err(e @ Problem::Unreachable(_)) => return Err(e),
            Err(e) if path.is_empty() => return Err(e),
            Err(_) => {
                tree.nodes.insert(path, Node::Closed);
                continue;
            }
        };
        for entry in entries.into_iter().filter(|e| has_name(&e.name, skip)) {
            let at = inside(&path, &entry.name);
            match (entry.kind, entry.size) {
                (Kind::Folder, _) => open.push((at, deep + 1)),
                (Kind::File, Some(size)) => {
                    tree.nodes.insert(at, Node::File(Stamp { size, changed: entry.changed }));
                }
                _ => drop(tree.nodes.insert(at, Node::Closed)),
            }
            if tree.nodes.len() + open.len() > MOST {
                return Err(too_many());
            }
        }
        tree.nodes.insert(path, Node::Folder { whole: true });
    }
    Ok(tree)
}

/// All folders around this one, from the nearest on. The last is the one everything is in.
fn above(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |p| {
        (!p.is_empty()).then(|| p.rsplit_once('/').map_or("", |(folder, _)| folder))
    })
    .skip(1)
}

/// Other names some disks have for `.git`. What lies in there is run by programs, so nobody may put it there unseen.
fn poses_as_git(name: &str) -> bool {
    let ignored = |c: char| matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}');
    let short = name.get(..4).is_some_and(|n| n.eq_ignore_ascii_case("git~"));
    short || (name.contains(ignored) && name.replace(ignored, "").eq_ignore_ascii_case(".git"))
}

/// Whether a file with this name can be on this computer. A server may call one `..\x` or `CON`.
fn can_be_here(path: &str) -> bool {
    path.split('/').all(|name| {
        let bare = name.strip_prefix('.').unwrap_or(name);
        is_a_name(name) && zdm_core::safe_name(bare) == bare && !poses_as_git(name)
    })
}

fn differs(from: Stamp, to: Stamp, rules: Rules) -> Option<(Why, Act)> {
    let same = from.size == to.size;
    let later = from.changed.zip(to.changed).map_or(0, |(from, to)| from.saturating_sub(to));
    match (same, later) {
        (true, _) if rules.by_size => None,
        (false, _) if rules.by_size => Some((Why::Size, Act::Send)),
        (_, later) if later > NEAR => Some((Why::Newer, Act::Send)),
        // It arrived there after it was changed here: that is how it should be.
        (true, later) if later < -NEAR && rules.up && !rules.dated => None,
        (_, later) if later < -NEAR => Some((Why::Older, Act::Keep)),
        (true, _) => None,
        (false, _) => Some((Why::Size, Act::Send)),
    }
}

/// What would have to happen for `to` to become like `from`, and how many files are the same already.
pub fn compare(from: &Tree, to: &Tree, rules: Rules) -> (Vec<Change>, usize) {
    let (mut all, mut same) = (Vec::new(), 0);
    let files = |tree: &Tree| {
        let file = |(path, node): (&String, &Node)| match node {
            Node::File(stamp) => Some((path.clone(), *stamp)),
            _ => None,
        };
        tree.nodes.iter().filter_map(file).collect::<Vec<_>>()
    };
    // Two that are one on a disk that doesn't tell A from a.
    let mut folded: BTreeMap<String, usize> = BTreeMap::new();
    if !rules.up && cfg!(any(windows, target_os = "macos")) {
        // Every step, or `A/x` and `a/y` would end in one folder.
        for path in from.nodes.keys() {
            *folded.entry(path.to_lowercase()).or_default() += 1;
        }
    }
    let twice = |path: &str| {
        std::iter::once(path)
            .chain(above(path))
            .any(|p| folded.get(&p.to_lowercase()).is_some_and(|n| *n > 1))
    };
    for (path, stamp) in files(from) {
        let there = to.nodes.get(&path);
        let blocked = || above(&path).any(|p| matches!(to.nodes.get(p), Some(Node::File(_) | Node::Closed)));
        let (why, act) = match there {
            _ if !rules.up && (!can_be_here(&path) || twice(&path)) => (Why::Name, Act::Keep),
            Some(Node::File(there)) => match differs(stamp, *there, rules) {
                Some(found) => found,
                None => {
                    same += 1;
                    continue;
                }
            },
            None if !blocked() => (Why::New, Act::Send),
            _ => (Why::InTheWay, Act::Keep),
        };
        let to = if let Some(Node::File(there)) = there { Some(*there) } else { None };
        all.push(Change { path, why, act, from: Some(stamp), to });
    }
    // An empty folder is more likely a disk that isn't there than a wish to delete everything.
    if rules.delete && !files(from).is_empty() {
        for (path, stamp) in files(to) {
            // Only where it is certain that it is missing.
            let missing = !from.nodes.contains_key(&path)
                && above(&path)
                    .all(|p| matches!(from.nodes.get(p), None | Some(Node::Folder { whole: true })));
            if missing {
                all.push(Change { path, why: Why::Only, act: Act::Delete, from: None, to: Some(stamp) });
            }
        }
    }
    all.sort_by(|a, b| a.path.cmp(&b.path));
    (all, same)
}

/// A file that is to come here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// On the server.
    pub path: String,
    /// The folder here, and the way from there.
    pub root: PathBuf,
    pub inside: String,
    pub from: Stamp,
    /// The one that is here now, and will be replaced.
    pub to: Option<Stamp>,
}

fn changed_here() -> Problem {
    Problem::Here("It changed after ZDM looked.".into())
}

/// The real folder a file goes into, made if it is missing. None of the steps from `root` on may be a link.
fn folder_for(root: &Path, inside: &str) -> Result<(PathBuf, String), Problem> {
    if !can_be_here(inside) {
        return Err(Problem::Here("This name can’t be used here.".into()));
    }
    std::fs::create_dir_all(root).map_err(|e| local(&e))?;
    let mut folder = std::fs::canonicalize(root).map_err(|e| local(&e))?;
    let (steps, name) = inside.rsplit_once('/').unwrap_or(("", inside));
    for step in steps.split('/').filter(|s| !s.is_empty()) {
        folder.push(step);
        match std::fs::create_dir(&folder) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(local(&e)),
            _ => {}
        }
        // Not a link, also not one of Windows.
        if !std::fs::symlink_metadata(&folder).is_ok_and(|a| a.is_dir()) {
            return Err(changed_here());
        }
    }
    Ok((folder, name.into()))
}

/// The file is still what it was when ZDM looked, or still missing.
fn is_as_seen(file: &Path, seen: Option<Stamp>) -> Result<Option<std::fs::Permissions>, Problem> {
    match (std::fs::symlink_metadata(file), seen) {
        (Err(e), None) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        (Ok(about), Some(seen)) if about.is_file() && stamp(&about) == seen => Ok(Some(about.permissions())),
        _ => Err(changed_here()),
    }
}

impl Shelf {
    /// The real path of a folder on the server, without a link in it.
    pub async fn root(self, to: Address, folder: String) -> Result<String, Problem> {
        let folder = if folder.len() > 1 { folder.trim_end_matches('/').to_string() } else { folder };
        match self.on(&to).await? {
            On::Ssh(on) => on.real(&folder).await,
            _ => Ok(folder),
        }
    }

    /// Deletes files in one folder, each only if it is still the one ZDM saw.
    pub async fn delete_seen(
        self,
        to: Address,
        folder: String,
        files: Vec<(String, Stamp)>,
        way: std::sync::Arc<Way>,
    ) -> Result<(), Problem> {
        let on = self.on(&to).await?;
        if matches!(on, On::Ftp(_)) {
            // What it calls a folder may be a link to somewhere else.
            return Err(Problem::Other("Over FTP ZDM deletes nothing in a sync.".into()));
        }
        let (_, now) = self.look(to, Some(folder.clone())).await?;
        let mut other = false;
        for (name, seen) in files {
            if way.stop.load(Ordering::Relaxed) {
                return Err(Problem::Stopped);
            }
            let Some(entry) = now.iter().find(|e| e.name == name) else { continue };
            if entry.kind != Kind::File || entry.size != Some(seen.size) || entry.changed != seen.changed {
                other = true;
                continue;
            }
            if let On::Ssh(on) = &on {
                on.is_real(&folder).await?;
            }
            on.remove(&inside(folder.trim_end_matches('/'), &name)).await?;
        }
        if other { Err(Problem::Other("It changed after ZDM looked.".into())) } else { Ok(()) }
    }

    /// Brings a file here. Until it is whole it has another name, and after a break it goes on where it was.
    pub async fn fetch(self, to: Address, file: Wanted, way: std::sync::Arc<Way>) -> Result<(), Problem> {
        let work = {
            let file = file.clone();
            move || {
                let (folder, name) = folder_for(&file.root, &file.inside)?;
                let target = folder.join(&name);
                is_as_seen(&target, file.to)?;
                let part = folder.join(part_name(&format!("/{name}")).trim_start_matches('/'));
                // Never one that is there already, nor through a link.
                let mut new = std::fs::File::options();
                new.write(true).create_new(true);
                // One that takes the place of another is private until it has the rights of that one.
                #[cfg(unix)]
                if file.to.is_some() {
                    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
                }
                let open = new.open(&part).map_err(|e| local(&e))?;
                Ok::<_, Problem>((folder, target, part, open))
            }
        };
        let gone = |e: tokio::task::JoinError| Problem::Other(e.to_string());
        let (folder, target, part, open) = tokio::task::spawn_blocking(work).await.map_err(gone)??;
        let mut open = tokio::fs::File::from_std(open);
        let done = async {
            self.read_into(&to, &file, &mut open, &way).await?;
            open.flush().await.map_err(|e| local(&e))?;
            let open = open.into_std().await;
            let part = part.clone();
            let finish = move || {
                // Before it has its name, so that nobody opens it unmarked, and before the time is set.
                zdm_core::from_the_internet(&part);
                if let Some(at) = file.from.changed.and_then(|at| u64::try_from(at).ok()) {
                    // Without the right time it would only be compared again.
                    let _ = open.set_modified(UNIX_EPOCH + Duration::from_secs(at));
                }
                open.sync_all().map_err(|e| local(&e))?;
                drop(open);
                let as_before = is_as_seen(&target, file.to)?;
                if !std::fs::canonicalize(&folder).is_ok_and(|real| real == folder) {
                    return Err(changed_here());
                }
                if let Some(rights) = as_before {
                    // Where this fails it stays private.
                    let _ = std::fs::set_permissions(&part, rights);
                }
                std::fs::rename(&part, &target).map_err(|e| local(&e))
            };
            tokio::task::spawn_blocking(finish).await.map_err(gone)?
        };
        let done = done.await;
        if done.is_err() {
            let _ = tokio::fs::remove_file(&part).await;
        }
        done
    }

    async fn read_into(
        &self,
        to: &Address,
        file: &Wanted,
        open: &mut tokio::fs::File,
        way: &Way,
    ) -> Result<(), Problem> {
        let (mut at, mut tries, mut version) = (0, 0, None);
        let other = || Problem::Other("It changed on the server while it was read.".into());
        loop {
            let before = at;
            let work = async {
                let found = self.on(to).await?.read(&file.path, at).await?;
                if found.size.is_some_and(|size| size != file.from.size) {
                    return Err(other());
                }
                match &version {
                    // Nobody can tell whether the rest belongs to the same file.
                    Some(known) if at > 0 && (*known != found.version || found.version.is_none()) => {
                        return Err(other());
                    }
                    _ => version = Some(found.version),
                }
                let mut body = found.body;
                while at < file.from.size {
                    if way.stop.load(Ordering::Relaxed) {
                        return Err(Problem::Stopped);
                    }
                    let piece = match body.next().await {
                        Ok(Some(piece)) => piece,
                        Ok(None) => return Err(other()),
                        Err(Refused::Said(why)) => return Err(Problem::Other(why)),
                        Err(_) => return Err(Problem::Unreachable("The connection broke.".into())),
                    };
                    let left = usize::try_from(file.from.size - at).unwrap_or(usize::MAX);
                    let piece = &piece[..piece.len().min(left)];
                    open.write_all(piece).await.map_err(|e| local(&e))?;
                    at += piece.len() as u64;
                    way.sent.store(at, Ordering::Relaxed);
                }
                Ok(())
            };
            match work.await {
                Err(Problem::Unreachable(why)) => {
                    tries = if at > before { 1 } else { tries + 1 };
                    if way.stop.load(Ordering::Relaxed) {
                        return Err(Problem::Stopped);
                    }
                    if tries > TRIES {
                        return Err(Problem::Unreachable(why));
                    }
                    tokio::time::sleep(Duration::from_millis(500) * 2u32.pow(tries - 1)).await;
                }
                done => return done,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(size: u64, changed: i64) -> Node {
        Node::File(Stamp { size, changed: Some(changed) })
    }
    const WHOLE: Node = Node::Folder { whole: true };

    fn tree(nodes: &[(&str, Node)]) -> Tree {
        let nodes = nodes.iter().map(|(path, node)| (path.to_string(), *node)).collect();
        Tree { root: "/x".into(), nodes }
    }

    const UP: Rules = Rules { up: true, delete: true, by_size: false, dated: true };

    fn says(from: &Tree, to: &Tree, rules: Rules) -> (Vec<(String, Why, Act)>, usize) {
        let (all, same) = compare(from, to, rules);
        (all.into_iter().map(|c| (c.path, c.why, c.act)).collect(), same)
    }

    #[test]
    fn z24_what_would_change() {
        let here = tree(&[
            ("", WHOLE),
            ("news", WHOLE),
            ("news/winter.md", at(4, 100)),
            ("index.html", at(14, 200)),
            ("hero.webp", at(388, 100)),
            ("config.toml", at(2, 100)),
            ("same", at(1, 101)),
            ("folder", at(1, 100)),
        ]);
        let there = tree(&[
            ("", WHOLE),
            ("index.html", at(14, 100)),
            ("hero.webp", at(402, 100)),
            ("config.toml", at(2, 900)),
            ("same", at(1, 100)),
            ("folder", WHOLE),
            ("old", WHOLE),
            ("old/landing.html", at(9, 1)),
        ]);
        let one = |path: &str, why, act| (path.to_string(), why, act);
        let (all, same) = says(&here, &there, UP);
        assert_eq!(
            all,
            [
                one("config.toml", Why::Older, Act::Keep),
                one("folder", Why::InTheWay, Act::Keep),
                one("hero.webp", Why::Size, Act::Send),
                one("index.html", Why::Newer, Act::Send),
                one("news/winter.md", Why::New, Act::Send),
                one("old/landing.html", Why::Only, Act::Delete),
            ]
        );
        assert_eq!(same, 1);
        assert!(!says(&here, &there, Rules { delete: false, ..UP }).0.iter().any(|c| c.2 == Act::Delete));
        // By size: only the one with another size, and the new one.
        let (all, same) = says(&here, &there, Rules { by_size: true, delete: false, ..UP });
        assert_eq!((all.iter().filter(|c| c.2 == Act::Send).count(), same), (2, 3));
        // A server that only knows when a file arrived.
        let (all, same) = says(&here, &there, Rules { dated: false, ..UP });
        assert!(!all.iter().any(|c| c.0 == "config.toml") && same == 2);
    }

    #[test]
    fn z24_nothing_is_deleted_that_may_be_there() {
        let there = tree(&[("", WHOLE), ("a", WHOLE), ("a/b", WHOLE), ("a/b/c", at(1, 1)), ("d", at(1, 1))]);
        let deleted = |here: &[(&str, Node)]| -> Vec<String> {
            let (all, _) = compare(&tree(here), &there, UP);
            all.into_iter().filter(|c| c.act == Act::Delete).map(|c| c.path).collect()
        };
        let some = ("z", at(1, 1));
        assert_eq!(deleted(&[("", WHOLE), some]), ["a/b/c", "d"]);
        assert_eq!(deleted(&[("", WHOLE), some, ("a", WHOLE)]), ["a/b/c", "d"]);
        // A link, a folder nobody can read, and one with names nobody can read.
        assert_eq!(deleted(&[("", WHOLE), some, ("a", Node::Closed)]), ["d"]);
        assert_eq!(deleted(&[("", WHOLE), some, ("a", Node::Folder { whole: false })]), ["d"]);
        assert_eq!(deleted(&[("", WHOLE), some, ("a", at(1, 1))]), ["d"]);
        assert_eq!(deleted(&[("", WHOLE), some, ("d", Node::Closed)]), ["a/b/c"]);
        assert!(deleted(&[("", Node::Folder { whole: false }), some]).is_empty());
        // An empty folder: perhaps the disk isn't there.
        assert!(deleted(&[("", WHOLE)]).is_empty());
    }

    #[test]
    fn z24_names_of_a_server_stay_in_the_folder() {
        for good in ["a/b.txt", ".htaccess", "a/.b/c", "ü ö"] {
            assert!(can_be_here(good), "{good}");
        }
        for alias in ["GIT~1/hooks/x", ".g\u{200c}it/config"] {
            assert!(!can_be_here(alias), "{alias:?}");
        }
        assert!(!has_name(".GIT", true) && !has_name("Node_Modules", true) && has_name(".GIT", false));
        for bad in
            ["..", "a/../b", "..\\x", "C:\\x", "CON", "a/nul.txt", "a//b", "", ".", "a/b:c", "x.", "a/.."]
        {
            assert!(!can_be_here(bad), "{bad}");
        }
        let there = tree(&[("", WHOLE), ("..\\x", at(1, 1)), ("ok", at(1, 1))]);
        let (all, _) = compare(&there, &tree(&[("", WHOLE)]), Rules { up: false, ..UP });
        let acts: Vec<_> = all.iter().map(|c| (c.path.as_str(), c.why, c.act)).collect();
        assert_eq!(acts, [("..\\x", Why::Name, Act::Keep), ("ok", Why::New, Act::Send)]);
    }

    #[tokio::test]
    async fn z24_a_server_can_not_keep_zdm_busy_forever() {
        let asked = std::cell::Cell::new(0);
        // Every folder has a thousand more in it.
        let look = |folder: String| {
            asked.set(asked.get() + 1);
            let one =
                |n| Entry { name: format!("{n}"), kind: Kind::Folder, size: None, changed: None, mode: None };
            std::future::ready(Ok((folder, (0..1000).map(one).collect())))
        };
        assert!(there("/".into(), true, look).await.is_err());
        assert!(asked.get() <= MOST / 999 + 2, "{}", asked.get());
    }

    #[test]
    fn z24_a_folder_here() {
        let dir = std::env::temp_dir().join(format!("zdm-sync-{}", std::process::id()));
        for folder in ["a/b", ".git", "node_modules/x"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        for file in ["a/b/c", ".git/config", "node_modules/x/y", "d", ".d.0123.zdmpart"] {
            std::fs::write(dir.join(file), "12").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink("/", dir.join("a/root")).unwrap();
        let found = here(&dir, true).unwrap();
        let mut is = vec!["", "a", "a/b", "a/b/c"];
        if cfg!(unix) {
            is.push("a/root");
            assert_eq!(found.nodes["a/root"], Node::Closed);
        }
        is.push("d");
        assert_eq!(found.nodes.keys().collect::<Vec<_>>(), is);
        assert!(here(&dir, false).unwrap().nodes.contains_key(".git/config"));
        assert!(here(&dir.join("gone"), true).is_err());
        // Nothing goes through a link, and nothing out of the folder.
        #[cfg(unix)]
        assert!(folder_for(&dir, "a/root/x").is_err());
        assert!(folder_for(&dir, "../x").is_err());
        assert!(folder_for(&dir, "new/deep/x").unwrap().0.ends_with("new/deep"));
        assert!(is_as_seen(&dir.join("d"), None).is_err());
        assert!(is_as_seen(&dir.join("e"), None).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
