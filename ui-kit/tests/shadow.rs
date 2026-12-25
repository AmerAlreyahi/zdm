//! Guards the fix in vendor/iced_tiny_skia: redrawing a small part must not darken the rest.
use iced::advanced::Renderer as _;
use iced::advanced::graphics::Viewport;
use iced::advanced::renderer::Quad;
use iced::{Color, Font, Rectangle, Shadow, Size, Vector};
use iced_tiny_skia::{Renderer, core};
use tiny_skia::{Mask, Pixmap};

#[test]
fn a_shadow_stays_inside_what_is_redrawn() {
    let size = Size::new(200, 200);
    let mut renderer = Renderer::new(Font::DEFAULT, core::Pixels(16.0));
    renderer.reset(Rectangle::with_size(Size::new(200.0, 200.0)));
    let shadow = Shadow { color: Color::BLACK, offset: Vector::ZERO, blur_radius: 30.0 };
    let bounds = Rectangle { x: 50.0, y: 50.0, width: 100.0, height: 100.0 };
    renderer.fill_quad(Quad { bounds, shadow, ..Quad::default() }, Color::WHITE);

    let viewport = Viewport::with_physical_size(size, 1.0);
    let (mut pixels, mut mask) = (Pixmap::new(200, 200).unwrap(), Mask::new(200, 200).unwrap());
    let mut draw = |damage: Rectangle| {
        renderer.draw(&mut pixels.as_mut(), &mut mask, &viewport, &[damage], Color::WHITE);
        pixels.data().to_vec()
    };
    let whole = draw(Rectangle::with_size(Size::new(200.0, 200.0)));
    for _ in 0..5 {
        assert!(whole == draw(Rectangle { x: 90.0, y: 90.0, width: 20.0, height: 20.0 }));
    }
}
