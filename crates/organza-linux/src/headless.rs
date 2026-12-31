//! An app with no window, for tests and pictures. It runs the same frames as
//! a window does and draws them with the Vulkan renderer. It sends no events:
//! keys are given to it with [`Headless::key`].

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use organza::text::TextBackend;
use organza::{App, El, Key, Size, Trim, Ui, WindowOptions, div};
use organza_shell::{Shell, Turn, png};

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
    /// a machine without Vulkan is the error of [`Renderer::new`].
    pub fn new(
        options: &WindowOptions,
        scale: f64,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
    ) -> io::Result<Headless> {
        let text = |renderer: &Renderer| Box::new(Text::with_app_fonts(renderer, options.fonts.clone())) as _;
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
    /// Returns whether one of them used it.
    pub fn key(&mut self, key: &Key) -> bool {
        self.shell.press_key(key)
    }

    /// Runs one application frame, at the next step of 60 Hz.
    pub fn frame(&mut self) {
        let now = frame_time(self.start, self.shell.frames() + 1);
        self.shell.run_frame(now);
        self.shell.ui().prepare();
        self.answer_pictures();
    }

    /// Gives the page the pictures that it asked for.
    fn answer_pictures(&mut self) {
        if self.shell.page().wants_picture() {
            let pixels = self.pixels();
            self.shell.ui().answer_pictures((self.width, self.height), pixels);
        }
    }

    /// Draws the current state on the GPU into a kept texture and waits for
    /// the GPU to finish, reading nothing back: what a window's frame costs
    /// the GPU, without the present.
    pub fn draw(&mut self) -> io::Result<()> {
        self.renderer.draw_offscreen(self.shell.ui(), self.width, self.height)
    }

    /// Runs one turn of a window's display at `now` and draws the page into a texture if something
    /// changed, as a window does: a benchmark that holds a scene calls it at the rate of a display.
    /// Returns whether it drew.
    pub fn turn(&mut self, now: Instant) -> io::Result<bool> {
        self.shell.run_frame(now);
        if !self.shell.ui().wants_frame() {
            return Ok(false);
        }
        self.shell.ui().prepare();
        self.draw()?;
        self.answer_pictures();
        Ok(true)
    }

    /// Does what a window does at `now`: runs the app's frame when one is due, and draws the page into a texture if
    /// something changed. Returns when the next one is due: at the display's next refresh after [`Turn::Draw`]. So an app
    /// can run on without a window, at the pace of a clock.
    pub fn step(&mut self, now: Instant) -> io::Result<Turn> {
        let turn = self.shell.turn(now);
        if turn == Turn::Draw {
            self.draw()?;
            self.answer_pictures();
        }
        Ok(turn)
    }

    /// Runs the app's [`App::closing`], as a window does before it closes. Nothing runs in [`Headless::step`] after it.
    pub fn close(&mut self) {
        self.shell.close();
    }

    /// Gives memory back, as a window does by itself: at rest with
    /// [`Trim::Idle`], hidden with [`Trim::Hidden`].
    pub fn trim(&mut self, how: Trim) {
        self.shell.ui().trim_memory(how);
        self.renderer.trim(how);
    }

    /// Draws the current state, including changes made since the last frame,
    /// and returns its pixels: BGRA, premultiplied, rows packed, top first.
    pub fn pixels(&mut self) -> io::Result<Vec<u8>> {
        self.shell.fit_page();
        self.shell.ui().prepare();
        self.renderer.capture(self.shell.ui(), self.width, self.height)
    }

    /// Draws the current state, as [`Headless::pixels`] does, and writes it
    /// to `path` as a PNG.
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        png::write(path, self.pixels()?, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use organza::text::FakeText;
    use organza::{FrameInfo, rgb};

    use super::*;

    fn fake(_: &Renderer) -> Box<dyn TextBackend> {
        Box::new(FakeText::default())
    }

    #[test]
    fn a_size_with_no_pixels_is_an_invalid_input_error() {
        for (width, height) in [(0., 10.), (10., 0.2), (-5., 10.)] {
            let options = WindowOptions { width, height, ..Default::default() };
            let Err(err) = Headless::with_text(&options, 1., fake, |_| Box::new(())) else { panic!("an error") };
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        }
    }

    #[test]
    fn a_step_runs_only_the_frames_that_are_due_until_the_app_closes() {
        struct Counts(Rc<Cell<(u32, u32)>>);
        impl App for Counts {
            fn frame(&mut self, _: &mut Ui, _: &FrameInfo) {
                self.0.set((self.0.get().0 + 1, self.0.get().1));
            }
            fn closing(&mut self, _: &mut Ui) {
                self.0.set((self.0.get().0, self.0.get().1 + 1));
            }
        }
        let options = WindowOptions { width: 40., height: 30., ..Default::default() };
        let seen = Rc::new(Cell::new((0, 0)));
        let counts = seen.clone();
        let mut app = Headless::new(&options, 1., |_| Box::new(Counts(counts))).expect("a headless app");
        let mut now = Instant::now();
        app.ui().request_frame();
        assert_eq!(app.step(now).expect("a step"), Turn::Draw);
        while app.step(now).expect("a step") == Turn::Draw {
            now += Duration::from_millis(20);
        }
        let (frames, _) = seen.get();
        app.step(now).expect("a step");
        assert_eq!(seen.get(), (frames, 0), "nothing is due");
        app.ui().request_tick();
        app.ui().wake_at(now);
        app.step(now).expect("a step");
        assert_eq!(seen.get(), (frames + 1, 0));
        app.close();
        app.close();
        app.ui().request_frame();
        assert_eq!(app.step(now).expect("a step"), Turn::Wait);
        assert_eq!(seen.get(), (frames + 1, 1));
    }

    #[test]
    fn the_page_is_saved_as_a_png_of_its_pixels() {
        let options = WindowOptions { width: 40., height: 30., clear: organza::rgb(0x336699), ..Default::default() };
        let mut app = Headless::with_text(&options, 2., fake, |_| Box::new(())).expect("a headless app");
        let path = std::env::temp_dir().join(format!("organza-headless-{}.png", std::process::id()));
        app.save(&path).expect("a file");
        let file = std::fs::read(&path).expect("the file");
        std::fs::remove_file(&path).expect("the file is there");
        let pixels: Vec<u8> = [0x33, 0x66, 0x99, 255].repeat(80 * 60);
        assert_eq!(file, png::encode(&organza::Image::new(80, 60, pixels).expect("an image")));
        assert!(app.save(&path.join("no folder")).is_err());
    }

    #[test]
    fn a_turn_draws_only_when_something_changed() {
        let options = WindowOptions { width: 40., height: 30., ..Default::default() };
        let mut app = Headless::with_text(&options, 1., fake, |_| Box::new(())).expect("a headless app");
        app.ui().request_frame();
        let turns: Vec<bool> = (0..3).map(|_| app.turn(Instant::now()).expect("a turn")).collect();
        assert_eq!(turns, [true, false, false]);
        app.ui().request_frame();
        assert!(app.turn(Instant::now()).expect("a turn"));
    }

    #[test]
    fn a_text_is_drawn_in_a_font_of_the_system() {
        let options = WindowOptions { width: 200., height: 40., ..Default::default() };
        let page = |text: &'static str| {
            let build = move |ui: &mut Ui| {
                let root = ui.root();
                ui.append(root, div().child(text)).expect("the root takes the text");
                Box::new(()) as _
            };
            Headless::new(&options, 1., build).expect("a headless app").pixels().expect("pixels")
        };
        let ink = |text| page(text).as_chunks::<4>().0.iter().filter(|pixel| pixel[0] < 128).count();
        assert_eq!(ink(""), 0);
        assert!((1..ink("Hello, Hello")).contains(&ink("Hello")));
    }

    /// Gives a box another colour in each frame.
    struct Painted(organza::NodeId);

    impl App for Painted {
        fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
            ui.set_bg(self.0, rgb(info.frame as u32 * 0x20));
        }
    }

    #[test]
    fn a_frame_after_a_trim_has_the_same_pixels_and_the_next_one_draws_on() {
        let options = WindowOptions { width: 40., height: 30., ..Default::default() };
        let mut app = Headless::with_text(&options, 2., fake, |ui| {
            let root = ui.root();
            let node = ui.append(root, div().w(20.).h(10.)).expect("the root takes the box");
            Box::new(Painted(node))
        })
        .expect("a headless app");
        app.frame();
        app.draw().expect("a frame");
        let first = app.pixels().expect("pixels");
        assert_eq!(first.len(), 80 * 60 * 4);
        assert_eq!(first[..4], [0x20, 0, 0, 255]);
        for how in [Trim::Idle, Trim::Hidden] {
            app.trim(how);
            assert!(app.pixels().expect("pixels") == first, "after {how:?}");
        }
        app.frame();
        app.draw().expect("a frame");
        assert_eq!(app.pixels().expect("pixels")[..4], [0x40, 0, 0, 255]);
    }
}
