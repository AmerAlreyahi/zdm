//! Brings in the sites of FileZilla. Its file is only read.
use std::path::{Path, PathBuf};

use iced::widget::{Column, column, container, row};
use iced::{Alignment, Element, Length, Task};
use zdm_protocol::door::Hidden;
use zdm_servers::Protocol;
use zdm_servers::filezilla::{self, Site};
use zdm_ui_kit::{Button, Head, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::dialogs::{Dialog, Message, Say};
use crate::server_dialogs::place_of;
use crate::servers::{Saved, Way};
use crate::words;

/// Larger than this is no list of sites.
const LARGEST: u64 = 8 << 20;

/// What was found in the file.
#[derive(Debug, Clone, Default)]
pub struct Import {
    file: PathBuf,
    /// Those that can be added, with their passwords.
    ready: Vec<(Saved, Option<Hidden>)>,
    /// Of these, how many have a password only FileZilla can open.
    locked: usize,
    /// Of these, how many go without their password for another reason.
    asks: usize,
    known: usize,
    /// What ZDM doesn't speak, or not without encryption, or what has no address.
    skipped: usize,
    trouble: Option<String>,
}

/// Where FileZilla keeps them.
fn usual() -> Option<PathBuf> {
    // Tests leave the person's own files alone.
    if cfg!(test) {
        return None;
    }
    let home = dirs::home_dir()?;
    let places = [
        dirs::config_dir().map(|d| d.join("FileZilla")),
        Some(home.join(".config/filezilla")),
        Some(home.join(".filezilla")),
        Some(home.join(".var/app/org.filezillaproject.Filezilla/config/filezilla")),
    ];
    places.into_iter().flatten().map(|d| d.join("sitemanager.xml")).find(|f| f.is_file())
}

fn open(file: &Path) -> Result<Vec<Site>, String> {
    let read = || {
        if std::fs::metadata(file)?.len() > LARGEST {
            return Err(std::io::Error::other(words::NOT_FILEZILLA()));
        }
        std::fs::read_to_string(file)
    };
    let xml = read().map_err(|e| e.to_string())?;
    filezilla::read(&xml).map_err(|_| words::NOT_FILEZILLA().into())
}

/// An ordinary file on this computer: `C:\keys\id`, `/home/me/id` or `~/.ssh/id`. Whatever else Windows knows may lead to
/// another computer or a device.
fn is_near(file: &str) -> bool {
    let plain = |rest: &str| !rest.is_empty() && !rest.starts_with(['/', '\\']) && !rest.contains(['?', ':']);
    let drive = file
        .split_once(':')
        .filter(|(drive, _)| drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic());
    match drive {
        Some((_, rest)) => rest.strip_prefix(['/', '\\']).is_some_and(plain),
        None => file.strip_prefix("~/").or_else(|| file.strip_prefix('/')).is_some_and(plain),
    }
}

fn saved(site: &Site) -> Option<Saved> {
    let kind = site.kind()?;
    // An address with http:// would send the password in the open.
    let place = place_of(kind, &site.host, site.port, &site.start).filter(|p| p.kind == kind)?;
    let way = match &site.key_file {
        // Windows signs in to another computer by itself when a file there is opened. The list may come from anybody.
        Some(file) if kind == Protocol::Sftp && !is_near(file) => return None,
        Some(file) if kind == Protocol::Sftp => Way::Key { file: file.clone() },
        _ => Way::Password,
    };
    let name = if site.name.is_empty() { &place.host } else { &site.name };
    Some(Saved {
        id: 0,
        name: name.clone(),
        kind: place.kind,
        host: place.host.clone(),
        port: place.port,
        user: Some(site.user.trim()).filter(|u| !u.is_empty())?.into(),
        start: place.start,
        way,
        remember: true,
        key: None,
        pair: None,
        only_files: false,
    })
}

impl Import {
    pub fn read(file: PathBuf, known: &[Saved]) -> Self {
        let mut found = Self { file, ..Self::default() };
        let sites = match open(&found.file) {
            Ok(sites) => sites,
            Err(why) => return Self { trouble: Some(why), ..found },
        };
        for site in sites {
            let Some(server) = saved(&site) else {
                found.skipped += 1;
                continue;
            };
            let is_same = |other: &Saved| {
                (other.kind, &other.host, other.port, &other.user, &other.start)
                    == (server.kind, &server.host, server.port, &server.user, &server.start)
            };
            if known.iter().chain(found.ready.iter().map(|r| &r.0)).any(is_same) {
                found.known += 1;
                continue;
            }
            found.locked += usize::from(site.locked);
            let asks = server.way == Way::Password && site.password.is_none() && !site.locked;
            found.asks += usize::from(asks);
            found.ready.push((server, site.password));
        }
        found
    }
}

impl App {
    /// Shows what is in the usual file, or asks for one.
    pub fn import_sites(&mut self) -> Task<AppMessage> {
        let import = usual().map(|file| Import::read(file, &self.servers.all));
        let missing = import.is_none();
        self.open_dialog(Dialog::Import(Box::new(import.unwrap_or_default())));
        // Nobody has to press a button to choose the only thing there is to choose.
        // Tests have no window of the system.
        if missing && !cfg!(test) { self.choose_sites(self.dialog_number) } else { Task::none() }
    }

    pub fn choose_sites(&self, number: u64) -> Task<AppMessage> {
        let ask = rfd::AsyncFileDialog::new()
            .set_title(words::CHOOSE_SITES())
            .add_filter(words::FILEZILLA_FILES(), &["xml"]);
        Task::perform(ask.pick_file(), move |picked| {
            AppMessage::Dialog(number, Message::Sites(picked.map(|f| f.path().to_path_buf())))
        })
    }
}

pub fn view<'a>(app: &'a App, to: Say, import: &'a Import) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let t = ui.t;
    let all = import.ready.len();
    let chosen = import.file.file_name().is_some();
    let name = import.file.file_name().map_or(words::NO_FILE().into(), |n| n.to_string_lossy().into_owned());
    let whole = import.file.parent().map(|f| f.display().to_string()).unwrap_or_default();
    let file = row![
        ui.tile(Icon::File, false, true),
        column![ui.cut(name, Kind::Name, t.fg), ui.cut(whole, Kind::Micro, t.fg_3)].width(Length::Fill),
        ui.button(
            Button::Plain,
            None,
            if chosen { words::ANOTHER_FILE() } else { words::CHOOSE_FILE() },
            Some(to.say(Message::Browse))
        ),
    ];
    let mut body = vec![ui.found(file.spacing(gap::L).align_y(Alignment::Center))];
    if let Some(why) = &import.trouble {
        body.push(ui.notice(why.clone(), Tone::Warn));
    }
    let line = |title: String, sub: &'static str, icon, says: &'static str, tone| {
        let words = column![ui.text(title, Kind::Body, t.fg), ui.text(sub, Kind::Micro, t.fg_3)];
        let line = ui.between(words, ui.status(icon, says, tone));
        container(line).padding([gap::M, 0.0]).into()
    };
    let mut lines = Vec::new();
    if all > 0 {
        let title = words::sites_ready(all);
        lines.push(line(title, words::SITES_READY_SUB(), Icon::Check, words::READY(), Tone::Good));
    }
    if import.locked > 0 {
        let title = words::sites_ask(import.locked);
        lines.push(line(title, words::SITES_LOCKED_SUB(), Icon::Warn, words::LATER(), Tone::Warn));
    }
    if import.asks > 0 {
        let title = words::sites_ask(import.asks);
        lines.push(line(title, words::SITES_ASK_SUB(), Icon::Warn, words::LATER(), Tone::Warn));
    }
    if import.known > 0 {
        let title = words::sites_known(import.known);
        lines.push(line(title, words::SITES_KNOWN_SUB(), Icon::Minus, words::SKIPPED(), Tone::Quiet));
    }
    if import.skipped > 0 {
        let title = words::sites_skipped(import.skipped);
        lines.push(line(title, words::SITES_SKIPPED_SUB(), Icon::Minus, words::SKIPPED(), Tone::Quiet));
    }
    if chosen && lines.is_empty() && import.trouble.is_none() {
        lines.push(ui.text(words::NO_SITES(), Kind::Body, t.fg_2));
    }
    if !lines.is_empty() {
        body.push(Column::new().push(ui.lines(lines)).into());
    }
    body.push(ui.answers(vec![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::add_servers(all), (all > 0).then(|| to.say(Message::Send))),
    ]));
    let sub = Some(words::IMPORT_SUB().into());
    let head = Head { icon: None, title: words::IMPORT_TITLE().into(), sub, close: words::CLOSE() };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

impl Import {
    pub fn take(&mut self) -> Vec<(Saved, Option<Hidden>)> {
        std::mem::take(&mut self.ready)
    }
}

/// The file of the tests and of the picture.
#[cfg(test)]
pub const SITES: &str = r#"<FileZilla3><Servers>
<Server><Host>files.example.org</Host><Port>2222</Port><Protocol>1</Protocol><User>me</User><Pass encoding="base64">b25l</Pass>
  <Logontype>1</Logontype><Name>Studio</Name><RemoteDir>1 0 3 var 3 www</RemoteDir></Server>
<Server><Host>files.example.org</Host><Port>2222</Port><Protocol>1</Protocol><User>me</User><Pass encoding="base64">b25l</Pass>
  <Logontype>1</Logontype><Name>Studio again</Name><RemoteDir>1 0 3 var 3 www</RemoteDir></Server>
<Server><Host>web.example.org</Host><Port>21</Port><Protocol>0</Protocol><User>web12</User><Pass encoding="crypt">eA==</Pass>
  <Logontype>1</Logontype><Name>Web</Name></Server>
<Server><Host>cloud.example.org</Host><Port>443</Port><Protocol>9</Protocol><User>me</User><Logontype>2</Logontype><Name>Cloud</Name>
  <RemoteDir>1 0 3 dav</RemoteDir></Server>
<Server><Host>key.example.org</Host><Port>22</Port><Protocol>1</Protocol><User>root</User><Keyfile>/home/me/.ssh/id</Keyfile>
  <Logontype>5</Logontype><Name></Name></Server>
<Server><Host>open.example.org</Host><Port>21</Port><Protocol>6</Protocol><User>x</User><Name>Open</Name></Server>
<Server><Host>http://bare.example.org</Host><Port>80</Port><Protocol>9</Protocol><User>x</User><Name>Bare</Name></Server>
<Server><Host>far.example.org</Host><Port>22</Port><Protocol>1</Protocol><User>x</User><Keyfile>\/far.example.org/share/id</Keyfile>
  <Logontype>5</Logontype><Name>Far</Name></Server>
<Server><Host>nas.example</Host><Port>22</Port><Protocol>1</Protocol><User>me</User><Pass encoding="base64">d3Jvbmc=</Pass>
  <Logontype>1</Logontype><Name>Mine with another folder</Name><RemoteDir>1 0 3 etc</RemoteDir></Server>
<Server><Host>evil.example.org/../ x</Host><Port>22</Port><Protocol>1</Protocol><User>x</User><Name>Bad</Name></Server>
</Servers></FileZilla3>"#;

#[cfg(test)]
pub fn sample() -> Import {
    let dir = std::env::temp_dir().join(format!("zdm-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sitemanager.xml");
    std::fs::write(&file, SITES).unwrap();
    let import = Import::read(file, &[]);
    std::fs::remove_dir_all(dir).unwrap();
    Import { file: "/home/user/.config/filezilla/sitemanager.xml".into(), ..import }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z26_only_keys_on_this_computer() {
        for good in ["/home/me/.ssh/id", "~/.ssh/id", r"C:\Users\me\id.ppk", "d:/keys/id"] {
            assert!(is_near(good), "{good}");
        }
        for bad in [
            r"\\host\share\id",
            "//host/share/id",
            r"/\host\share\id",
            r"~/\\host\share\id",
            "~//host/share/id",
            r"\??\UNC\host\share\id",
            "/??/UNC/host/share/id",
            r"\\?\UNC\host\share\id",
            r"\\.\pipe\x",
            r"C:\\host\share",
            "C:id",
            "id",
            "~",
            "",
            r"\id",
            "é:/x",
        ] {
            assert!(!is_near(bad), "{bad}");
        }
    }
}
