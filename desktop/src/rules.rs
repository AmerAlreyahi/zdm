//! What always counts for the downloads of one site.
use std::path::Path;

use iced::widget::{column, row};
use iced::{Alignment, Element, Length, Task};
use zdm_protocol::{New, Queue, Rule, Settings};
use zdm_ui_kit::{Button, Field, Head, Icon, Kind, Tone, dim, gap};

use crate::app::{App, Message as AppMessage};
use crate::dialogs::{FIRST, Message, Say};
use crate::kinds::host;
use crate::many::Pick;
use crate::words;

const MOST_CONNECTIONS: u8 = 16;

/// `images.nasa.gov` for that, for a whole link, or for `*.nasa.gov`, which is the same as `nasa.gov`.
fn site_of(words: &str) -> Option<String> {
    let words = words.trim().trim_start_matches("*.");
    let link = if words.contains("://") { words.to_string() } else { format!("https://{words}") };
    let site = host(&link);
    (!site.is_empty() && !words.contains(char::is_whitespace)).then_some(site)
}

/// The rule for a link: that of its site, or of the site it is a part of. The closest one counts.
pub fn rule_for<'a>(rules: &'a [Rule], url: &str) -> Option<&'a Rule> {
    let host = host(url);
    let fits =
        |r: &&Rule| host == r.site || host.strip_suffix(&r.site).is_some_and(|rest| rest.ends_with('.'));
    rules.iter().filter(fits).max_by_key(|r| r.site.len())
}

/// Where the rule sends files. A name alone is a folder inside of the usual one.
pub fn folder_of(rule: &Rule, settings: &Settings) -> Option<String> {
    let folder = Path::new(rule.folder.as_ref()?);
    Some(Path::new(&settings.folder).join(folder).display().to_string())
}

/// Changes a download as the rule of its site says.
pub fn follow(settings: &Settings, new: &mut New) {
    let Some(rule) = rule_for(&settings.rules, &new.url) else { return };
    if let Some(folder) = folder_of(rule, settings) {
        new.folder = folder;
    }
    if let Some(connections) = rule.connections {
        new.connections = connections;
    }
    // The queue may have been deleted since.
    if let Some(queue) = rule.queue.filter(|id| settings.queues.iter().any(|q| q.id == *id)) {
        new.queue = Some(queue);
    }
}

pub struct Draft {
    /// Its place in the list. None for a new one.
    place: Option<usize>,
    site: String,
    folder: String,
    connections: Option<u8>,
    queue: Option<u32>,
}

#[derive(Debug, Clone)]
pub enum Change {
    Site(String),
    Folder(String),
    Browse,
    Browsed(Option<String>),
    Connections(Option<u8>),
    Queue(Option<u32>),
    Delete,
}

impl Draft {
    pub fn of(rules: &[Rule], place: Option<usize>) -> Self {
        let rule = place.and_then(|i| rules.get(i));
        Self {
            place: place.filter(|_| rule.is_some()),
            site: rule.map(|r| r.site.clone()).unwrap_or_default(),
            folder: rule.and_then(|r| r.folder.clone()).unwrap_or_default(),
            connections: rule.and_then(|r| r.connections),
            queue: rule.and_then(|r| r.queue),
        }
    }

    /// The rule, once it says something about a site.
    pub fn ready(&self) -> Option<Rule> {
        let folder = Some(self.folder.trim().to_string()).filter(|f| !f.is_empty());
        let says = folder.is_some() || self.connections.is_some() || self.queue.is_some();
        let site = site_of(&self.site).filter(|_| says)?;
        Some(Rule { site, folder, connections: self.connections, queue: self.queue })
    }
}

impl App {
    pub fn change_rule(&mut self, number: u64, change: Change) -> Task<AppMessage> {
        let Some(crate::dialogs::Dialog::Rule(draft)) = &mut self.dialog else { return Task::none() };
        match change {
            Change::Site(site) => draft.site = site,
            Change::Folder(folder) => draft.folder = folder,
            Change::Browsed(Some(folder)) => draft.folder = folder,
            Change::Browsed(None) => {}
            Change::Connections(count) => draft.connections = count,
            Change::Queue(queue) => draft.queue = queue,
            Change::Browse => {
                let start = if draft.folder.is_empty() { &self.settings.folder } else { &draft.folder };
                let ask = rfd::AsyncFileDialog::new().set_title(words::CHOOSE_FOLDER()).set_directory(start);
                return Task::perform(ask.pick_folder(), move |picked| {
                    let picked = picked.map(|f| f.path().display().to_string());
                    AppMessage::Dialog(number, Message::Rule(Change::Browsed(picked)))
                });
            }
            Change::Delete => {
                if let Some(place) = draft.place.filter(|i| *i < self.settings.rules.len()) {
                    self.settings.rules.remove(place);
                }
                self.keep_rules();
            }
        }
        Task::none()
    }

    pub fn save_rule(&mut self) {
        let Some(crate::dialogs::Dialog::Rule(draft)) = &self.dialog else { return };
        let Some(rule) = draft.ready() else { return };
        let rules = &mut self.settings.rules;
        if let Some(old) = draft.place.and_then(|i| rules.get_mut(i)) {
            *old = rule.clone();
        } else {
            rules.push(rule.clone());
        }
        // One rule for each site: this one replaces an older one.
        let last = draft.place.unwrap_or(rules.len() - 1);
        let mut at = 0;
        rules.retain(|r| {
            at += 1;
            at - 1 == last || r.site != rule.site
        });
        self.keep_rules();
    }

    fn keep_rules(&mut self) {
        self.engine.set_settings(self.settings.clone());
        self.close_dialog();
    }
}

fn says(rule: &Rule, queues: &[Queue]) -> String {
    let queue = rule.queue.and_then(|id| queues.iter().find(|q| q.id == id));
    let parts = [
        rule.folder.as_ref().map(|f| words::always_to(f)),
        rule.connections.map(words::always_connections),
        queue.map(|q| words::always_in(&q.name)),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    let all = if parts.is_empty() { words::RULE_EMPTY().into() } else { parts.join(words::COMMA()) };
    // Whichever comes first begins the sentence. A letter can be longer than one byte.
    let mut letters = all.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

/// The rules in the settings.
pub fn list(app: &App) -> Element<'_, AppMessage> {
    let ui = app.ui;
    let mut all = iced::widget::Column::new().spacing(gap::M);
    for (i, rule) in app.settings.rules.iter().enumerate() {
        let below = says(rule, &app.settings.queues);
        let names =
            column![ui.cut(rule.site.as_str(), Kind::Body, ui.t.fg), ui.cut(below, Kind::Micro, ui.t.fg_3)];
        let edit = Some(AppMessage::AskRule(Some(i)));
        let edit = ui.icon_button(Button::Quiet, Icon::Edit, words::EDIT_RULE(), dim::CONTROL, edit);
        let line = row![ui.icon(Icon::Globe, dim::ICON, Tone::Plain), names.width(Length::Fill), edit];
        all = all.push(line.spacing(gap::L).align_y(Alignment::Center)).push(ui.rule());
    }
    if app.settings.rules.is_empty() {
        all = all.push(ui.note(words::NO_RULES(), Kind::Small, ui.t.fg_3));
    }
    let add = ui.button(Button::Plain, Some(Icon::Plus), words::ADD_RULE(), Some(AppMessage::AskRule(None)));
    all.push(add).into()
}

pub fn view<'a>(app: &'a App, to: Say, draft: &'a Draft) -> Element<'a, AppMessage> {
    let ui = app.ui;
    let say = move |change| to.say(Message::Rule(change));
    let mut site = Field::new(&draft.site, "images.nasa.gov", move |s| say(Change::Site(s)));
    site.id = Some(FIRST);
    site.icon = Some(Icon::Globe);
    site.on_submit = Some(to.say(Message::Send));
    let bad = !draft.site.trim().is_empty() && site_of(&draft.site).is_none();
    let site_says = if bad { words::SITE_BAD() } else { words::SITE_SUB() };
    let mut folder = Field::new(&draft.folder, words::AS_USUAL(), move |s| say(Change::Folder(s)));
    folder.icon = Some(Icon::Folder);
    let browse = Some(say(Change::Browse));
    let browse = ui.icon_button(Button::Plain, Icon::Folder, words::CHOOSE_FOLDER(), dim::CONTROL, browse);
    let usual = || words::AS_USUAL().to_string();
    let counts = (1..=MOST_CONNECTIONS).map(|n| Pick(Some(n), n.to_string()));
    let counts: Vec<_> = std::iter::once(Pick(None, usual())).chain(counts).collect();
    let count = counts.iter().find(|p| p.0 == draft.connections).cloned();
    let queues = app.settings.queues.iter().map(|q| Pick(Some(q.id), q.name.clone()));
    let queues: Vec<_> = std::iter::once(Pick(None, words::NO_QUEUE().to_string())).chain(queues).collect();
    let queue = queues.iter().find(|p| p.0 == draft.queue).cloned();
    let mut left = iced::widget::Row::new();
    if draft.place.is_some() {
        left = left.push(ui.button(Button::Danger, None, words::DELETE_RULE(), Some(say(Change::Delete))));
    }
    let yes = row![
        ui.button(Button::Plain, None, words::CANCEL(), Some(AppMessage::CloseDialog)),
        ui.button(Button::Main, None, words::SAVE(), draft.ready().map(|_| to.say(Message::Send))),
    ];
    let body = vec![
        ui.labelled(words::SITE(), ui.field(site), Some(site_says.into())),
        ui.labelled(
            words::SAVE_TO(),
            row![ui.field(folder), browse].spacing(gap::S),
            Some(words::RULE_FOLDER().into()),
        ),
        row![
            ui.labelled(
                words::CONNECTIONS(),
                ui.select(counts, count, move |p| say(Change::Connections(p.0))),
                None
            ),
            ui.labelled(words::QUEUE(), ui.select(queues, queue, move |p| say(Change::Queue(p.0))), None),
        ]
        .spacing(gap::L)
        .into(),
        ui.between(left, yes.spacing(gap::M)),
    ];
    let title = if draft.place.is_some() { words::EDIT_RULE() } else { words::NEW_RULE() };
    let head =
        Head { icon: None, title: title.into(), sub: Some(words::RULE_SUB().into()), close: words::CLOSE() };
    ui.dialog(head, dim::DIALOG, AppMessage::CloseDialog, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(site: &str, connections: u8) -> Rule {
        Rule { site: site.into(), folder: None, connections: Some(connections), queue: None }
    }

    #[test]
    fn the_closest_site_counts() {
        let rules = [rule("nasa.gov", 1), rule("images.nasa.gov", 2), rule("example", 3)];
        let which = |url: &str| rule_for(&rules, url).and_then(|r| r.connections);
        assert_eq!(which("https://images.nasa.gov/a.mp4"), Some(2));
        assert_eq!(which("https://www.NASA.gov:8443/a"), Some(1));
        assert_eq!(which("https://notnasa.gov/a"), None, "only whole parts of a name");
        assert_eq!(which("https://nasa.gov.evil.org/a"), None);
        assert_eq!(which("https://nasa.gov@evil.org/a"), None);
    }

    #[test]
    fn a_site_is_read_from_what_people_paste() {
        for (words, is) in [
            ("images.nasa.gov", Some("images.nasa.gov")),
            (" https://Images.NASA.gov/a/b?c ", Some("images.nasa.gov")),
            ("*.nasa.gov", Some("nasa.gov")),
            ("localhost:8080", Some("localhost")),
            ("", None),
            ("two words", None),
        ] {
            assert_eq!(site_of(words).as_deref(), is, "{words}");
        }
    }

    #[test]
    fn a_queue_that_is_gone_is_not_followed() {
        let rules = [Rule { queue: Some(9), folder: Some("there".into()), ..rule("a.example", 2) }];
        let settings = Settings { folder: "/usual".into(), rules: rules.into(), ..Settings::default() };
        let mut new = New {
            url: "https://a.example/f".into(),
            name: "f".into(),
            folder: "/here".into(),
            connections: 8,
            start_at: None,
            queue: None,
            sha256: None,
            visit: Default::default(),
        };
        follow(&settings, &mut new);
        assert!(Path::new(&new.folder) == Path::new("/usual/there"), "{}", new.folder);
        assert_eq!((new.connections, new.queue), (2, None));
    }
}
