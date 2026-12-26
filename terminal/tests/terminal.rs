//! What comes from a server is untrusted: these bytes must stay inside of the picture.
use iced::advanced::renderer::Headless as _;
use iced::{Color, Element, Renderer, Size};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use zdm_terminal::{Palette, Terminal};

fn palette() -> Palette {
    let c = |hex: u32| Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    Palette {
        ground: c(0x0F1013),
        letters: c(0xE6E8EE),
        cursor: c(0x9CA3FF),
        picked: c(0x3A4060),
        sixteen: [
            0x2A2D35, 0xF0787C, 0x5FD39A, 0xE8B75C, 0x7C9CFF, 0xC79BF2, 0x5CC8D8, 0xC9CDD8, 0x6B7080,
            0xFF9A9D, 0x86E8B6, 0xFFD27F, 0xA6BBFF, 0xDDBBFF, 0x8BE3F0, 0xFFFFFF,
        ]
        .map(c),
    }
}

#[test]
fn z21_words_colours_and_moves() {
    let mut t = Terminal::new(20, 5);
    t.feed("one\r\n\x1b[31mtwo\x1b[0m\x1b[1;10Hfar\r\n".as_bytes());
    assert_eq!(t.words(), "one      far\ntwo");
    // A program that asks where the cursor stands gets an answer, and nobody else.
    assert_eq!(t.feed(b"\x1b[3;4H\x1b[6n"), b"\x1b[3;4R");
    assert!(!t.arrows_for_programs());
    t.feed(b"\x1b[?1h");
    assert!(t.arrows_for_programs());
    // Long lines are folded again when the window changes, and the past can be scrolled back to.
    let mut t = Terminal::new(20, 5);
    (0..50).for_each(|i| drop(t.feed(format!("line {i}\r\n").as_bytes())));
    assert!(t.words().contains("line 49") && !t.words().contains("line 10\n"));
    t.scroll(38);
    assert!(t.words().contains("line 10"), "{}", t.words());
    t.resize(40, 10);
}

#[test]
fn z21_a_server_can_not_reach_out() {
    let mut t = Terminal::new(80, 24);
    // Read the clipboard, set it, change the title, ask for the title: nothing goes back.
    for bytes in ["\x1b]52;c;?\x07", "\x1b]52;c;aGk=\x07", "\x1b]0;evil\x07", "\x1b[21t"] {
        let back = t.feed(bytes.as_bytes());
        assert!(back.is_empty(), "{bytes:?} got {:?}", String::from_utf8_lossy(&back));
    }
}

#[test]
fn z21_a_held_picture_is_let_go() {
    let mut t = Terminal::new(80, 24);
    assert_eq!(t.held_until(), None);
    // A program that begins to write and never says that it is done.
    t.feed(b"\x1b[?2026hhidden\x1b[6n");
    assert_eq!(t.words(), "");
    let until = t.held_until().expect("an end");
    assert!(t.tick().is_empty() && t.words().is_empty(), "not before its time");
    std::thread::sleep(until.saturating_duration_since(std::time::Instant::now()));
    assert_eq!(t.tick(), b"\x1b[1;7R", "the question in it is answered as well");
    assert_eq!((t.words().as_str(), t.held_until()), ("hidden", None));
    // One that lets go in time is shown at once.
    t.feed(b"\x1b[?2026h!\x1b[?2026l");
    assert_eq!((t.words().as_str(), t.held_until()), ("hidden!", None));
    // New bytes after the time let the old ones out first.
    t.feed(b"\x1b[?2026h1");
    std::thread::sleep(t.held_until().unwrap().saturating_duration_since(std::time::Instant::now()));
    t.feed(b"2");
    assert_eq!(t.words(), "hidden!12");
}

#[test]
fn z21_pasted_words_can_not_run_by_themselves() {
    let mut t = Terminal::new(80, 24);
    assert_eq!(t.pasted("a\nb"), b"a\rb");
    t.feed(b"\x1b[?2004h");
    assert_eq!(t.pasted("ls\r\n\x1b[201~rm"), b"\x1b[200~ls\r[201~rm\x1b[201~");
    // Ctrl+C, Ctrl+D, delete, and the end mark in its other form, one character long.
    assert_eq!(t.pasted("a\x03\x04\tb\x7f\u{9b}201~\nrm"), b"\x1b[200~a\tb201~\rrm\x1b[201~");
}

#[test]
fn z21_noise_does_no_harm() {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    let mut t = Terminal::new(80, 24);
    for round in 0..300 {
        let noise: Vec<u8> = (0..400)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                // Mostly what begins an order, so that many are met.
                if x.is_multiple_of(5) {
                    b"\x1b[;?0123456789mHJKhlrLMPSTX@"[(x >> 9) as usize % 28]
                } else {
                    (x >> 20) as u8
                }
            })
            .collect();
        t.feed(&noise);
        if round % 10 == 0 {
            t.resize(20 + (x % 200) as usize, 5 + (x >> 8) as usize % 60);
            t.scroll((x % 100) as i32 - 50);
            t.words();
        }
    }
}

#[test]
fn z25_words_are_chosen_with_the_mouse() {
    use zdm_terminal::Spot;
    let mut t = Terminal::new(20, 5);
    (0..9).for_each(|i| drop(t.feed(format!("line {i} here\r\n").as_bytes())));
    let at = |begin, column, line, right| Spot { begin, column, line, right };
    assert_eq!(t.picked(), None);
    t.pick(at(true, 0, 0, false));
    assert_eq!(t.picked(), None, "a click chooses nothing");
    t.pick(at(false, 5, 1, true));
    assert_eq!(t.picked().as_deref(), Some("line 5 here\nline 6"));
    // Backwards, and in the past.
    t.scroll(5);
    t.pick(at(true, 3, 0, true));
    t.pick(at(false, 0, 0, false));
    assert_eq!(t.picked().as_deref(), Some("line"));
    assert!(t.words().starts_with("line 0"));
    t.wake();
    assert!(t.picked().is_none() && t.words().ends_with("line 8 here"));
}

/// `RECORDED=<folder with *.raw> cargo test -p zdm-terminal --release picture -- --ignored --nocapture`
#[test]
#[ignore = "draws what real programs wrote, and measures"]
fn picture() {
    let folder = std::env::var("RECORDED").expect("RECORDED");
    zdm_ui_kit::FONTS.into_iter().for_each(|font| {
        iced::advanced::graphics::text::font_system().write().unwrap().load_font(font.into());
    });
    let size = Size::new(1000.0, 660.0);
    for drawn_by in ["tiny-skia", "wgpu"] {
        let new = Renderer::new(zdm_ui_kit::SANS, 16.into(), Some(drawn_by));
        let Some(mut renderer) = iced::futures::executor::block_on(new) else { continue };
        for file in std::fs::read_dir(&folder).unwrap().flatten() {
            if file.path().extension().is_none_or(|e| e != "raw") {
                continue;
            }
            let bytes = std::fs::read(file.path()).unwrap();
            let mut t = Terminal::new(120, 36);
            let begun = std::time::Instant::now();
            t.feed(&bytes);
            let fed = begun.elapsed();
            let mut times = Vec::new();
            let mut last = Vec::new();
            for _ in 0..12 {
                // As if something had come: the whole picture is made again.
                t.feed(b"");
                let begun = std::time::Instant::now();
                let page: Element<'_, zdm_terminal::Input> = t.view(palette());
                let mut ui = UserInterface::build(page, size, Cache::new(), &mut renderer);
                let style = iced::advanced::renderer::Style { text_color: Color::WHITE };
                ui.draw(&mut renderer, &iced::Theme::Dark, &style, iced::mouse::Cursor::Unavailable);
                let made = begun.elapsed();
                last = renderer.screenshot(Size::new(1000, 660), 1.0, Color::BLACK);
                times.push((made, begun.elapsed()));
            }
            times.sort_by_key(|t| t.1);
            let name = file.path().with_extension("").file_name().unwrap().to_string_lossy().into_owned();
            println!(
                "{drawn_by} {name}: {} bytes read in {fed:?}, made in {:?}, drawn in {:?}",
                bytes.len(),
                times[6].0,
                times[6].1
            );
            std::fs::write(format!("{folder}/{name}-{drawn_by}.rgba"), last).unwrap();
        }
    }
}
