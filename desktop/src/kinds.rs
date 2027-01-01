//! What a file is, by the end of its name.
use url::Url;
use zdm_ui_kit::Icon;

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
            Self::Programs => words::PROGRAMS(),
            Self::Archives => words::ARCHIVES(),
            Self::Video => words::VIDEO(),
            Self::Music => words::MUSIC(),
            Self::Documents => words::DOCUMENTS(),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Programs => Icon::Box,
            Self::Archives => Icon::Archive,
            Self::Video => Icon::Film,
            Self::Music => Icon::Music,
            Self::Documents => Icon::File,
        }
    }

    /// The folder on the disk. It has the same name in every language: files would be in two places after a change.
    pub fn folder(self) -> &'static str {
        match self {
            Self::Programs => "Programs",
            Self::Archives => "Archives",
            Self::Video => "Video",
            Self::Music => "Music",
            Self::Documents => "Documents",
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
        "iso" | "img" => words::DISK_IMAGE(),
        _ if name.ends_with('/') => words::FOLDER(),
        _ => match Category::of(name) {
            Category::Programs => words::PROGRAM(),
            Category::Archives => words::ARCHIVE(),
            Category::Video => words::VIDEO(),
            Category::Music => words::MUSIC(),
            Category::Documents => words::DOCUMENT(),
        },
    }
}

/// A link ZDM can fetch: http or https, with a site in it. Read by the same rules as the engine and browsers.
pub fn link(words: &str) -> Option<Url> {
    let words = words.trim();
    if words.contains(|c: char| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let url = Url::parse(words).ok()?;
    let web = matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|h| !h.is_empty());
    web.then_some(url)
}

/// The site or server a link really goes to. Letters that only look like others are written out (xn--…).
pub fn host(url: &str) -> String {
    let server = || Url::parse(url).ok().filter(|u| zdm_core::remote::is_server(u.scheme()));
    link(url).or_else(server).and_then(|url| url.host_str().map(str::to_string)).unwrap_or_default()
}

/// The address of the site of a page, without the page.
pub fn site(url: &str) -> Option<String> {
    link(url).map(|url| format!("{}/", url.origin().ascii_serialization()))
}

/// The last word of a link's path, to guess what it is.
pub fn last_word(url: &str) -> String {
    link(url).and_then(|url| url.path_segments()?.next_back().map(str::to_string)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(Category::of("blender-5.0-linux-x64.tar.XZ"), Category::Archives);
        assert_eq!(Category::of("README"), Category::Documents);
        assert_eq!(kind("a.iso"), "Disk image");
    }

    #[test]
    fn the_site_is_the_one_the_engine_goes_to() {
        let sites = [
            ("https://user:pw@files.example.com:8443/a@b?c", "files.example.com"),
            ("https://example.com?x=/y", "example.com"),
            ("http://[::1]:80/a", "[::1]"),
            (r"https://bad.example\@good.example/f", "bad.example"),
            ("https://good.example@bad.example/f", "bad.example"),
            ("HTTPS://EXAMPLE.com/a.iso", "example.com"),
            ("sftp://me@nas.example:22/a", "nas.example"),
            ("https://ex\u{0430}mple.com/", "xn--exmple-4nf.com"),
        ];
        for (url, site) in sites {
            assert_eq!(host(url), site, "{url}");
        }
        let bad = [
            "",
            "https://",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "sftp://me@nas.example:22/a",
            "example.com",
            "https://a.b/c d",
            "https://good.example\n.bad.example/",
            "https://a.b/\u{0}",
        ];
        for bad in bad {
            assert!(link(bad).is_none(), "{bad:?}");
        }
        assert_eq!(last_word("https://a.b/c/film.mp4?x=y.zip"), "film.mp4");
    }
}
