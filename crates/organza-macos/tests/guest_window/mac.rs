//! A program with an event loop, a menu bar and a delegate of its own opens
//! Organza's window, closes it and opens another. The program must go on, get
//! its menu bar back, and keep nothing of the closed window. Nobody sees the windows.

use std::cell::{Cell, RefCell};
use std::io::ErrorKind;
use std::time::{Duration, Instant};

use organza::{App, FrameInfo, Menu, MenuItem, Ui, WindowOptions, div};
use organza_macos::sys::appkit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSWindow,
};
use organza_macos::sys::dispatch::on_main_queue;
use organza_macos::sys::foundation::{NSNotification, NSNotificationCenter, NSObject, NSString};
use organza_macos::sys::geometry::CGPoint;
use organza_macos::sys::runtime::{Bool, ObjectType};
use organza_macos::sys::{
    MainThreadMarker, Object, Retained, Sel, Weak, autoreleasepool, messages, selector, subclass,
};
use organza_macos::{bring_to_front, on_main, open};

#[path = "../unseen/mod.rs"]
#[allow(dead_code)]
mod unseen;

const TITLE: &str = "Guest";
/// A window that the page of the first one opens.
const OTHER: &str = "Another guest";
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

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    fn objc_msgSend();
}

/// Sends a message that Organza itself has no use for, and that takes a sender.
fn send(object: &Object, action: Sel) {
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
    window_named(TITLE)
}

fn window_named(title: &str) -> Option<Retained<NSWindow>> {
    let windows = app().windows();
    let mut windows = windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok());
    windows.find(|window| window.title().to_string() == title)
}

fn open_page() -> std::io::Result<()> {
    let options = WindowOptions { title: TITLE.into(), width: 320., height: 200., ..Default::default() };
    let quit = || QUITS.set(QUITS.get() + 1);
    open(options, quit, |ui| {
        unseen::hide(TITLE);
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
        if autoreleasepool(ready) {
            eprintln!("guest window: {what}");
            return then();
        }
        check_time(what, since);
        wake_the_loop();
        std::thread::sleep(Duration::from_millis(5));
        when(what, since, ready, then);
    });
}

/// `NSEventTypeMouseMoved`.
const MOUSE_MOVED: usize = 5;

/// Gives the event loop a movement of the pointer over no window: AppKit lets
/// go of what an event left behind when the next one comes.
fn wake_the_loop() {
    let none = NSEventModifierFlags(0);
    let event = NSEvent::mouse_event(NSEventType(MOUSE_MOVED), CGPoint::default(), none, 0., 0, None, 0, 0, 0.);
    let event = event.expect("an event");
    // SAFETY: the message takes an event and a `BOOL`, and answers nothing.
    unsafe {
        let entry: unsafe extern "C-unwind" fn(*const Object, Sel, *const Object, Bool) =
            std::mem::transmute(objc_msgSend as unsafe extern "C-unwind" fn());
        entry(app().as_object(), selector!("postEvent:atStart:"), event.as_object(), Bool::from(false));
    }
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

/// The runner of a test may not give the keyboard to a program with no bundle,
/// so the window is told that it has it, as AppKit tells it.
fn with_keyboard() {
    check(menus_of(app().main_menu()) == OWN_BAR || window().is_some_and(|w| w.is_key()), "the bar is the program's");
    tell(&window().expect("the window"), "NSWindowDidBecomeKeyNotification");
    let bar = app().main_menu().expect("a bar");
    check(bar.count() == GUEST_BAR, "with the keyboard the bar is that of the window");
    let quit = bar.item_at(0).and_then(|item| item.submenu()).and_then(|menu| menu.item_at(4));
    let action = quit.and_then(|item| item.action()).expect("a Quit item");
    check(action.name() == c"organzaQuit:", "Quit asks the program");
    let view = page_view(&window().expect("the window"));
    send(&view, action);
    check(QUITS.replace(0) == 1, "the program is asked once");
    tell(&window().expect("the window"), "NSWindowDidResignKeyNotification");
    check(menus_of(app().main_menu()) == OWN_BAR, "without the keyboard the bar is the program's");
    open_other();
}

/// The page opens another window, whose bar has one menu more.
fn open_other() {
    on_main(|ui| {
        let menus = vec![Menu::new("Pages").item(MenuItem::new("Next", |_| ()))];
        let options = WindowOptions { title: OTHER.into(), width: 320., height: 200., menus, ..Default::default() };
        ui.open_window(options, |_| {
            unseen::hide(OTHER);
            Box::new(())
        });
    });
    wait(
        "another window",
        || window_named(OTHER).is_some_and(|window| window.is_visible()),
        || {
            let other = window_named(OTHER).expect("the other window");
            tell(&other, "NSWindowDidBecomeKeyNotification");
            check(menus_of(app().main_menu()) == GUEST_BAR + 1, "it has a bar of its own");
            tell(&other, "NSWindowDidResignKeyNotification");
            tell(&window().expect("the window"), "NSWindowDidBecomeKeyNotification");
            check(menus_of(app().main_menu()) == GUEST_BAR, "the first window has its bar again");
            autoreleasepool(|| send(other.as_object(), selector!("performClose:")));
            wait("the other window is gone", || window_named(OTHER).is_none(), close_first);
        },
    );
}

/// Organza's view, in the plain one that fills the window.
fn page_view(window: &NSWindow) -> Retained<Object> {
    let views = window.content_view().expect("a view").subviews();
    views.iter().last().expect("Organza's view")
}

fn tell(window: &NSWindow, name: &str) {
    let (center, name) = (NSNotificationCenter::shared(), NSString::from_text(name));
    // SAFETY: the message takes a string and an object, and answers nothing.
    unsafe {
        let entry: unsafe extern "C-unwind" fn(*const Object, Sel, *const Object, *const Object) =
            std::mem::transmute(objc_msgSend as unsafe extern "C-unwind" fn());
        entry(center.as_object(), selector!("postNotificationName:object:"), name.as_object(), window.as_object());
    }
}

fn close_first() {
    let first = window().expect("the window");
    let view = page_view(&first);
    FIRST.set(Some((Weak::new(&*first), Weak::new(view.downcast_ref::<NSObject>().expect("an object")))));
    autoreleasepool(|| send(first.as_object(), selector!("performClose:")));
    wait(
        "the page is dropped",
        || DROPS.get() == 1,
        || {
            check(CLOSINGS.get() == 1, "the page heard that it closes, once");
            check(menus_of(app().main_menu()) == OWN_BAR, "the program has its bar again");
            check(!bring_to_front(), "there is no window to show");
            on_main(|_| check(false, "a call for the closed window is dropped"));
            wait(
                "the closed window is gone",
                || is_gone(|(window, _)| window.load().is_none()),
                || {
                    wait("its view is gone", || is_gone(|(_, view)| view.load().is_none()), open_second);
                },
            );
        },
    );
}

fn is_gone(ask: fn(&(Weak<NSWindow>, Weak<NSObject>)) -> bool) -> bool {
    FIRST.with_borrow(|first| first.as_ref().is_some_and(ask))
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
    // A program that is not regular is not in the Dock, and a prohibited one never gets the keyboard.
    let hidden = unseen::is_unseen();
    let policy =
        if hidden { NSApplicationActivationPolicy::Prohibited } else { NSApplicationActivationPolicy::Regular };
    app.set_activation_policy(policy);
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
