//! What is drawn on a canvas: the line of a speed, the ring and the track of a slider.
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineDash, Path, Stroke};
use iced::widget::stack;
use iced::{Color, Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme, mouse};

use crate::tokens::{Tokens, dim};
use crate::ui::Ui;

/// Values over time, the newest at the end, drawn from zero up.
#[derive(Debug, Clone)]
pub struct Line {
    pub values: Vec<f32>,
    /// Dashed bands behind the line, 0 for none.
    pub bands: u8,
    /// A dot at the newest value.
    pub dot: bool,
    /// The value at the upper edge. None takes the highest one, with some room above.
    pub most: Option<f32>,
}

struct Chart {
    line: Line,
    t: Tokens,
}

/// The software renderer repaints only the exact shape that changed, without its soft edge, and leaves
/// specks. This can't be seen, but it covers the whole drawing and changes with the values.
fn repaint_all(frame: &mut Frame, values: impl Iterator<Item = f32>) {
    let mark = values.fold(7_u32, |h, v| h.wrapping_mul(31).wrapping_add(v.to_bits()));
    let alpha = 0.0001 + (mark % 997) as f32 * 0.000_001;
    frame.fill_rectangle(Point::ORIGIN, frame.size(), Color { a: alpha, ..Color::BLACK });
}

impl<M> canvas::Program<M> for Chart {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        repaint_all(&mut frame, self.line.values.iter().copied());
        // The dot needs half of itself beside the line.
        let (width, height) = (bounds.width - DOT / 2.0, bounds.height - DOT);
        let at = |x: f32, y: f32| Point::new(x, y + DOT / 2.0);
        for band in 0..self.line.bands + u8::from(self.line.bands > 0) {
            let y = (height * f32::from(band) / f32::from(self.line.bands)).floor() + 0.5;
            let dashes = LineDash { segments: &[3.0, 4.0], offset: 0 };
            let stroke = Stroke { line_dash: dashes, ..Stroke::default().with_color(self.t.line) };
            frame.stroke(&Path::line(at(0.0, y), at(width, y)), stroke);
        }
        let values = match self.line.values.as_slice() {
            [] => vec![0.0; 2],
            [one] => vec![*one; 2],
            many => many.to_vec(),
        };
        // What can't be drawn would end the program.
        let sound = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        let values: Vec<f32> = values.into_iter().map(sound).collect();
        let highest = || values.iter().copied().fold(0.0, f32::max) * 1.3;
        let top = self.line.most.unwrap_or_else(highest);
        let points: Vec<Point> = values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let up = if top > 0.0 { v / top } else { 0.0 };
                at(width * i as f32 / (values.len() - 1) as f32, height * (1.0 - up))
            })
            .collect();
        let through = |p: &mut canvas::path::Builder| points.iter().for_each(|&point| p.line_to(point));
        let area = Path::new(|p| {
            p.move_to(at(0.0, height));
            through(p);
            p.line_to(at(width, height));
            p.close();
        });
        frame.fill(&area, self.t.soft);
        let line = Path::new(|p| {
            p.move_to(points[0]);
            through(p);
        });
        frame.stroke(&line, Stroke::default().with_color(self.t.accent).with_width(1.6));
        if let (true, Some(last)) = (self.line.dot, points.last()) {
            frame.fill(&Path::circle(*last, DOT / 2.0), self.t.accent);
        }
        vec![frame.into_geometry()]
    }
}

const DOT: f32 = 7.0;

struct Ring {
    part: f32,
    t: Tokens,
}

impl<M> canvas::Program<M> for Ring {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        repaint_all(&mut frame, std::iter::once(self.part));
        let (center, radius) = (frame.center(), bounds.width / 2.0 - 8.0);
        let stroke = Stroke { line_cap: LineCap::Round, ..Stroke::default().with_width(12.0) };
        frame.stroke(&Path::circle(center, radius), stroke.with_color(self.t.edge));
        if self.part >= 1.0 {
            frame.stroke(&Path::circle(center, radius), stroke.with_color(self.t.accent));
        } else if self.part > 0.0 {
            let start = -std::f32::consts::FRAC_PI_2;
            let arc = canvas::path::Arc {
                center,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + std::f32::consts::TAU * self.part),
            };
            frame.stroke(&Path::new(|p| p.arc(arc)), stroke.with_color(self.t.accent));
        }
        vec![frame.into_geometry()]
    }
}

/// Track and handle of a slider.
pub(crate) struct Track {
    pub part: f32,
    pub t: Tokens,
}

impl<M> canvas::Program<M> for Track {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        const HANDLE: f32 = 16.0;
        let mut frame = Frame::new(renderer, bounds.size());
        repaint_all(&mut frame, std::iter::once(self.part));
        let middle = bounds.height / 2.0;
        let mut rail = |width: f32, color: Color| {
            let from = Point::new(0.0, middle - 2.0);
            frame.fill(&Path::rounded_rectangle(from, Size::new(width, 4.0), 2.0.into()), color);
        };
        let x = HANDLE / 2.0 + (bounds.width - HANDLE) * self.part;
        rail(bounds.width, self.t.edge);
        rail(x, self.t.accent);
        for (radius, color) in [(9.0, self.t.fg), (8.0, self.t.panel), (4.0, self.t.fg)] {
            frame.fill(&Path::circle(Point::new(x, middle), radius), color);
        }
        vec![frame.into_geometry()]
    }
}

impl Ui {
    pub fn chart<'a, M: 'a>(self, line: Line, height: f32) -> Element<'a, M> {
        Canvas::new(Chart { line, t: self.t }).width(Length::Fill).height(height).into()
    }

    /// The percentage in the exact centre of a ring, with two short lines below it.
    pub fn ring<'a, M: 'a>(self, percent: Option<u8>, below: [String; 2]) -> Element<'a, M> {
        use crate::ui::Kind;
        use iced::widget::{column, container};
        let part = f32::from(percent.unwrap_or(0)) / 100.0;
        let [first, second] = below;
        let words = column![
            self.percent_in_ring(percent),
            container(self.text(first, Kind::Small, self.t.fg)).padding(iced::Padding::default().top(8.0)),
            self.text(second, Kind::Micro, self.t.fg_3),
        ];
        let ring = Canvas::new(Ring { part, t: self.t }).width(dim::RING).height(dim::RING);
        stack![ring, container(words.align_x(iced::Alignment::Center)).center(dim::RING)].into()
    }
}
