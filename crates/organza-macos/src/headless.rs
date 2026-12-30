//! An app with no window, for tests and pictures. It runs the same frames as
//! a window does, draws them on the GPU and writes PNG files. It takes no
//! key focus and sends no events: keys are given to it with [`Headless::key`].

use std::io;
use std::path::Path;
use std::time::Instant;

use organza::text::TextBackend;
use organza::{App, El, Key, Size, Ui, WindowOptions, div};
use organza_shell::Shell;

use crate::coretext::CoreText;
use crate::mac::frame_time;
use crate::png;
use crate::renderer::Renderer;
use crate::sys::autoreleasepool;

/// Pixels across `points` at `scale`. Zero when the size gives none.
fn pixels(points: f64, scale: f64) -> usize {
    (points * scale).round() as usize
}

/// An app with no window. Build it with [`Headless::new`], run frames with
/// [`Headless::frame`] and press keys with [`Headless::key`].
pub struct Headless {
    shell: Shell,
    renderer: Renderer,
    start: Instant,
    width: usize,
    height: usize,
}

impl Headless {
    /// An app of the size in `options`, at `scale`, that shapes its text with
    /// the system's fonts and the fonts in `options`. `build` makes the app from the Ui, as a window's
    /// build does. A size that gives no pixel is an `InvalidInput` error, and
    /// a Mac without a usable Metal device is the error of [`Renderer::new`].
    pub fn new(
        options: &WindowOptions,
        scale: f64,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
    ) -> io::Result<Headless> {
        let text = |renderer: &Renderer| Box::new(CoreText::with_app_fonts(renderer, options.fonts.clone())) as _;
        Headless::with_text(options, scale, text, build)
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
        let shell = Shell::new(ui, app, options.menus.clone());
        Ok(Headless { shell, renderer, start: Instant::now(), width, height })
    }

    /// The app's Ui, to read it or change it between frames, as a test does.
    pub fn ui(&mut self) -> &mut Ui {
        self.shell.ui()
    }

    /// Gives a key press to the Ui, then to the app's [`App::key`], and when
    /// neither uses it, runs the enabled menu item whose shortcut it is.
    /// Returns whether one of them used it. It types nothing: a key that a
    /// focused text input takes in a window goes on to the app here. Type with
    /// [`Ui::edit`].
    pub fn key(&mut self, key: &Key) -> bool {
        self.shell.press_key(key)
    }

    /// Runs one application frame, at the next step of 60 Hz.
    pub fn frame(&mut self) {
        autoreleasepool(|| {
            self.shell.run_frame(frame_time(self.start, self.shell.frames() + 1));
            self.shell.ui().prepare();
        });
    }

    /// Draws the current state on the GPU into a kept texture and waits for
    /// the GPU to finish, reading nothing back: what a window's frame costs
    /// the GPU, without the present.
    pub fn draw(&mut self) -> io::Result<()> {
        self.draw_timed().map(|_| ())
    }

    /// Like [`Headless::draw`], and returns the GPU's own time for the frame
    /// in seconds.
    pub fn draw_timed(&mut self) -> io::Result<f64> {
        autoreleasepool(|| self.renderer.draw_offscreen(self.shell.ui(), self.width, self.height))
    }

    /// Runs one turn of a window's display at `now` and draws the page into a texture if something
    /// changed, as a window does: a benchmark that holds a scene calls it at the rate of a display.
    /// Returns whether it drew.
    pub fn turn(&mut self, now: Instant) -> io::Result<bool> {
        autoreleasepool(|| {
            self.shell.run_frame(now);
            if !self.shell.ui().wants_frame() {
                return Ok(false);
            }
            self.shell.ui().prepare();
            self.draw().map(|()| true)
        })
    }

    /// Gives memory back, as a window does by itself: at rest with
    /// [`organza::Trim::Idle`], hidden with [`organza::Trim::Hidden`].
    pub fn trim(&mut self, how: organza::Trim) {
        autoreleasepool(|| {
            self.shell.ui().trim_memory(how);
            self.renderer.trim(how);
        });
    }

    /// Draws the current state, including changes made since the last frame,
    /// and returns its pixels: BGRA, premultiplied, rows packed, top first.
    pub fn pixels(&mut self) -> io::Result<Vec<u8>> {
        autoreleasepool(|| {
            self.shell.fit_page();
            self.shell.ui().prepare();
            self.renderer.capture(self.shell.ui(), self.width, self.height)
        })
    }

    /// Draws the current state, as [`Headless::pixels`] does, and writes it
    /// to `path` as a PNG.
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        let mut pixels = self.pixels()?;
        autoreleasepool(|| png::write(path, &mut pixels, self.width, self.height))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{Menu, MenuItem, NodeId};

    use super::*;

    #[test]
    fn a_size_with_no_pixels_is_an_invalid_input_error() {
        let options = WindowOptions { width: 0., ..Default::default() };
        let err = Headless::new(&options, 2., |_| Box::new(())).err().expect("an error");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let options = WindowOptions { height: f64::NAN, ..Default::default() };
        assert!(Headless::new(&options, 2., |_| Box::new(())).is_err());
    }

    #[test]
    fn a_turn_draws_only_when_something_changed() {
        let options = WindowOptions { width: 40., height: 30., ..Default::default() };
        let mut app = Headless::new(&options, 1., |_| Box::new(())).expect("a headless app");
        app.ui().request_frame();
        let turns: Vec<bool> = (0..3).map(|_| app.turn(Instant::now()).expect("a turn")).collect();
        assert_eq!(turns, [true, false, false]);
        app.ui().request_frame();
        assert!(app.turn(Instant::now()).expect("a turn"));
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
    fn a_key_nobody_uses_runs_the_menu_item_with_that_shortcut() {
        let runs = Rc::new(std::cell::Cell::new(0));
        let counter = runs.clone();
        let save = Key { name: "s".into(), command: true, ..Default::default() };
        let options =
            WindowOptions {
                width: 100.,
                height: 100.,
                menus: vec![Menu::new("File").item(
                    MenuItem::new("Save", move |_: &mut Ui| counter.set(counter.get() + 1)).shortcut(save.clone()),
                )],
                ..Default::default()
            };
        let mut headless = Headless::new(&options, 1., |_| Box::new(())).expect("a headless app");
        assert!(headless.key(&save));
        assert_eq!(runs.get(), 1);
        assert!(!headless.key(&Key { name: "s".into(), ..Default::default() }));
        assert_eq!(runs.get(), 1);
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

    #[test]
    fn a_frame_after_a_trim_has_the_same_pixels() {
        use organza::{Image, Trim, div, icon, icons, img, rgb, text};
        let options = WindowOptions { width: 300., height: 200., ..Default::default() };
        let mut app = Headless::new(&options, 2., |ui| {
            let picture = ui.add_image(Image::new(2, 2, vec![200u8; 16]).expect("an image"));
            let mark = ui.add_icon(organza::Icon::from_svg(icons::ALL[0].1).expect("an icon"));
            let page = div().size_full().flex_col().bg(rgb(0xf1f5f9)).children([
                text("Text and \u{1F642} emoji").text_color(rgb(0x0f172a)),
                img(picture).w(40.).h(20.),
                icon(mark).w(24.).h(24.),
            ]);
            ui.append(ui.root(), page);
            Box::new(())
        })
        .expect("a headless app");
        let shot = |app: &mut Headless| app.pixels().expect("pixels");
        let before = shot(&mut app);
        assert!(before.chunks(4).any(|p| p != &before[..4]), "the page is blank");
        for how in [Trim::Idle, Trim::Hidden, Trim::Hidden, Trim::Idle] {
            app.trim(how);
            assert!(shot(&mut app) == before, "{how:?} changed a pixel");
        }
    }

    #[test]
    fn an_app_of_unit_builds_a_page_and_draws_a_frame() {
        let options = WindowOptions { width: 320., height: 200., ..Default::default() };
        let mut headless = Headless::new(&options, 1., |ui| {
            ui.append(ui.root(), div().size_full().bg(organza::rgb(0xff0000)));
            Box::new(())
        })
        .expect("a headless app");
        let before = headless.ui().frame_number();
        headless.frame();
        assert_eq!(headless.ui().frame_number(), before + 1, "one frame was drawn");
    }

    #[test]
    fn a_headless_app_keeps_reduced_motion_off() {
        let options = WindowOptions { width: 320., height: 200., ..Default::default() };
        let mut headless = Headless::new(&options, 1., |_| Box::new(())).expect("a headless app");
        assert!(!headless.ui().reduced_motion(), "nothing reads the system setting headless");
    }
}
