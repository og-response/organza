//! An app with no window, for tests and pictures. It runs the same frames as
//! a window does, draws them on the GPU and writes PNG files. It takes no
//! key focus and sends no events: keys are given to it with [`Headless::key`].

use std::io;
use std::path::Path;
use std::time::Instant;

use weft::{El, Key, Size, Ui, div};

use crate::coretext::CoreText;
use crate::png;
use crate::renderer::Renderer;
use crate::{App, FrameInfo, WindowOptions, frame_time, press};

/// Pixels across `points` at `scale`. Zero when the size gives none.
fn pixels(points: f64, scale: f64) -> usize {
    (points * scale).round() as usize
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
    /// An app of the size in `options`, at `scale`, built as [`crate::run`]
    /// builds it. A size that gives no pixel is an `InvalidInput` error, and
    /// a Mac without a usable Metal device is the error of [`Renderer::new`].
    pub fn new(options: &WindowOptions, scale: f64, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> io::Result<Headless> {
        let (width, height) = (pixels(options.width, scale), pixels(options.height, scale));
        if width == 0 || height == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the size gives no pixels"));
        }
        let mut renderer = Renderer::new()?;
        renderer.set_clear(options.clear);
        let text = CoreText::new(&renderer);
        let root: El = div().size_full();
        let mut ui = Ui::new(Box::new(text), Size { w: options.width as f32, h: options.height as f32 }, scale as f32, root);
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
        press(&mut self.ui, self.app.as_mut(), key)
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
    /// and writes it to `path` as a PNG.
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        self.ui.prepare();
        let mut pixels = self.renderer.capture(&self.ui, self.width, self.height);
        png::write(path, &mut pixels, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use weft::{Key, NodeId};

    use super::*;

    struct Still;
    impl App for Still {}

    #[test]
    fn a_size_with_no_pixels_is_an_invalid_input_error() {
        let options = WindowOptions { width: 0., ..Default::default() };
        let err = Headless::new(&options, 2., |_| Box::new(Still)).err().expect("an error");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let options = WindowOptions { height: f64::NAN, ..Default::default() };
        assert!(Headless::new(&options, 2., |_| Box::new(Still)).is_err());
    }

    /// Records the names of the keys it gets, and answers `used`.
    struct Recorder {
        calls: Rc<RefCell<Vec<String>>>,
        used: bool,
    }

    impl App for Recorder {
        fn key(&mut self, _ui: &mut Ui, key: &Key) -> bool {
            self.calls.borrow_mut().push(key.name.clone());
            self.used
        }
    }

    /// A headless app with one focused node that takes the key "x" and
    /// leaves every other key, and an app that answers `used`.
    fn app_with_a_focused_node(used: bool) -> (Headless, Rc<RefCell<Vec<String>>>) {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = calls.clone();
        let options = WindowOptions { width: 100., height: 100., ..Default::default() };
        let headless = Headless::new(&options, 1., move |ui| {
            let root = ui.root();
            let takes_x = div().focusable().on_key(|_: &mut Ui, _: NodeId, key: &Key| key.name == "x");
            let node = ui.append(root, takes_x).expect("appended");
            ui.focus(node);
            Box::new(Recorder { calls: seen, used })
        })
        .expect("a headless app");
        (headless, calls)
    }

    fn press(name: &str) -> Key {
        Key { name: name.into(), ..Default::default() }
    }

    #[test]
    fn a_key_the_ui_takes_does_not_reach_the_app() {
        let (mut headless, calls) = app_with_a_focused_node(false);
        assert!(headless.key(&press("x")));
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn a_key_the_ui_leaves_reaches_the_app_and_its_answer_is_returned() {
        let (mut headless, calls) = app_with_a_focused_node(true);
        assert!(headless.key(&press("y")));
        assert_eq!(*calls.borrow(), ["y"]);
        let (mut headless, calls) = app_with_a_focused_node(false);
        assert!(!headless.key(&press("y")));
        assert_eq!(*calls.borrow(), ["y"]);
    }
}
