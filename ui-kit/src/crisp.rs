//! Small pictures on whole pixels of the screen. The graphics card rounds both edges of a picture on their own,
//! so one that begins at half a pixel became a pixel too narrow, and thin lines vanished: a plus lost its bar.
use std::sync::atomic::{AtomicU32, Ordering};

use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::svg::{Handle, Renderer as _, Svg};
use iced::advanced::widget::Tree;
use iced::advanced::{Widget, mouse, renderer};
use iced::{Color, Element, Length, Rectangle, Renderer, Size, Theme};

// ponytail: one scale for the whole program; needs one for each window when there is a second one.
static SCALE: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

/// Pixels of the screen for one of ours. The window tells it when it opens and when it moves to another screen.
pub fn set_scale(scale: f32) {
    if scale.is_finite() && scale > 0.0 {
        SCALE.store(scale.to_bits(), Ordering::Relaxed);
    }
}

pub(crate) struct Crisp {
    handle: Handle,
    px: f32,
    color: Option<Color>,
    /// In the colour of the words around it.
    inked: bool,
}

impl Crisp {
    pub(crate) fn new(handle: Handle, px: f32) -> Self {
        Self { handle, px, color: None, inked: false }
    }

    /// Without one it takes the colour of the words around it.
    pub(crate) fn color(mut self, color: Option<Color>) -> Self {
        (self.color, self.inked) = (color, color.is_none());
        self
    }
}

/// The nearest place that begins and ends between two pixels.
fn on_pixels(place: Rectangle, scale: f32) -> Rectangle {
    let whole = |x: f32| (x * scale + 0.5).floor() / scale;
    // A trace smaller, or rounding could ask for a picture with one more pixel.
    let size = |x: f32| ((x * scale).round().max(1.0) - 0.002) / scale;
    Rectangle { x: whole(place.x), y: whole(place.y), width: size(place.width), height: size(place.height) }
}

impl<M> Widget<M, Theme, Renderer> for Crisp {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.px), Length::Fixed(self.px))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &Limits) -> Node {
        let side = Length::Fixed(self.px);
        Node::new(limits.resolve(side, side, Size::ZERO))
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let place = on_pixels(layout.bounds(), f32::from_bits(SCALE.load(Ordering::Relaxed)));
        let mut picture = Svg::new(self.handle.clone());
        picture.color = if self.inked { Some(style.text_color) } else { self.color };
        // One pixel of room, so that the last line isn't cut.
        if let Some(seen) = place.expand(1.0).intersection(&viewport.expand(1.0)) {
            renderer.draw_svg(picture, place, seen);
        }
    }
}

impl<'a, M: 'a> From<Crisp> for Element<'a, M> {
    fn from(crisp: Crisp) -> Self {
        Element::new(crisp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_gets_all_its_pixels() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for step in 0..40_u8 {
                let at = 100.0 + f32::from(step) * 0.1;
                let place = Rectangle { x: at, y: at, width: 15.0, height: 15.0 };
                let new = on_pixels(place, scale);
                // What the graphics card does with it.
                let (first, end) = ((new.x * scale).round(), ((new.x + new.width) * scale).round());
                assert!((end - first - (15.0 * scale).round()).abs() < 0.01, "{at} at {scale}");
                assert!(((new.width * scale).ceil() - (end - first)).abs() < 0.01, "{at} at {scale}");
                assert!((new.x - at).abs() * scale <= 0.51, "it hardly moves");
            }
        }
    }
}
