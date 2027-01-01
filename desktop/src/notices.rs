//! What ZDM says beside the clock while somebody looks at another window. Each system shows it in its own way and takes
//! it away by itself.
use crate::app::Message;

/// Linux knows ZDM by this name, and so does the list of programs that may tell something on Windows.
#[cfg(any(windows, target_os = "linux"))]
const NAME: &str = "io.github.ameralreyahi.zdm";

#[derive(Debug, Clone)]
pub struct Notice {
    pub title: String,
    /// One line, or two.
    pub body: String,
    /// What a click on it does.
    pub press: Message,
}

/// Before the first one. Windows wants to know who speaks, and what the picture is.
#[cfg(windows)]
pub fn introduce() -> Option<()> {
    use std::os::windows::process::CommandExt as _;
    const NO_WINDOW: u32 = 0x0800_0000;
    let picture = crate::prefs::folder()?.join("zdm.png");
    if !picture.is_file() {
        std::fs::create_dir_all(picture.parent()?).ok()?;
        std::fs::write(&picture, include_bytes!("../../assets/icons/zdm.png")).ok()?;
    }
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let reg = std::path::Path::new(&windows).join(r"System32\reg.exe");
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{NAME}");
    let name = std::ffi::OsString::from(crate::words::FULL_NAME());
    for (what, is) in [("DisplayName", name), ("IconUri", picture.into_os_string())] {
        let mut command = std::process::Command::new(&reg);
        command.args(["add", &key, "/v", what, "/t", "REG_SZ", "/f", "/d"]).arg(is);
        let _ = command.creation_flags(NO_WINDOW).status();
    }
    Some(())
}

#[cfg(not(windows))]
pub fn introduce() -> Option<()> {
    Some(())
}

/// Whether it could be shown changes nothing: what it says also stands in the list.
pub async fn show(notice: Notice) {
    let _ = system::show(notice).await;
}

/// What these letters are in XML.
#[cfg(any(windows, target_os = "linux", test))]
fn plain(words: &str) -> String {
    words
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&apos;".into(),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;
    use std::time::Duration;

    use iced::futures::StreamExt as _;
    use zbus::{Connection, MatchRule, MessageStream, Variant, message};

    use super::{NAME, Notice, plain};
    use crate::{tray, words};

    const DESK: &str = "org.freedesktop.Notifications";
    const PLACE: &str = "/org/freedesktop/Notifications";
    /// Some desktops keep it in a list, where it can still be clicked later.
    const LISTEN: Duration = Duration::from_secs(30 * 60);

    pub async fn show(notice: Notice) -> zbus::Result<()> {
        let bus = Connection::session().await?;
        let answers = MatchRule::builder().msg_type(message::Type::Signal).interface(DESK).path(PLACE);
        // Before it is shown, so that no click is missed.
        let mut answers = MessageStream::for_match_rule(answers.build()?, &bus, None).await?;
        let knows = bus.call_method(Some(DESK), PLACE, Some(DESK), "GetCapabilities", &()).await?;
        let knows: Vec<String> = knows.body().deserialize()?;
        let body = if knows.iter().any(|k| k == "body-markup") { plain(&notice.body) } else { notice.body };
        // "default" is a click anywhere on it.
        let buttons = ["default", words::SHOW(), "show", words::SHOW()];
        let about = HashMap::from([
            ("desktop-entry", Variant::from(NAME)),
            ("suppress-sound", Variant::from(true)),
            ("category", Variant::from("transfer")),
        ]);
        let what = (words::FULL_NAME(), 0_u32, NAME, notice.title, body, &buttons[..], about, -1_i32);
        let shown = bus.call_method(Some(DESK), PLACE, Some(DESK), "Notify", &what).await?;
        let shown: u32 = shown.body().deserialize()?;
        let wait = async {
            while let Some(Ok(said)) = answers.next().await {
                let (body, member) = (said.body(), said.header().member().map(ToString::to_string));
                match member.as_deref() {
                    Some("ActionInvoked")
                        if body.deserialize().is_ok_and(|(id, _): (u32, String)| id == shown) =>
                    {
                        return tray::press(notice.press);
                    }
                    Some("NotificationClosed")
                        if body.deserialize().is_ok_and(|(id, _): (u32, u32)| id == shown) =>
                    {
                        return;
                    }
                    _ => {}
                }
            }
        };
        let _ = tokio::time::timeout(LISTEN, wait).await;
        Ok(())
    }
}

#[cfg(windows)]
mod system {
    use std::collections::VecDeque;
    use std::sync::{Mutex, PoisonError};

    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows::core::HSTRING;

    use super::{NAME, Notice, plain};
    use crate::{tray, words};

    /// A click is only heard while ZDM still holds the notice.
    static SHOWN: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());
    const KEPT: usize = 20;

    pub async fn show(notice: Notice) -> windows::core::Result<()> {
        let lines: String = notice.body.lines().map(|line| format!("<text>{}</text>", plain(line))).collect();
        let what = format!(
            "<toast launch=\"show\"><visual><binding template=\"ToastGeneric\"><text>{}</text>{lines}</binding></visual>\
             <actions><action content=\"{}\" arguments=\"show\"/></actions><audio silent=\"true\"/></toast>",
            plain(&notice.title),
            plain(words::SHOW()),
        );
        let page = XmlDocument::new()?;
        page.LoadXml(&HSTRING::from(what))?;
        let toast = ToastNotification::CreateToastNotification(&page)?;
        let press = notice.press;
        toast.Activated(&TypedEventHandler::new(move |_, _| {
            tray::press(press.clone());
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(NAME))?.Show(&toast)?;
        let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
        shown.push_back(toast);
        if shown.len() > KEPT {
            shown.pop_front();
        }
        Ok(())
    }
}

/// A Mac only lets signed programs speak for themselves, so here it can't be clicked.
#[cfg(target_os = "macos")]
mod system {
    use super::Notice;

    pub async fn show(notice: Notice) -> std::io::Result<()> {
        // The words are passed beside the script, and never become part of it.
        const SCRIPT: &str =
            "on run what\ndisplay notification (item 2 of what) with title (item 1 of what)\nend run";
        let mut command = std::process::Command::new("/usr/bin/osascript");
        command.args(["-e", SCRIPT, "--", &notice.title, &notice.body]);
        let status = tokio::task::spawn_blocking(move || command.status()).await;
        status.map_err(std::io::Error::other)?.map(|_| ())
    }
}

#[test]
fn z71_a_name_never_becomes_part_of_the_notice() {
    assert_eq!(plain("a <b> & \"c\"'\u{7}.zip"), "a &lt;b&gt; &amp; &quot;c&quot;&apos;.zip");
    assert_eq!(plain("one\ntwo"), "one\ntwo");
}
