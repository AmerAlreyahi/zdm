//! A terminal as a part of the window. What the bytes of a server mean is the work of `alacritty_terminal`; this draws
//! the result and turns keys into bytes.
//!
//! What a server sends can't reach further than this picture: it may not read or set the clipboard, change the title of
//! the window or open a link.
mod input;
mod keys;

use std::cell::Cell;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color as Named, CursorShape, NamedColor, Processor, Rgb};
use iced::font::{Style, Weight};
use iced::widget::canvas::{self, Cache, Frame, Geometry, Text};
use iced::widget::text::{LineHeight, Shaping};
use iced::{Color, Element, Font, Length, Point, Rectangle, Renderer, Size, Theme, mouse};

use input::Hold;
pub use input::{Input, Spot};
pub use keys::bytes_for;

/// The letters. Each is as wide as the others, so a place is a number of cells.
const FONT: Font = Font::with_name("IBM Plex Mono");
const TEXT: f32 = 13.0;
/// The width this font gives each letter, as a part of its size.
const ADVANCE: f32 = 0.6;
const LINE: f32 = 18.0;
const CELL: Size = Size::new(TEXT * ADVANCE, LINE);
/// Empty space around the letters. It belongs to the terminal: a click there is a click in it.
const EDGE: f32 = 12.0;
/// Lines that can be scrolled back to.
const HISTORY: usize = 10_000;

/// The colours of a terminal: ground, letters, and the sixteen that programs ask for by number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub ground: Color,
    pub letters: Color,
    pub cursor: Color,
    /// Behind chosen words.
    pub picked: Color,
    pub sixteen: [Color; 16],
}

/// Only answers that belong into the connection are kept, such as where the cursor stands.
#[derive(Clone, Default)]
struct Answers(Arc<Mutex<Vec<u8>>>);

impl EventListener for Answers {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(words) = event {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).extend(words.into_bytes());
        }
    }
}

struct Cells {
    columns: usize,
    lines: usize,
}

impl Dimensions for Cells {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.columns
    }
}

pub struct Terminal {
    term: Term<Answers>,
    parser: Processor,
    answers: Answers,
    drawn: Cache,
    /// What it was drawn with. Another theme draws it again.
    painted: Cell<Option<Palette>>,
}

impl Terminal {
    pub fn new(columns: usize, lines: usize) -> Self {
        let answers = Answers::default();
        let config = Config { scrolling_history: HISTORY, ..Config::default() };
        let term = Term::new(config, &Cells { columns, lines }, answers.clone());
        Self { term, parser: Processor::new(), answers, drawn: Cache::new(), painted: Cell::new(None) }
    }

    /// How many columns and lines fit into this much room.
    pub fn fitting(room: Size) -> (usize, usize) {
        let cells = |room: f32, one: f32, least: usize| ((room / one) as usize).clamp(least, 1000);
        (cells(room.width - 2.0 * EDGE, CELL.width, 20), cells(room.height - 2.0 * EDGE, CELL.height, 5))
    }

    /// Takes what the server sent, and returns what has to be sent back.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.end_a_late_hold();
        self.parser.advance(&mut self.term, bytes);
        self.drawn.clear();
        self.take_answers()
    }

    /// A program may ask to hold the picture until it has written all of it. Until when: then `tick` has to be called,
    /// or a server that never lets go would freeze the picture.
    pub fn held_until(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Shows what was held back, if its time is over, and returns what has to be sent back.
    pub fn tick(&mut self) -> Vec<u8> {
        self.end_a_late_hold();
        self.take_answers()
    }

    fn end_a_late_hold(&mut self) {
        if self.held_until().is_some_and(|until| until <= Instant::now()) {
            self.parser.stop_sync(&mut self.term);
            self.drawn.clear();
        }
    }

    fn take_answers(&self) -> Vec<u8> {
        std::mem::take(&mut self.answers.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn resize(&mut self, columns: usize, lines: usize) {
        self.term.resize(Cells { columns, lines });
        self.drawn.clear();
    }

    /// Up into what is past with a number above zero, down with one below.
    pub fn scroll(&mut self, lines: i32) {
        self.term.scroll_display(Scroll::Delta(lines));
        self.drawn.clear();
    }

    /// Whether the program wants the arrow keys in their other form, as full screen programs do.
    pub fn arrows_for_programs(&self) -> bool {
        self.term.mode().contains(TermMode::APP_CURSOR)
    }

    /// Pasted text, in the marks a program may have asked for. Without them each line would be run at once.
    pub fn pasted(&self, words: &str) -> Vec<u8> {
        // The end mark inside of the text, or a hidden Ctrl+C, would let the rest out. Only tabs and line ends stay.
        let kept = |c: &char| !c.is_control() || matches!(c, '\r' | '\t');
        let words: String = words.replace("\r\n", "\r").replace('\n', "\r").chars().filter(kept).collect();
        if self.term.mode().contains(TermMode::BRACKETED_PASTE) {
            format!("\x1b[200~{words}\x1b[201~").into_bytes()
        } else {
            words.into_bytes()
        }
    }

    /// The words on the screen, for tests and for copying.
    pub fn words(&self) -> String {
        let mut all = String::new();
        for cell in self.term.renderable_content().display_iter {
            if cell.point.column.0 == 0 && !all.is_empty() {
                all.truncate(all.trim_end_matches(' ').len());
                all.push('\n');
            }
            if !cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                all.push(cell.c);
            }
        }
        all.truncate(all.trim_end().len());
        all
    }

    pub fn view(&self, palette: Palette) -> Element<'_, Input> {
        if self.painted.replace(Some(palette)) != Some(palette) {
            self.drawn.clear();
        }
        canvas::Canvas::new(Picture { terminal: self, palette })
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

struct Picture<'a> {
    terminal: &'a Terminal,
    palette: Palette,
}

/// Letters beside each other that look the same are drawn in one go.
#[derive(Clone, PartialEq)]
struct Look {
    ink: Color,
    bold: bool,
    slanted: bool,
}

struct Run {
    look: Look,
    line: usize,
    column: usize,
    words: String,
}

impl Palette {
    fn of_rgb(rgb: Rgb) -> Color {
        Color::from_rgb8(rgb.r, rgb.g, rgb.b)
    }

    fn color(&self, color: Named, bold: bool) -> Color {
        match color {
            Named::Spec(rgb) => Self::of_rgb(rgb),
            Named::Indexed(i) => self.indexed(i),
            Named::Named(name) => match name {
                NamedColor::Background => self.ground,
                NamedColor::Cursor => self.cursor,
                name if (name as usize) < 8 && bold => self.sixteen[name as usize + 8],
                name if (name as usize) < 16 => self.sixteen[name as usize],
                NamedColor::DimForeground => self.letters.scale_alpha(0.66),
                name if name as usize >= NamedColor::DimBlack as usize
                    && name as usize <= NamedColor::DimWhite as usize =>
                {
                    self.sixteen[name as usize - NamedColor::DimBlack as usize].scale_alpha(0.66)
                }
                _ => self.letters,
            },
        }
    }

    /// The letters as they are, unless nobody could read them on this ground: then dark or light ones.
    fn readable(&self, ink: Color, ground: Color) -> Color {
        let contrast = |ink: Color| {
            let (a, b) = (ink.relative_luminance() + 0.05, ground.relative_luminance() + 0.05);
            a.max(b) / a.min(b)
        };
        if contrast(ink) >= 2.0 {
            return ink;
        }
        if contrast(self.ground) > contrast(self.letters) { self.ground } else { self.letters }
    }

    /// The 256 colours: sixteen of ours, a cube, and a row of greys.
    fn indexed(&self, i: u8) -> Color {
        let step = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
        match i {
            0..16 => self.sixteen[usize::from(i)],
            16..232 => {
                let i = i - 16;
                Color::from_rgb8(step(i / 36), step(i / 6 % 6), step(i % 6))
            }
            _ => {
                let grey = 8 + 10 * (i - 232);
                Color::from_rgb8(grey, grey, grey)
            }
        }
    }
}

impl Picture<'_> {
    fn draw(&self, frame: &mut Frame) {
        let content = self.terminal.term.renderable_content();
        let offset = content.display_offset as i32;
        // The ground is painted by whoever shows this, who knows about its corners.
        frame.translate(iced::Vector::new(EDGE, EDGE));
        let mut runs: Vec<Run> = Vec::new();
        // The ground of a line is painted in as few pieces as it has colours: line, first and last column.
        let mut ground: Option<(Color, usize, usize, usize)> = None;
        let place =
            |line: usize, column: usize| Point::new(column as f32 * CELL.width, line as f32 * CELL.height);
        let paint = |frame: &mut Frame, piece: (Color, usize, usize, usize)| {
            let (color, line, from, to) = piece;
            let size = Size::new((to - from + 1) as f32 * CELL.width + 0.5, CELL.height);
            frame.fill_rectangle(place(line, from), size, color);
        };
        for cell in content.display_iter {
            let (line, column) = ((cell.point.line.0 + offset) as usize, cell.point.column.0);
            let flags = cell.flags;
            let bold = flags.contains(Flags::BOLD);
            let (mut ink, mut under) =
                (self.palette.color(cell.fg, bold), self.palette.color(cell.bg, false));
            if flags.contains(Flags::DIM) {
                ink = ink.scale_alpha(0.66);
            }
            if flags.contains(Flags::INVERSE) {
                (ink, under) = (under, ink);
            }
            if content.selection.is_some_and(|chosen| chosen.contains(cell.point)) {
                under = self.palette.picked;
            }
            if under != self.palette.ground {
                ink = self.palette.readable(ink, under);
            }
            let width = if flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
            if under != self.palette.ground && !flags.contains(Flags::WIDE_CHAR_SPACER) {
                match &mut ground {
                    Some((color, l, _, to)) if *color == under && *l == line && *to + 1 == column => {
                        *to = column + width - 1;
                    }
                    other => {
                        if let Some(piece) = other.replace((under, line, column, column + width - 1)) {
                            paint(frame, piece);
                        }
                    }
                }
            }
            for (flag, down) in [(Flags::ALL_UNDERLINES, 15.0), (Flags::STRIKEOUT, 9.0)] {
                if flags.intersects(flag) {
                    let at = place(line, column) + iced::Vector::new(0.0, down);
                    // Painted with the letters, after the ground of its cell.
                    runs.push(Run {
                        look: Look { ink, bold: false, slanted: false },
                        line: usize::MAX,
                        column: 0,
                        words: format!("{} {} {}", at.x, at.y, width),
                    });
                }
            }
            let empty =
                cell.c == ' ' || cell.c == '\t' || flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::HIDDEN);
            if empty {
                continue;
            }
            let look = Look { ink, bold, slanted: flags.contains(Flags::ITALIC) };
            // Letters of other scripts may have another width, so each stands alone in its cell.
            let alone = !cell.c.is_ascii();
            match runs.last_mut() {
                Some(run)
                    if !alone
                        && run.look == look
                        && run.line == line
                        && run.words.is_ascii()
                        && run.column + run.words.len() == column =>
                {
                    run.words.push(cell.c);
                }
                _ => runs.push(Run { look, line, column, words: cell.c.to_string() }),
            }
        }
        if let Some(piece) = ground {
            paint(frame, piece);
        }
        self.cursor(frame, &content.cursor, offset);
        for run in runs {
            if run.line == usize::MAX {
                let mut at = run.words.split(' ').filter_map(|n| n.parse::<f32>().ok());
                if let (Some(x), Some(y), Some(cells)) = (at.next(), at.next(), at.next()) {
                    frame.fill_rectangle(Point::new(x, y), Size::new(cells * CELL.width, 1.0), run.look.ink);
                }
                continue;
            }
            frame.fill_text(Text {
                content: run.words,
                position: place(run.line, run.column),
                color: run.look.ink,
                size: TEXT.into(),
                line_height: LineHeight::Absolute(LINE.into()),
                font: Font {
                    weight: if run.look.bold { Weight::Medium } else { Weight::Normal },
                    style: if run.look.slanted { Style::Italic } else { Style::Normal },
                    ..FONT
                },
                shaping: Shaping::Advanced,
                ..Text::default()
            });
        }
    }

    fn cursor(&self, frame: &mut Frame, cursor: &alacritty_terminal::term::RenderableCursor, offset: i32) {
        let line = cursor.point.line.0 + offset;
        let lines = self.terminal.term.screen_lines() as i32;
        if cursor.shape == CursorShape::Hidden || !(0..lines).contains(&line) {
            return;
        }
        let at = Point::new(cursor.point.column.0 as f32 * CELL.width, line as f32 * CELL.height);
        let (at, size) = match cursor.shape {
            CursorShape::Beam => (at, Size::new(2.0, CELL.height)),
            CursorShape::Underline => {
                (at + iced::Vector::new(0.0, CELL.height - 2.0), Size::new(CELL.width, 2.0))
            }
            _ => (at, CELL),
        };
        frame.fill_rectangle(at, size, self.palette.cursor.scale_alpha(0.55));
    }
}

impl canvas::Program<Input> for Picture<'_> {
    type State = Hold;

    fn update(
        &self,
        hold: &mut Hold,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Input>> {
        input::heard(self.terminal, hold, event, bounds, cursor)
    }

    fn mouse_interaction(&self, _: &Hold, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Text } else { mouse::Interaction::default() }
    }

    fn draw(
        &self,
        _: &Hold,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        vec![self.terminal.drawn.draw(renderer, bounds.size(), |frame| self.draw(frame))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z21_letters_can_be_read_on_every_ground() {
        let (dark, light) = (Color::from_rgb8(15, 16, 19), Color::from_rgb8(230, 232, 238));
        let palette =
            Palette { ground: dark, letters: light, cursor: light, picked: light, sixteen: [light; 16] };
        let yellow = Color::from_rgb8(255, 210, 127);
        assert_eq!(palette.readable(light, yellow), dark);
        assert_eq!(palette.readable(dark, yellow), dark);
        let blue = Color::from_rgb8(20, 30, 90);
        assert_eq!(palette.readable(dark, blue), light);
        assert_eq!(palette.readable(yellow, blue), yellow, "what can be read stays as the program wants it");
    }
}
