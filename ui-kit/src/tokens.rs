//! Colours of a theme with their meaning, and the sizes of the design.
use iced::Color;

use crate::themes::Theme;

/// Every colour the window uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    pub light: bool,
    pub bg: Color,
    pub panel: Color,
    pub card: Color,
    pub raised: Color,
    /// Behind text fields and choices.
    pub sunk: Color,
    pub hover: Color,
    pub line: Color,
    /// A stronger line, around controls.
    pub edge: Color,
    pub fg: Color,
    pub fg_2: Color,
    pub fg_3: Color,
    pub accent: Color,
    pub soft: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub primary: Color,
    pub on_primary: Color,
}

pub(crate) fn hex(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::from_rgb8(r, g, b)
}

impl From<&Theme> for Tokens {
    fn from(theme: &Theme) -> Self {
        let [bg, panel, card, raised, fg, fg_2, fg_3, accent] = theme.colors.map(hex);
        let light = theme.light;
        let pick = |day: f32, night: f32| if light { day } else { night };
        let veil = |alpha: f32| if light { hex(0x16_181D) } else { Color::WHITE }.scale_alpha(alpha);
        let [good, warn, bad] =
            if light { [0x0B_6243, 0x85_4206, 0xA3_2A36] } else { [0x5A_D4A3, 0xF0_A35E, 0xEF_7B84] }
                .map(hex);
        Self {
            light,
            bg,
            panel,
            card,
            raised,
            sunk: if light { raised } else { bg },
            hover: veil(0.05),
            line: veil(pick(0.09, 0.08)),
            edge: veil(pick(0.18, 0.16)),
            fg,
            fg_2,
            fg_3,
            accent,
            soft: accent.scale_alpha(pick(0.12, 0.16)),
            good,
            warn,
            bad,
            primary: fg,
            on_primary: if light { panel } else { bg },
        }
    }
}

/// `part` of one solid colour on top of another.
pub(crate) fn mix(top: Color, part: f32, under: Color) -> Color {
    let one = |a: f32, b: f32| a * part + b * (1.0 - part);
    Color::from_rgb(one(top.r, under.r), one(top.g, under.g), one(top.b, under.b))
}

/// WCAG contrast of two solid colours.
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.relative_luminance(), b.relative_luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Round corners of everything that is a box: the sheet, cards, controls and dialogs.
pub(crate) const RADIUS: f32 = 12.0;
/// The corners of something that lies in such a box, this far from its edge.
pub(crate) const fn inside(far: f32) -> f32 {
    RADIUS - far
}

/// Space between things.
pub mod gap {
    pub const NONE: f32 = 0.0;
    /// Rows of the list.
    pub const HAIR: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 6.0;
    pub const M: f32 = 10.0;
    /// Between a picture and its name.
    pub const NAME: f32 = 11.0;
    pub const L: f32 = 12.0;
    pub const XL: f32 = 14.0;
    /// Between the parts of a page.
    pub const PAGE: f32 = 16.0;
    pub const WIDE: f32 = 30.0;
    /// Inside of a card, and above a first line of small buttons.
    pub const CARD: f32 = 21.0;
    pub const CARD_LOW: f32 = 19.0;
    pub const CARD_HIGH: f32 = 13.0;
    pub const CARD_WIDE: f32 = 24.0;
    /// Around the ring.
    pub const TRIO: f32 = 40.0;
}

/// Sizes that a page has to know.
pub mod dim {
    pub const TOP_BAR: f32 = 68.0;
    pub const SIDEBAR: f32 = 232.0;
    pub const SUMMARY: f32 = 336.0;
    /// The left half of the summary at the bottom.
    pub const SUMMARY_HEAD: f32 = 330.0;
    pub const RING: f32 = 228.0;
    pub const FIND: f32 = 230.0;
    pub const FIND_SMALL: f32 = 150.0;
    pub const CONTROL: f32 = 34.0;
    pub const SMALL_CONTROL: f32 = 30.0;
    pub const ROW: f32 = 58.0;
    pub const DIALOG: f32 = 600.0;
    pub const WIDE_DIALOG: f32 = 640.0;
    /// A field for several lines, and the list of what was found in it.
    pub const EDITOR: f32 = 88.0;
    pub const MANY: f32 = 262.0;
    pub const SMALL_DIALOG: f32 = 480.0;
    pub const CHART: f32 = 150.0;
    pub const TABLE_HEAD: f32 = 21.0;
    /// Places for figures at the end of a line.
    pub const PERCENT: f32 = 32.0;
    pub const PART_NUMBER: f32 = 12.0;
    pub const PART_SPEED: f32 = 56.0;
    pub const PART_LINE: f32 = 24.0;
    pub const RANGE: f32 = 84.0;
    pub const LANE_SPEED: f32 = 64.0;
    /// One line of the details, and one of a list of choices.
    /// What a tab may take below the list in a small window.
    pub const LOW_TAB: f32 = 178.0;
    pub const FACT: f32 = 32.0;
    pub const ITEM: f32 = 52.0;
    /// The names on the left of the settings.
    pub const SECTION: f32 = 226.0;
    /// A slider in the settings, the number beside it, and a field for a number.
    pub const SETTING: f32 = 210.0;
    pub const NUMBER: f32 = 22.0;
    pub const SHORT_FIELD: f32 = 100.0;
    /// Name of a line in the details.
    pub const LABEL: f32 = 92.0;
    /// Icons: in a control, beside words, in a row, of the summary, of a page.
    pub const ICON: f32 = 15.0;
    pub const ICON_S: f32 = 14.0;
    pub const FILE: f32 = 34.0;
    pub const FILE_M: f32 = 36.0;
    pub const FILE_L: f32 = 44.0;
    pub const FILE_XL: f32 = 56.0;
    /// Below this the summary can't stand beside the list.
    pub const NARROW: f32 = 1060.0;
    /// In a lower window than this a full page scrolls as a whole, with a list of this height in it.
    pub const LOW: f32 = 720.0;
    pub const LOW_TABLE: f32 = 260.0;
    pub const WINDOW: (f32, f32) = (1280.0, 820.0);
    pub const LEAST_WINDOW: (f32, f32) = (980.0, 600.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::THEMES;

    #[test]
    fn words_can_be_read_in_every_theme() {
        for theme in &THEMES {
            let t = Tokens::from(theme);
            for ground in [t.bg, t.panel, t.card] {
                for ink in [t.fg, t.fg_2, t.fg_3, t.accent, t.good, t.warn, t.bad] {
                    assert!(contrast(ink, ground) >= 4.5, "{}: {ink:?} on {ground:?}", theme.key);
                }
            }
            assert!(contrast(t.on_primary, t.primary) >= 4.5, "{}", theme.key);
            // Where the soft gradient is strongest.
            for part in crate::window::run(t.light) {
                for ink in [t.fg, t.fg_2, t.fg_3] {
                    assert!(
                        contrast(ink, mix(t.accent, part, t.bg)) >= 4.5,
                        "{}: {ink:?} at {part}",
                        theme.key
                    );
                }
            }
        }
    }
}
