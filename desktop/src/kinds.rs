//! What a file is, by the end of its name.
use crate::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Programs,
    Archives,
    Video,
    Music,
    Documents,
}

impl Category {
    pub const ALL: [Self; 5] = [Self::Programs, Self::Archives, Self::Video, Self::Music, Self::Documents];

    pub fn name(self) -> &'static str {
        match self {
            Self::Programs => words::PROGRAMS,
            Self::Archives => words::ARCHIVES,
            Self::Video => words::VIDEO,
            Self::Music => words::MUSIC,
            Self::Documents => words::DOCUMENTS,
        }
    }

    pub fn of(name: &str) -> Self {
        match end(name).as_str() {
            "exe" | "msi" | "appimage" | "dmg" | "pkg" | "deb" | "rpm" | "apk" | "iso" | "img" => {
                Self::Programs
            }
            "zip" | "xz" | "7z" | "gz" | "tgz" | "bz2" | "zst" | "rar" | "tar" => Self::Archives,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => Self::Video,
            "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" | "aac" => Self::Music,
            _ => Self::Documents,
        }
    }
}

impl std::fmt::Display for Category {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

fn end(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, end)| end.to_lowercase())
}

/// "Disk image"
pub fn kind(name: &str) -> &'static str {
    match end(name).as_str() {
        "iso" | "img" => words::DISK_IMAGE,
        _ if name.ends_with('/') => words::FOLDER,
        _ => match Category::of(name) {
            Category::Programs => words::PROGRAM,
            Category::Archives => words::ARCHIVE,
            Category::Video => words::VIDEO,
            Category::Music => words::MUSIC,
            Category::Documents => words::DOCUMENT,
        },
    }
}

/// The site a link belongs to, without a sign-in or a port.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let all = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let place = all.rsplit_once('@').map_or(all, |(_, place)| place);
    match place.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => place,
    }
}

/// A link ZDM can fetch: http or https, with a site in it.
pub fn is_link(words: &str) -> bool {
    let lower = words.to_lowercase();
    let web = lower.starts_with("https://") || lower.starts_with("http://");
    web && !host(words).is_empty() && !words.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_links() {
        assert_eq!(Category::of("blender-5.0-linux-x64.tar.XZ"), Category::Archives);
        assert_eq!(Category::of("README"), Category::Documents);
        assert_eq!(kind("a.iso"), "Disk image");
        assert_eq!(host("https://user:pw@files.example.com:8443/a@b?c"), "files.example.com");
        assert_eq!(host("https://example.com?x=/y"), "example.com");
        assert_eq!(host("http://[::1]:80/a"), "[::1]");
        assert!(is_link("HTTPS://example.com/a.iso"));
        for bad in ["", "https://", "file:///etc/passwd", "example.com", "https://a.b/c d"] {
            assert!(!is_link(bad), "{bad}");
        }
    }
}
