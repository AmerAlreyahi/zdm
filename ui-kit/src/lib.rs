//! Colours, type and every control, built once.
//!
//! Everything is made by [`Ui`], which holds the theme. No colour and no size is written outside of this crate.
mod buttons;
mod controls;
mod crisp;
mod cut;
mod draw;
mod field;
mod file_icon;
mod focus;
mod glow;
mod icons;
mod level;
mod mirror;
mod pieces;
mod press;
mod reveal;
mod surface;
mod swatch;
mod themes;
mod tokens;
mod ui;
mod window;

pub use buttons::Button;
pub use crisp::set_scale;
pub use cut::Shortened;
pub use draw::Line;
pub use field::{EDITOR, Field, SEARCH};
pub use focus::{Focus, Inert};
pub use glow::set_still;
pub use icons::{Icon, icon, logo};
pub use level::Level;
pub use mirror::{set_rtl, turned};
pub use pieces::Piece;
pub use press::Press;
pub use reveal::reveal;
pub use surface::{Head, MenuEntry};
pub use themes::{THEMES, Theme};
pub use tokens::{Tokens, contrast, dim, gap};
pub use ui::{Kind, Tone, Ui};
pub use window::{Folds, Mark, Nav, Shell, Twig};

use iced::Font;
use iced::font::Weight;

macro_rules! face {
    ($name:literal) => {
        include_bytes!(concat!("../../design/fonts/", $name, ".ttf"))
    };
}

/// All fonts, to be loaded at start. They are under the SIL Open Font License.
pub const FONTS: [&[u8]; 9] = [
    face!("InstrumentSerif-Regular"),
    face!("IBMPlexSans-Regular"),
    face!("IBMPlexSans-Medium"),
    face!("IBMPlexSans-SemiBold"),
    face!("IBMPlexMono-Regular"),
    face!("IBMPlexMono-Medium"),
    face!("IBMPlexSansArabic-Regular"),
    face!("IBMPlexSansArabic-Medium"),
    face!("IBMPlexSansArabic-SemiBold"),
];

pub const SANS: Font = Font::with_name("IBM Plex Sans");
const SERIF: Font = Font::with_name("Instrument Serif");

const fn sans(weight: Weight) -> Font {
    Font { weight, ..SANS }
}
