//! Drives a real window with key presses and calls to the text input client,
//! and checks the text inputs after each step:
//! `cargo run -p organza-macos --example input_drive`. It prints one line per
//! check, exits 0 when all pass and 1 otherwise, and stops by itself within
//! about five seconds. Every event goes to this window only. The window is
//! shown without taking the keyboard, and the last check proves it.

#[cfg(target_os = "macos")]
fn main() {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::fmt::Debug;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use organza::{Color, Key, MemoryClipboard, NodeId, Slot, Ui, div, rgb, text_input};
    use organza_macos::sys::MainThreadMarker;
    use organza_macos::sys::appkit::{
        NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSTextInputClient, NSWindow,
    };
    use organza_macos::sys::dispatch::on_main_queue;
    use organza_macos::sys::foundation::NSString;
    use organza_macos::sys::geometry::{CGPoint, NOT_FOUND, NSRange};
    use organza_macos::sys::runtime::ObjectType;
    use organza_macos::{App, FrameInfo, SystemClipboard, WindowOptions};

    /// Frames to wait after each step, so its events are handled before the next.
    const GAP: u32 = 2;
    const LIMIT: Duration = Duration::from_millis(4500);
    const TITLE: &str = "Input drive";

    /// The checks that failed. A check that fails on the main queue counts here too.
    static FAILED: AtomicUsize = AtomicUsize::new(0);

    struct Ids {
        single: NodeId,
        multi: NodeId,
    }

    type Act = Box<dyn Fn(&mut Ui, &Ids)>;
    type Test = Box<dyn Fn(&Ui, &Ids, &[String]) -> Result<(), String>>;

    enum Step {
        /// Changes the Ui, in a frame.
        Ui(Act),
        /// Checks the Ui, in a frame.
        Check(&'static str, Test),
        /// Sends events or calls the input client, on the main queue, after the frame.
        Send(Box<dyn FnOnce() + Send>),
        /// Checks AppKit's answers, on the main queue, after the frame.
        AppKit(&'static str, Box<dyn FnOnce() -> Result<(), String> + Send>),
    }

    struct Driver {
        steps: VecDeque<Step>,
        ids: Ids,
        keys: Rc<RefCell<Vec<String>>>,
        wait: u32,
        started: Instant,
    }

    impl App for Driver {
        fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
            ui.request_frame();
            if self.started.elapsed() > LIMIT {
                println!("FAIL the run did not finish within {LIMIT:?}");
                finish(ui, 1);
            }
            if self.wait > 0 {
                self.wait -= 1;
                return;
            }
            let Some(step) = self.steps.pop_front() else {
                finish(ui, i32::from(FAILED.load(Ordering::SeqCst) > 0));
            };
            self.wait = GAP;
            match step {
                Step::Ui(act) => act(ui, &self.ids),
                Step::Check(name, test) => {
                    let keys = self.keys.borrow().clone();
                    report(name, test(ui, &self.ids, &keys));
                }
                Step::Send(work) => on_main_queue(work),
                Step::AppKit(name, check) => on_main_queue(move || report(name, check())),
            }
        }

        fn key(&mut self, _ui: &mut Ui, key: &Key) -> bool {
            self.keys.borrow_mut().push(key.name.clone());
            false
        }
    }

    fn report(name: &str, result: Result<(), String>) {
        match result {
            Ok(()) => println!("PASS {name}"),
            Err(why) => {
                FAILED.fetch_add(1, Ordering::SeqCst);
                println!("FAIL {name}: {why}");
            }
        }
    }

    /// Ends the run: the private clipboard is released, then the process exits.
    fn finish(ui: &mut Ui, code: i32) -> ! {
        ui.set_clipboard(Box::new(MemoryClipboard::default()));
        std::process::exit(code)
    }

    fn expect<T: PartialEq + Debug>(got: T, want: T) -> Result<(), String> {
        if got == want { Ok(()) } else { Err(format!("got {got:?}, want {want:?}")) }
    }

    fn text(ui: &Ui, id: NodeId) -> String {
        ui.input_text(id).unwrap_or_default().to_string()
    }

    /// Runs `f` on this example's window, if it is open.
    fn with_window<R>(f: impl FnOnce(&NSWindow) -> R) -> Option<R> {
        let mtm = MainThreadMarker::new()?;
        let app = NSApplication::shared(mtm);
        let windows = app.windows();
        let mut windows = windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok());
        let window = windows.find(|window| window.title().to_string() == TITLE)?;
        Some(f(&window))
    }

    /// Runs `f` on the view of that window, as the input method sees it.
    fn with_view<R>(f: impl FnOnce(&NSTextInputClient) -> R) -> Option<R> {
        // SAFETY: the content view is Organza's, which is a text input client.
        with_window(|window| window.content_view().map(|view| f(unsafe { view.as_text_client() }))).flatten()
    }

    /// Presses a key in the window. A Command shortcut goes through
    /// `performKeyEquivalent:` first, as AppKit sends it.
    fn press(characters: &str, ignoring: &str, key_code: u16, flags: NSEventModifierFlags) {
        let (typed, plain) = (NSString::from_text(characters), NSString::from_text(ignoring));
        with_window(|window| {
            let event = NSEvent::key_event(
                NSEventType::KeyDown,
                CGPoint { x: 0., y: 0. },
                flags,
                0.,
                window.number(),
                None,
                &typed,
                &plain,
                false,
                key_code,
            );
            if let Some(event) = event
                && !window.perform_key_equivalent(&event)
            {
                window.send_event(&event);
            }
        });
    }

    /// The window never took the keyboard: the app is not active and the window is not key.
    fn never_took_the_keyboard() -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        let active = NSApplication::shared(mtm).is_active();
        let key = with_window(|window| window.is_key()).ok_or("no window")?;
        println!("NSApp.isActive() = {active}, window.isKeyWindow() = {key}");
        expect((active, key), (false, false))
    }

    /// Calls `insertText:replacementRange:` on the view.
    fn insert(text: &'static str, replacement: NSRange) {
        let string = NSString::from_text(text);
        with_view(|view| {
            // SAFETY: the text is a string.
            unsafe { view.insert_text(string.as_object(), replacement) };
        });
    }

    /// Calls `setMarkedText:selectedRange:replacementRange:` on the view.
    fn set_marked(text: &'static str, selected: NSRange) {
        let string = NSString::from_text(text);
        let no_range = NSRange { location: NOT_FOUND, length: 0 };
        with_view(|view| {
            // SAFETY: the text is a string.
            unsafe { view.set_marked_text(string.as_object(), selected, no_range) };
        });
    }

    fn range(location: usize, length: usize) -> NSRange {
        NSRange { location, length }
    }

    fn has_marked_text() -> Option<bool> {
        with_view(NSTextInputClient::has_marked_text)
    }

    /// The caret rectangle that the input system asks for lies on screen, inside the window.
    fn caret_is_inside_the_window() -> Result<(), String> {
        let (caret, frame) = with_window(|window| {
            let view = window.content_view()?;
            // SAFETY: the view is Organza's, which is a text input client, and the range is not asked for.
            let caret = unsafe { view.as_text_client().first_rect(range(0, 0), std::ptr::null_mut()) };
            Some((caret, window.frame()))
        })
        .flatten()
        .ok_or("no window")?;
        let inside = caret.size.width > 0.
            && caret.size.height > 0.
            && caret.origin.x >= frame.origin.x
            && caret.origin.y >= frame.origin.y
            && caret.origin.x + caret.size.width <= frame.origin.x + frame.size.width
            && caret.origin.y + caret.size.height <= frame.origin.y + frame.size.height;
        if inside { Ok(()) } else { Err(format!("caret {caret:?} is not inside the window at {frame:?}")) }
    }

    // US key codes.
    const A: u16 = 0;
    const B: u16 = 11;
    const C: u16 = 8;
    const E: u16 = 14;
    const CONTROL_A: u16 = 0;
    const CONTROL_E: u16 = 14;
    const CONTROL_K: u16 = 40;
    const H: u16 = 4;
    const I: u16 = 34;
    const K: u16 = 40;
    const V: u16 = 9;
    const X: u16 = 7;
    const Z: u16 = 6;
    const RETURN: u16 = 36;
    const BACKSPACE: u16 = 51;
    const ESCAPE: u16 = 53;
    const LEFT: u16 = 123;
    const RIGHT: u16 = 124;
    const LEFT_CHARS: &str = "\u{f702}";
    const RIGHT_CHARS: &str = "\u{f703}";

    fn key(chars: &'static str, code: u16, command: bool, shift: bool) -> Step {
        let held = |flag, on| if on { flag } else { NSEventModifierFlags::EMPTY };
        let flags = held(NSEventModifierFlags::Command, command) | held(NSEventModifierFlags::Shift, shift);
        Step::Send(Box::new(move || press(chars, chars, code, flags)))
    }

    /// A Control key: `typed` is the control character, `plain` the key's letter.
    fn control_key(typed: &'static str, plain: &'static str, code: u16) -> Step {
        Step::Send(Box::new(move || press(typed, plain, code, NSEventModifierFlags::Control)))
    }

    fn check(name: &'static str, test: impl Fn(&Ui, &Ids, &[String]) -> Result<(), String> + 'static) -> Step {
        Step::Check(name, Box::new(test))
    }

    fn appkit(name: &'static str, test: impl FnOnce() -> Result<(), String> + Send + 'static) -> Step {
        Step::AppKit(name, Box::new(test))
    }

    fn focus(which: fn(&Ids) -> NodeId) -> Step {
        Step::Ui(Box::new(move |ui, ids| ui.focus(which(ids))))
    }

    fn set_text(which: fn(&Ids) -> NodeId, value: &'static str) -> Step {
        Step::Ui(Box::new(move |ui, ids| ui.set_input_text(which(ids), value)))
    }

    fn single(ids: &Ids) -> NodeId {
        ids.single
    }

    fn multi(ids: &Ids) -> NodeId {
        ids.multi
    }

    let options = WindowOptions {
        title: TITLE.into(),
        width: 420.,
        height: 300.,
        clear: Color::WHITE,
        max_fps: None,
        activate: false,
        ..Default::default()
    };
    organza_macos::run(options, |ui| {
        let (single_slot, multi_slot) = (Slot::default(), Slot::default());
        let items = [
            text_input("").w(340.).placeholder("Single line").slot(&single_slot),
            text_input("").w(340.).multiline().h(90.).slot(&multi_slot),
        ];
        ui.append(ui.root(), div().size_full().bg(rgb(0xffffff)).p(20.).flex_col().gap(16.).children(items));
        ui.set_clipboard(Box::new(SystemClipboard::private()));
        let ids = Ids { single: single_slot.get().expect("mounted"), multi: multi_slot.get().expect("mounted") };
        let keys = Rc::new(RefCell::new(Vec::new()));

        let steps = VecDeque::from([
            focus(single),
            key("h", H, false, false),
            key("i", I, false, false),
            check("typing goes into the focused single-line input", |ui, ids, _| {
                expect(text(ui, ids.single).as_str(), "hi")
            }),
            key(LEFT_CHARS, LEFT, false, false),
            check("Left moves the caret before the last character", |ui, ids, _| {
                expect(ui.input_selection(ids.single), Some(1..1))
            }),
            key(LEFT_CHARS, LEFT, false, true),
            check("Shift-Left selects the character before the caret", |ui, ids, _| {
                expect(ui.input_selection(ids.single), Some(0..1))
            }),
            key("\u{7f}", BACKSPACE, false, false),
            check("Backspace deletes the selection", |ui, ids, _| expect(text(ui, ids.single).as_str(), "i")),
            focus(multi),
            key("a", A, false, false),
            key("\r", RETURN, false, false),
            key("b", B, false, false),
            check("Return starts a new line in the multi-line input", |ui, ids, _| {
                expect(text(ui, ids.multi).as_str(), "a\nb")
            }),
            key("a", A, true, false),
            key("z", Z, false, false),
            check("Command-A selects all, and typing replaces the selection", |ui, ids, _| {
                expect(text(ui, ids.multi).as_str(), "z")
            }),
            key("a", A, true, false),
            key("c", C, true, false),
            key(RIGHT_CHARS, RIGHT, false, false),
            key("\r", RETURN, false, false),
            key("v", V, true, false),
            check("Command-C copies and Command-V pastes", |ui, ids, _| expect(text(ui, ids.multi).as_str(), "z\nz")),
            key("a", A, true, false),
            key("x", X, true, false),
            check("Command-X cuts the selection", |ui, ids, _| expect(text(ui, ids.multi).as_str(), "")),
            key("v", V, true, false),
            check("Command-V pastes what Command-X cut", |ui, ids, _| expect(text(ui, ids.multi).as_str(), "z\nz")),
            control_key("\u{5}", "e", CONTROL_E),
            check("Control-E moves to the end of the paragraph", |ui, ids, _| {
                expect(ui.input_selection(ids.multi), Some(3..3))
            }),
            control_key("\u{1}", "a", CONTROL_A),
            check("Control-A moves to the start of the paragraph", |ui, ids, _| {
                expect(ui.input_selection(ids.multi), Some(2..2))
            }),
            control_key("\u{b}", "k", CONTROL_K),
            check("Control-K deletes to the end of the paragraph", |ui, ids, _| {
                expect(text(ui, ids.multi).as_str(), "z\n")
            }),
            Step::Ui(Box::new(|ui, _| ui.blur())),
            key("k", K, false, false),
            check("A key with nothing focused reaches App::key", |ui, ids, keys| {
                expect(keys.last().map(String::as_str), Some("k"))?;
                expect(text(ui, ids.multi).as_str(), "z\n")
            }),
            focus(single),
            key("\u{1b}", ESCAPE, false, false),
            check("Escape blurs the focused input", |ui, _, _| expect(ui.focused(), None)),
            set_text(single, ""),
            focus(single),
            key("e", E, false, false),
            check("hold e: the e is typed", |ui, ids, _| expect(text(ui, ids.single).as_str(), "e")),
            Step::Send(Box::new(|| insert("\u{e9}", range(0, 1)))),
            check("hold e, pick \u{e9}: the accent replaces the e before the caret", |ui, ids, _| {
                expect(text(ui, ids.single).as_str(), "\u{e9}")
            }),
            set_text(multi, ""),
            focus(multi),
            appkit("the caret rectangle is on screen, inside the window", caret_is_inside_the_window),
            Step::Send(Box::new(|| set_marked("ni", range(2, 0)))),
            check("setMarkedText shows composing text with an underline", |ui, ids, _| {
                expect(text(ui, ids.multi).as_str(), "ni")?;
                expect(ui.input_marked(ids.multi), Some(0..2))?;
                expect(ui.input_selection(ids.multi), Some(2..2))
            }),
            Step::Send(Box::new(|| insert("\u{4f60}", range(NOT_FOUND, 0)))),
            check("insertText commits the composing text", |ui, ids, _| {
                expect(text(ui, ids.multi).as_str(), "\u{4f60}")?;
                expect(ui.input_marked(ids.multi), None)
            }),
            set_text(multi, ""),
            focus(multi),
            Step::Send(Box::new(|| set_marked("ni", range(2, 0)))),
            Step::Ui(Box::new(|ui, _| ui.blur())),
            check("blurring during a composition keeps the composed text", |ui, ids, _| {
                expect(text(ui, ids.multi).as_str(), "ni")?;
                expect(ui.input_marked(ids.multi), None)
            }),
            appkit("blurring during a composition leaves hasMarkedText false", || {
                expect(has_marked_text().unwrap_or(true), false)
            }),
            appkit("the window never took the keyboard", never_took_the_keyboard),
        ]);

        Box::new(Driver { steps, ids, keys, wait: 0, started: Instant::now() })
    })
}

#[cfg(not(target_os = "macos"))]
fn main() {}
