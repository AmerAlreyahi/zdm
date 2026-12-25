//! ZDM's themes. The list is made by `design/source/themes.py`; a test compares the two.

/// The colours that differ between themes. Everything else follows from them, see `Tokens`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    pub words: &'static str,
    pub light: bool,
    /// Window, sheet, card, raised, words, second words, third words, accent.
    pub colors: [u32; 8],
}

const fn theme(
    key: &'static str,
    name: &'static str,
    words: &'static str,
    light: bool,
    colors: [u32; 8],
) -> Theme {
    Theme { key, name, words, light, colors }
}

pub const THEMES: [Theme; 18] = [
    theme(
        "iris",
        "Iris",
        "ZDM’s own",
        false,
        [0x0D_0E11, 0x15_171C, 0x1B_1E24, 0x25_2932, 0xEC_EDF1, 0xB3_B7C2, 0x90_95A2, 0x9B_A6FF],
    ),
    theme(
        "sapphire",
        "Sapphire",
        "Deep blue",
        false,
        [0x07_0F1F, 0x0D_1A33, 0x12_213F, 0x1A_2C52, 0xEE_F3FC, 0xA9_B8D3, 0x8D_9DBB, 0x4C_C2FF],
    ),
    theme(
        "station",
        "Station",
        "Black and gold",
        false,
        [0x0A_0D12, 0x10_141B, 0x15_1A23, 0x1E_2430, 0xEC_E8E1, 0xA9_AFBA, 0x8E_95A2, 0xE6_C58F],
    ),
    theme(
        "emerald",
        "Emerald",
        "Dark green",
        false,
        [0x06_100D, 0x0C_1A16, 0x11_221D, 0x19_3029, 0xE8_F1EC, 0xA5_B8AF, 0x86_9B91, 0x4F_D6A0],
    ),
    theme(
        "violet",
        "Violet",
        "Ink and lilac",
        false,
        [0x0D_0A15, 0x16_1122, 0x1C_162B, 0x28_2039, 0xF0_ECF8, 0xB5_ACC8, 0x98_8EAF, 0xB9_9FFF],
    ),
    theme(
        "black",
        "Black",
        "For OLED screens",
        false,
        [0x00_0000, 0x00_0000, 0x0C_0C0D, 0x1A_1A1C, 0xFF_FFFF, 0xB8_B8BA, 0x92_9295, 0x7C_B8FF],
    ),
    theme(
        "graphite",
        "Graphite",
        "No colour at all",
        false,
        [0x0E_0F10, 0x17_181A, 0x1D_1F21, 0x29_2B2E, 0xED_EDEC, 0xB1_B3B6, 0x93_969A, 0xD5_DAE1],
    ),
    theme(
        "copper",
        "Copper",
        "Warm and dark",
        false,
        [0x11_0C09, 0x1B_1410, 0x22_1A15, 0x30_251E, 0xF3_EAE3, 0xC2_B1A4, 0xA0_8E81, 0xF0_9A6B],
    ),
    theme(
        "fjord",
        "Fjord",
        "Cold blue grey",
        false,
        [0x1B_212B, 0x22_2936, 0x29_313F, 0x34_3E4F, 0xE7_ECF3, 0xB7_C1D0, 0xA0_ACBD, 0x8F_C7DE],
    ),
    theme(
        "rose",
        "Rose",
        "Night and pink",
        false,
        [0x12_0B10, 0x1C_1219, 0x24_1820, 0x33_232E, 0xF6_EAF0, 0xC6_B0BC, 0xA5_8E9A, 0xF5_9BC0],
    ),
    theme(
        "lagoon",
        "Lagoon",
        "Deep teal",
        false,
        [0x05_1114, 0x0A_1C20, 0x0F_2429, 0x17_333A, 0xE4_F2F3, 0xA3_BBBF, 0x83_9DA1, 0x45_D0D8],
    ),
    theme(
        "cocoa",
        "Cocoa",
        "Brown and cream",
        false,
        [0x14_100D, 0x1E_1915, 0x26_201B, 0x34_2C25, 0xF2_EBDF, 0xBF_B3A4, 0xA3_9687, 0xDC_C08A],
    ),
    theme(
        "mist",
        "Mist",
        "ZDM’s own",
        true,
        [0xE9_EAEE, 0xFF_FFFF, 0xF6_F7F9, 0xEC_EDF2, 0x16_181D, 0x47_4C58, 0x5A_606D, 0x4A_4FD0],
    ),
    theme(
        "daylight",
        "Daylight",
        "White and blue",
        true,
        [0xE9_EEF6, 0xFF_FFFF, 0xF4_F7FC, 0xE6_ECF6, 0x0F_1B2E, 0x43_5069, 0x54_6078, 0x1D_5FD1],
    ),
    theme(
        "sand",
        "Sand",
        "Warm and rust",
        true,
        [0xEF_EAE1, 0xFB_F8F2, 0xF5_F0E7, 0xEA_E3D6, 0x23_1D14, 0x5A_5040, 0x67_5C4A, 0x94_3E0B],
    ),
    theme(
        "paper",
        "Paper",
        "Grey and bronze",
        true,
        [0xF1_F2F4, 0xFF_FFFF, 0xF7_F8FA, 0xEC_EEF1, 0x14_171D, 0x4B_5261, 0x5C_636F, 0x7D_5210],
    ),
    theme(
        "mint",
        "Mint",
        "Fresh green",
        true,
        [0xE4_EFEA, 0xFC_FEFD, 0xF2_F8F5, 0xE3_EEE9, 0x10_211A, 0x40_574D, 0x50_665C, 0x0B_6E55],
    ),
    theme(
        "blush",
        "Blush",
        "Soft pink",
        true,
        [0xF4_E9ED, 0xFF_FCFD, 0xFA_F2F5, 0xF1_E4E9, 0x27_151D, 0x5F_4852, 0x6D_5560, 0xA8_2C5F],
    ),
];

impl Theme {
    pub fn find(key: &str) -> Option<&'static Self> {
        THEMES.iter().find(|t| t.key == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(row[..3], [theme.key, theme.name, theme.words]);
            assert_eq!(row[3] == "1", theme.light, "{}", theme.key);
            let colors: Vec<u32> = row[4..].iter().map(|c| u32::from_str_radix(c, 16).unwrap()).collect();
            assert_eq!(colors, theme.colors, "{}", theme.key);
        }
    }
}
