//! What a person does with the terminal: typing, choosing words, scrolling.
use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Line, Point as Place, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::canvas::Action;
use iced::{Event, Point, Rectangle, mouse, window};

use crate::{CELL, EDGE, Terminal, bytes_for};

/// Something for the window to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// So many columns and lines fit now.
    Size(usize, usize),
    Write(Vec<u8>),
    Copy,
    Paste,
    /// Lines, up with a number above zero.
    Scroll(i32),
    Pick(Spot),
}

/// A place in the picture, in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    /// The mouse button has just gone down here.
    pub begin: bool,
    pub column: usize,
    pub line: usize,
    /// In the right half of the cell.
    pub right: bool,
}

/// What the picture remembers between two events.
#[derive(Default)]
pub struct Hold {
    /// Somebody clicked elsewhere: what is typed is not for the terminal.
    away: bool,
    picking: bool,
    /// Parts of a line the wheel has turned.
    turned: f32,
}

fn spot(terminal: &Terminal, at: Point, begin: bool) -> Spot {
    let at = Point::new(at.x - EDGE, at.y - EDGE);
    let (columns, lines) = terminal.size();
    let column = at.x.max(0.0) / CELL.width;
    let line = (at.y.max(0.0) / CELL.height) as usize;
    let right = column.fract() > 0.5 || column as usize >= columns;
    Spot { begin, column: (column as usize).min(columns - 1), line: line.min(lines - 1), right }
}

/// Copy and paste as terminals have them, because Ctrl+C is taken: with Shift, or with Command on a Mac.
fn clipboard(letter: Option<char>, held: Modifiers) -> Option<Input> {
    let ours = if cfg!(target_os = "macos") {
        held.logo() && !held.control()
    } else {
        held.control() && held.shift() && !held.alt()
    };
    match letter.map(|l| l.to_ascii_lowercase()).filter(|_| ours) {
        Some('c') => Some(Input::Copy),
        Some('v') => Some(Input::Paste),
        _ => None,
    }
}

fn typed(terminal: &Terminal, event: &keyboard::Event) -> Option<Input> {
    let keyboard::Event::KeyPressed { key, physical_key, modifiers: held, text, .. } = event else {
        return None;
    };
    // Also on an Arabic keyboard.
    let latin = key.to_latin(*physical_key);
    if let Some(input) = clipboard(latin, *held) {
        return Some(input);
    }
    let page = terminal.size().1 as i32 - 1;
    match key {
        // The keys of the system are not for the server.
        _ if held.logo() => return None,
        Key::Named(Named::Insert) if held.shift() => return Some(Input::Paste),
        Key::Named(Named::PageUp) if held.shift() => return Some(Input::Scroll(page)),
        Key::Named(Named::PageDown) if held.shift() => return Some(Input::Scroll(-page)),
        _ => {}
    }
    let key = match latin {
        Some(letter) if held.control() && !held.alt() => Key::Character(letter.to_string().into()),
        _ => key.clone(),
    };
    bytes_for(&key, *held, text.as_deref(), terminal.arrows_for_programs()).map(Input::Write)
}

pub fn heard(
    terminal: &Terminal,
    hold: &mut Hold,
    event: &Event,
    bounds: Rectangle,
    cursor: mouse::Cursor,
) -> Option<Action<Input>> {
    let inside = cursor.position_in(bounds);
    let do_it = |input| Some(Action::publish(input).and_capture());
    match event {
        Event::Window(window::Event::RedrawRequested(_)) => {
            let (columns, lines) = Terminal::fitting(bounds.size());
            ((columns, lines) != terminal.size()).then(|| Action::publish(Input::Size(columns, lines)))
        }
        Event::Mouse(mouse::Event::ButtonPressed(button)) => {
            hold.away = inside.is_none();
            let at = inside.filter(|_| *button == mouse::Button::Left)?;
            hold.picking = true;
            do_it(Input::Pick(spot(terminal, at, true)))
        }
        Event::Mouse(mouse::Event::CursorMoved { position }) if hold.picking => {
            let at = Point::new(position.x - bounds.x, position.y - bounds.y);
            do_it(Input::Pick(spot(terminal, at, false)))
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if hold.picking => {
            hold.picking = false;
            Some(Action::capture())
        }
        Event::Mouse(mouse::Event::WheelScrolled { delta }) if inside.is_some() => {
            hold.turned += match delta {
                mouse::ScrollDelta::Lines { y, .. } => y * 3.0,
                mouse::ScrollDelta::Pixels { y, .. } => y / CELL.height,
            };
            let lines = hold.turned.trunc();
            hold.turned -= lines;
            if lines == 0.0 { Some(Action::capture()) } else { do_it(terminal.wheel(lines as i32)) }
        }
        Event::Keyboard(event) if !hold.away => typed(terminal, event).and_then(do_it),
        _ => None,
    }
}

impl Terminal {
    /// The past, or for a program that fills the whole screen the arrow keys: it has no past of its own.
    fn wheel(&self, lines: i32) -> Input {
        if !self.term.mode().contains(TermMode::ALT_SCREEN) {
            return Input::Scroll(lines);
        }
        let key = Key::Named(if lines > 0 { Named::ArrowUp } else { Named::ArrowDown });
        let one = bytes_for(&key, Modifiers::empty(), None, self.arrows_for_programs()).unwrap_or_default();
        Input::Write(one.repeat(lines.unsigned_abs().min(50) as usize))
    }

    pub fn size(&self) -> (usize, usize) {
        (self.term.columns(), self.term.screen_lines())
    }

    /// Chooses words, from where the button went down to here.
    pub fn pick(&mut self, spot: Spot) {
        let past = self.term.grid().display_offset() as i32;
        let place = Place::new(Line(spot.line as i32 - past), Column(spot.column));
        let side = if spot.right { Side::Right } else { Side::Left };
        match &mut self.term.selection {
            Some(chosen) if !spot.begin => chosen.update(place, side),
            _ => self.term.selection = Some(Selection::new(SelectionType::Simple, place, side)),
        }
        self.drawn.clear();
    }

    /// The chosen words.
    pub fn picked(&self) -> Option<String> {
        self.term.selection_to_string().filter(|words| !words.is_empty())
    }

    /// Somebody writes: what is chosen is let go, and the last line is shown again.
    pub fn wake(&mut self) {
        self.term.selection = None;
        self.scroll(i32::MIN / 2);
    }
}
