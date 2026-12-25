//! The whole file as small squares.
use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::widget::Tree;
use iced::advanced::{Renderer as _, Widget, mouse, renderer};
use iced::{Border, Element, Length, Rectangle, Renderer, Shadow, Size, Theme};

use crate::tokens::{Tokens, mix};
use crate::ui::Ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    Here,
    /// A connection is writing in it now.
    Arriving,
    ToCome,
}

impl Piece {
    pub(crate) fn color(self, t: Tokens) -> iced::Color {
        match self {
            Self::Here => mix(t.accent, 0.48, t.panel),
            Self::Arriving => t.fg,
            Self::ToCome => t.edge,
        }
    }
}

const GAP: f32 = 3.0;

struct Pieces {
    columns: u16,
    pieces: Vec<Piece>,
    t: Tokens,
}

impl Pieces {
    /// Width of a square and the way from one to the next.
    fn side(&self, width: f32) -> (f32, f32) {
        let side = (width - GAP * f32::from(self.columns - 1)).max(0.0) / f32::from(self.columns);
        (side, side + GAP)
    }
}

impl<M> Widget<M, Theme, Renderer> for Pieces {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &Limits) -> Node {
        let width = limits.max().width;
        let rows = self.pieces.len().div_ceil(usize::from(self.columns)) as f32;
        let height = rows * self.side(width).1 - GAP;
        Node::new(Size::new(width, height.max(0.0)))
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let place = layout.bounds();
        let (side, step) = self.side(place.width);
        for (i, piece) in self.pieces.iter().enumerate() {
            let columns = usize::from(self.columns);
            let bounds = Rectangle {
                x: place.x + step * (i % columns) as f32,
                y: place.y + step * (i / columns) as f32,
                width: side,
                height: side,
            };
            let border = Border::default().rounded(2.0);
            let square = renderer::Quad { bounds, border, shadow: Shadow::default(), snap: false };
            renderer.fill_quad(square, piece.color(self.t));
        }
    }
}

impl Ui {
    /// One square, to explain the colours.
    pub fn piece<'a, M: 'a>(self, piece: Piece) -> Element<'a, M> {
        let ink = piece.color(self.t);
        iced::widget::container(iced::widget::Space::new().width(9).height(9))
            .style(move |_| iced::widget::container::background(ink).border(Border::default().rounded(3)))
            .into()
    }

    pub fn pieces<'a, M: 'a>(self, columns: u16, pieces: Vec<Piece>) -> Element<'a, M> {
        Element::new(Pieces { columns: columns.max(1), pieces, t: self.t })
    }
}
