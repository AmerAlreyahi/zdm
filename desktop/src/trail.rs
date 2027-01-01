//! Where the person has been: the side buttons of the mouse walk back and forward through it, as in a browser.
use iced::Task;

use crate::app::{App, Message, Page};
use crate::servers::{Part, Saved, Status};
use crate::{console, look};

/// The oldest steps are forgotten after this many.
const MOST: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Back,
    Forward,
}

/// A page, and what was open on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    page: Page,
    on: On,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum On {
    Nothing,
    Settings(look::Part),
    /// The folder is empty until the server has told which one it is.
    Server(Part, String),
}

impl Place {
    /// A server that has just opened or closed isn't a step by itself.
    fn is(&self, other: &Self) -> bool {
        match (&self.on, &other.on) {
            (On::Server(_, a), On::Server(_, b)) if a.is_empty() || b.is_empty() => self.page == other.page,
            _ => self == other,
        }
    }
}

#[derive(Debug, Default)]
pub struct Trail {
    back: Vec<Place>,
    forward: Vec<Place>,
    /// Where the last step leads to. A folder on a server takes a moment to open.
    to: Option<Place>,
}

impl App {
    pub fn place(&self) -> Place {
        let on = match self.page {
            Page::Settings => On::Settings(self.settings_part),
            Page::Server(id) => {
                let live = self.servers.live.get(&id);
                live.map_or(On::Server(Part::default(), String::new()), |l| {
                    On::Server(l.part, l.folder.clone())
                })
            }
            _ => On::Nothing,
        };
        Place { page: self.page, on }
    }

    /// Whatever has led to another place, it was one step.
    pub fn note_step(&mut self, from: Place) {
        let now = self.place();
        if now.is(&from) {
            // The folder didn't open, or it is the first one of the server.
            if !self.is_looking() {
                self.trail.to = None;
            }
            return;
        }
        // The folder that a step leads to has opened.
        if self.trail.to.take().is_some_and(|to| to == now) {
            return;
        }
        self.trail.forward.clear();
        self.trail.back.push(from);
        if self.trail.back.len() > MOST {
            self.trail.back.remove(0);
        }
    }

    fn is_looking(&self) -> bool {
        matches!(self.page, Page::Server(id) if self.servers.live.get(&id).is_some_and(|l| l.looking))
    }

    /// Downloads, queues and servers may be gone by now.
    fn is_there(&self, page: Page) -> bool {
        match page {
            Page::List(_) | Page::Settings => true,
            Page::One(id) => self.get(id).is_some(),
            Page::Queue(id) => self.queue(id).is_some(),
            Page::Servers => self.prefs.servers,
            Page::Server(id) => self.prefs.servers && self.servers.get(id).is_some(),
        }
    }

    pub fn step(&mut self, way: Way) -> Task<Message> {
        // A question comes first, and what was typed for it stays.
        if self.dialog.is_some() {
            return Task::none();
        }
        let late = self.trail.to.take();
        let waits = late.is_some();
        let here = late.unwrap_or_else(|| self.place());
        let place = loop {
            let next = match way {
                Way::Back => self.trail.back.pop(),
                Way::Forward => self.trail.forward.pop(),
            };
            match next {
                Some(place) if place.is(&here) || !self.is_there(place.page) => {}
                Some(place) => break place,
                // Nowhere to go: a folder that is on its way still opens.
                None => {
                    self.trail.to = waits.then_some(here);
                    return Task::none();
                }
            }
        };
        match way {
            Way::Back => self.trail.forward.push(here.clone()),
            Way::Forward => self.trail.back.push(here.clone()),
        }
        // The words of a search stay while one of its downloads is looked at.
        if place.page != here.page && ![place.page, here.page].iter().any(|p| matches!(p, Page::One(_))) {
            self.find.clear();
            self.search.clear();
        }
        self.page = place.page;
        self.keep_shown();
        match (place.page, place.on.clone()) {
            (_, On::Settings(part)) => self.settings_part = part,
            (Page::Server(id), On::Server(part, folder)) => {
                return self.step_on_server(id, part, folder, waits, place);
            }
            _ => {}
        }
        Task::none()
    }

    fn step_on_server(
        &mut self,
        id: u32,
        part: Part,
        folder: String,
        waits: bool,
        to: Place,
    ) -> Task<Message> {
        let live = self.servers.live.get(&id).filter(|l| matches!(l.status, Status::Open(_)));
        let Some((now, open)) = live.map(|l| (l.part, l.folder == folder && !waits)) else {
            return Task::none();
        };
        // It may be another kind of server by now.
        let shell = self.servers.get(id).is_some_and(Saved::has_shell);
        let part = if shell || matches!(part, Part::Files | Part::Sync) { part } else { Part::Files };
        let mut tasks = Vec::new();
        if now != part {
            tasks.push(self.update_console(console::Message::Show(id, part)));
        }
        if !open && !folder.is_empty() {
            self.trail.to = Some(to);
            tasks.push(self.look_in(id, Some(folder)));
        }
        Task::batch(tasks)
    }
}
