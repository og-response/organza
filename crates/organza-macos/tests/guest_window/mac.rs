//! A program with an event loop, a menu bar and a delegate of its own opens
//! Organza's window, closes it and opens another. The program must go on, get
//! its menu bar back, and keep nothing of the closed window.

use std::cell::{Cell, RefCell};
use std::io::ErrorKind;
use std::time::{Duration, Instant};

use organza::{App, FrameInfo, Ui, WindowOptions, div};
use organza_macos::sys::appkit::{NSApplication, NSApplicationActivationPolicy, NSMenu, NSWindow};
use organza_macos::sys::dispatch::on_main_queue;
use organza_macos::sys::foundation::{NSNotification, NSObject, NSString};
use organza_macos::sys::runtime::ObjectType;
use organza_macos::sys::{MainThreadMarker, Object, Retained, Sel, Weak, messages, selector, subclass};
use organza_macos::{bring_to_front, on_main, open};

const TITLE: &str = "Guest";
/// How long a step may take to show its effect.
const PATIENCE: Duration = Duration::from_secs(20);

thread_local! {
    static FRAMES: Cell<u32> = const { Cell::new(0) };
    static CLOSINGS: Cell<u32> = const { Cell::new(0) };
    static DROPS: Cell<u32> = const { Cell::new(0) };
    static QUITS: Cell<u32> = const { Cell::new(0) };
    /// Whether the program's own delegate heard of the end.
    static HEARD: Cell<bool> = const { Cell::new(false) };
    static FIRST: RefCell<Option<(Weak<NSWindow>, Weak<NSObject>)>> = const { RefCell::new(None) };
}

subclass! {
    /// The program's own delegate, which Organza must leave in place.
    struct OrganzaHostDelegate: NSObject, state: (), protocols: ["NSApplicationDelegate"];
    const METHODS;

    override "applicationWillTerminate:" fn will_terminate(&self, _notification: &NSNotification) {
        HEARD.set(true);
    }
}

messages! {
    const SENT;

    impl OrganzaHostDelegate {
        super_init with_state() -> Retained<OrganzaHostDelegate> = "init";
    }
}

/// Sends a message that Organza itself has no use for, and that takes a sender.
fn send(object: &Object, action: Sel) {
    #[link(name = "objc", kind = "dylib")]
    unsafe extern "C-unwind" {
        fn objc_msgSend();
    }
    // SAFETY: both messages of this test take one object, which may be nil, and answer nothing.
    unsafe {
        let entry: unsafe extern "C-unwind" fn(*const Object, Sel, *const Object) =
            std::mem::transmute(objc_msgSend as unsafe extern "C-unwind" fn());
        entry(object, action, std::ptr::null());
    }
}

struct Page;

impl App for Page {
    fn frame(&mut self, _: &mut Ui, _: &FrameInfo) {
        FRAMES.set(FRAMES.get() + 1);
    }

    fn closing(&mut self, _: &mut Ui) {
        CLOSINGS.set(CLOSINGS.get() + 1);
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        DROPS.set(DROPS.get() + 1);
    }
}

fn check(holds: bool, what: &str) {
    if !holds {
        eprintln!("guest window: FAILED: {what}");
        std::process::exit(1);
    }
    eprintln!("guest window: {what}");
}

fn app() -> Retained<NSApplication> {
    NSApplication::shared(MainThreadMarker::new().expect("the main thread"))
}

fn window() -> Option<Retained<NSWindow>> {
    let windows = app().windows();
    let mut windows = windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok());
    windows.find(|window| window.title().to_string() == TITLE)
}

fn open_page() -> std::io::Result<()> {
    let options = WindowOptions { title: TITLE.into(), width: 320., height: 200., ..Default::default() };
    let quit = || QUITS.set(QUITS.get() + 1);
    open(options, quit, |ui| {
        ui.append(ui.root(), div().size_full());
        Box::new(Page)
    })
}

fn menus_of(menu: Option<Retained<NSMenu>>) -> isize {
    menu.map_or(-1, |menu| menu.count())
}

/// Runs `then` once `ready` holds, between two events.
fn when(what: &'static str, since: Instant, ready: fn() -> bool, then: fn()) {
    on_main_queue(move || {
        if ready() {
            eprintln!("guest window: {what}");
            return then();
        }
        check_time(what, since);
        std::thread::sleep(Duration::from_millis(5));
        when(what, since, ready, then);
    });
}

fn check_time(what: &str, since: Instant) {
    if since.elapsed() > PATIENCE {
        check(false, what);
    }
}

fn wait(what: &'static str, ready: fn() -> bool, then: fn()) {
    when(what, Instant::now(), ready, then);
}

/// The program's bar has no item, and that of the window has three menus.
const OWN_BAR: isize = 0;
const GUEST_BAR: isize = 3;

fn start() {
    open_page().expect("a window");
    let again = open_page().expect_err("one window at a time");
    check(again.kind() == ErrorKind::AlreadyExists, "a second window is refused");
    wait("the page draws in the program's event loop", || FRAMES.get() > 0, with_keyboard);
}

fn with_keyboard() {
    wait(
        "the window has the keyboard",
        || window().is_some_and(|w| w.is_key()),
        || {
            check(menus_of(app().main_menu()) == GUEST_BAR, "the bar is that of the window");
            let bar = app().main_menu().expect("a bar");
            let quit = bar.item_at(0).and_then(|item| item.submenu()).and_then(|menu| menu.item_at(4));
            let action = quit.and_then(|item| item.action()).expect("a Quit item");
            check(action.name() == c"organzaQuit:", "Quit asks the program");
            on_main(|_| {});
            close_first();
        },
    );
}

fn close_first() {
    let first = window().expect("the window");
    let view = first.content_view().expect("a view");
    FIRST.set(Some((Weak::new(&*first), Weak::new(view.downcast_ref::<NSObject>().expect("an object")))));
    send(first.as_object(), selector!("performClose:"));
    wait(
        "the page is dropped",
        || DROPS.get() == 1,
        || {
            check(CLOSINGS.get() == 1, "the page heard that it closes, once");
            check(menus_of(app().main_menu()) == OWN_BAR, "the program has its bar again");
            check(!bring_to_front(), "there is no window to show");
            wait("nothing of the window is left", nothing_left, open_second);
        },
    );
}

fn nothing_left() -> bool {
    FIRST.with_borrow(|first| {
        first.as_ref().is_some_and(|(window, view)| window.load().is_none() && view.load().is_none())
    })
}

fn open_second() {
    FRAMES.set(0);
    open_page().expect("a second window");
    check(bring_to_front(), "the second window is shown");
    wait(
        "the second page draws",
        || FRAMES.get() > 0,
        || {
            check(QUITS.get() == 0, "no one asked to quit");
            send(app().as_object(), selector!("terminate:"));
        },
    );
}

/// The last thing of the process, however it ends.
extern "C" fn ended() {
    unsafe extern "C" {
        fn _exit(status: i32) -> !;
    }
    if !HEARD.get() || CLOSINGS.get() != 2 {
        eprintln!("guest window: FAILED: the program and the second page hear that the application ends");
        // SAFETY: it ends the process at once, with a status that says so.
        unsafe { _exit(1) };
    }
    eprintln!("guest window: 1 test passed");
}

pub fn main() {
    let mtm = MainThreadMarker::new().expect("the test runs on the main thread");
    let app = NSApplication::shared(mtm);
    app.set_activation_policy(NSApplicationActivationPolicy::Regular);
    app.set_main_menu(Some(&NSMenu::with_title(mtm, &NSString::from_text("Host"))));
    let delegate = OrganzaHostDelegate::with_state(());
    // SAFETY: the class follows the protocol, and the delegate lives until the process ends.
    unsafe { app.set_delegate(Some(delegate.as_object())) };
    unsafe extern "C" {
        fn atexit(run: extern "C" fn()) -> i32;
    }
    // SAFETY: the function takes nothing and lives as long as the process.
    unsafe { atexit(ended) };
    on_main_queue(start);
    app.run();
}
