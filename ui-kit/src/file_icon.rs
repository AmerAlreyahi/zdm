//! Pictures of files by their type, for when the system has no icon of its own.
use iced::widget::svg::Handle;
use iced::widget::{container, stack, text};
use iced::{Color, Element, Padding, font::Weight};

use crate::crisp::Crisp;
use crate::sans;
use crate::tokens::{hex, mix};
use crate::ui::Ui;

const BLUE: u32 = 0x8F_B4FF;
const YELLOW: u32 = 0xF2_C063;
const RED: u32 = 0xF0_8A84;
const PURPLE: u32 = 0xC9_A3F5;
const ORANGE: u32 = 0xF0_A07A;
const GREEN: u32 = 0x8C_CFAE;
const GREY: u32 = 0xA9_B1BE;

/// Colour and word of a sheet of paper with a label.
fn sheet(end: &str) -> (u32, String) {
    let color = match end {
        "iso" | "img" | "docx" | "doc" | "odt" | "css" => BLUE,
        "zip" | "xz" | "7z" | "gz" | "rar" | "tar" | "bz2" | "zst" => YELLOW,
        "pdf" => RED,
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => PURPLE,
        "html" | "htm" => ORANGE,
        "xml" | "tif" | "webp" | "png" | "jpg" | "jpeg" | "xlsx" | "ods" => GREEN,
        _ => GREY,
    };
    let word = if end.is_empty() { "FILE".to_string() } else { end.to_uppercase().chars().take(4).collect() };
    (color, word)
}

fn film(name: &str) -> String {
    let (ground, b, c) = [
        ("#12243F", "#3E7CC4", "#BFE3FF"),
        ("#24163C", "#7A5BC7", "#9FF0C8"),
        ("#3A2016", "#C77B4A", "#FFE0B0"),
    ][name.chars().map(|c| c as usize).sum::<usize>() % 3];
    let art = match b {
        "#3E7CC4" => format!(
            r#"<circle cx="21" cy="25" r="15" fill="{b}"/><path d="M12 22q6-7 13-3t9 0v15H10z" fill="{c}" fill-opacity=".55"/>"#
        ),
        "#7A5BC7" => format!(
            r##"<path d="M0 22Q9 6 17 15T34 8V18Q24 24 17 20T0 28z" fill="{c}" fill-opacity=".7"/><path d="M0 30l9-8 8 6 9-9 8 8v7H0z" fill="#0D0A18"/>"##
        ),
        _ => format!(
            r#"<circle cx="23" cy="13" r="6" fill="{c}"/><path d="M0 34V24l10-6 9 7 15-6v15z" fill="{b}"/>"#
        ),
    };
    format!(
        r##"<clipPath id="v"><rect width="34" height="34" rx="8"/></clipPath><g clip-path="url(#v)"><rect width="34" height="34" fill="{ground}"/>{art}<path d="M14 12.5v9l7.5-4.500z" fill="#fff" fill-opacity=".95"/></g>"##
    )
}

const FOLDER: &str = r##"<path d="M3 9a3 3 0 0 1 3-3h7l3 4h12a3 3 0 0 1 3 3v2H3z" fill="#D9A441"/><path d="M3 13h28v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3z" fill="#F2C063"/>"##;
const PROGRAM: &str = r##"<rect width="34" height="34" rx="9" fill="#5B8DEF"/><path d="M17 8l8 4.500v9L17 26l-8-4.500v-9zM9 12.500l8 4.500 8-4.500M17 17v9" fill="none" stroke="#fff" stroke-width="2" stroke-linejoin="round"/>"##;

impl Ui {
    /// `name` is the file's name. A folder ends with a slash.
    pub fn file<'a, M: 'a>(self, name: &str, px: f32) -> Element<'a, M> {
        let end = name.rsplit_once('.').map_or(String::new(), |(_, end)| end.to_lowercase());
        let mut label = None;
        let art = match end.as_str() {
            _ if name.ends_with('/') => FOLDER.to_string(),
            "mp4" | "mkv" | "webm" | "mov" | "avi" => film(name),
            "exe" | "msi" | "appimage" | "dmg" | "deb" | "rpm" | "apk" => PROGRAM.to_string(),
            end => {
                let (color, word) = sheet(end);
                // Mixed here: half see-through shapes in a picture come out too dark on a graphics card.
                let part = |part| {
                    let [r, g, b, _] = mix(hex(color), part, self.t.panel).into_rgba8();
                    format!("#{r:02x}{g:02x}{b:02x}")
                };
                let (sheet, fold) = (part(0.2), part(0.64));
                label = Some(word);
                format!(
                    r##"<path d="M7 3h15l7 7v21a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" fill="{sheet}"/><path d="M22 3l7 7h-5a2 2 0 0 1-2-2z" fill="{fold}"/><rect x="2" y="18" width="24" height="11" rx="3" fill="#{color:06x}"/>"##
                )
            }
        };
        let art = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 34 34">{art}</svg>"#);
        let picture = Element::from(Crisp::new(Handle::from_memory(art.into_bytes()), px));
        // The label is text of the window: a picture would look for fonts of the system.
        let unit = px / 34.0;
        let label = label.map(|word| {
            let word =
                text(word).font(sans(Weight::Semibold)).size(7.6 * unit).color(Color::from_rgb8(16, 17, 20));
            container(container(word).center_x(24.0 * unit).center_y(11.0 * unit))
                .padding(Padding::ZERO.left(2.0 * unit).top(18.0 * unit))
        });
        crate::mirror::turned(stack![picture].push(label).width(px).height(px))
    }

    /// The icon the system gave.
    pub fn real_icon<'a, M: 'a>(self, icon: &iced::widget::image::Handle, px: f32) -> Element<'a, M> {
        iced::widget::image(icon.clone()).width(px).height(px).into()
    }

    /// Several files, one half behind the other.
    pub fn files<'a, M: 'a>(self, names: impl Iterator<Item = &'a str>, px: f32) -> Element<'a, M> {
        let pile = names.map(|name| self.file(name, px));
        iced::widget::Row::with_children(pile).spacing(-14.0).into()
    }
}
