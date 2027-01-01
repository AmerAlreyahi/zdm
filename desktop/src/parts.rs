//! The parts of a download: as squares of the file, and as connections at work.
use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length};
use zdm_protocol::{Download, Part, State};
use zdm_ui_kit::{Kind, Piece, Ui, dim, gap};

use crate::app::Message;
use crate::{format, words};

/// The file cut in `count` equal pieces, in order.
pub fn pieces(d: &Download, count: u64) -> Vec<Piece> {
    let size = d.size.unwrap_or(0);
    let writing = d.state == State::Running;
    let edge = |i: u64| (u128::from(size) * u128::from(i) / u128::from(count)) as u64;
    let piece = |i: u64| {
        let (from, to) = (edge(i), edge(i + 1));
        let filled = |p: &Part| p.start.saturating_add(p.done).min(to).saturating_sub(p.start.max(from));
        let here: u64 = d.parts.iter().map(filled).sum();
        let head = |p: &Part| {
            let at = p.start.saturating_add(p.done);
            writing && at < p.end && (from..to).contains(&at)
        };
        if d.state == State::Done || (to > from && here >= to - from) {
            Piece::Here
        } else if d.parts.iter().any(head) {
            Piece::Arriving
        } else {
            Piece::ToCome
        }
    };
    (0..count).map(piece).collect()
}

pub fn legend<'a>(ui: Ui, end: Option<String>) -> Element<'a, Message> {
    let mark = |piece, says| {
        row![ui.piece(piece), ui.text(says, Kind::Micro, ui.t.fg_3)]
            .spacing(gap::S)
            .align_y(Alignment::Center)
    };
    let marks = row![
        mark(Piece::Here, words::HERE()),
        mark(Piece::Arriving, words::ARRIVING()),
        mark(Piece::ToCome, words::TO_COME()),
    ];
    let end = end.map(|end| container(ui.text(end, Kind::Micro, ui.t.fg_3)).align_right(Length::Fill));
    Row::new().push(marks.spacing(gap::L).wrap().vertical_spacing(0.0)).push(end).into()
}

pub fn pieces_tab<'a>(ui: Ui, d: &Download, columns: u16, count: u64) -> Element<'a, Message> {
    let Some(size) = d.size else { return ui.note(words::NO_PIECES(), Kind::Micro, ui.t.fg_3) };
    let one = words::square_is(&format::size(size / count));
    let map = ui.pieces(columns, pieces(d, count));
    // On the side there is no room for everything in one line.
    if columns > 32 {
        column![map, legend(ui, Some(one))].spacing(gap::L).into()
    } else {
        let one = container(ui.text(one, Kind::Micro, ui.t.fg_3)).align_right(Length::Fill);
        column![map, legend(ui, None), one].spacing(gap::L).into()
    }
}

/// The parts worth a line, in the order of the file. The engine splits parts while it works, so there can be
/// many: those at work come first, and finished ones fill the list up to the eight of a normal download.
pub fn main_parts(d: &Download) -> Vec<(usize, Part)> {
    const USUAL: usize = 8;
    const MOST: usize = 16;
    let (mut shown, done): (Vec<_>, Vec<_>) =
        d.parts.iter().copied().enumerate().partition(|(_, p)| !complete(d, p));
    shown.truncate(MOST);
    let free = USUAL.saturating_sub(shown.len());
    shown.extend(done.into_iter().take(free));
    shown.sort_by_key(|(_, p)| p.start);
    shown
}

/// How much of a part is here, from 0 to 1. Nobody knows while the size of the file is unknown.
pub fn share(d: &Download, part: &Part) -> Option<f32> {
    if d.state == State::Done {
        return Some(1.0);
    }
    d.size?;
    let size = part.end.saturating_sub(part.start);
    Some(if size == 0 { 1.0 } else { (part.done as f64 / size as f64).min(1.0) as f32 })
}

pub fn complete(d: &Download, part: &Part) -> bool {
    share(d, part).is_some_and(|share| share >= 1.0)
}

/// Connections that bring something now.
pub fn working(d: &Download) -> usize {
    if d.state == State::Running { d.parts.iter().filter(|p| !complete(d, p)).count() } else { 0 }
}

pub fn connections<'a>(ui: Ui, d: &Download, columns: usize) -> Element<'a, Message> {
    let t = ui.t;
    let lane = |(i, part): &(usize, Part)| {
        // Without a size: how much came over this connection.
        let percent = match share(d, part) {
            Some(share) => format!("{}%", (share * 100.0) as u8),
            None => String::new(),
        };
        let end = |words: String, width| {
            container(ui.text(words, Kind::Micro, t.fg_2)).align_right(Length::Fixed(width))
        };
        let line = row![
            container(ui.text((i + 1).to_string(), Kind::Small, t.fg_3)).width(dim::PART_NUMBER),
            ui.thin_bar(share(d, part).unwrap_or(0.0)),
            end(percent, dim::PERCENT),
            end(format::speed_line(part.speed), dim::PART_SPEED),
        ];
        Element::from(container(line.spacing(gap::M).align_y(Alignment::Center)).center_y(dim::PART_LINE))
    };
    let shown = main_parts(d);
    let half = shown.len().div_ceil(columns).max(1);
    let sides = shown
        .chunks(half)
        .map(|some| Column::with_children(some.iter().map(lane)).width(Length::Fill).into());
    let sides = Row::with_children(sides).spacing(gap::WIDE);
    column![sides, ui.note(words::why_parts(d.parts.len()), Kind::Micro, t.fg_3)].spacing(gap::L).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::Sample;

    #[test]
    fn pieces_of_the_sample() {
        let mut d = Sample::new().list()[0].clone();
        let count = |d: &Download, piece| pieces(d, 512).iter().filter(|p| **p == piece).count();
        assert_eq!(count(&d, Piece::Here), 344);
        assert_eq!(count(&d, Piece::Arriving), 8, "one for each connection");
        d.state = State::Paused;
        assert_eq!(count(&d, Piece::Arriving), 0);
        // Two parts that meet in the middle of a piece fill it together.
        d.size = Some(100);
        d.parts = vec![
            Part { start: 0, end: 15, done: 15, speed: 0 },
            Part { start: 15, end: 100, done: 5, speed: 0 },
        ];
        assert_eq!(pieces(&d, 10)[..3], [Piece::Here, Piece::Here, Piece::ToCome]);
    }

    #[test]
    fn any_number_of_parts_keeps_the_lines_readable() {
        let mut d = Sample::new().list()[0].clone();
        assert_eq!(main_parts(&d).len(), 8);
        let part = |i: u64, done| Part { start: i * 10, end: i * 10 + 10, done, speed: 0 };
        let mut lines = |count: u64, finished: u64| {
            d.parts = (0..count).map(|i| part(i, if i < finished { 10 } else { 3 })).collect();
            main_parts(&d).iter().map(|(i, _)| *i).collect::<Vec<_>>()
        };
        assert_eq!(lines(18, 15), [0, 1, 2, 3, 4, 15, 16, 17], "all that work, then finished ones");
        assert_eq!(lines(18, 18).len(), 8);
        assert_eq!(lines(18, 0).len(), 16);
        assert_eq!(lines(3, 0).len(), 3);
        assert!(lines(0, 0).is_empty());
    }
}
