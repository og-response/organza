//! The page in the browser: [`run`] makes it, and the script calls the functions below for what happens to it.
//!
//! An event changes the page at once. A frame is drawn when the browser asks for one: the script then calls
//! [`organza_step`], which runs the app, draws what changed and says when it wants to be called again. A page that
//! stands still is not called, and costs nothing.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::Path;
use std::time::Instant;

use organza::{
    App, Clipboard, Cursor, Image, NotificationId, Point, PointerButton, Size, Ui, WindowId, WindowOptions, div,
};
use organza_shell::access::Wish;
use organza_shell::access_bytes::AccessBytes;
use organza_shell::atlas::Atlas;
use organza_shell::text::Text;
use organza_shell::text::drawn::Drawn;
use organza_shell::text::font_file::FontFile;
use organza_shell::{KeyName, KeyPress, Modifiers, Shell, Touch, Turn, Wheel, queue};

use crate::renderer::{Renderer, SHADER};
use crate::sys;
use crate::text::Browser;

thread_local! {
    /// The page, from the end of [`run`] on.
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
    /// The text that the script writes for the next call.
    static GIVEN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The text that the browser pasted last, or the page copied.
    static CLIPBOARD: RefCell<Option<String>> = const { RefCell::new(None) };
    /// What a screen reader finds of the page, for the script to read.
    static FOUND: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// What the script reads after each call: the shape of the pointer, and the place of the caret.
    static SEEN: Cell<Seen> = const { Cell::new(Seen { cursor: 0, takes_text: 0, x: 0., y: 0., height: 0. }) };
}

/// What the browser shows for the page besides its pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    /// The place of the cursor in [`CURSORS`].
    cursor: u32,
    /// Whether an input has the keyboard.
    takes_text: u32,
    /// Its caret, in logical pixels.
    x: f32,
    y: f32,
    height: f32,
}

/// The cursors in the words of CSS, which the script knows in this order.
const CURSORS: [(Cursor, &str); 22] = [
    (Cursor::Default, "default"),
    (Cursor::Pointer, "pointer"),
    (Cursor::Text, "text"),
    (Cursor::Crosshair, "crosshair"),
    (Cursor::Grab, "grab"),
    (Cursor::Grabbing, "grabbing"),
    (Cursor::NotAllowed, "not-allowed"),
    (Cursor::ResizeX, "ew-resize"),
    (Cursor::ResizeY, "ns-resize"),
    (Cursor::VerticalText, "vertical-text"),
    (Cursor::ResizeUp, "n-resize"),
    (Cursor::ResizeDown, "s-resize"),
    (Cursor::ResizeLeft, "w-resize"),
    (Cursor::ResizeRight, "e-resize"),
    (Cursor::ResizeNwse, "nwse-resize"),
    (Cursor::ResizeNesw, "nesw-resize"),
    (Cursor::ResizeColumn, "col-resize"),
    (Cursor::ResizeRow, "row-resize"),
    (Cursor::Move, "move"),
    (Cursor::ContextMenu, "context-menu"),
    (Cursor::Alias, "alias"),
    (Cursor::Copy, "copy"),
];

/// Runs `f` on the page, and wakes it so that the change is drawn. A call made before the page exists runs once it
/// does.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push(Box::new(f));
}

/// Runs `f` on the page of `window`, as [`on_main`] does. A browser has one.
pub fn on_window(window: WindowId, f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push_to(window, Box::new(f));
}

/// Whether the browser asks for dark pages.
pub fn dark_appearance() -> bool {
    sys::is_dark()
}

/// Always an error: a browser gives a program no files. Give [`Ui::add_image`] the pixels of a picture instead.
pub fn load_image_covering(path: &Path, _width: u32, _height: u32) -> io::Result<Image> {
    let error = format!("a browser has no file {}", path.display());
    Err(io::Error::new(io::ErrorKind::Unsupported, error))
}

/// Opens the page of the app in the canvas. `build` receives the empty root (full canvas size) and returns the
/// application. The program ends here: the page goes on with the events of the browser. Of the options, the title, the
/// colour, the most frames a second, the menus for their keys, and the fonts are used.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let live = Live::new(options, build);
    LIVE.set(Some(live));
    sys::park()
}

/// What the browser and the page have copied.
struct Copied;

impl Clipboard for Copied {
    fn read(&mut self) -> Option<String> {
        CLIPBOARD.with_borrow(Clone::clone)
    }

    fn write(&mut self, text: &str) {
        CLIPBOARD.set(Some(text.into()));
        sys::copy(text);
    }
}

/// The page, the app and what draws them.
struct Live {
    renderer: Renderer,
    shell: Shell,
    /// The notifications that are shown, in the order of their numbers.
    notices: Vec<NotificationId>,
    /// Whether the page showed text that the browser composes.
    composing: bool,
    /// What the script knows of the page for a screen reader.
    told: AccessBytes,
}

impl Live {
    fn new(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> Live {
        for font in &options.fonts {
            let Some(file) = FontFile::read(font) else { continue };
            file.names.iter().for_each(|name| sys::add_font(name, &file.weight(), file.italic, font));
        }
        let renderer = Renderer::new(options.clear);
        let text = Text::<Drawn<Browser>, Atlas>::new(Drawn::default(), renderer.atlases());
        // The script says how large the canvas is before the first frame.
        let size = Size { w: options.width as f32, h: options.height as f32 };
        let mut ui = Ui::new(Box::new(text), size, 1., div().size_full());
        ui.set_clipboard(Box::new(Copied));
        let app = build(&mut ui);
        queue::open(ui.window_id());
        queue::attach(sys::wake);
        let mut shell = Shell::new(ui, app, options.menus);
        shell.set_max_fps(options.max_fps);
        shell.ui().request_frame();
        sys::title(&options.title);
        Live { renderer, shell, notices: Vec::new(), composing: false, told: AccessBytes::default() }
    }

    /// Runs the app when something is due, and draws. Returns the milliseconds until the next call, below 0 for none.
    fn step(&mut self) -> f64 {
        self.obey();
        let now = Instant::now();
        let turn = self.shell.turn(now);
        self.obey();
        if turn == Turn::Draw {
            self.renderer.draw(self.shell.ui());
        } else if let Some(how) = self.shell.trim(now) {
            self.renderer.trim(how);
        }
        if queue::pending(self.shell.page().window_id()) {
            return 0.;
        }
        let due = match turn {
            Turn::Draw => return 0.,
            Turn::Wait => None,
            Turn::WaitUntil(at) => Some(at),
        };
        let next = [due, self.shell.trim_at()].into_iter().flatten().min();
        next.map_or(-1., |at| at.saturating_duration_since(Instant::now()).as_secs_f64() * 1000.)
    }

    /// Does what the page asked of its window.
    fn obey(&mut self) {
        for (id, notification) in self.shell.serve_alone() {
            sys::notify(self.notices.len() as u32, &notification.title, &notification.text);
            self.notices.push(id);
        }
    }

    /// Writes down what the browser shows for the page.
    fn look(&mut self) {
        let ui = self.shell.ui();
        let cursor = CURSORS.iter().position(|(cursor, _)| *cursor == ui.cursor()).unwrap_or(0) as u32;
        let input = ui.focused_input();
        let caret = input.and_then(|id| ui.caret_rect(id)).map(|rect| ui.page_to_window(rect)).unwrap_or_default();
        let takes_text = input.is_some().into();
        SEEN.set(Seen { cursor, takes_text, x: caret.x, y: caret.y, height: caret.h });
        self.composing = input.and_then(|id| ui.input_marked(id)).is_some();
    }
}

/// Has the page do `what`, and writes down what the browser shows for it then. `none` before there is a page.
fn with<T>(none: T, what: impl FnOnce(&mut Live) -> T) -> T {
    LIVE.with_borrow_mut(|live| {
        let Some(live) = live else { return none };
        let answer = what(live);
        live.look();
        answer
    })
}

/// The text that the script gave.
fn given() -> String {
    String::from_utf8(GIVEN.take()).unwrap_or_default()
}

/// The modifier keys in the bits of `held`.
fn modifiers(held: u32) -> Modifiers {
    Modifiers { shift: held & 1 != 0, control: held & 2 != 0, alt: held & 4 != 0 }
}

/// The key that a browser names `name`, with the text that it types. `None` for one that Organza has no name for.
fn key(name: &str, modifiers: Modifiers) -> Option<KeyPress> {
    let named = match name {
        "Tab" => "tab",
        "Enter" => "enter",
        " " => "space",
        "Escape" => "escape",
        "ArrowLeft" => "left",
        "ArrowRight" => "right",
        "ArrowUp" => "up",
        "ArrowDown" => "down",
        "Backspace" => "backspace",
        "Delete" => "delete",
        "Home" => "home",
        "End" => "end",
        "PageUp" => "pageup",
        "PageDown" => "pagedown",
        _ if name.chars().count() == 1 => {
            let text = (!modifiers.control).then(|| name.into());
            return Some(KeyPress { key: KeyName::Character(name.into()), text });
        }
        // F1 to F12.
        _ => organza::KEY_NAMES.iter().find(|key| key.starts_with('f') && key.eq_ignore_ascii_case(name))?,
    };
    Some(KeyPress { key: KeyName::Named(named), text: (name == " ").then(|| " ".into()) })
}

/// Declares the functions that the script calls. Only a program for a browser has them under their names.
macro_rules! for_the_script {
    ($($(#[$doc:meta])* fn $name:ident($($arg:ident: $kind:ty),*) $(-> $out:ty)? $body:block)*) => {
        $(
            $(#[$doc])*
            #[cfg_attr(target_os = "wasi", unsafe(no_mangle))]
            pub extern "C" fn $name($($arg: $kind),*) $(-> $out)? $body
        )*
    };
}

for_the_script! {
    /// Where the script writes a text of `size` bytes for the next call.
    fn organza_give(size: usize) -> *mut u8 {
        GIVEN.with_borrow_mut(|given| {
            given.clear();
            given.resize(size, 0);
            given.as_mut_ptr()
        })
    }

    /// Where the shader is, and how long it is.
    fn organza_shader() -> *const u8 {
        SHADER.as_ptr()
    }

    /// See [`organza_shader`].
    fn organza_shader_size() -> usize {
        SHADER.len()
    }

    /// Where [`Seen`] is.
    fn organza_seen() -> *const Seen {
        SEEN.with(Cell::as_ptr)
    }

    /// Runs what is due and draws. The milliseconds until the next call, below 0 for none.
    fn organza_step() -> f64 {
        with(-1., Live::step)
    }

    /// The canvas has another size: its device pixels, and how many of them a logical one has.
    fn organza_resize(width: u32, height: u32, scale: f64) {
        with((), |live| {
            let logical = |side: u32| (f64::from(side) / scale) as f32;
            live.shell.resized(Size { w: logical(width), h: logical(height) }, scale);
            live.renderer.resize(width as usize, height as usize);
            live.shell.request_frame();
        });
    }

    /// The pointer is at this place, in logical pixels.
    fn organza_pointer(x: f32, y: f32) {
        with((), |live| live.shell.pointer_moved(Point { x, y }));
    }

    /// The pointer left the canvas.
    fn organza_left() {
        with((), |live| live.shell.pointer_left());
    }

    /// The main button went down or up.
    fn organza_button(is_down: u32) {
        with((), |live| _ = live.shell.button(is_down != 0));
    }

    /// Another button went down: 1 for the right one, 2 for the middle one.
    fn organza_other_button(button: u32) {
        let button = if button == 1 { PointerButton::Secondary } else { PointerButton::Middle };
        with((), |live| live.shell.other_button(button));
    }

    /// A finger came to the canvas (0), moved (1), went (2), or the browser took it (3).
    fn organza_touch(what: u32, x: f32, y: f32) {
        let touch = [Touch::Down, Touch::Moved, Touch::Up, Touch::Cancelled][what.min(3) as usize];
        with((), |live| live.shell.touch(touch, Point { x, y }, Instant::now()));
    }

    /// The wheel turned by so many logical pixels, up and to the left above 0.
    fn organza_wheel(x: f32, y: f32) {
        with((), |live| live.shell.wheel(Wheel::Pixels(Point { x, y })));
    }

    /// The modifier keys that are held: 1 for shift, 2 for the main one, 4 for alt.
    fn organza_held(held: u32) {
        with((), |live| live.shell.modifiers(modifiers(held)));
    }

    /// The key with the given name went down. 1 when the page used it, so that the browser should not.
    fn organza_key(held: u32) -> u32 {
        let (name, held) = (given(), modifiers(held));
        with(0, |live| {
            live.shell.modifiers(held);
            key(&name, held).is_some_and(|press| live.shell.key(&press)).into()
        })
    }

    /// The browser typed the given text, which may end a composition.
    fn organza_type() {
        let text = given();
        with((), |live| live.shell.commit(&text));
    }

    /// The browser composes the given text, with the caret after so many of its bytes.
    fn organza_compose(caret: usize) {
        let text = given();
        with((), |live| {
            let caret = Some(caret).filter(|&at| text.is_char_boundary(at)).unwrap_or(text.len());
            live.shell.preedit(&text, Some((caret, caret)));
        });
    }

    /// Whether the page still shows what the browser composes.
    fn organza_is_composing() -> u32 {
        with(0, |live| live.composing.into())
    }

    /// The browser pastes the given text.
    fn organza_paste() {
        CLIPBOARD.set(Some(given()));
        with((), |live| {
            let paste = KeyPress { key: KeyName::Character("v".into()), text: None };
            live.shell.modifiers(Modifiers { control: true, ..Modifiers::default() });
            live.shell.key(&paste);
            live.shell.modifiers(Modifiers::default());
        });
    }

    /// The keyboard came to the page, or left it.
    fn organza_focus(has_keyboard: u32) {
        with((), |live| live.shell.focus_changed(has_keyboard != 0));
    }

    /// The tab is seen, or not any more.
    fn organza_visible(is_seen: u32) {
        with((), |live| live.shell.set_visible(is_seen != 0));
    }

    /// The device is gone, and the script has another one.
    fn organza_lost() {
        with((), |live| {
            live.renderer.lose();
            live.shell.request_frame();
        });
    }

    /// Looks at the page for a screen reader. How many bytes there are at [`organza_found`], or 0 when they are the same
    /// as the last time. [`AccessBytes`] says what they are.
    fn organza_find() -> usize {
        with(0, |live| {
            let Some(bytes) = live.told.changed(live.shell.page()) else { return 0 };
            FOUND.with_borrow_mut(|found| {
                found.clear();
                found.extend_from_slice(bytes);
            });
            bytes.len()
        })
    }

    /// See [`organza_find`].
    fn organza_found() -> *const u8 {
        FOUND.with_borrow(|found| found.as_ptr())
    }

    /// A screen reader wants something of the node with this number: to press it (0), to set it lower (1) or higher (2)
    /// or to `number` (3), to give it the keyboard (4), or to have the given text in it (5).
    fn organza_wish(low: u32, high: u32, what: u32, number: f64) {
        let wish = match what {
            0 => Wish::Press,
            1 | 2 => Wish::Step { up: what == 2 },
            3 => Wish::Number(number),
            4 => Wish::Focus,
            _ => Wish::Text(given()),
        };
        with((), |live| {
            let told = &live.told;
            live.shell.run_job(|ui| _ = told.grant(ui, u64::from(high) << 32 | u64::from(low), wish));
            live.shell.request_frame();
        });
    }

    /// The user clicked the notification `number`, or it went.
    fn organza_noticed(number: u32, is_clicked: u32) {
        with((), |live| {
            let Some(&id) = live.notices.get(number as usize) else { return };
            live.shell.run_job(|ui| if is_clicked != 0 { ui.click_notification(id) } else { ui.end_notification(id) });
        });
    }
}

#[cfg(test)]
mod tests {
    use organza::{Slot, text_input};

    use super::*;

    fn give(text: &str) {
        organza_give(text.len());
        GIVEN.set(text.as_bytes().to_vec());
    }

    /// A page with an input that has the keyboard.
    fn open() -> organza::NodeId {
        let input = Slot::default();
        let built = input.clone();
        let live = Live::new(WindowOptions::default(), move |ui| {
            ui.append(ui.root(), div().size_full().child(text_input("").w(100.).h(20.).slot(&built)));
            Box::new(())
        });
        LIVE.set(Some(live));
        organza_resize(400, 200, 2.);
        let input = input.get().unwrap();
        with((), |live| live.shell.ui().focus(input));
        input
    }

    fn typed(input: organza::NodeId) -> String {
        with(String::new(), |live| live.shell.ui().input_text(input).unwrap_or_default().to_string())
    }

    #[test]
    fn the_page_draws_once_and_then_rests() {
        open();
        assert_eq!(with(Size::default(), |live| live.shell.ui().viewport()), Size { w: 200., h: 100. });
        assert_eq!(organza_step(), 0., "it asks whether there is more");
        let rest = organza_step();
        assert!(rest > 0., "the caret blinks, or memory goes back: {rest}");
        assert_eq!(SEEN.get().takes_text, 1);
        assert!(SEEN.get().height > 0.);
        with((), |live| live.shell.ui().close_window());
        assert!(organza_step() > 1000., "only the memory of a page that closed is still due");
    }

    #[test]
    fn keys_type_and_edit_and_the_browser_keeps_what_the_page_does_not_use() {
        let input = open();
        for name in ["H", "i", " ", "x", "Backspace"] {
            give(name);
            assert_eq!(organza_key(u32::from(name == "H")), 1, "{name}");
        }
        assert_eq!(typed(input), "Hi ");
        give("F5");
        assert_eq!(organza_key(0), 0);
        give("Unidentified");
        assert_eq!(organza_key(0), 0);
        give("there");
        organza_type();
        assert_eq!(typed(input), "Hi there");
        give("a");
        assert_eq!(organza_key(2), 1, "all of it is chosen");
        give("c");
        assert_eq!(organza_key(2), 1);
        assert_eq!(CLIPBOARD.take().as_deref(), Some("Hi there"));
        give("\u{44f}");
        organza_paste();
        assert_eq!(typed(input), "\u{44f}");
    }

    #[test]
    fn a_composition_is_shown_until_it_is_typed() {
        let input = open();
        give("\u{306b}\u{307b}");
        organza_compose(6);
        assert_eq!((typed(input).as_str(), organza_is_composing()), ("\u{306b}\u{307b}", 1));
        give("\u{65e5}\u{672c}");
        organza_type();
        assert_eq!((typed(input).as_str(), organza_is_composing()), ("\u{65e5}\u{672c}", 0));
    }

    #[test]
    fn a_job_a_window_and_a_dialog_do_not_wait_for_ever() {
        open();
        // The tests of this crate share the queue.
        let own = with(None, |live| Some(live.shell.page().window_id())).unwrap();
        on_window(own, |ui| {
            let other = ui.open_window(WindowOptions::default(), |_| panic!("it cannot open"));
            ui.in_window(other, |_| panic!("it is not there"));
            ui.in_window(ui.window_id(), |ui| ui.copy_text("done"));
        });
        organza_step();
        organza_step();
        assert_eq!(CLIPBOARD.take().as_deref(), Some("done"));
    }

    #[test]
    fn a_screen_reader_finds_the_page_and_writes_into_it() {
        let input = open();
        let size = organza_find();
        assert_eq!(FOUND.with_borrow(Vec::len), size);
        assert_eq!(FOUND.with_borrow(|found| found[0]), 1, "one node: the field");
        assert_eq!(organza_find(), 0, "nothing differs");
        let id = input.to_bits();
        give("Ada");
        organza_wish(id as u32, (id >> 32) as u32, 5, 0.);
        assert_eq!(typed(input), "Ada");
        assert!(organza_find() > size);
    }

    #[test]
    fn every_cursor_has_a_word() {
        let words: std::collections::HashSet<_> = CURSORS.iter().map(|(_, word)| word).collect();
        assert_eq!(words.len(), CURSORS.len());
    }
}
