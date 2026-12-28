//! The icons of the design, drawn as vectors in one colour, and the logo.
use std::sync::OnceLock;

use iced::widget::svg::Handle;
use iced::{Color, Element};

use crate::crisp::Crisp;

macro_rules! icons {
    ($($name:ident $key:literal $path:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon { $($name),* }

        impl Icon {
            pub const ALL: &[Self] = &[$(Self::$name),*];
            const DRAWN: &[(&str, &str)] = &[$(($key, $path)),*];
        }
    };
}

// The words in between are the names in `design/source/kit.py`.
icons! {
    Archive "zip" "M6 3h12v18H6zM12 3v2M12 7v2M12 11v2M10 15h4v3h-4z",
    Arrow "right" "M9 6l6 6-6 6",
    ArrowLeft "left" "M15 6l-6 6 6 6",
    Box "box" "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8",
    Calendar "cal" "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4",
    Check "check" "M5 12.500l4.500 4.500L19 7.500",
    Close "x" "M6 6l12 12M18 6L6 18",
    Copy "copy" "M9 9h11v11H9zM5 15H4V4h11v1",
    Disk "disk" "M4 14h16v5H4zM4 14l3-9h10l3 9M16 16.500h.01",
    DockBottom "dockb" "M4 5h16v14H4zM4 13h16M7 16h4",
    DockSide "dockr" "M4 5h16v14H4zM14 5v14M16.500 9h1M16.500 12h1",
    Down "down" "M6 9l6 6 6-6",
    Download "dl" "M12 4v11M7 11l5 5 5-5M5 20h14",
    File "file" "M6 3h8l5 5v13H6zM14 3v5h5",
    Film "film" "M4 5h16v14H4zM8 5v14M16 5v14M4 10h4M4 14h4M16 10h4M16 14h4",
    Folder "folder" "M3 6h6l2 2h10v11H3z",
    Gear "gear" "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6M19 12l2-1-1-3-2 .3-1.300-1.300.3-2-3-1-1 2h-2l-1-2-3 1 .3 2L6 8.300 4 8l-1 3 2 1v2l-2 1 1 3 2-.3L7.300 19l-.3 2 3 1 1-2h2l1 2 3-1-.3-2 1.300-1.300 2 .3 1-3-2-1z",
    Info "info" "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18M12 11v5M12 8h.01",
    Link "link" "M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1",
    Globe "globe" "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18",
    List "list" "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01",
    Maximise "max" "M5 5h14v14H5z",
    Minus "minus" "M5 12h14",
    More "more" "M4 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M11 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0M18 12a1 1 0 1 0 2 0a1 1 0 1 0-2 0",
    Music "music" "M9 18V6l10-2v12M9 18a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0M19 16a2.500 2.500 0 1 1-5 0 2.500 2.500 0 0 1 5 0",
    Open "out" "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
    Pause "pause" "M8 5v14M16 5v14",
    Play "play" "M7 5l12 7-12 7z",
    Plus "plus" "M12 5v14M5 12h14",
    Pulse "pulse" "M3 12h4l3-8 4 16 3-8h4",
    Refresh "refresh" "M20 11a8 8 0 0 0-14-4L4 9M4 4v5h5M4 13a8 8 0 0 0 14 4l2-2M20 20v-5h-5",
    Search "search" "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14M16 16l5 5",
    Shield "shield" "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6z",
    Edit "edit" "M4 20h4L19 9l-4-4L4 16z",
    Timer "timer" "M12 8v5l3 2M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16M9 2h6",
    Trash "trash" "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13",
    Warn "warn" "M12 4l9.500 16h-19zM12 10v4M12 17h.01",
    Server "server" "M4 4h16v7H4zM4 13h16v7H4zM8 7.500h.01M8 16.500h.01",
    Key "key" "M3 7h18v10H3zM7 11h.01M11 11h.01M15 11h.01M8 14h8",
    Power "power" "M12 3v9M7 6a8 8 0 1 0 10 0",
    Lock "lock" "M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3",
    Up "up" "M6 15l6-6 6 6",
    Upload "ul" "M12 16V5M7 9l5-5 5 5M5 20h14",
    User "user" "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8M4 21c0-5 4-7 8-7s8 2 8 7",
    Wifi "wifi" "M3 9c5-5 13-5 18 0M6 13c3-3 9-3 12 0M9 16.500c2-2 4-2 6 0M12 20h.01",
}

/// One icon in one colour.
pub fn icon<'a, M: 'a>(icon: Icon, px: f32, color: Color) -> Element<'a, M> {
    static HANDLES: OnceLock<Vec<Handle>> = OnceLock::new();
    let handles = HANDLES.get_or_init(|| {
        Icon::DRAWN
            .iter()
            .map(|(_, path)| {
                Handle::from_memory(
                    format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="white" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
                    )
                    .into_bytes(),
                )
            })
            .collect()
    });
    Crisp::new(handles[icon as usize].clone(), px).color(color).into()
}

pub fn logo<'a, M: 'a>(px: f32) -> Element<'a, M> {
    static HANDLE: OnceLock<Handle> = OnceLock::new();
    let handle = HANDLE.get_or_init(|| Handle::from_memory(LOGO.as_bytes()));
    Crisp::new(handle.clone(), px).into()
}

const LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="1" y="1" width="22" height="22" rx="6" fill="#4A4FD0"/><path d="M7 7h10L8.5 14" stroke="#FFFFFF" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/><path d="M7 18h10" stroke="#C3C9FF" stroke-width="2.6" stroke-linecap="round"/></svg>"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_as_the_design() {
        let source = include_str!("../../design/source/kit.py");
        assert_eq!(Icon::ALL.len(), Icon::DRAWN.len());
        for (key, path) in Icon::DRAWN {
            assert!(source.contains(&format!("{key}='{path}'")), "{key} differs from the design");
        }
    }
}
