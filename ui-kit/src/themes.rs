//! ZDM's themes. The list is made by `design/source/themes.py`; a test compares the two.

/// The colours that differ between themes. Everything else follows from them, see `Tokens`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    pub light: bool,
    /// Window, sheet, card, raised, words, second words, third words, accent.
    pub colors: [u32; 8],
}

const fn theme(key: &'static str, name: &'static str, light: bool, colors: [u32; 8]) -> Theme {
    Theme { key, name, light, colors }
}

pub const THEMES: [Theme; 9] = [
    theme(
        "iris",
        "Iris",
        false,
        [0x0D_0E11, 0x15_171C, 0x1B_1E24, 0x25_2932, 0xEC_EDF1, 0xB3_B7C2, 0x90_95A2, 0x9B_A6FF],
    ),
    theme(
        "sapphire",
        "Sapphire",
        false,
        [0x07_0F1F, 0x0D_1A33, 0x12_213F, 0x1A_2C52, 0xEE_F3FC, 0xA9_B8D3, 0x8D_9DBB, 0x4C_C2FF],
    ),
    theme(
        "emerald",
        "Emerald",
        false,
        [0x06_100D, 0x0C_1A16, 0x11_221D, 0x19_3029, 0xE8_F1EC, 0xA5_B8AF, 0x86_9B91, 0x4F_D6A0],
    ),
    theme(
        "graphite",
        "Graphite",
        false,
        [0x0E_0F10, 0x17_181A, 0x1D_1F21, 0x29_2B2E, 0xED_EDEC, 0xB1_B3B6, 0x93_969A, 0xD5_DAE1],
    ),
    theme(
        "copper",
        "Copper",
        false,
        [0x11_0C09, 0x1B_1410, 0x22_1A15, 0x30_251E, 0xF3_EAE3, 0xC2_B1A4, 0xA0_8E81, 0xF0_9A6B],
    ),
    theme(
        "rose",
        "Rose",
        false,
        [0x12_0B10, 0x1C_1219, 0x24_1820, 0x33_232E, 0xF6_EAF0, 0xC6_B0BC, 0xA5_8E9A, 0xF5_9BC0],
    ),
    theme(
        "mist",
        "Mist",
        true,
        [0xE9_EAEE, 0xFF_FFFF, 0xF6_F7F9, 0xEC_EDF2, 0x16_181D, 0x47_4C58, 0x5A_606D, 0x4A_4FD0],
    ),
    theme(
        "sand",
        "Sand",
        true,
        [0xEF_EAE1, 0xFB_F8F2, 0xF5_F0E7, 0xEA_E3D6, 0x23_1D14, 0x5A_5040, 0x67_5C4A, 0x94_3E0B],
    ),
    theme(
        "mint",
        "Mint",
        true,
        [0xE4_EFEA, 0xFC_FEFD, 0xF2_F8F5, 0xE3_EEE9, 0x10_211A, 0x40_574D, 0x50_665C, 0x0B_6E55],
    ),
];

/// Themes that ZDM had once, each with the one that comes nearest.
const GONE: [(&str, &str); 9] = [
    ("station", "graphite"),
    ("violet", "iris"),
    ("black", "graphite"),
    ("fjord", "sapphire"),
    ("lagoon", "emerald"),
    ("cocoa", "copper"),
    ("daylight", "mist"),
    ("paper", "mist"),
    ("blush", "sand"),
];

impl Theme {
    pub fn find(key: &str) -> Option<&'static Self> {
        let key = GONE.iter().find(|(gone, _)| *gone == key).map_or(key, |(_, near)| near);
        THEMES.iter().find(|t| t.key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_that_is_gone_leads_to_one_that_is_there() {
        for (gone, near) in GONE {
            assert!(THEMES.iter().all(|t| t.key != gone), "{gone}");
            assert_eq!(Theme::find(gone).map(|t| t.key), Some(near));
        }
    }

    /// Reads the lines `('iris','Iris','words',0,'0D0E11',...)` of the design's own list.
    #[test]
    fn same_as_the_design() {
        let source = include_str!("../../design/source/themes.py");
        let list = source.split("T=[").nth(1).and_then(|s| s.split(")]").next()).unwrap();
        let rows: Vec<Vec<&str>> = list
            .split("),")
            .map(|line| {
                line.trim().trim_start_matches('(').split(',').map(|v| v.trim_matches('\'')).collect()
            })
            .collect();
        assert_eq!(rows.len(), THEMES.len());
        for (row, theme) in rows.iter().zip(&THEMES) {
            assert_eq!(row[..2], [theme.key, theme.name]);
            assert_eq!(row[3] == "1", theme.light, "{}", theme.key);
            let colors: Vec<u32> = row[4..].iter().map(|c| u32::from_str_radix(c, 16).unwrap()).collect();
            assert_eq!(colors, theme.colors, "{}", theme.key);
        }
    }
}
