//! The terminal on a server.
use std::time::Instant;

use iced::advanced::widget::operation::focusable::unfocus;
use iced::futures::SinkExt as _;
use iced::widget::{Column, container, row};
use iced::{Alignment, Color, Element, Length, Task};
use zdm_servers::{Problem, Shell};
use zdm_terminal::{Input, Palette, Terminal};
use zdm_ui_kit::{Button, Icon, Kind, Tokens, Tone, gap};

use crate::app::{App, Message as AppMessage};
use crate::servers::{Link, Part, Status};
use crate::words;

/// Until the window says how much fits.
const SIZE: (usize, usize) = (100, 30);
/// Pieces that came together are shown together, up to this.
const AT_ONCE: usize = 256 * 1024;

/// The way to what runs on the server.
#[derive(Debug, Clone)]
pub enum Line {
    Real(Shell),
    #[cfg(test)]
    Sample(std::sync::Arc<crate::sample::Server>),
}

impl Line {
    fn write(&self, bytes: Vec<u8>) {
        match self {
            Self::Real(shell) => shell.write(bytes),
            #[cfg(test)]
            Self::Sample(server) => server.typed.lock().unwrap().extend(bytes),
        }
    }

    /// What the terminal itself says, such as where its cursor stands.
    fn answer(&self, bytes: Vec<u8>) {
        match self {
            Self::Real(shell) => shell.answer(bytes),
            #[cfg(test)]
            Self::Sample(_) => self.write(bytes),
        }
    }

    fn resize(&self, (columns, lines): (usize, usize)) {
        match self {
            Self::Real(shell) => shell.resize(columns, lines),
            #[cfg(test)]
            Self::Sample(_) => {}
        }
    }
}

// ponytail: one for each server; several beside each other when somebody misses them.
pub struct Console {
    /// Counts them, so that the last words of an old one never land in a new one.
    number: u64,
    pub term: Terminal,
    line: Option<Line>,
    /// Why it is over.
    over: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Opened(Line),
    Said(Vec<u8>),
    Over(Option<Problem>),
}

#[derive(Debug, Clone)]
pub enum Message {
    /// One of the parts of the page.
    Show(u32, Part),
    Open(u32),
    Heard(u32, u64, Event),
    Input(u32, Input),
    Pasted(u32, Option<String>),
    /// A program held the picture for too long.
    LetGo(u32, u64),
}

fn say(message: Message) -> AppMessage {
    AppMessage::Console(message)
}

/// Opens a terminal and tells what happens in it.
fn run(link: Link) -> impl iced::futures::Stream<Item = Event> {
    iced::stream::channel(8, async move |mut tell: iced::futures::channel::mpsc::Sender<Event>| {
        let (shelf, to) = match link {
            Link::Real(shelf, to) => (shelf, to),
            #[cfg(test)]
            Link::Sample(server) => {
                let _ = tell.send(Event::Opened(Line::Sample(server))).await;
                let _ = tell.send(Event::Said(b"user@studio:~$ ".to_vec())).await;
                return;
            }
        };
        let (shell, mut said) = match shelf.shell(to, SIZE.0, SIZE.1).await {
            Ok(open) => open,
            Err(problem) => return drop(tell.send(Event::Over(Some(problem))).await),
        };
        if tell.send(Event::Opened(Line::Real(shell))).await.is_err() {
            return;
        }
        while let Some(mut bytes) = said.recv().await {
            while bytes.len() < AT_ONCE
                && let Ok(more) = said.try_recv()
            {
                bytes.extend(more);
            }
            if tell.send(Event::Said(bytes)).await.is_err() {
                return;
            }
        }
        let _ = tell.send(Event::Over(None)).await;
    })
}

impl App {
    fn open_console(&mut self, id: u32) -> Task<AppMessage> {
        let Some(Status::Open(link)) = self.servers.live.get(&id).map(|l| &l.status) else {
            return Task::none();
        };
        self.servers.opened += 1;
        let number = self.servers.opened;
        let term = Terminal::new(SIZE.0, SIZE.1);
        let task = Task::run(run(link.clone()), move |event| say(Message::Heard(id, number, event)));
        // Dropping the old one ends what runs in it.
        self.servers.consoles.insert(id, Console { number, term, line: None, over: None });
        task
    }

    pub fn update_console(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Show(id, part) => {
                if let Some(live) = self.servers.live.get_mut(&id) {
                    live.part = part;
                }
                // The keys are for the terminal now, not for the tab that was clicked.
                let let_go = iced::advanced::widget::operate(unfocus());
                let begin = match part {
                    Part::Terminal if !self.servers.consoles.contains_key(&id) => self.open_console(id),
                    Part::Status => self.watch_health(id),
                    Part::Docker => {
                        self.servers.health.entry(id).or_default();
                        self.ask_docker(id)
                    }
                    Part::Space => self.show_space(id),
                    Part::Sync => {
                        self.show_sync(id);
                        Task::none()
                    }
                    Part::Files | Part::Terminal => Task::none(),
                };
                return Task::batch([let_go, begin]);
            }
            Message::Open(id) => return self.open_console(id),
            Message::Heard(id, number, event) => {
                let console = self.servers.consoles.get_mut(&id).filter(|c| c.number == number);
                let Some(console) = console else { return Task::none() };
                match event {
                    Event::Opened(line) => {
                        line.resize(console.term.size());
                        console.line = Some(line);
                    }
                    Event::Said(bytes) => {
                        let answer = console.term.feed(&bytes);
                        console.answer(answer);
                        return console.watch(id);
                    }
                    Event::Over(problem) => {
                        console.line = None;
                        console.over = Some(match problem {
                            Some(problem) => words::server_problem(&problem),
                            None => words::TERMINAL_OVER().into(),
                        });
                    }
                }
            }
            Message::LetGo(id, number) => {
                if let Some(console) = self.servers.consoles.get_mut(&id).filter(|c| c.number == number) {
                    let answer = console.term.tick();
                    console.answer(answer);
                    return console.watch(id);
                }
            }
            Message::Input(id, input) => return self.console_input(id, input),
            Message::Pasted(id, words) => {
                if let Some((console, words)) = self.servers.consoles.get_mut(&id).zip(words) {
                    let bytes = console.term.pasted(&words);
                    console.write(bytes);
                }
            }
        }
        Task::none()
    }

    fn console_input(&mut self, id: u32, input: Input) -> Task<AppMessage> {
        let Some(console) = self.servers.consoles.get_mut(&id) else { return Task::none() };
        match input {
            Input::Size(columns, lines) => {
                console.term.resize(columns, lines);
                if let Some(line) = &console.line {
                    line.resize((columns, lines));
                }
            }
            Input::Write(bytes) => console.write(bytes),
            Input::Copy => return console.term.picked().map_or_else(Task::none, iced::clipboard::write),
            Input::Paste => {
                return iced::clipboard::read().map(move |words| say(Message::Pasted(id, words)));
            }
            Input::Scroll(lines) => console.term.scroll(lines),
            Input::Pick(spot) => console.term.pick(spot),
        }
        Task::none()
    }
}

impl Console {
    /// What a person sends.
    fn write(&mut self, bytes: Vec<u8>) {
        self.term.wake();
        if let Some(line) = &self.line {
            line.write(bytes);
        }
    }

    fn answer(&self, bytes: Vec<u8>) {
        if let Some(line) = self.line.as_ref().filter(|_| !bytes.is_empty()) {
            line.answer(bytes);
        }
    }

    /// Comes back when a held picture has to be let go.
    fn watch(&self, id: u32) -> Task<AppMessage> {
        let Some(until) = self.term.held_until() else { return Task::none() };
        let number = self.number;
        let wait = async move { tokio::time::sleep(until.saturating_duration_since(Instant::now())).await };
        Task::perform(wait, move |()| say(Message::LetGo(id, number)))
    }
}

/// The colours of the theme, with sixteen that can be read on its ground.
fn palette(t: Tokens) -> Palette {
    let rgb = |c: u32| Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8);
    let sixteen: [u32; 16] = if t.light {
        [
            0x2A2D35, 0xB4232A, 0x1D7A46, 0x8A5A00, 0x2F55C8, 0x8A3FB5, 0x0B7285, 0x6B7080, 0x565B69,
            0xC92A32, 0x23864F, 0x9A6700, 0x3D64DD, 0x9C4DCC, 0x0C8599, 0x3B3F4A,
        ]
    } else {
        [
            0x4A4F5C, 0xF0787C, 0x5FD39A, 0xE8B75C, 0x7C9CFF, 0xC79BF2, 0x5CC8D8, 0xC9CDD8, 0x7B8192,
            0xFF9A9D, 0x86E8B6, 0xFFD27F, 0xA6BBFF, 0xDDBBFF, 0x8BE3F0, 0xFFFFFF,
        ]
    };
    // Solid, or nobody could say whether letters can be read on it.
    let mix = |a: f32, b: f32| a + (b - a) * 0.35;
    let (g, a) = (t.sunk, t.accent);
    let picked = Color::from_rgb(mix(g.r, a.r), mix(g.g, a.g), mix(g.b, a.b));
    Palette { ground: t.sunk, letters: t.fg, cursor: t.accent, picked, sixteen: sixteen.map(rgb) }
}

/// A terminal in its box.
pub fn screen<'a>(
    app: &App,
    term: &'a Terminal,
    say: impl Fn(Input) -> AppMessage + 'a,
) -> Element<'a, AppMessage> {
    let (colors, line) = (palette(app.ui.t), app.ui.t.line);
    let picture = container(term.view(colors).map(say)).width(Length::Fill).height(Length::Fill);
    let style = move |_: &iced::Theme| container::Style {
        background: Some(colors.ground.into()),
        border: iced::Border { color: line, width: 1.0, radius: 12.0.into() },
        ..container::Style::default()
    };
    picture.style(style).into()
}

pub fn view(app: &App, id: u32) -> Element<'_, AppMessage> {
    let ui = app.ui;
    let Some(console) = app.servers.consoles.get(&id) else { return Column::new().into() };
    let picture = screen(app, &console.term, move |input| say(Message::Input(id, input)));
    let over = console.over.as_deref().map(|why| {
        let again = Some(say(Message::Open(id)));
        let again = ui.button(Button::Main, Some(Icon::Plus), words::NEW_TERMINAL(), again);
        row![container(ui.status(Icon::Info, why, Tone::Quiet)).width(Length::Fill), again]
            .align_y(Alignment::Center)
    });
    let hint = console.over.is_none().then(|| ui.text(words::terminal_keys(), Kind::Micro, ui.t.fg_3));
    Column::new().push(picture).push(over).push(hint).spacing(gap::M).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zdm_ui_kit::{THEMES, contrast};

    #[test]
    fn z25_letters_can_be_read_in_every_theme() {
        for theme in &THEMES {
            let p = palette(Tokens::from(theme));
            for (what, ink, ground, least) in
                [("letters", p.letters, p.ground, 4.5), ("chosen", p.letters, p.picked, 4.5)]
            {
                let is = contrast(ink, ground);
                assert!(is >= least, "{} {what} {is:.1}", theme.key);
            }
            // All but black, which programs use as a ground.
            for (i, ink) in p.sixteen.into_iter().enumerate().skip(1) {
                let is = contrast(ink, p.ground);
                assert!(is >= 3.0, "{} colour {i} {is:.1}", theme.key);
            }
        }
    }
}
