//! Nothing may reach over the edge of what it stands on: no text out of its card, its button, its tab or the window,
//! and no text over another one. Looks at every page, dialog and menu as it would be painted, in every language, in the
//! smallest window too, and with names and errors as long as people have them.
use std::collections::{BTreeMap, HashSet};
use std::process::{Command, Stdio};

use iced::advanced::graphics::text::Text;
use iced::advanced::graphics::text::cosmic_text::Buffer;
use iced::advanced::renderer::{Headless as _, Style};
use iced::advanced::widget::operation::{Operation, TextInput};
use iced::{Color, Rectangle, Renderer, Size, mouse};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use zdm_ui_kit::{Shortened, dim};

use crate::app::App;
use crate::screens::walk;
use crate::servers::Status;
use crate::view::view;

/// Letters are drawn on whole points, so this much is nothing.
const SLACK: f32 = 1.5;

/// A field shows a part of what was typed in it, and moves with the cursor.
#[derive(Default)]
struct Told {
    typed: HashSet<String>,
    shortened: Vec<String>,
    /// Dots that stand for something by themselves, as in a way through folders.
    dots: usize,
}

impl Operation for Told {
    fn traverse(&mut self, on: &mut dyn FnMut(&mut dyn Operation)) {
        on(self);
    }

    fn text_input(&mut self, _: Option<&iced::widget::Id>, _: Rectangle, field: &mut dyn TextInput) {
        self.typed.insert(field.text().into());
    }

    fn text(&mut self, _: Option<&iced::widget::Id>, _: Rectangle, words: &str) {
        self.dots += usize::from(words == "…");
    }

    fn custom(&mut self, _: Option<&iced::widget::Id>, _: Rectangle, state: &mut dyn std::any::Any) {
        if let Some(Shortened(words)) = state.downcast_ref() {
            self.shortened.push(words.clone());
        }
    }
}

fn reaches_out(inner: Rectangle, outer: Rectangle) -> bool {
    inner.x < outer.x - SLACK
        || inner.y < outer.y - SLACK
        || inner.x + inner.width > outer.x + outer.width + SLACK
        || inner.y + inner.height > outer.y + outer.height + SLACK
}

/// A line that ends in the middle of a word. Chinese and Japanese may do so.
fn broken(buffer: &Buffer) -> bool {
    let letter = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() && c < '\u{2e80}');
    buffer.lines.iter().any(|line| {
        let parts = line.layout_opt().into_iter().flatten();
        let ends = parts.filter_map(|part| part.glyphs.iter().map(|g| g.end).max());
        let text = line.text();
        ends.into_iter()
            .any(|end| letter(text[..end].chars().next_back()) && letter(text[end..].chars().next()))
    })
}

/// What is wrong in the window as it is now.
fn faults(app: &App, renderer: &mut Renderer) -> Vec<String> {
    let mut ui = UserInterface::build(view(app), app.size, Cache::new(), renderer);
    let mut told = Told::default();
    ui.operate(renderer, &mut told);
    // Below a dialog no field is asked.
    told.typed.extend(app.servers.sync.values().flat_map(|s| [s.pair.here.clone(), s.pair.there.clone()]));
    let style = Style { text_color: Color::WHITE };
    ui.draw(renderer, &crate::base(app), &style, mouse::Cursor::Unavailable);
    let Renderer::Secondary(skia) = renderer else { unreachable!() };
    let window = Rectangle::with_size(app.size);
    let named = |words: &str| words.contains(FAR) || words.contains(WORDY);
    let shortened = told.shortened.iter().filter(|words| !named(words));
    let mut wrong: Vec<_> = shortened.map(|words| format!("no room for all of {words:?}")).collect();
    // In the order they are painted.
    let mut grounds: Vec<Rectangle> = vec![window];
    for layer in skia.layers() {
        let quads = layer.quads.iter().map(|(quad, _)| quad.bounds);
        // Lines and bars carry nothing.
        grounds.extend(quads.filter(|q| q.height > 10.0 && q.width > 10.0));
        let mut before: Vec<(String, Rectangle)> = Vec::new();
        for text in layer.text.iter().flat_map(|group| group.as_slice()) {
            let Text::Paragraph { paragraph, position, clip_bounds, .. } = text else { continue };
            let whole = Rectangle::new(*position, paragraph.min_bounds);
            let Some(buffer) = paragraph.upgrade() else { continue };
            let lines: Vec<_> = buffer.buffer().lines.iter().map(|l| l.text().to_string()).collect();
            let words = lines.join("\n").replace('\u{200b}', "");
            let seen = clip_bounds.intersection(&layer.bounds).and_then(|c| c.intersection(&whole));
            let Some(seen) = seen.filter(|s| s.height > 2.0 && !words.trim().is_empty()) else { continue };
            if told.typed.contains(&words) {
                continue;
            }
            // Under a dialog nobody tells which dots they are, and that page is looked at without it too.
            if words == "…" && app.dialog.is_none() {
                match told.dots.checked_sub(1) {
                    Some(rest) => told.dots = rest,
                    None => wrong.push("nothing but dots".into()),
                }
            }
            if !named(&words) && broken(buffer.buffer()) {
                wrong.push(format!("broken inside of a word: {words:?}"));
            }
            // What is scrolled away at the top or the bottom is no fault, at the side it is.
            if seen.width < whole.width - SLACK {
                wrong.push(format!("cut off without dots: {words:?}"));
                continue;
            }
            let middle = seen.center_y();
            let on = [whole.x + 2.0, whole.center_x(), whole.x + whole.width - 2.0].map(|x| {
                let under = |g: &&Rectangle| g.contains(iced::Point::new(x, middle));
                grounds.iter().rev().find(under).copied().unwrap_or(window)
            });
            if let Some(ground) = on.into_iter().find(|g| reaches_out(seen, *g)) {
                wrong.push(format!("out of its box: {words:?} {seen:?} on {ground:?}"));
                continue;
            }
            let over = |(_, other): &&(String, Rectangle)| {
                other.intersection(&seen).is_some_and(|both| both.width > 3.0 && both.height > 5.0)
            };
            if let Some((other, _)) = before.iter().find(over) {
                wrong.push(format!("over another text: {words:?} and {other:?}"));
            }
            let under_icon = |image: &&iced::advanced::graphics::Image| {
                let icon = image.bounds();
                icon.width < 40.0
                    && icon.intersection(&seen).is_some_and(|both| both.width > 2.0 && both.height > 5.0)
            };
            if layer.images.iter().any(|image| under_icon(&image)) {
                wrong.push(format!("over an icon: {words:?}"));
            }
            before.push((words, seen));
        }
    }
    wrong
}

const FAR: &str = "Everything-that-anybody-could-ever-want-to-keep-from-the-old-computer-in-one-place-";
const WORDY: &str = "The server can’t be reached: Nothing answers at this port, and the address \
    backups.department-of-long-names.customer-number-four.hosting.example didn’t answer either, so look whether it is on.";

/// The same page where everything that people name themselves has a long name, and everything that fails says much.
fn stretch(app: &mut App) {
    let far = |words: &mut String| {
        if !words.contains(FAR) {
            words.insert_str(0, FAR);
        }
    };
    let deep = |path: &mut String| {
        if !path.contains(FAR) {
            path.push_str(&format!("/{FAR}1/{FAR}2"));
        }
    };
    let why = || Some(WORDY.to_string());
    for d in &mut app.list {
        far(&mut d.name);
        d.size = d.size.map(|_| 1_023_900_000_000);
        d.url = format!("https://archive.department-of-long-names.example.org/{FAR}{FAR}/{}", d.name);
        d.path = format!("C:/Users/{FAR}/{FAR}/{}", d.name);
        d.speed = if d.speed > 0 { 1_023_900_000 } else { 0 };
    }
    deep(&mut app.settings.folder);
    app.settings.queues.iter_mut().for_each(|q| far(&mut q.name));
    for rule in &mut app.settings.rules {
        far(&mut rule.site);
        rule.folder.iter_mut().for_each(deep);
    }
    for server in &mut app.servers.all {
        far(&mut server.name);
        far(&mut server.host);
        far(&mut server.user);
    }
    for live in app.servers.live.values_mut() {
        deep(&mut live.folder);
        live.entries.iter_mut().for_each(|e| far(&mut e.name));
        if let Status::Failed(says) = &mut live.status {
            *says = WORDY.into();
        }
    }
    for health in app.servers.health.values_mut() {
        if let Some(last) = &mut health.last {
            last.tasks.iter_mut().for_each(|t| (far(&mut t.name), far(&mut t.user)).0);
            last.disks.iter_mut().for_each(|d| deep(&mut d.place));
            far(&mut last.system);
            far(&mut last.kernel);
        }
        if let Some(Ok(Some(all))) = &mut health.docker {
            for one in all {
                far(&mut one.name);
                far(&mut one.image);
                far(&mut one.ports);
            }
        }
        deep(&mut health.space.folder);
        health.space.space.iter_mut().flat_map(|s| &mut s.parts).for_each(|(name, _)| far(name));
    }
    for sync in app.servers.sync.values_mut() {
        deep(&mut sync.pair.here);
        deep(&mut sync.pair.there);
        sync.found.iter_mut().flat_map(|f| &mut f.changes).for_each(|c| far(&mut c.path));
    }
    if app.broken.is_some() {
        app.broken = why();
    }
}

/// What can go wrong on a page, said on that page.
fn trouble(app: &mut App) {
    app.notice = Some(WORDY.into());
    app.servers.live.values_mut().for_each(|l| l.trouble = Some(WORDY.into()));
    app.servers.sync.values_mut().for_each(|s| s.trouble = Some(WORDY.into()));
    for health in app.servers.health.values_mut() {
        health.trouble = Some(WORDY.into());
        health.docker = Some(Err(WORDY.into()));
        health.space.trouble = Some(WORDY.into());
    }
}

/// One language, in a program of its own: the language counts for the whole program.
#[test]
#[ignore = "z28 begins it for each language"]
fn one_language() {
    let code = std::env::var("SPEAKS").unwrap_or_else(|_| "en".into());
    crate::lang::choose(Some(&code));
    let mut system = iced::advanced::graphics::text::font_system().write().unwrap();
    zdm_ui_kit::FONTS.into_iter().for_each(|font| system.load_font(font.into()));
    drop(system);
    let clock = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let renderer = Renderer::new(zdm_ui_kit::SANS, 16.into(), Some("tiny-skia"));
    let mut renderer = clock.block_on(renderer).unwrap();
    let least = Size::new(dim::LEAST_WINDOW.0, dim::LEAST_WINDOW.1);
    let mut wrong = BTreeMap::new();
    // The tall one shows what the smallest one scrolls to.
    for (window, size) in
        [("usual", None), ("smallest", Some(least)), ("narrow", Some(Size::new(least.width, 1_900.0)))]
    {
        for names in ["short", "long", "trouble"] {
            walk(false, size, &mut |app, page| {
                let kept = (app.notice.clone(), app.size);
                if names != "short" {
                    stretch(app);
                }
                if names == "trouble" {
                    trouble(app);
                }
                for fault in faults(app, &mut renderer) {
                    wrong.entry(fault).or_insert_with(|| format!("{code}, {page}, {window}, {names}"));
                }
                (app.notice, app.size) = kept;
            });
        }
    }
    let all: Vec<_> = wrong.into_iter().map(|(fault, place)| format!("{place}: {fault}")).collect();
    assert!(all.is_empty(), "{} faults\n{}", all.len(), all.join("\n"));
}

#[test]
fn z28_nothing_reaches_out_of_its_box() {
    let this = std::env::current_exe().unwrap();
    let begun: Vec<_> = crate::lang::ALL
        .iter()
        .map(|language| {
            let mut one = Command::new(&this);
            one.args(["--ignored", "--exact", "bounds::one_language"]).env("SPEAKS", language.code);
            one.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
        })
        .collect();
    let mut said = String::new();
    for one in begun {
        let one = one.wait_with_output().unwrap();
        if !one.status.success() {
            said += &String::from_utf8_lossy(&one.stdout);
        }
    }
    assert!(said.is_empty(), "{said}");
}
