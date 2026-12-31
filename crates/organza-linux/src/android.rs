//! The screen of a phone or a tablet with Android: [`run`] opens the page there, between the edges that the system keeps
//! for itself and over the keyboard while that is shown.
//!
//! `OrganzaActivity`, which is Java, starts the program and hears of the fingers and the keys on the thread of the
//! screen. It passes them on with [`tell`]. The page has a thread of its own, where [`run`] rests until something is
//! told, or until the display refreshes while something changes on the page.
//!
//! The system takes the window away when the app is not seen, and gives another when it is again. The renderer goes and
//! comes with it, and the page stays.

mod keys;
mod text;

use std::io;
use std::path::Path;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use organza::{
    App, Clipboard, Color, Image, NotificationId, Point, PointerButton, Size, Ui, WindowId, WindowOptions, div,
};
use organza_shell::access::Wish;
use organza_shell::access_bytes::AccessBytes;
use organza_shell::atlas::{Atlas, Kind, SharedAtlas};
use organza_shell::covering::Covering;
use organza_shell::text::Text;
use organza_shell::text::drawn::Drawn;
use organza_shell::text::font_file::FontFile;
use organza_shell::{Modifiers, Shell, Touch, Turn, Wheel, queue};

use crate::renderer::Renderer;
use crate::sys::android::{Rest, Window, wake};
use crate::sys::{java, vulkan};
use keys::{BACK, key_of, modifiers};
use text::Paint;

/// What the screen tells the page.
#[derive(Debug)]
pub enum Happened {
    /// The page has a window of `size` device pixels, or none.
    Placed {
        window: Option<Window>,
        size: (u32, u32),
        density: f32,
    },
    /// A finger came (0), moved (1), went (2), or the system took it (3).
    Touch(i32, f32, f32),
    /// A mouse moved (0), its main button went down (1) or up (2), another did, the second (3) or the middle one (4), it
    /// left (5), or its wheel turned by so much (6).
    Mouse(i32, f32, f32),
    /// A key went down: its number, its character, and the modifier keys that are held.
    Key(i32, i32, i32),
    Typed(String),
    Composed(String),
    Seen(bool),
    Focus(bool),
    /// Whether a service such as TalkBack listens.
    Listened(bool),
    /// What it wants of the node with this number.
    Wished(u64, Wish),
}

/// What the page has not heard yet.
static TOLD: Mutex<Told> = Mutex::new(Told { all: Vec::new(), count: 0, heard: 0 });
static HEARD: Condvar = Condvar::new();

struct Told {
    all: Vec<Happened>,
    /// How much was told, and how much of it the page has dealt with.
    count: u64,
    heard: u64,
}

/// Tells the page what happened, and returns at once.
pub fn tell(what: Happened) {
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    told.all.push(what);
    told.count += 1;
    drop(told);
    wake();
}

/// Tells the page what happened, and returns when it has dealt with it.
pub fn tell_and_wait(what: Happened) {
    tell(what);
    let told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    let count = told.count;
    drop(HEARD.wait_while(told, |told| told.heard < count));
}

fn take() -> Vec<Happened> {
    std::mem::take(&mut TOLD.lock().unwrap_or_else(PoisonError::into_inner).all)
}

fn have_heard(count: usize) {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner).heard += count as u64;
    HEARD.notify_all();
}

/// Runs `f` on the page, and wakes it so that the change is drawn. A call made before the page exists runs once it
/// does. Callable from any thread.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push(Box::new(f));
}

/// Runs `f` on the page of `window`, as [`on_main`] does. An app has one here.
pub fn on_window(window: WindowId, f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push_to(window, Box::new(f));
}

/// Whether the system shows dark apps.
pub fn dark_appearance() -> bool {
    java::dark() != 0
}

/// Decodes an image file to fill a box of `width` by `height` device pixels, as [`organza::Fit::Cover`] shows it: it
/// covers the box, and what stands out on two sides is cut off, so no pixel is kept that is not seen. A smaller image is
/// cut and not enlarged. A photo is shown the way up that its file says. Callable from any thread.
pub fn load_image_covering(path: &Path, width: u32, height: u32) -> io::Result<Image> {
    // Opening the file says why it cannot be read.
    std::fs::File::open(path)?;
    let fail = || io::Error::other(format!("could not decode {}", path.display()));
    let side = |side: u32| i32::try_from(side).unwrap_or(i32::MAX);
    let size = java::open(path.to_str().ok_or_else(fail)?, side(width), side(height)) as u64;
    let size = ((size >> 32) as u32, size as u32);
    let covering = Covering::new(size, (width, height)).filter(|_| size.0 > 0).ok_or_else(fail)?;
    let mut pixels = vec![0; size.0 as usize * size.1 as usize * 4];
    java::write_pixels(true, &mut pixels);
    // Java made it cover the box already.
    Covering { scaled: size, ..covering }.cut(&pixels).ok_or_else(fail)
}

/// Opens the page of the app on the screen. `build` receives the empty root, which has the size of the options until the
/// system gives the app its place, and returns the application. It runs until the system ends the program. Without a
/// usable Vulkan device it says so in the log and exits with status 1. Of the options, the colour, the most frames a
/// second, the menus for their keys, and the fonts are used.
///
/// The app needs `OrganzaActivity`, which starts it: the guide says how, in "On Android".
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let rest = Rest::new();
    let mut live = Live::new(options, build);
    queue::attach(wake);
    // The time at which something is due, and whether a refresh was asked for.
    let (mut due, mut asked) = (Some(Instant::now()), false);
    loop {
        let refreshed = rest.until(if asked { None } else { due });
        asked &= !refreshed;
        let told = take();
        let count = told.len();
        told.into_iter().for_each(|what| live.hear(what));
        have_heard(count);
        // Without a window the page does not wait for the display.
        asked &= live.renderer.is_some();
        let is_due = due.is_some_and(|at| at <= Instant::now());
        if refreshed || (is_due && live.renderer.is_none()) {
            due = live.step();
        } else if !asked && (is_due || count > 0 || live.has_jobs()) {
            // It is drawn at the next refresh, with all that happens until then.
            due = Some(Instant::now());
            asked = live.renderer.is_some();
            if asked {
                rest.ask_for_refresh();
            }
        }
    }
}

/// The clipboard of the system.
struct Copied;

impl Clipboard for Copied {
    fn read(&mut self) -> Option<String> {
        java::copied()
    }

    fn write(&mut self, text: &str) {
        java::copy(text);
    }
}

/// The page, the app and what draws them.
struct Live {
    /// While the page has a window. It goes before that.
    renderer: Option<Renderer>,
    window: Option<Window>,
    atlases: (SharedAtlas, SharedAtlas),
    clear: Color,
    shell: Shell,
    /// Whether the user sees the app.
    is_seen: bool,
    /// Whether the keyboard was asked for.
    types: bool,
    /// What the services know of the page, while one listens, and when they are told what changed.
    told: Option<AccessBytes>,
    tell_at: Option<Instant>,
}

impl Live {
    fn new(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> Live {
        for font in &options.fonts {
            let Some(file) = FontFile::read(font) else { continue };
            for name in &file.names {
                let (first, last) = file.weights;
                java::add(name, first.into(), last.into(), file.italic, &mut font.to_vec());
            }
        }
        let atlases = (Atlas::shared(Kind::Mask), Atlas::shared(Kind::Colour));
        let text = Text::<Drawn<Paint>, Atlas>::new(Drawn::default(), atlases.clone());
        let size = Size { w: options.width as f32, h: options.height as f32 };
        let mut ui = Ui::new(Box::new(text), size, 1., div().size_full());
        ui.set_clipboard(Box::new(Copied));
        let app = build(&mut ui);
        queue::open(ui.window_id());
        let mut shell = Shell::new(ui, app, options.menus);
        shell.set_max_fps(options.max_fps);
        // It has no window yet.
        shell.set_visible(false);
        let c = options.clear;
        let part = |c: f32| (c.clamp(0., 1.) * 255.).round() as u32;
        java::paint((0xff << 24 | part(c.r) << 16 | part(c.g) << 8 | part(c.b)) as i32);
        Live {
            renderer: None,
            window: None,
            atlases,
            clear: options.clear,
            shell,
            is_seen: true,
            types: false,
            told: None,
            tell_at: None,
        }
    }

    fn has_jobs(&self) -> bool {
        queue::pending(self.shell.page().window_id())
    }

    fn hear(&mut self, what: Happened) {
        match what {
            Happened::Placed { window, size, density } => self.place(window, size, density),
            Happened::Touch(what, x, y) => {
                let touch = [Touch::Down, Touch::Moved, Touch::Up, Touch::Cancelled][what.clamp(0, 3) as usize];
                self.shell.touch(touch, Point { x, y }, Instant::now());
                // The user may have sent the keyboard away since.
                self.types &= touch != Touch::Up || self.shell.ui().focused_input().is_none();
            }
            Happened::Mouse(what, x, y) => self.mouse(what, Point { x, y }),
            Happened::Key(code, character, held) => {
                let held = modifiers(held);
                self.shell.modifiers(held);
                let used = key_of(code, character, held).is_some_and(|press| self.shell.key(&press));
                self.shell.modifiers(Modifiers::default());
                if code == BACK && !used {
                    java::leave();
                }
            }
            Happened::Typed(text) => self.shell.commit(&text),
            Happened::Composed(text) => self.shell.preedit(&text, Some((text.len(), text.len()))),
            Happened::Seen(is_seen) => {
                self.is_seen = is_seen;
                self.shell.set_visible(is_seen && self.renderer.is_some());
            }
            Happened::Focus(has_keyboard) => self.shell.focus_changed(has_keyboard),
            Happened::Listened(is_so) => {
                self.told = is_so.then(AccessBytes::default);
                self.tell_at = is_so.then(Instant::now);
            }
            Happened::Wished(id, wish) => {
                let Some(told) = &self.told else { return };
                self.shell.run_job(|ui| _ = told.grant(ui, id, wish));
                self.shell.request_frame();
            }
        }
        self.show_keyboard();
    }

    fn mouse(&mut self, what: i32, at: Point) {
        if (0..5).contains(&what) {
            self.shell.pointer_moved(at);
        }
        match what {
            1 => _ = self.shell.button(true),
            2 => _ = self.shell.button(false),
            3 => _ = self.shell.other_button(PointerButton::Secondary),
            4 => _ = self.shell.other_button(PointerButton::Middle),
            5 => self.shell.pointer_left(),
            6 => self.shell.wheel(Wheel::Lines { x: at.x, y: at.y }),
            _ => {}
        }
    }

    /// The page has another window, or its window another size.
    fn place(&mut self, window: Option<Window>, size: (u32, u32), density: f32) {
        if window != self.window {
            self.renderer = None;
            self.window = window;
            self.renderer = self.window.as_ref().map(|window| match renderer(window, &self.atlases) {
                Ok(mut renderer) => {
                    renderer.set_clear(self.clear);
                    renderer
                }
                Err(error) => fail(&error),
            });
            self.shell.set_visible(self.is_seen && self.renderer.is_some());
        }
        let Some(renderer) = &mut self.renderer else { return };
        renderer.resize(size.0, size.1);
        let logical = |side: u32| side as f32 / density;
        self.shell.resized(Size { w: logical(size.0), h: logical(size.1) }, density.into());
        self.shell.request_frame();
    }

    /// Shows the keyboard when an input has the focus, and hides it when none has.
    fn show_keyboard(&mut self) {
        let types = self.shell.ui().focused_input().is_some();
        if std::mem::replace(&mut self.types, types) != types {
            java::keyboard(types);
        }
    }

    /// Runs what is due and draws. Returns when to do so again, if at all.
    fn step(&mut self) -> Option<Instant> {
        // Notifications are not shown here yet.
        let unseen: Vec<NotificationId> = self.shell.serve_alone().into_iter().map(|(id, _)| id).collect();
        unseen.into_iter().for_each(|id| self.shell.ui().end_notification(id));
        let now = Instant::now();
        let turn = self.shell.turn(now);
        if turn == Turn::Draw {
            if let Some(renderer) = &mut self.renderer {
                match renderer.present(self.shell.ui()) {
                    Ok(true) => {}
                    Ok(false) => self.shell.request_frame(),
                    // The window went: the system says so soon, and gives another when the page is seen again.
                    Err(error) => {
                        eprintln!("organza: {error}");
                        (self.renderer, self.window) = (None, None);
                        self.shell.set_visible(false);
                    }
                }
            }
        } else if let Some(how) = self.shell.trim(now)
            && let Some(renderer) = &mut self.renderer
        {
            renderer.trim(how);
        }
        // The app itself may have moved the focus.
        self.show_keyboard();
        self.tell_services(turn == Turn::Draw, now);
        if turn == Turn::Draw || self.has_jobs() {
            return Some(now);
        }
        let at = if let Turn::WaitUntil(at) = turn { Some(at) } else { None };
        [at, self.shell.trim_at(), self.tell_at].into_iter().flatten().min()
    }

    /// Sends the services what changed on the page, a moment after it did: they do not need each frame.
    fn tell_services(&mut self, has_drawn: bool, now: Instant) {
        let Some(told) = &mut self.told else { return };
        if self.tell_at.is_some_and(|at| at <= now) {
            self.tell_at = None;
            if let Some(bytes) = told.changed(self.shell.page()) {
                java::read(&mut bytes.to_vec());
            }
        }
        if has_drawn {
            self.tell_at.get_or_insert(now + Duration::from_millis(100));
        }
    }
}

fn renderer(window: &Window, atlases: &(SharedAtlas, SharedAtlas)) -> io::Result<Renderer> {
    let window = vulkan::Window::Android { window: window.raw() };
    // SAFETY: `Live` keeps the window for longer than the renderer, and has one renderer at a time.
    #[allow(unsafe_code)]
    unsafe {
        Renderer::for_next_window(window, atlases.clone())
    }
}

fn fail(error: &io::Error) -> ! {
    eprintln!("organza: {error}");
    // The log is written by another thread.
    std::thread::sleep(std::time::Duration::from_millis(100));
    std::process::exit(1)
}
