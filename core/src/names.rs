//! File names that are safe on Windows, macOS and Linux, and never taken twice.
use std::path::Path;

pub(crate) const PART_SUFFIX: &str = ".zdmpart";
/// Most systems allow 255 bytes; the part file needs its suffix too.
const MAX: usize = 255 - PART_SUFFIX.len();

/// One plain file name out of whatever a site or a person sent. It can't leave its folder.
pub fn safe(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            // Direction marks can make "exe.txt" read as "txt.exe".
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    // A leading dot would hide the file, or name the folder above.
    let trimmed = trim(cleaned.trim_start_matches(['.', ' ']));
    if trimmed.is_empty() {
        return "download".into();
    }
    let name = if reserved(trimmed) { format!("_{trimmed}") } else { trimmed.into() };
    with_suffix(&name, "")
}

fn trim(s: &str) -> &str {
    s.trim_end_matches(['.', ' '])
}

/// Windows keeps these for devices, with any extension.
fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return true;
    }
    let digit = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT"));
    digit.is_some_and(|d| d.chars().count() == 1 && "0123456789¹²³".contains(d))
}

/// `name` with `suffix` before its extension, cut to fit and keeping the extension.
fn with_suffix(name: &str, suffix: &str) -> String {
    let dot = name.rfind('.').filter(|&i| i > 0 && name.len() - i <= 32);
    // `x.tar.gz` has an extension in two parts.
    let dot = dot.map(|i| name[..i].strip_suffix(".tar").filter(|s| !s.is_empty()).map_or(i, str::len));
    let (stem, ext) = name.split_at(dot.unwrap_or(name.len()));
    let mut end = stem.len().min(MAX - ext.len() - suffix.len());
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let cut = if end < stem.len() { trim(&stem[..end]) } else { stem };
    format!("{cut}{suffix}{ext}")
}

/// The first of `name`, `name (2)`, `name (3)`… that nothing on disk or in the list has.
pub(crate) fn unique(folder: &Path, name: &str, taken: impl Fn(&Path) -> bool) -> String {
    let free = |candidate: &str| {
        let path = folder.join(candidate);
        let mut part = path.clone().into_os_string();
        part.push(PART_SUFFIX);
        // symlink_metadata also sees a link that points nowhere.
        path.symlink_metadata().is_err() && Path::new(&part).symlink_metadata().is_err() && !taken(&path)
    };
    if free(name) {
        return name.into();
    }
    let mut n = 2u64;
    loop {
        let candidate = with_suffix(name, &format!(" ({n})"));
        if free(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Whether `name` is `wanted`, or what [`unique`] made of it: `name (2)`.
pub(crate) fn is_or_follows(name: &str, wanted: &str) -> bool {
    let (name, wanted) = (name.to_lowercase(), wanted.to_lowercase());
    // Only the numbers in the name can be the one that was added.
    let numbers = name.split(" (").skip(1).filter_map(|piece| piece.split_once(')')?.0.parse::<u64>().ok());
    name == wanted || numbers.filter(|n| *n > 1).any(|n| with_suffix(&wanted, &format!(" ({n})")) == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z04_names_are_safe_everywhere() {
        let table = [
            ("file.iso", "file.iso"),
            ("../../etc/passwd", "_.._etc_passwd"),
            ("..\\..\\boot.ini", "_.._boot.ini"),
            ("/absolute", "_absolute"),
            ("C:\\x", "C__x"),
            ("\\\\host\\share\\x", "__host_share_x"),
            ("..", "download"),
            (".", "download"),
            ("", "download"),
            ("   ", "download"),
            (".hidden", "hidden"),
            ("a\0b\nc\x7f", "a_b_c_"),
            ("what?*<>|\".txt", "what______.txt"),
            ("trailing. . .", "trailing"),
            ("CON", "_CON"),
            ("con.txt", "_con.txt"),
            ("Lpt9 .tar.gz", "_Lpt9 .tar.gz"),
            ("COM10", "COM10"),
            ("console.log", "console.log"),
            ("gpj\u{202e}exe.jpg", "gpj_exe.jpg"),
            ("تقرير.pdf", "تقرير.pdf"),
        ];
        for (raw, want) in table {
            assert_eq!(safe(raw), want, "{raw:?}");
        }
        for long in ["é".repeat(300) + ".iso", "a".repeat(400), format!("x.{}", "y".repeat(400))] {
            let name = safe(&long);
            assert!(name.len() <= MAX, "{}", name.len());
            assert!(with_suffix(&name, " (999)").len() <= MAX);
        }
        for (name, second) in [
            ("a.zip", "a (2).zip"),
            ("linux-1.90.tar.xz", "linux-1.90 (2).tar.xz"),
            (".tar.gz", ".tar (2).gz"),
            ("a", "a (2)"),
        ] {
            assert_eq!(with_suffix(name, " (2)"), second);
        }
        assert!(safe(&("é".repeat(300) + ".iso")).ends_with(".iso"));
    }

    #[test]
    fn z70_a_second_copy_is_known_by_its_name() {
        for (name, wanted, is) in [
            ("a.iso", "a.iso", true),
            ("A.ISO", "a.iso", true),
            ("a (2).iso", "a.iso", true),
            ("a (12).tar.gz", "a.tar.gz", true),
            ("a (2) (3).iso", "a (2).iso", true),
            ("a (1).iso", "a.iso", false),
            ("a (x).iso", "a.iso", false),
            ("a (2).iso", "b.iso", false),
            ("a.iso", "a (2).iso", false),
        ] {
            assert_eq!(is_or_follows(name, wanted), is, "{name} {wanted}");
        }
    }
}
