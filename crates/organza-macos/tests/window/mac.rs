//! A window whose page draws its own title bar, driven from another thread while the main one runs the system's event
//! loop. It is open without taking the keyboard, nobody sees it, and every event goes to it alone.
//!
//! The end of the window is the end of its process, so the test runs the window in a process of its own and looks at
//! what that said.

use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use organza::{Ui, div, rgb};
use organza_macos::sys::MainThreadMarker;
use organza_macos::sys::appkit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSWindow, NSWindowButton, NSWindowOcclusionState,
    NSWindowStyleMask,
};
use organza_macos::sys::dispatch::on_main_queue;
use organza_macos::sys::geometry::{CGPoint, CGSize};
use organza_macos::sys::runtime::ObjectType;
use organza_macos::{App, WindowOptions, on_main, run};

#[path = "../unseen/mod.rs"]
mod unseen;

/// Says to this program that it is the one with the window.
const WITH_WINDOW: &str = "ORGANZA_TEST_WINDOW";
const TITLE: &str = "Its own title bar";
const THE_END: &str = "the app was told that its window closes";
const SIZE: (f64, f64) = (400., 300.);
const LEAST: (f64, f64) = (200., 150.);
const LIMIT: Duration = Duration::from_secs(10);

static CLICKS: AtomicUsize = AtomicUsize::new(0);

struct Page;

impl App for Page {
    fn closing(&mut self, _: &mut Ui) {
        println!("{THE_END}");
    }
}

pub fn main() {
    if std::env::var_os(WITH_WINDOW).is_some() {
        open()
    }
    let program = std::env::current_exe().expect("the path of this program");
    let output = Command::new(program).env(WITH_WINDOW, "1").output().expect("a process with a window");
    let said = String::from_utf8_lossy(&output.stdout);
    print!("{said}{}", String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "the process with the window ended with {}", output.status);
    assert!(said.contains(THE_END), "App::closing runs before the window closes");
}

/// A bar over the whole width that moves the window, with a button of 80 by 32 from 200 on, and one of 80 by 40 at (40, 80).
fn open() -> ! {
    let options = WindowOptions {
        title: TITLE.into(),
        width: SIZE.0,
        height: SIZE.1,
        activate: false,
        decorations: false,
        min_size: Some(LEAST),
        ..Default::default()
    };
    std::thread::spawn(|| {
        if std::panic::catch_unwind(use_window).is_err() {
            std::process::exit(1);
        }
    });
    if unseen::is_unseen() {
        unseen::stay_out_of_the_dock();
    }
    run(options, |ui| {
        unseen::hide(TITLE);
        let click = |_: &mut Ui, _| {
            CLICKS.fetch_add(1, Ordering::SeqCst);
        };
        let button = || div().absolute().w(80.).bg(rgb(0xc04040)).on_click(click);
        let bar = div().window_drag().w_full().h(32.).child(button().left(200.).top(0.).h(32.));
        let below = button().left(40.).top(80.).h(40.);
        ui.append(ui.root(), div().size_full().bg(rgb(0x204060)).child(bar).child(below));
        Box::new(Page)
    })
}

/// What `f` finds in the page, on the main thread.
fn page<T: Send + 'static>(f: impl FnOnce(&mut Ui) -> T + Send + 'static) -> T {
    let (tell, hear) = mpsc::channel();
    on_main(move |ui| tell.send(f(ui)).expect("the test waits"));
    hear.recv_timeout(LIMIT).expect("the page answers")
}

/// What `f` finds in the window, on the main thread.
fn window<T: Send + 'static>(f: impl FnOnce(&NSWindow) -> T + Send + 'static) -> T {
    let (tell, hear) = mpsc::channel();
    on_main_queue(move || {
        let mtm = MainThreadMarker::new().expect("the main queue runs on the main thread");
        let windows = NSApplication::shared(mtm).windows();
        let mut windows = windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok());
        let window = windows.find(|window| window.title().to_string() == TITLE).expect("the window");
        tell.send(f(&window)).expect("the test waits");
    });
    hear.recv_timeout(LIMIT).expect("the window answers")
}

fn wait(what: &str, mut happened: impl FnMut() -> bool) {
    let start = Instant::now();
    while !happened() {
        if start.elapsed() > LIMIT {
            let seen = window(|window| window.occlusion_state().contains(NSWindowOcclusionState::Visible));
            panic!("it never happened: {what}. The page is {:?}, and the system shows the window: {seen}", laid_out());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("ok: {what}");
}

/// Presses the button of the pointer at a place, counted from the upper left corner of the window, and lets it go.
fn click(x: f64, y: f64) {
    window(move |window| {
        let at = CGPoint { x, y: window.frame().size.height - y };
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            let (flags, number) = (NSEventModifierFlags::EMPTY, window.number());
            let event = NSEvent::mouse_event(kind, at, flags, 0., number, None, 0, 1, 1.).expect("an event");
            window.send_event(&event);
        }
    });
}

/// The view that the system gives a press at a place of the window to, by its class.
fn hit(x: f64, y: f64) -> String {
    window(move |window| {
        let frame = window.content_view().and_then(|content| content.superview()).expect("the frame of the window");
        let at = CGPoint { x, y: window.frame().size.height - y };
        frame.hit(at).map_or("nothing".into(), |view| format!("{:?}", view.as_object()))
    })
}

/// The size that the last frame gave the page. Before the first one it has none, and nothing on it can be pressed.
fn laid_out() -> (f32, f32) {
    page(|ui| ui.bounds(ui.root()).map_or((0., 0.), |page| (page.w, page.h)))
}

fn frame() -> (f64, f64) {
    let CGSize { width, height } = window(|window| window.frame().size);
    (width, height)
}

fn use_window() {
    wait("a page as large as the window, with no title bar around it", || {
        laid_out() == (400., 300.) && frame() == SIZE
    });
    let buttons = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];
    let shown = window(move |window| {
        assert!(window.style().contains(NSWindowStyleMask::FullSizeContentView));
        let is_shown = |kind| window.standard_button(kind).is_some_and(|button| !button.is_hidden());
        buttons.into_iter().filter(|&kind| is_shown(kind)).count()
    });
    assert_eq!(shown, 0, "buttons of the system");
    let CGSize { width, height } = window(|window| window.least_content());
    assert_eq!((width, height), LEAST);

    let page_view = hit(80., 100.);
    click(80., 100.);
    wait("a click on the page", || CLICKS.load(Ordering::SeqCst) == 1);
    assert_eq!(hit(240., 16.), page_view, "what takes a press where the system has its title bar");
    click(240., 16.);
    wait("a click where the system has its title bar", || CLICKS.load(Ordering::SeqCst) == 2);
    click(300., 200.);

    page(|ui| ui.set_zoom(2.));
    wait("a page of half the size", || laid_out() == (200., 150.));
    assert_eq!(frame(), SIZE, "the window keeps its size");
    // The lower button is 160 by 80 points of the window now.
    click(230., 230.);
    wait("a click on a page that is zoomed", || CLICKS.load(Ordering::SeqCst) == 3);
    page(|ui| ui.set_zoom(1.));
    wait("a page of its own size", || laid_out() == (400., 300.));

    page(|ui| ui.toggle_maximize_window());
    wait("a window as large as the screen lets it be", || {
        page(|ui| ui.window_maximized()) && window(|window| window.is_zoomed()) && frame() != SIZE
    });
    page(|ui| ui.toggle_maximize_window());
    wait("a window of its own size", || !page(|ui| ui.window_maximized()) && frame() == SIZE);

    page(|ui| ui.minimize_window());
    if unseen::is_unseen() {
        wait("a window that is asked to go to the Dock", unseen::was_minimized);
    } else {
        wait("a window in the Dock", || window(|window| window.is_miniaturized()));
    }
    // The end of the window is that of the process.
    on_main(|ui| ui.close_window());
    std::thread::sleep(LIMIT);
    panic!("the window does not close");
}
