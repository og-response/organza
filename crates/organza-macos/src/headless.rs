//! An app with no window, for tests and pictures. It runs the same frames as
//! a window does, draws them on the GPU and writes PNG files. It takes no
//! key focus and sends no events: keys are given to it with [`Headless::key`].

use std::io;
use std::path::Path;
use std::time::Instant;

use organza::{El, Key, Menu, Size, Ui, div};

use crate::coretext::CoreText;
use crate::png;
use crate::renderer::Renderer;
use crate::{App, FrameInfo, WindowOptions, frame_time};
use organza::press;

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
    menus: Vec<Menu>,
}

impl Headless {
    /// An app of the size in `options`, at `scale`, built as [`crate::run`]
    /// builds it. A size that gives no pixel is an `InvalidInput` error, and
    /// a Mac without a usable Metal device is the error of [`Renderer::new`].
    pub fn new(
        options: &WindowOptions,
        scale: f64,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
    ) -> io::Result<Headless> {
        let (width, height) = (pixels(options.width, scale), pixels(options.height, scale));
        if width == 0 || height == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the size gives no pixels"));
        }
        let mut renderer = Renderer::new()?;
        renderer.set_clear(options.clear);
        let text = CoreText::new(&renderer);
        let root: El = div().size_full();
        let mut ui =
            Ui::new(Box::new(text), Size { w: options.width as f32, h: options.height as f32 }, scale as f32, root);
        let app = build(&mut ui);
        Ok(Headless {
            ui,
            app,
            renderer,
            start: Instant::now(),
            frames: 0,
            width,
            height,
            menus: options.menus.clone(),
        })
    }

    /// The app's Ui, to read it or change it between frames, as a test does.
    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// Gives a key press to the Ui, then to the app's [`App::key`], and when
    /// neither uses it, runs the enabled menu item whose shortcut it is.
    /// Returns whether one of them used it.
    pub fn key(&mut self, key: &Key) -> bool {
        press(&mut self.ui, self.app.as_mut(), &self.menus, key)
    }

    /// Runs one application frame, at the next step of 60 Hz.
    pub fn frame(&mut self) {
        objc2::rc::autoreleasepool(|_| {
            self.frames += 1;
            let now = frame_time(self.start, self.frames);
            self.ui.advance_to(now);
            self.app.frame(&mut self.ui, &FrameInfo { frame: self.frames, time: now });
            self.ui.take_wake();
            self.ui.take_tick();
            self.ui.prepare();
        });
    }

    /// Draws the current state into a kept texture the size of the app, waits
    /// for the GPU and returns its time for the frame in seconds. `None` when
    /// Metal gave no texture or command buffer.
    pub fn draw(&mut self) -> Option<f64> {
        objc2::rc::autoreleasepool(|_| self.renderer.draw_offscreen(&self.ui, self.width, self.height))
    }

    /// Gives memory back, as a window does by itself: at rest with
    /// [`organza::Trim::Idle`], hidden with [`organza::Trim::Hidden`].
    pub fn trim(&mut self, how: organza::Trim) {
        objc2::rc::autoreleasepool(|_| {
            self.ui.trim_memory(how);
            self.renderer.trim(how);
        });
    }

    /// Draws the current state, including changes made since the last frame,
    /// and writes it to `path` as a PNG.
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        objc2::rc::autoreleasepool(|_| {
            self.ui.prepare();
            let mut pixels = self.renderer.capture(&self.ui, self.width, self.height);
            png::write(path, &mut pixels, self.width, self.height)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{Key, MenuItem, NodeId};

    use super::*;

    #[test]
    fn a_size_with_no_pixels_is_an_invalid_input_error() {
        let options = WindowOptions { width: 0., ..Default::default() };
        let err = Headless::new(&options, 2., |_| Box::new(())).err().expect("an error");
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let options = WindowOptions { height: f64::NAN, ..Default::default() };
        assert!(Headless::new(&options, 2., |_| Box::new(())).is_err());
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
        let shot = |app: &mut Headless| {
            app.ui.prepare();
            app.renderer.capture(&app.ui, app.width, app.height)
        };
        let before = shot(&mut app);
        assert!(before.chunks(4).any(|p| p != &before[..4]), "the page is blank");
        for how in [Trim::Idle, Trim::Hidden, Trim::Hidden, Trim::Idle] {
            app.trim(how);
            assert!(shot(&mut app) == before, "{how:?} changed a pixel");
        }
    }

    /// The process's physical memory footprint in bytes, as Activity Monitor shows it.
    fn footprint() -> u64 {
        #[repr(C)]
        #[derive(Default)]
        struct TaskVmInfo {
            virtual_size: u64,
            region_count: i32,
            page_size: i32,
            resident_size: u64,
            resident_size_peak: u64,
            device: u64,
            device_peak: u64,
            internal: u64,
            internal_peak: u64,
            external: u64,
            external_peak: u64,
            reusable: u64,
            reusable_peak: u64,
            purgeable_volatile_pmap: u64,
            purgeable_volatile_resident: u64,
            purgeable_volatile_virtual: u64,
            compressed: u64,
            compressed_peak: u64,
            compressed_lifetime: u64,
            phys_footprint: u64,
            min_address: u64,
            max_address: u64,
        }
        unsafe extern "C" {
            static mach_task_self_: u32;
            fn task_info(task: u32, flavor: u32, info: *mut TaskVmInfo, count: *mut u32) -> i32;
        }
        const TASK_VM_INFO: u32 = 22;
        let mut info = TaskVmInfo::default();
        let mut count = (std::mem::size_of::<TaskVmInfo>() / std::mem::size_of::<u32>()) as u32;
        let status = unsafe { task_info(mach_task_self_, TASK_VM_INFO, &mut info, &mut count) };
        assert_eq!(status, 0, "task_info");
        info.phys_footprint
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

    #[test]
    fn saving_the_same_page_again_and_again_keeps_no_memory() {
        let options = WindowOptions { width: 800., height: 600., ..Default::default() };
        let mut headless = Headless::new(&options, 2., |_| Box::new(())).expect("a headless app");
        let path = std::env::temp_dir().join(format!("organza-footprint-{}.png", std::process::id()));
        for _ in 0..5 {
            headless.save(&path).expect("a PNG");
        }
        let before = footprint();
        for _ in 0..50 {
            headless.save(&path).expect("a PNG");
        }
        let grown = footprint().saturating_sub(before);
        let _ = std::fs::remove_file(&path);
        assert!(grown <= 20 << 20, "50 saves grew the footprint by {} MB", grown >> 20);
    }
}
