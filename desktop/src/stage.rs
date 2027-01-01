//! The window without a screen, for tests. Unlike a picture it stays open: fields keep their cursor, buttons
//! stay half pressed and lists stay where they were scrolled to, from one step to the next.
use std::sync::Arc;
use std::time::Duration;

use iced::advanced::renderer::Headless as _;
use iced::advanced::widget::operation::{Operation as _, Outcome};
use iced::advanced::{clipboard, widget};
use iced::futures::StreamExt as _;
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{self, Key, Location, Modifiers};
use iced::{Event, Point, Rectangle, Renderer, Size, Task, mouse, window};
use iced_test::Selector;
use iced_test::runtime::user_interface::{Cache, UserInterface};
use iced_test::runtime::{Action, task};
use zdm_protocol::{Download, Id};

use crate::app::{App, Message, heard};
use crate::engine::Engine;
use crate::sample::{self, Sample};
use crate::view::view;

pub struct Stage {
    pub app: App,
    pub sample: Arc<Sample>,
    /// What the window asked of the system.
    pub asked: Vec<String>,
    cache: Option<Cache>,
    renderer: Renderer,
    pointer: Point,
    held: Modifiers,
    clock: tokio::runtime::Runtime,
    /// Look at the small window instead of the large one.
    pub small: bool,
}

/// What the window shows, where only the changed places are painted anew.
#[derive(Default)]
pub struct Painted {
    layers: Vec<iced_tiny_skia::Layer>,
    pixels: Vec<u8>,
}

type Ui<'a> = UserInterface<'a, Message, iced::Theme, Renderer>;

impl Stage {
    pub fn new(sample: Sample) -> Self {
        let sample = Arc::new(sample);
        let mut app = App::new(Ok(Engine::Sample(sample.clone())), None);
        app.fixed_now = Some(sample::now());
        let clock = tokio::runtime::Builder::new_current_thread().enable_all().start_paused(true).build();
        let clock = clock.unwrap();
        // Without them each system would put its own letters, with other widths, in their place.
        static FONTS: std::sync::Once = std::sync::Once::new();
        FONTS.call_once(|| {
            let mut system = iced::advanced::graphics::text::font_system().write().unwrap();
            zdm_ui_kit::FONTS.into_iter().for_each(|font| system.load_font(font.into()));
        });
        let renderer = clock.block_on(Renderer::new(zdm_ui_kit::SANS, 16.into(), Some("tiny-skia"))).unwrap();
        let mut stage = Self {
            app,
            sample,
            asked: Vec::new(),
            cache: Some(Cache::new()),
            renderer,
            pointer: Point::ORIGIN,
            held: Modifiers::empty(),
            clock,
            small: false,
        };
        stage.tell(Message::Opened(window::Id::unique()));
        stage.tell(Message::Resized(Size::new(1440.0, 956.0)));
        stage.asked.clear();
        stage
    }

    /// Work with the window as it is now, and keep what its parts remember.
    fn with<T>(&mut self, work: impl FnOnce(&mut Ui<'_>, &mut Renderer) -> T) -> T {
        let cache = self.cache.take().unwrap();
        let small = self.app.repeats.window.filter(|_| self.small).is_some();
        let (view, size) = if small {
            (crate::repeat::view(&self.app), self.app.repeats.size())
        } else {
            (view(&self.app), self.app.size)
        };
        let mut ui = UserInterface::build(view, size, cache, &mut self.renderer);
        let answer = work(&mut ui, &mut self.renderer);
        self.cache = Some(ui.into_cache());
        answer
    }

    /// Something happens in the window. Its messages are answered in the same order as in the real one.
    pub fn event(&mut self, event: Event) {
        let pointer = mouse::Cursor::Available(self.pointer);
        let (mut messages, status) = self.with(|ui, renderer| {
            let mut messages = Vec::new();
            let events = [event.clone()];
            let (_, status) = ui.update(&events, pointer, renderer, &mut clipboard::Null, &mut messages);
            (messages, status[0])
        });
        let window = if self.small { self.app.repeats.window } else { self.app.window() };
        messages.extend(window.and_then(|window| heard(event, status, window)));
        messages.into_iter().for_each(|m| self.tell(m));
        // The window is built again after every answer.
        self.with(|_, _| ());
    }

    pub fn tell(&mut self, message: Message) {
        let task = self.app.update(message);
        self.with(|_, _| ());
        self.run(task);
    }

    /// Like `tell`, but the work it begins isn't done yet.
    pub fn begin(&mut self, message: Message) -> Task<Message> {
        let task = self.app.update(message);
        self.with(|_, _| ());
        task
    }

    pub fn run(&mut self, task: Task<Message>) {
        let Some(mut actions) = task::into_stream(task) else { return };
        while let Some(action) = self.next(&mut actions) {
            match action {
                Action::Output(message) => self.tell(message),
                Action::Widget(operation) => self.operate(operation),
                other => self.asked.push(format!("{other:?}")),
            }
        }
    }

    fn next<S: iced::futures::Stream + Unpin>(&self, actions: &mut S) -> Option<S::Item> {
        // Time jumps ahead while nothing else can happen.
        let next = async { tokio::time::timeout(Duration::from_secs(60), actions.next()).await };
        self.clock.block_on(next).ok().flatten()
    }

    fn operate(&mut self, operation: Box<dyn widget::Operation>) {
        let mut next = Some(operation);
        while let Some(mut operation) = next.take() {
            self.with(|ui, renderer| ui.operate(renderer, operation.as_mut()));
            if let Outcome::Chain(then) = operation.finish() {
                next = Some(then);
            }
        }
    }

    /// Paints as the window without a graphics card does. How many points then differ from a fresh picture.
    pub fn repaint(&mut self, on: &mut Painted, scale: f32) -> usize {
        use iced::advanced::graphics::{Viewport, damage};
        use iced_tiny_skia::Layer;
        let size = self.app.size;
        let real = Size::new((size.width * scale) as u32, (size.height * scale) as u32);
        let port = Viewport::with_physical_size(real, scale);
        let whole = Rectangle::with_size(port.logical_size());
        let back = self.app.ui.t.bg;
        let pointer = mouse::Cursor::Available(self.pointer);
        self.with(|ui, renderer| {
            let theme = iced::Theme::Dark;
            let style = iced::advanced::renderer::Style { text_color: iced::Color::WHITE };
            ui.draw(renderer, &theme, &style, pointer);
            let Renderer::Secondary(skia) = renderer else { unreachable!() };
            let layers = skia.layers().to_vec();
            let changed = if on.pixels.is_empty() {
                on.pixels = vec![0; (real.width * real.height * 4) as usize];
                vec![whole]
            } else {
                damage::group(damage::diff(&on.layers, &layers, |l| vec![l.bounds], Layer::damage), whole)
            };
            on.layers = layers;
            let mut mask = tiny_skia::Mask::new(real.width, real.height).unwrap();
            let mut paint = |pixels: &mut [u8], places: &[Rectangle]| {
                let mut map = tiny_skia::PixmapMut::from_bytes(pixels, real.width, real.height).unwrap();
                skia.draw(&mut map, &mut mask, &port, places, back);
            };
            if !changed.is_empty() {
                paint(&mut on.pixels, &changed);
            }
            let mut fresh = vec![0; on.pixels.len()];
            paint(&mut fresh, &[whole]);
            let differs = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 24);
            on.pixels.chunks(4).zip(fresh.chunks(4)).filter(differs).count()
        })
    }

    // ---- like a person ----

    /// Where these words can be seen.
    pub fn find(&mut self, words: &str) -> Option<Rectangle> {
        let mut search = Selector::find(words);
        self.with(|ui, renderer| ui.operate(renderer, &mut widget::operation::black_box(&mut search)));
        match search.finish() {
            Outcome::Some(found) => found.and_then(|text| text.visible_bounds()),
            _ => None,
        }
    }

    #[track_caller]
    pub fn point(&mut self, words: &str) {
        let place = self.find(words).unwrap_or_else(|| panic!("{words:?} can't be seen"));
        self.point_at(place.center());
    }

    pub fn point_at(&mut self, at: Point) {
        self.pointer = at;
        self.event(Event::Mouse(mouse::Event::CursorMoved { position: at }));
    }

    pub fn down(&mut self) {
        self.event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
    }

    pub fn up(&mut self) {
        self.event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)));
    }

    #[track_caller]
    pub fn click(&mut self, words: &str) {
        self.point(words);
        self.down();
        self.up();
    }

    #[track_caller]
    pub fn right_click(&mut self, words: &str) {
        self.point(words);
        self.event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)));
        self.event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)));
    }

    pub fn hold(&mut self, keys: Modifiers) {
        self.held = keys;
        self.event(Event::Keyboard(keyboard::Event::ModifiersChanged(keys)));
    }

    pub fn stroke(&mut self, key: Key, place: Code) {
        self.event(Event::Keyboard(keyboard::Event::KeyPressed {
            text: match (&key, self.held.is_empty()) {
                (Key::Character(c), true) => Some(c.clone()),
                _ => None,
            },
            modified_key: key.clone(),
            key,
            physical_key: Physical::Code(place),
            location: Location::Standard,
            modifiers: self.held,
            repeat: false,
        }));
    }

    pub fn key(&mut self, key: Named) {
        self.stroke(Key::Named(key), Code::Fn);
    }

    pub fn write(&mut self, words: &str) {
        for c in words.chars() {
            self.stroke(Key::Character(c.to_string().into()), Code::Fn);
        }
    }

    // ---- to look at ----

    pub fn chosen(&self) -> Vec<u64> {
        self.app.chosen.ids().map(|id| id.0).collect()
    }

    pub fn shown(&self) -> Vec<u64> {
        self.app.shown().iter().map(|d| d.id.0).collect()
    }

    pub fn get(&self, id: u64) -> &Download {
        self.app.get(Id(id)).unwrap()
    }
}
