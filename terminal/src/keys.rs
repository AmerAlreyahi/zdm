//! What a key sends to a server, as terminals have done it since the VT100.
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

/// `written` is what the key would write in a field. None for a key that sends nothing.
pub fn bytes_for(key: &Key, held: Modifiers, written: Option<&str>, for_programs: bool) -> Option<Vec<u8>> {
    let named = |named: &Named| -> Option<Vec<u8>> {
        let some = |s: &str| Some(s.as_bytes().to_vec());
        // Which of Shift, Alt and Ctrl are held, as a number that begins at 1.
        let with = 1 + u8::from(held.shift()) + 2 * u8::from(held.alt()) + 4 * u8::from(held.control());
        let arrow = |end: char| match (with, for_programs) {
            (1, true) => format!("\x1bO{end}").into_bytes(),
            (1, false) => format!("\x1b[{end}").into_bytes(),
            _ => format!("\x1b[1;{with}{end}").into_bytes(),
        };
        let number = |n: u8| match with {
            1 => format!("\x1b[{n}~").into_bytes(),
            _ => format!("\x1b[{n};{with}~").into_bytes(),
        };
        Some(match named {
            Named::Enter if held.alt() => return some("\x1b\r"),
            Named::Enter => return some("\r"),
            Named::Backspace if held.control() => return some("\x08"),
            Named::Backspace if held.alt() => return some("\x1b\x7f"),
            Named::Backspace => return some("\x7f"),
            Named::Tab if held.shift() => return some("\x1b[Z"),
            Named::Tab => return some("\t"),
            Named::Escape => return some("\x1b"),
            Named::Space if held.control() => return some("\0"),
            Named::Space => return some(" "),
            Named::ArrowUp => arrow('A'),
            Named::ArrowDown => arrow('B'),
            Named::ArrowRight => arrow('C'),
            Named::ArrowLeft => arrow('D'),
            Named::Home => arrow('H'),
            Named::End => arrow('F'),
            Named::Insert => number(2),
            Named::Delete => number(3),
            Named::PageUp => number(5),
            Named::PageDown => number(6),
            Named::F1 if with == 1 => return some("\x1bOP"),
            Named::F2 if with == 1 => return some("\x1bOQ"),
            Named::F3 if with == 1 => return some("\x1bOR"),
            Named::F4 if with == 1 => return some("\x1bOS"),
            Named::F1 => arrow('P'),
            Named::F2 => arrow('Q'),
            Named::F3 => arrow('R'),
            Named::F4 => arrow('S'),
            Named::F5 => number(15),
            Named::F6 => number(17),
            Named::F7 => number(18),
            Named::F8 => number(19),
            Named::F9 => number(20),
            Named::F10 => number(21),
            Named::F11 => number(23),
            Named::F12 => number(24),
            _ => return None,
        })
    };
    match key {
        Key::Named(key) => named(key),
        // AltGr is Ctrl and Alt together on Windows, and writes a letter.
        Key::Character(letter) if held.control() && !held.alt() => {
            let byte = letter.bytes().next().filter(|_| letter.len() == 1)?.to_ascii_lowercase();
            match byte {
                b'a'..=b'z' => Some(vec![byte - b'a' + 1]),
                b'[' | b'\\' | b']' | b'^' | b'_' => Some(vec![byte - 64]),
                b'/' => Some(vec![31]),
                _ => None,
            }
        }
        Key::Character(letter) => {
            let words = written.filter(|w| !w.is_empty()).unwrap_or(letter);
            let mut bytes = if held.alt() && !held.control() { vec![0x1b] } else { Vec::new() };
            bytes.extend(words.as_bytes());
            Some(bytes)
        }
        Key::Unidentified => written.map(|w| w.as_bytes().to_vec()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_send_what_programs_expect() {
        let letter = |c: &str| Key::Character(c.into());
        let none = Modifiers::empty();
        let table = [
            (letter("a"), none, Some("a"), false, "a"),
            (letter("a"), Modifiers::SHIFT, Some("A"), false, "A"),
            (letter("ش"), none, Some("ش"), false, "ش"),
            (letter("c"), Modifiers::CTRL, None, false, "\x03"),
            (letter("C"), Modifiers::CTRL | Modifiers::SHIFT, None, false, "\x03"),
            (letter("["), Modifiers::CTRL, None, false, "\x1b"),
            (letter("b"), Modifiers::ALT, Some("b"), false, "\x1bb"),
            (letter("q"), Modifiers::CTRL | Modifiers::ALT, Some("@"), false, "@"),
            (Key::Named(Named::ArrowUp), none, None, false, "\x1b[A"),
            (Key::Named(Named::ArrowUp), none, None, true, "\x1bOA"),
            (Key::Named(Named::ArrowLeft), Modifiers::CTRL, None, true, "\x1b[1;5D"),
            (Key::Named(Named::Delete), none, None, false, "\x1b[3~"),
            (Key::Named(Named::Backspace), none, None, false, "\x7f"),
            (Key::Named(Named::F5), Modifiers::SHIFT, None, false, "\x1b[15;2~"),
        ];
        for (key, held, written, programs, is) in table {
            let bytes = bytes_for(&key, held, written, programs).unwrap();
            assert_eq!(String::from_utf8_lossy(&bytes), is, "{key:?} {held:?}");
        }
        assert_eq!(bytes_for(&letter("ش"), Modifiers::CTRL, None, false), None);
        assert_eq!(bytes_for(&Key::Named(Named::Shift), Modifiers::SHIFT, None, false), None);
    }
}
