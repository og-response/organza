//! Weft on macOS: one AppKit window with a CAMetalLayer, frames paced by a
//! CADisplayLink that stops when nothing changes.
#![cfg(target_os = "macos")]

mod atlas;
mod bitmap;
mod clipboard;
mod coretext;
mod decode;
mod main_queue;
mod menu;
pub mod keys;
mod png;
pub mod reference;
mod renderer;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::Path;
use std::time::{Duration, Instant};

use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType, NSCursor, NSEvent,
    NSEventModifierFlags, NSMenuItem, NSResponder, NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow,
    NSWindowDelegate, NSWindowStyleMask,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSNotification, NSObjectProtocol, NSPoint,
    NSRange, NSRangePointer, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer,
};
use objc2_metal::MTLPixelFormat;
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange, CAMetalLayer};
use main_queue::{Turn, Window};
use weft::{Color, Cursor, EditCommand, El, Event, Key, Point, Rect, Size, Ui, div};

pub use clipboard::SystemClipboard;
pub use coretext::CoreText;
pub use decode::{decode_image, encode_png, load_image};
pub use renderer::Renderer;

/// The US keyboard's characters by virtual key code, `0` where a code is no
/// character key.
const US_KEYS: &[u8; 48] = b"asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.";

/// The key a shortcut matches. A key that types a non-Latin character, as
/// on a Russian or Greek layout, gives the US key at the same place, as
/// AppKit's Command shortcuts and GPUI do. Latin layouts keep their own
/// letters (`ö` stays `ö`), and arrows and other function keys pass through.
fn shortcut_key(chars: String, key_code: u16) -> String {
    let latin = |c: char| c <= '\u{24f}' || ('\u{1e00}'..='\u{1eff}').contains(&c);
    match US_KEYS.get(key_code as usize) {
        Some(&us) if us != 0 && !chars.chars().all(latin) => (us as char).to_string(),
        _ => chars,
    }
}

/// The key of a key press for [`Ui::key`]: its name and its modifiers.
fn weft_key(chars: &str, key_code: u16, flags: NSEventModifierFlags) -> Key {
    Key {
        name: keys::key_name(key_code, &shortcut_key(chars.to_string(), key_code)),
        shift: flags.contains(NSEventModifierFlags::Shift),
        control: flags.contains(NSEventModifierFlags::Control),
        option: flags.contains(NSEventModifierFlags::Option),
        command: flags.contains(NSEventModifierFlags::Command),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{frame_time, shortcut_key};

    #[test]
    fn frame_i_is_at_start_plus_i_sixtieths_of_a_second() {
        let start = Instant::now();
        assert_eq!(frame_time(start, 1), start + Duration::from_secs_f64(1. / 60.));
        assert_eq!(frame_time(start, 60), start + Duration::from_secs(1));
    }

    #[test]
    fn a_non_latin_layout_gives_the_us_key_and_latin_layouts_keep_theirs() {
        assert_eq!(shortcut_key("й".into(), 12), "q");
        assert_eq!(shortcut_key("к".into(), 15), "r");
        assert_eq!(shortcut_key("х".into(), 33), "[");
        assert_eq!(shortcut_key("q".into(), 12), "q");
        assert_eq!(shortcut_key("o".into(), 1), "o");
        assert_eq!(shortcut_key("ö".into(), 41), "ö");
        assert_eq!(shortcut_key("6".into(), 22), "6");
        assert_eq!(shortcut_key("\u{f701}".into(), 125), "\u{f701}");
        assert_eq!(shortcut_key("\r".into(), 36), "\r");
    }
}

pub struct WindowOptions {
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub clear: Color,
    /// Caps the frame rate below the display's, e.g. 60 on a 120 Hz display.
    pub max_fps: Option<f32>,
    /// Whether the window takes the keyboard and brings the app forward. False
    /// shows it without either, for a test window that must not steal typing.
    pub activate: bool,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self { title: "Weft".into(), width: 1280., height: 820., clear: Color::WHITE, max_fps: None, activate: true }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FrameInfo {
    pub frame: u64,
    pub time: Instant,
}

/// The application: state and callbacks around the [`Ui`].
pub trait App: 'static {
    /// Runs at the start of every display refresh while frames are wanted.
    /// Call [`Ui::request_frame`] to keep ticking without a change, or
    /// [`Ui::wake_at`] to sleep until a timer is due.
    fn frame(&mut self, _ui: &mut Ui, _info: &FrameInfo) {}
    fn key(&mut self, _ui: &mut Ui, _key: &str) {}
    /// Runs once before the process ends: on Quit, or when the window closes.
    fn closing(&mut self, _ui: &mut Ui) {}
}

struct State {
    ui: Ui,
    app: Box<dyn App>,
    renderer: Renderer,
    layer: Retained<CAMetalLayer>,
    link: Option<Retained<CADisplayLink>>,
    timer: Option<Retained<NSTimer>>,
    frames: u64,
}

#[derive(Default)]
pub struct ViewIvars {
    state: RefCell<Option<State>>,
    /// The cursor the window shows.
    cursor: Cell<Cursor>,
    /// Set once the window has closed, so `App::closing` runs once.
    closed: Cell<bool>,
}

thread_local! {
    /// The window's view, once `run` has made it. Only the main thread has one.
    static WINDOW: RefCell<Option<Retained<WeftView>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WeftView"]
    #[ivars = ViewIvars]
    struct WeftView;

    impl WeftView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(step:))]
        fn step(&self, _link: &CADisplayLink) {
            self.frame();
        }

        #[unsafe(method(wake:))]
        fn wake(&self, _timer: &NSTimer) {
            let Ok(mut guard) = self.ivars().state.try_borrow_mut() else { return };
            let Some(st) = guard.as_mut() else { return };
            st.timer = None;
            if let Some(link) = &st.link {
                link.setPaused(false);
            }
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(Event::MouseMove { pos });
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(Event::MouseMove { pos });
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.dispatch(Event::MouseExit);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(Event::MouseDown { pos });
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(Event::MouseUp { pos });
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let pos = self.position(event);
            let (dx, dy) = (event.scrollingDeltaX(), event.scrollingDeltaY());
            let factor = if event.hasPreciseScrollingDeltas() { 1. } else { 20. };
            self.dispatch(Event::Scroll { pos, delta: Point { x: -(dx * factor) as f32, y: -(dy * factor) as f32 } });
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let chars = event.charactersIgnoringModifiers().map(|c| c.to_string());
            let key = weft_key(chars.as_deref().unwrap_or(""), event.keyCode(), event.modifierFlags());
            // Keys typed into a focused input go to AppKit, except Tab, which
            // the focus may take. AppKit answers through the text input client
            // below, which borrows the state, so no borrow is held here.
            if self.is_editing() && key.name != "tab" {
                self.interpretKeyEvents(&NSArray::from_slice(&[event]));
                return;
            }
            let Some(chars) = chars else { return };
            let mut handled = false;
            self.act(|ui| handled = ui.key(&key));
            if handled {
                return;
            }
            if self.is_editing() {
                self.interpretKeyEvents(&NSArray::from_slice(&[event]));
                return;
            }
            let key = shortcut_key(chars, event.keyCode());
            self.with_state(|st| st.app.key(&mut st.ui, &key));
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            match self.shortcut_command(event) {
                Some(command) => {
                    self.edit(command);
                    true
                }
                None => false,
            }
        }

        #[unsafe(method(cut:))]
        fn cut(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Cut);
        }

        #[unsafe(method(copy:))]
        fn copy(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Copy);
        }

        #[unsafe(method(paste:))]
        fn paste(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Paste);
        }

        #[unsafe(method(selectAll:))]
        fn select_all(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::SelectAll);
        }

        /// The Edit items are enabled only while a text input has focus.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, _item: &NSMenuItem) -> bool {
            self.is_editing()
        }


        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.resized();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            self.resized();
        }
    }

    unsafe impl NSObjectProtocol for WeftView {}

    unsafe impl NSTextInputClient for WeftView {
        #[unsafe(method(insertText:replacementRange:))]
        unsafe fn insert_text_replacement_range(&self, string: &AnyObject, replacement: NSRange) {
            let text = plain_text(string);
            self.act(|ui| {
                select_replacement(ui, replacement);
                ui.edit(EditCommand::Insert(text));
            });
        }

        #[unsafe(method(doCommandBySelector:))]
        unsafe fn do_command_by_selector(&self, selector: Sel) {
            let name = selector.name().to_str().unwrap_or_default();
            if let Some(key) = keys::key_for_selector(name) {
                // During a composition, Escape only ends it, and the text stays, as the input system does.
                if self.is_composing() {
                    self.act(|ui| {
                        ui.edit(EditCommand::Unmark);
                    });
                } else {
                    self.act(|ui| {
                        ui.key(&key);
                    });
                }
            } else if let Some(command) = keys::command_for_selector(name) {
                self.edit(command);
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        unsafe fn set_marked_text(&self, string: &AnyObject, selected: NSRange, replacement: NSRange) {
            let text = plain_text(string);
            let start = keys::utf16_to_byte(&text, selected.location);
            let end = keys::utf16_to_byte(&text, selected.location.saturating_add(selected.length));
            self.act(|ui| {
                // A replacement range only replaces text when no composition is under way.
                if ui.focused().and_then(|id| ui.input_marked(id)).is_none() {
                    select_replacement(ui, replacement);
                }
                ui.edit(EditCommand::Mark { text, selected: start..end });
            });
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.edit(EditCommand::Unmark);
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            self.focused_input().map_or_else(no_range, |f| utf16_range(&f.text, f.selection))
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            self.focused_input().and_then(|f| f.marked.map(|m| utf16_range(&f.text, m))).unwrap_or_else(no_range)
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.focused_input().is_some_and(|f| f.marked.is_some())
        }

        /// Nil: the input has no attributed text to give.
        #[unsafe(method(attributedSubstringForProposedRange:actualRange:))]
        unsafe fn attributed_substring(&self, _range: NSRange, _actual: NSRangePointer) -> *mut NSAttributedString {
            std::ptr::null_mut()
        }

        /// An empty array, autoreleased as AppKit expects.
        #[unsafe(method(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> *mut NSArray<NSAttributedStringKey> {
            Retained::autorelease_return(NSArray::new())
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        unsafe fn first_rect(&self, range: NSRange, actual: NSRangePointer) -> NSRect {
            if !actual.is_null() {
                unsafe { *actual = range };
            }
            self.caret_on_screen()
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index(&self, _point: NSPoint) -> usize {
            NSNotFound as usize
        }
    }

    unsafe impl NSWindowDelegate for WeftView {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.run_closing();
            std::process::exit(0);
        }
    }

    unsafe impl NSApplicationDelegate for WeftView {
        /// Quit ends the app through here, so `App::closing` runs on Quit too.
        #[unsafe(method(applicationWillTerminate:))]
        fn application_will_terminate(&self, _notification: &NSNotification) {
            self.run_closing();
        }
    }
);

/// Unpauses the display link when the Ui wants a frame.
fn wake_link(st: &State) {
    if st.ui.wants_frame()
        && let Some(link) = &st.link
    {
        link.setPaused(false);
    }
}

/// Runs `f` on the main thread with the window's Ui, and wakes the window so
/// the change is drawn. Callable from any thread. Calls from one thread run in
/// order. A call made before the window exists runs once it does, and a call
/// made after the window closed is dropped.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    main_queue::push(Box::new(f));
}

/// Runs the queued [`on_main`] jobs in order, on the main thread.
fn drain_main_queue() {
    let view = WINDOW.with(|w| w.borrow().clone());
    let window = match &view {
        None => Window::Pending,
        Some(view) if view.ivars().closed.get() => Window::Closed,
        Some(_) => Window::Open,
    };
    // Only the jobs queued before this drain run now. A job queued by a job
    // waits for the next drain, so a job that queues jobs cannot hold the loop.
    let mut budget = main_queue::len();
    while budget > 0 {
        budget -= 1;
        let Some(job) = main_queue::pop() else { return };
        let busy = view.as_ref().is_some_and(|view| view.ivars().state.try_borrow_mut().is_err());
        match (main_queue::turn(window, busy), &view) {
            (Turn::Run, Some(view)) => view.act(job),
            (Turn::PostAgain, _) => {
                main_queue::put_back(job);
                main_queue::schedule();
                return;
            }
            (Turn::Wait, _) => {
                main_queue::put_back(job);
                return;
            }
            _ => {
                main_queue::clear();
                return;
            }
        }
    }
}

/// Shows the system cursor of a weft cursor.
fn show_cursor(cursor: Cursor) {
    match cursor {
        Cursor::Default => NSCursor::arrowCursor().set(),
        Cursor::Pointer => NSCursor::pointingHandCursor().set(),
        Cursor::Text => NSCursor::IBeamCursor().set(),
    }
}

impl WeftView {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ViewIvars::default());
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    fn position(&self, event: &NSEvent) -> Point {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        Point { x: p.x as f32, y: p.y as f32 }
    }

    fn with_state(&self, f: impl FnOnce(&mut State)) {
        let Ok(mut guard) = self.ivars().state.try_borrow_mut() else { return };
        let Some(st) = guard.as_mut() else { return };
        f(st);
        wake_link(st);
    }

    /// Runs `App::closing` once. Later calls to [`on_main`] are dropped. The
    /// flag is set only when `closing` ran, so a call skipped because the
    /// state was borrowed can still run.
    fn run_closing(&self) {
        if self.ivars().closed.get() {
            return;
        }
        let mut ran = false;
        self.with_state(|st| {
            st.app.closing(&mut st.ui);
            ran = true;
        });
        if ran {
            self.ivars().closed.set(true);
        }
    }

    fn dispatch(&self, event: Event) {
        self.act(|ui| {
            ui.dispatch(event);
        });
    }

    /// Runs `f` on the Ui and updates the cursor, as an event does. Returns
    /// whether the focus left the input it was on.
    fn update(&self, f: impl FnOnce(&mut Ui)) -> bool {
        let mut lost = false;
        self.with_state(|st| {
            let before = st.ui.focused();
            // A hover that starts a transition begins at the time now, not at the last frame.
            st.ui.advance_to(Instant::now());
            f(&mut st.ui);
            lost = before.is_some() && st.ui.focused() != before;
            let cursor = st.ui.cursor();
            if cursor != self.ivars().cursor.get() {
                self.ivars().cursor.set(cursor);
                show_cursor(cursor);
            }
        });
        lost
    }

    /// [`Self::update`], and then the end of a composition that lost its input.
    fn act(&self, f: impl FnOnce(&mut Ui)) {
        if self.update(f) {
            self.discard_composition();
        }
    }

    fn edit(&self, command: EditCommand) {
        self.act(|ui| {
            ui.edit(command);
        });
    }

    /// Tells the input system to drop its composition. AppKit calls back into
    /// the view from here, so no borrow of the state may be held.
    fn discard_composition(&self) {
        if let Some(context) = self.inputContext() {
            context.discardMarkedText();
        }
    }

    /// Reads the Ui, if the state is free.
    fn read_ui<R>(&self, f: impl FnOnce(&Ui) -> R) -> Option<R> {
        let guard = self.ivars().state.try_borrow().ok()?;
        guard.as_ref().map(|st| f(&st.ui))
    }

    /// The edit that a Command shortcut makes in the focused input, if the
    /// event is one. Shortcuts with Shift, Control or Option are not edits.
    fn shortcut_command(&self, event: &NSEvent) -> Option<EditCommand> {
        let flags = event.modifierFlags();
        let plain_command = flags.contains(NSEventModifierFlags::Command)
            && !flags.intersects(NSEventModifierFlags::Shift | NSEventModifierFlags::Control | NSEventModifierFlags::Option);
        if !plain_command || !self.is_editing() {
            return None;
        }
        let chars = event.charactersIgnoringModifiers()?;
        keys::shortcut_command(&shortcut_key(chars.to_string(), event.keyCode()))
    }

    /// Whether the focused input has a composition under way.
    fn is_composing(&self) -> bool {
        self.read_ui(|ui| ui.focused_input().and_then(|id| ui.input_marked(id)).is_some()).unwrap_or(false)
    }

    fn is_editing(&self) -> bool {
        self.read_ui(|ui| ui.focused_input().is_some()).unwrap_or(false)
    }

    /// The text and the selection of the focused input, as the input system reads them.
    fn focused_input(&self) -> Option<Focused> {
        self.read_ui(|ui| {
            let id = ui.focused_input()?;
            Some(Focused {
                text: ui.input_text(id)?.to_string(),
                selection: ui.input_selection(id)?,
                marked: ui.input_marked(id),
                caret: ui.caret_rect(id),
            })
        })
        .flatten()
    }

    /// The caret of the focused input, in screen coordinates, so the candidate window opens under it.
    fn caret_on_screen(&self) -> NSRect {
        let Some(caret) = self.focused_input().and_then(|f| f.caret) else { return NSRect::ZERO };
        let in_window = self.convertRect_toView(ns_rect(caret), None);
        self.window().map_or(in_window, |window| window.convertRectToScreen(in_window))
    }


    fn scale(&self) -> f64 {
        self.window().map_or(1., |w| w.backingScaleFactor())
    }

    fn resized(&self) {
        let bounds = self.bounds();
        let scale = self.scale();
        self.with_state(|st| {
            st.layer.setContentsScale(scale);
            st.layer.setDrawableSize(CGSize {
                width: (bounds.size.width * scale).round(),
                height: (bounds.size.height * scale).round(),
            });
            st.ui.set_viewport(Size { w: bounds.size.width as f32, h: bounds.size.height as f32 }, scale as f32);
        });
    }

    fn frame(&self) {
        if self.draw_frame() {
            self.discard_composition();
        }
    }

    /// Runs one frame and draws it. Returns whether the focus left its input.
    fn draw_frame(&self) -> bool {
        let Ok(mut guard) = self.ivars().state.try_borrow_mut() else { return false };
        let Some(st) = guard.as_mut() else { return false };
        let before = st.ui.focused();
        self.tick(st);
        before.is_some() && st.ui.focused() != before
    }

    fn tick(&self, st: &mut State) {
        st.frames += 1;
        let info = FrameInfo { frame: st.frames, time: Instant::now() };
        st.ui.advance_to(info.time);
        st.app.frame(&mut st.ui, &info);
        let wake = st.ui.take_wake();
        let tick = st.ui.take_tick();
        if !st.ui.wants_frame() {
            if tick {
                return;
            }
            if let Some(link) = &st.link {
                link.setPaused(true);
            }
            if let Some(old) = st.timer.take() {
                old.invalidate();
            }
            if let Some(at) = wake {
                let delay = at.saturating_duration_since(Instant::now()).as_secs_f64();
                // SAFETY: the view outlives its timers: the window keeps it until the process exits.
                let timer = unsafe {
                    NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(delay, self, sel!(wake:), None, false)
                };
                unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
                st.timer = Some(timer);
            }
            return;
        }
        st.ui.prepare();
        st.renderer.draw(&st.ui, &st.layer);
    }
}

/// The focused input, as the input system reads it.
struct Focused {
    text: String,
    selection: Range<usize>,
    marked: Option<Range<usize>>,
    caret: Option<Rect>,
}

/// The text of an `NSString` or an `NSAttributedString`, as AppKit passes text.
fn plain_text(object: &AnyObject) -> String {
    if let Some(text) = object.downcast_ref::<NSString>() {
        text.to_string()
    } else if let Some(text) = object.downcast_ref::<NSAttributedString>() {
        text.string().to_string()
    } else {
        String::new()
    }
}

/// Selects the focused input's text in the UTF-16 `range` that AppKit gives
/// as a replacement. Nothing is selected for AppKit's "no range".
fn select_replacement(ui: &mut Ui, range: NSRange) {
    if range.location == NSNotFound as usize {
        return;
    }
    let Some(id) = ui.focused_input() else { return };
    let Some(bytes) = ui.input_text(id).map(|text| {
        keys::utf16_to_byte(text, range.location)..keys::utf16_to_byte(text, range.location.saturating_add(range.length))
    }) else {
        return;
    };
    ui.set_input_selection(id, bytes);
}

/// AppKit's "no range": a location of NSNotFound and a length of 0.
fn no_range() -> NSRange {
    NSRange { location: NSNotFound as usize, length: 0 }
}

/// The UTF-16 range of the bytes `bytes` in `text`.
fn utf16_range(text: &str, bytes: Range<usize>) -> NSRange {
    let start = keys::byte_to_utf16(text, bytes.start);
    NSRange { location: start, length: keys::byte_to_utf16(text, bytes.end) - start }
}

fn ns_rect(rect: Rect) -> NSRect {
    NSRect::new(NSPoint::new(rect.x as f64, rect.y as f64), NSSize::new(rect.w as f64, rect.h as f64))
}

/// Whether the system shows dark windows.
pub fn dark_appearance() -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let app = NSApplication::sharedApplication(mtm);
    let appearance = app.effectiveAppearance();
    appearance.name().to_string().contains("Dark")
}

/// Opens the window and runs the application until it closes. `build`
/// receives the empty root (full window size) and returns the application.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let mtm = MainThreadMarker::new().expect("run on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    // Without activation the app stays out of the Dock and the menu bar.
    let policy = if options.activate { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
    app.setActivationPolicy(policy);
    if options.activate {
        menu::install(mtm, &app, &options.title);
    }
    let rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(options.width, options.height));
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect,
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(&options.title));
    window.setAcceptsMouseMovedEvents(true);
    let view = WeftView::new(mtm, rect);
    window.setContentView(Some(&view));
    let responder: &NSResponder = &view;
    window.makeFirstResponder(Some(responder));
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            rect,
            NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect,
            Some(&view),
            None,
        )
    };
    view.addTrackingArea(&area);
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    app.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    window.center();
    let scale = window.backingScaleFactor();

    let mut renderer = Renderer::new();
    let c = options.clear;
    renderer.clear = [c.r as f64, c.g as f64, c.b as f64, c.a as f64];
    let layer = CAMetalLayer::new();
    layer.setDevice(Some(renderer.device()));
    layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    layer.setFramebufferOnly(true);
    layer.setOpaque(true);
    layer.setContentsScale(scale);
    layer.setDrawableSize(CGSize { width: options.width * scale, height: options.height * scale });
    view.setLayer(Some(&layer));
    view.setWantsLayer(true);

    let text = CoreText::new(&renderer);
    let root: El = div().size_full();
    let mut ui = Ui::new(Box::new(text), Size { w: options.width as f32, h: options.height as f32 }, scale as f32, root);
    ui.set_clipboard(Box::new(SystemClipboard::general()));
    let application = build(&mut ui);
    view.ivars().state.replace(Some(State { ui, app: application, renderer, layer, link: None, timer: None, frames: 0 }));

    let link = unsafe { view.displayLinkWithTarget_selector(&view, sel!(step:)) };
    if let Some(fps) = options.max_fps {
        link.setPreferredFrameRateRange(CAFrameRateRange { minimum: fps, maximum: fps, preferred: fps });
    }
    unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
    if let Some(st) = view.ivars().state.borrow_mut().as_mut() {
        st.link = Some(link);
    }
    WINDOW.with(|w| *w.borrow_mut() = Some(view.clone()));

    if options.activate {
        window.makeKeyAndOrderFront(None);
        app.activate();
    } else {
        // Shown in front of the other apps' windows, but never key: the keyboard stays where it was.
        window.orderFrontRegardless();
    }
    app.run();
    std::process::exit(0)
}

/// The time of frame `frame` (from 1) in a capture that starts at `start`:
/// frames run at 60 Hz, so a shot is the same on every run.
fn frame_time(start: Instant, frame: u64) -> Instant {
    start + Duration::from_secs_f64(frame as f64 / 60.)
}

/// Runs `frames` application frames without a window, draws the last one
/// at `scale` and writes it to `path` as a PNG. `build` is as in [`run`].
pub fn snapshot(
    options: &WindowOptions,
    scale: f64,
    frames: u64,
    path: &Path,
    build: impl FnOnce(&mut Ui) -> Box<dyn App>,
) -> std::io::Result<()> {
    let mut renderer = Renderer::new();
    let c = options.clear;
    renderer.clear = [c.r as f64, c.g as f64, c.b as f64, c.a as f64];
    let text = CoreText::new(&renderer);
    let root: El = div().size_full();
    let mut ui = Ui::new(Box::new(text), Size { w: options.width as f32, h: options.height as f32 }, scale as f32, root);
    let mut application = build(&mut ui);
    let start = Instant::now();
    for frame in 1..=frames {
        let now = frame_time(start, frame);
        ui.advance_to(now);
        application.frame(&mut ui, &FrameInfo { frame, time: now });
        ui.take_wake();
        ui.take_tick();
        ui.prepare();
    }
    let width = (options.width * scale).round() as usize;
    let height = (options.height * scale).round() as usize;
    let mut pixels = renderer.capture(&ui, width, height);
    png::write(path, &mut pixels, width, height)
}
