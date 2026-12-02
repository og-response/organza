//! An app with no window, for tests and pictures. It runs the same frames as
//! a window does and draws them with the wgpu renderer. It sends no events:
//! keys are given to it with [`Headless::key`].

use std::io;
use std::time::{Duration, Instant};

use weft::text::TextBackend;
use weft::{App, El, FrameInfo, Key, Size, Ui, WindowOptions, div};

use crate::renderer::Renderer;
use crate::text::Text;

/// Pixels across `points` at `scale`. Zero when the size gives none.
fn pixels(points: f64, scale: f64) -> usize {
    (points * scale).round() as usize
}

/// The time of frame `frame` (from 1): frames run at 60 Hz from `start`, so
/// a run is the same on every machine.
fn frame_time(start: Instant, frame: u64) -> Instant {
    start + Duration::from_secs_f64(frame as f64 / 60.)
}

/// An app with no window. Build it with [`Headless::new`], run frames with
/// [`Headless::frame`] and press keys with [`Headless::key`].
pub struct Headless {
    ui: Ui,
    app: Box<dyn App>,
    renderer: Renderer,
    start: Instant,
    frames: u64,
    width: usize,
    height: usize,
}

impl Headless {
    /// An app of the size in `options`, at `scale`, that shapes its text with
    /// the system's fonts. `build` makes the app from the Ui, as a window's
    /// build does. A size that gives no pixel is an `InvalidInput` error, and
    /// a machine without a usable GPU is the error of [`Renderer::new`].
    pub fn new(
        options: &WindowOptions,
        scale: f64,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
    ) -> io::Result<Headless> {
        Headless::with_text(options, scale, |renderer| Box::new(Text::new(renderer)), build)
    }

    /// Like [`Headless::new`], but the text is shaped by the backend that
    /// `text` makes from the renderer, such as one with only the fonts an
    /// app ships.
    pub fn with_text(
        options: &WindowOptions,
        scale: f64,
        text: impl FnOnce(&Renderer) -> Box<dyn TextBackend>,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
    ) -> io::Result<Headless> {
        let (width, height) = (pixels(options.width, scale), pixels(options.height, scale));
        if width == 0 || height == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the size gives no pixels"));
        }
        let mut renderer = Renderer::new()?;
        renderer.set_clear(options.clear);
        let text = text(&renderer);
        let root: El = div().size_full();
        let size = Size { w: options.width as f32, h: options.height as f32 };
        let mut ui = Ui::new(text, size, scale as f32, root);
        let app = build(&mut ui);
        Ok(Headless { ui, app, renderer, start: Instant::now(), frames: 0, width, height })
    }

    /// The app's Ui, to read it or change it between frames, as a test does.
    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// Gives a key press to the Ui and, when the Ui does not use it, to the
    /// app's [`App::key`]. Returns whether one of them used it.
    pub fn key(&mut self, key: &Key) -> bool {
        self.ui.key(key) || self.app.key(&mut self.ui, key)
    }

    /// Runs one application frame, at the next step of 60 Hz.
    pub fn frame(&mut self) {
        self.frames += 1;
        let now = frame_time(self.start, self.frames);
        self.ui.advance_to(now);
        self.app.frame(&mut self.ui, &FrameInfo { frame: self.frames, time: now });
        self.ui.take_wake();
        self.ui.take_tick();
        self.ui.prepare();
    }

    /// Draws the current state, including changes made since the last frame,
    /// and returns its pixels: BGRA, premultiplied, rows packed, top first.
    pub fn pixels(&mut self) -> io::Result<Vec<u8>> {
        self.ui.prepare();
        self.renderer.capture(&self.ui, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use weft::text::FakeText;

    use super::*;

    fn fake(_: &Renderer) -> Box<dyn TextBackend> {
        Box::new(FakeText::default())
    }

    #[test]
    fn a_size_with_no_pixels_is_an_invalid_input_error() {
        let options = WindowOptions { width: 0., ..Default::default() };
        let Err(err) = Headless::with_text(&options, 2., fake, |_| Box::new(())) else { panic!("an error") };
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let options = WindowOptions { height: f64::NAN, ..Default::default() };
        let Err(err) = Headless::with_text(&options, 2., fake, |_| Box::new(())) else { panic!("an error") };
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }

    /// Records the frame numbers and times it is run for.
    struct Clock {
        seen: Rc<RefCell<Vec<(u64, Instant)>>>,
    }

    impl App for Clock {
        fn frame(&mut self, _ui: &mut Ui, info: &FrameInfo) {
            self.seen.borrow_mut().push((info.frame, info.time));
        }
    }

    #[test]
    fn frames_are_numbered_from_one_and_run_at_60_hz() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        let mut app = Headless::with_text(&WindowOptions::default(), 1., fake, move |_| Box::new(Clock { seen: sink })).unwrap();
        for _ in 0..3 {
            app.frame();
        }
        let seen = seen.borrow();
        let numbers: Vec<u64> = seen.iter().map(|(n, _)| *n).collect();
        assert_eq!(numbers, vec![1, 2, 3]);
        assert_eq!(seen[2].1 - seen[0].1, Duration::from_secs_f64(2. / 60.));
    }

    /// Answers the key "x" and no other.
    struct Taker;

    impl App for Taker {
        fn key(&mut self, _ui: &mut Ui, key: &Key) -> bool {
            key.name == "x"
        }
    }

    #[test]
    fn a_key_the_ui_does_not_use_goes_to_the_app() {
        let mut app = Headless::with_text(&WindowOptions::default(), 1., fake, |_| Box::new(Taker)).unwrap();
        assert!(app.key(&Key { name: "x".into(), ..Default::default() }));
        assert!(!app.key(&Key { name: "y".into(), ..Default::default() }));
    }
}
