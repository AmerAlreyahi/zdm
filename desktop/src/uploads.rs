//! Sending files to a server, and changing what is there.
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use iced::Task;
use iced::widget::operation::focus;
use zdm_servers::sync::{Stamp, Wanted};
use zdm_servers::{Problem, Way, is_a_name};

use crate::app::{App, Message as AppMessage, Page};
use crate::dialogs::{Dialog, FIRST};
use crate::server_dialogs::Far;
use crate::servers::{Link, Message as Servers, Status, join};
use crate::words;

/// More files than this are not sent at once.
const MOST_FILES: usize = 10_000;
/// Folders inside of folders inside of folders.
const DEEPEST: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Folder(String),
    File {
        file: PathBuf,
        path: String,
        size: u64,
        /// Something with this name is on the server already.
        there: bool,
    },
    /// Takes the place of the very file that was seen, or of none.
    Put {
        file: PathBuf,
        path: String,
        size: u64,
        seen: Option<Stamp>,
    },
    /// Files of one folder on the server, each only if it is still the one that was seen.
    Delete {
        folder: String,
        files: Vec<(String, Stamp)>,
    },
    /// Comes from the server.
    Get(Wanted),
}

impl Step {
    fn path(&self) -> &str {
        match self {
            Self::Folder(path) | Self::File { path, .. } | Self::Put { path, .. } => path,
            Self::Delete { folder, .. } => folder,
            Self::Get(file) => &file.path,
        }
    }

    pub fn name(&self) -> &str {
        self.path().rsplit('/').next().unwrap_or_default()
    }

    pub fn size(&self) -> u64 {
        match self {
            Self::File { size, .. } | Self::Put { size, .. } => *size,
            Self::Get(file) => file.from.size,
            Self::Folder(_) | Self::Delete { .. } => 0,
        }
    }

    fn is_file(&self) -> bool {
        matches!(self, Self::File { .. } | Self::Put { .. } | Self::Get(_))
    }

    pub fn is_there(&self) -> bool {
        matches!(self, Self::File { there: true, .. })
    }
}

/// What an upload will do, before it does anything. A folder comes before what is in it.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Links, devices, and what can't be read.
    pub left_out: usize,
    /// There were more files than ZDM takes at once.
    pub more: bool,
}

/// Files on their way to one server.
// ponytail: one after the other; several at once if folders with many small files are too slow over long distances.
pub struct Sending {
    pub now: Step,
    pub next: VecDeque<Step>,
    pub way: Arc<Way>,
    /// Files and bytes that are done, also those that failed.
    pub done: (usize, u64),
    pub failed: Vec<(String, Problem)>,
    /// Two folders become alike. They are compared again afterwards.
    pub sync: bool,
}

impl Sending {
    /// Which file it is, and how many there are.
    pub fn count(&self) -> (usize, usize) {
        let left = std::iter::once(&self.now).chain(&self.next).filter(|step| step.is_file()).count();
        let at = self.done.0 + 1;
        (at, at.max(self.done.0 + left))
    }

    /// Bytes sent, and all bytes.
    pub fn bytes(&self) -> (u64, u64) {
        let sent = self.way.sent.load(Ordering::Relaxed).min(self.now.size());
        let left = self.now.size() + self.next.iter().map(Step::size).sum::<u64>();
        (self.done.1 + sent, self.done.1 + left)
    }

    pub fn stop(&mut self) {
        self.next.clear();
        self.way.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Choose files with the window of the system.
    Pick(u32),
    Picked(u32, Vec<PathBuf>),
    /// Files are held over the window, or no longer.
    Over(bool),
    /// One was let go. The system tells of each by itself.
    Dropped(PathBuf),
    AllDropped,
    Planned(u32, Result<Plan, Problem>),
    Sent(u32, Result<(), Problem>),
    Stop(u32),
    AskFolder(u32),
    /// A link for the server itself.
    AskFar(u32),
    AskRename(u32),
    AskDelete(u32),
    Changed(u32, Result<(), Problem>),
}

fn say(message: Message) -> AppMessage {
    AppMessage::Uploads(message)
}

/// Everything in these files and folders. Links in folders are left out: they may lead anywhere on this computer.
fn walk(chosen: Vec<PathBuf>, folder: &str) -> Plan {
    let mut plan = Plan::default();
    // The real path of each, and where it goes.
    let mut open: Vec<(PathBuf, String, usize)> = Vec::new();
    for file in chosen.into_iter().rev() {
        let name = file.file_name().and_then(|n| n.to_str()).filter(|n| is_a_name(n));
        // Somebody who chose a link means what it leads to.
        match (name, std::fs::canonicalize(&file)) {
            (Some(name), Ok(real)) => open.push((real, join(folder, name), 0)),
            _ => plan.left_out += 1,
        }
    }
    while let Some((file, path, deep)) = open.pop() {
        if plan.steps.len() >= MOST_FILES {
            plan.more = true;
            break;
        }
        let Ok(about) = std::fs::symlink_metadata(&file) else {
            plan.left_out += 1;
            continue;
        };
        if about.is_file() {
            plan.steps.push(Step::File { size: about.len(), path, file, there: false });
            continue;
        }
        match std::fs::read_dir(&file) {
            Ok(entries) if about.is_dir() && deep < DEEPEST => {
                let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
                entries.sort();
                for entry in entries.into_iter().rev() {
                    match entry.file_name().and_then(|n| n.to_str()).map(|name| join(&path, name)) {
                        Some(to) => open.push((entry, to, deep + 1)),
                        None => plan.left_out += 1,
                    }
                }
                plan.steps.push(Step::Folder(path));
            }
            _ => plan.left_out += 1,
        }
    }
    plan
}

/// Finds out what would be sent, and what is there already.
async fn plan(link: Link, chosen: Vec<PathBuf>, folder: String) -> Result<Plan, Problem> {
    let into = folder.clone();
    let walked = tokio::task::spawn_blocking(move || walk(chosen, &into)).await;
    let mut plan = walked.map_err(|e| Problem::Other(e.to_string()))?;
    let look = |folder: String| {
        let link = link.clone();
        async move {
            let (folder, entries) = link.look(Some(folder)).await?;
            Ok::<_, Problem>(entries.into_iter().map(move |e| join(&folder, &e.name)))
        }
    };
    let mut all: HashSet<String> = look(folder).await?.collect();
    for step in &mut plan.steps {
        match step {
            Step::File { path, there, .. } => *there = all.contains(path),
            // Only a folder that is there can have something in it.
            Step::Folder(path) if all.contains(path) => match look(path.clone()).await {
                Ok(inside) => all.extend(inside),
                Err(gone @ Problem::Unreachable(_)) => return Err(gone),
                // The server says so again when a file is sent there.
                Err(_) => {}
            },
            _ => {}
        }
    }
    Ok(plan)
}

impl App {
    /// The open connection of a server and the folder that is shown.
    pub fn open_place(&self, id: u32) -> Option<(Link, String)> {
        let live = self.servers.live.get(&id)?;
        let Status::Open(link) = &live.status else { return None };
        (!live.folder.is_empty()).then(|| (link.clone(), live.folder.clone()))
    }

    /// Where files that are let go over the window would go to.
    pub fn drop_place(&self) -> Option<(u32, String)> {
        let Page::Server(id) = self.page else { return None };
        self.open_place(id).filter(|_| self.dialog.is_none()).map(|(_, folder)| (id, folder))
    }

    fn plan_upload(&mut self, id: u32, files: Vec<PathBuf>) -> Task<AppMessage> {
        let Some((link, folder)) = self.open_place(id).filter(|_| !files.is_empty()) else {
            return Task::none();
        };
        Task::perform(plan(link, files, folder), move |plan| say(Message::Planned(id, plan)))
    }

    /// Begins to send, or puts it behind what is on its way. Without `replace` files that are there stay.
    pub fn send_files(&mut self, id: u32, plan: Plan, replace: bool) -> Task<AppMessage> {
        if plan.left_out > 0 || plan.more {
            self.notice = Some(words::left_out(plan.left_out, plan.more));
        }
        let mut steps: VecDeque<Step> = plan.steps.into_iter().filter(|s| replace || !s.is_there()).collect();
        if let Some(sending) = self.servers.sending.get_mut(&id) {
            sending.next.extend(steps);
            return Task::none();
        }
        let Some(now) = steps.pop_front() else { return Task::none() };
        let sending =
            Sending { now, next: steps, way: Arc::default(), done: (0, 0), failed: Vec::new(), sync: false };
        self.servers.sending.insert(id, sending);
        self.send_one(id)
    }

    fn send_one(&mut self, id: u32) -> Task<AppMessage> {
        let Some(sending) = self.servers.sending.get(&id) else { return Task::none() };
        let (step, way) = (sending.now.clone(), sending.way.clone());
        let link = self.open_link(id);
        let work = async move {
            let link = link.ok_or(Problem::Unreachable(words::DISCONNECTED().into()))?;
            match step {
                Step::Folder(path) => link.make_folder(path).await,
                Step::File { file, path, there, .. } => link.upload(file, path, there, way).await,
                Step::Put { file, path, seen, .. } => link.upload_seen(file, path, seen, way).await,
                Step::Delete { folder, files } => link.delete_seen(folder, files, way).await,
                Step::Get(file) => link.fetch(file, way).await,
            }
        };
        Task::perform(work, move |sent| say(Message::Sent(id, sent)))
    }

    fn sent_one(&mut self, id: u32, answer: Result<(), Problem>) -> Task<AppMessage> {
        let Some(sending) = self.servers.sending.get_mut(&id) else { return Task::none() };
        let file = sending.now.is_file();
        sending.done = (sending.done.0 + usize::from(file), sending.done.1 + sending.now.size());
        let mut over = sending.next.is_empty();
        if let Err(problem) = answer {
            // Without the server the others would only wait for it one by one.
            over |= matches!(problem, Problem::Unreachable(_) | Problem::Stopped);
            sending.failed.push((sending.now.name().to_string(), problem));
        }
        if !over && let Some(next) = sending.next.pop_front() {
            sending.now = next;
            sending.way = Arc::default();
            return self.send_one(id);
        }
        if let Some(sending) = self.servers.sending.remove(&id) {
            let left = sending.next.iter().filter(|s| s.is_file()).count();
            if let Some((name, problem)) = sending.failed.first() {
                let (count, why) = (sending.failed.len() + left, words::server_problem(problem));
                self.notice = Some(match problem {
                    Problem::Stopped if sending.sync => words::SYNC_STOPPED().into(),
                    Problem::Stopped => words::UPLOAD_STOPPED().into(),
                    _ if sending.sync => words::not_synced(name, count, &why),
                    _ => words::not_sent(name, count, &why),
                });
            }
            if sending.sync {
                return Task::batch([self.look_at_server(id), self.look_for_sync(id)]);
            }
        }
        self.look_at_server(id)
    }

    /// The folder that is shown, as it is now.
    fn look_at_server(&mut self, id: u32) -> Task<AppMessage> {
        let Some((_, folder)) = self.open_place(id) else { return Task::none() };
        self.update_servers(Servers::Look(id, Some(folder)))
    }

    /// After the name was written: a new folder, or another name for what is chosen.
    pub fn name_file(&mut self, id: u32, from: Option<String>, name: &str) -> Task<AppMessage> {
        self.close_dialog();
        let Some((link, folder)) = self.open_place(id) else { return Task::none() };
        let name = name.to_string();
        let work = async move {
            match from {
                // It stays in the folder it is in, also if another one is shown by now.
                Some(from) => {
                    let above = crate::servers::above(&from).unwrap_or(folder);
                    link.rename(from, join(&above, &name)).await
                }
                None => link.make_new_folder(join(&folder, &name)).await,
            }
        };
        Task::perform(work, move |done| say(Message::Changed(id, done)))
    }

    pub fn delete_files(&mut self, id: u32, paths: Vec<String>) -> Task<AppMessage> {
        self.close_dialog();
        let Some((link, _)) = self.open_place(id) else { return Task::none() };
        let work = async move {
            for path in paths {
                link.clone().delete(path).await?;
            }
            Ok(())
        };
        Task::perform(work, move |done| say(Message::Changed(id, done)))
    }

    /// Ends all uploads. The answer is there once nothing half is left on a server.
    pub fn stop_uploads(&mut self) -> impl Future<Output = ()> + Send + 'static {
        let ways: Vec<_> = self.servers.sending.values().map(|s| s.way.clone()).collect();
        self.servers.sending.values_mut().for_each(Sending::stop);
        self.servers.sending.clear();
        async move {
            // The upload itself is the only other one who holds it.
            while ways.iter().any(|way| Arc::strong_count(way) > 1) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }

    pub fn update_uploads(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Pick(id) => {
                let ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_UPLOAD());
                return Task::perform(ask.pick_files(), move |picked| {
                    let picked = picked.unwrap_or_default();
                    say(Message::Picked(id, picked.iter().map(|f| f.path().to_path_buf()).collect()))
                });
            }
            Message::Picked(id, files) => return self.plan_upload(id, files),
            Message::Over(on) => self.files_over = on,
            Message::Dropped(file) => {
                self.files_over = false;
                self.dropped.push(file);
                if self.dropped.len() == 1 {
                    // Made inside of the task, where there is a clock.
                    let wait = async { tokio::time::sleep(Duration::from_millis(150)).await };
                    return Task::perform(wait, |()| say(Message::AllDropped));
                }
            }
            Message::AllDropped => {
                let files = std::mem::take(&mut self.dropped);
                if let Some((id, _)) = self.drop_place() {
                    return self.plan_upload(id, files);
                }
            }
            Message::Planned(id, Ok(plan)) => {
                if !plan.steps.iter().any(Step::is_there) {
                    return self.send_files(id, plan, false);
                }
                if self.dialog.is_none() {
                    self.open_dialog(Dialog::Replace { id, plan });
                }
            }
            Message::Planned(id, Err(problem)) | Message::Changed(id, Err(problem)) => {
                self.notice = Some(words::server_problem(&problem));
                return self.look_at_server(id);
            }
            Message::Changed(id, Ok(())) => return self.look_at_server(id),
            Message::Sent(id, answer) => return self.sent_one(id, answer),
            Message::Stop(id) => {
                if let Some(sending) = self.servers.sending.get_mut(&id) {
                    sending.stop();
                }
            }
            Message::AskFar(id) => {
                if let Some((_, folder)) = self.open_place(id) {
                    self.open_dialog(Dialog::Far(Box::new(Far::new(id, Some(folder), String::new()))));
                    return focus(FIRST);
                }
            }
            Message::AskFolder(id) => {
                self.open_dialog(Dialog::Name { id, from: None, name: String::new() });
                return focus(FIRST);
            }
            Message::AskRename(id) => {
                let one = self.chosen_paths(id).pop();
                if let Some(from) = one {
                    let name = from.rsplit('/').next().unwrap_or_default().to_string();
                    self.open_dialog(Dialog::Name { id, from: Some(from), name });
                    return focus(FIRST);
                }
            }
            Message::AskDelete(id) => {
                let paths = self.chosen_paths(id);
                if !paths.is_empty() {
                    self.open_dialog(Dialog::DeleteFiles { id, paths });
                }
            }
        }
        Task::none()
    }

    /// The whole paths of what is chosen on the page of a server.
    pub fn chosen_paths(&self, id: u32) -> Vec<String> {
        let Some(live) = self.servers.live.get(&id) else { return Vec::new() };
        self.chosen_entries(id).iter().map(|e| join(&live.folder, &e.name)).collect()
    }

    fn open_link(&self, id: u32) -> Option<Link> {
        match &self.servers.live.get(&id)?.status {
            Status::Open(link) => Some(link.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z23_a_folder_of_this_computer_is_walked() {
        let dir = std::env::temp_dir().join(format!("zdm-walk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("site/deep")).unwrap();
        std::fs::write(dir.join("site/index.html"), "12345").unwrap();
        std::fs::write(dir.join("site/deep/a"), "1").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/", dir.join("site/root")).unwrap();
        let plan = walk(vec![dir.join("site"), dir.join("gone")], "/www");
        let paths: Vec<_> = plan.steps.iter().map(|s| (s.path(), s.size())).collect();
        let is =
            [("/www/site", 0), ("/www/site/deep", 0), ("/www/site/deep/a", 1), ("/www/site/index.html", 5)];
        assert_eq!(paths, is);
        assert_eq!((plan.left_out, plan.more), (if cfg!(unix) { 2 } else { 1 }, false));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
