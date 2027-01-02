//! A window whose page draws its own title bar, driven from another thread while the main one runs the system's event
//! loop. Nobody at the Mac sees it: it is transparent, and takes neither the keyboard nor the pointer. Every event goes
//! to it alone.
//!
//! The end of the window is the end of its process, so the test runs the window in a process of its own and looks at
//! what that said.

use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use organza::{NodeId, Rect, Ui, WindowId, div, rgb};
use organza_macos::sys::MainThreadMarker;
use organza_macos::sys::appkit::{
    NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSView, NSWindow, NSWindowButton,
    NSWindowOcclusionState, NSWindowStyleMask,
};
use organza_macos::sys::dispatch::on_main_queue;
use organza_macos::sys::geometry::{CGPoint, CGSize};
use organza_macos::sys::runtime::ObjectType;
use organza_macos::{App, Retained, WindowOptions, on_main, on_window, run};

#[path = "../unseen/mod.rs"]
mod unseen;

/// Says to this program that it is the one with the window, and which one.
const WITH_WINDOW: &str = "ORGANZA_TEST_WINDOW";
const BARE: &str = "bare";
const WITH_BUTTONS: &str = "with the buttons of the system";
const ANIMATED: &str = "with an animation that goes on";
const WITH_ANOTHER: &str = "with another window";
const TITLE: &str = "Its own title bar";
const THE_END: &str = "the app was told that its window closes";
const SIZE: (f64, f64) = (400., 300.);
const LEAST: (f64, f64) = (200., 150.);
/// Lower and further to the right than the system has them.
const BUTTONS: (f64, f64) = (20., 19.);
const LIMIT: Duration = Duration::from_secs(10);

static CLICKS: AtomicUsize = AtomicUsize::new(0);
/// The steps of the animation so far, one in each frame.
static STEPS: AtomicUsize = AtomicUsize::new(0);

struct Page;

impl App for Page {
    fn closing(&mut self, _: &mut Ui) {
        println!("{THE_END}");
    }
}

pub fn main() {
    match std::env::var(WITH_WINDOW).as_deref() {
        Ok(BARE) => open(None, use_window),
        Ok(ANIMATED) => open(None, animate_window),
        Ok(WITH_ANOTHER) => open(None, use_two_windows),
        Ok(_) => open(Some(BUTTONS), use_window_with_buttons),
        Err(_) => {}
    }
    let program = std::env::current_exe().expect("the path of this program");
    for which in [BARE, WITH_BUTTONS, ANIMATED, WITH_ANOTHER] {
        let output = Command::new(&program).env(WITH_WINDOW, which).output().expect("a process with a window");
        let said = String::from_utf8_lossy(&output.stdout);
        print!("{which}:\n{said}{}", String::from_utf8_lossy(&output.stderr));
        assert!(output.status.success(), "the process with the window ended with {}", output.status);
        assert!(said.contains(THE_END), "App::closing runs before the window closes");
    }
}

/// A bar over the whole width that moves the window, with a button of 80 by 32 from 200 on, and one of 80 by 40 at (40, 80).
fn open(window_buttons: Option<(f64, f64)>, test: fn()) -> ! {
    let options = WindowOptions {
        title: TITLE.into(),
        width: SIZE.0,
        height: SIZE.1,
        activate: false,
        decorations: false,
        window_buttons,
        min_size: Some(LEAST),
        ..Default::default()
    };
    std::thread::spawn(move || {
        if std::panic::catch_unwind(test).is_err() {
            std::process::exit(1);
        }
    });
    if unseen::is_unseen() {
        unseen::stay_out_of_the_dock();
    }
    run(options, |ui| {
        // The window is made, and not shown yet.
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

/// The window with this title, if there is one. Called on the main thread.
fn window_named(title: &str) -> Option<Retained<NSWindow>> {
    let mtm = MainThreadMarker::new().expect("this is the main thread");
    let windows = NSApplication::shared(mtm).windows();
    let mut windows = windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok());
    windows.find(|window| window.title().to_string() == title)
}

/// What `f` finds in the window. Called on the main thread.
fn own_window<T>(f: impl FnOnce(&NSWindow) -> T) -> T {
    f(&window_named(TITLE).expect("the window"))
}

/// What `f` finds on the main thread, for the thread of the test.
fn on_main_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tell, hear) = mpsc::channel();
    on_main_queue(move || tell.send(f()).expect("the test waits"));
    hear.recv_timeout(LIMIT).expect("the main thread answers")
}

/// What `f` finds in the window, for the thread of the test.
fn window<T: Send + 'static>(f: impl FnOnce(&NSWindow) -> T + Send + 'static) -> T {
    on_main_thread(move || own_window(f))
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
    click_in(TITLE, x, y);
}

/// The same in the window with this title, counted from the upper left corner of its page.
fn click_in(title: &'static str, x: f64, y: f64) {
    on_main_thread(move || {
        let window = window_named(title).expect("the window");
        let at = CGPoint { x, y: window.content_view().expect("a page").bounds().size.height - y };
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

/// The buttons of the system that are shown, each from the upper left corner of the window: x, y, width and height.
fn system_buttons() -> Vec<[f64; 4]> {
    window(|window| {
        let kinds = [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];
        let buttons = kinds.into_iter().filter_map(|kind| window.standard_button(kind));
        let shown = buttons.filter(|button| !button.is_hidden());
        let height = window.frame().size.height;
        let place = |button: Retained<NSView>| {
            let r = button.rect_to(button.bounds(), None);
            [r.origin.x, height - r.origin.y - r.size.height, r.size.width, r.size.height]
        };
        shown.map(place).collect()
    })
}

fn frame() -> (f64, f64) {
    let CGSize { width, height } = window(|window| window.frame().size);
    (width, height)
}

fn use_window() {
    wait("a page as large as the window, with no title bar around it", || {
        laid_out() == (400., 300.) && frame() == SIZE
    });
    assert!(window(|window| window.style().contains(NSWindowStyleMask::FullSizeContentView)));
    assert_eq!(system_buttons(), [[0.; 4]; 0], "buttons of the system");
    assert_eq!(page(|ui| ui.window_buttons()), None);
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

/// Adds something to the page that turns until it is taken away.
fn turn() -> NodeId {
    page(|ui| {
        ui.set_reduced_motion(false);
        let round = Duration::from_secs(1);
        let turning = div().absolute().left(300.).top(200.).w(40.).h(40.).bg(rgb(0xffffff));
        ui.append(
            ui.root(),
            turning.animate_loop(round, |ui, id, t| {
                STEPS.fetch_add(1, Ordering::SeqCst);
                ui.set_paint(id, |p| p.transform.rotate = 360. * t);
            }),
        )
    })
    .expect("the page has a root")
}

/// Waits for this many more steps of the animation.
fn steps(what: &str, more: usize) {
    let from = STEPS.load(Ordering::SeqCst);
    wait(what, || STEPS.load(Ordering::SeqCst) >= from + more);
}

/// A long animation goes over to Metal's display link, which owns the layer's textures. Whatever else happens to the
/// window meanwhile goes on, and at the end the view's link is back.
fn animate_window() {
    wait("a page as large as the window", || laid_out() == (400., 300.));
    // Asked outside of the page, which is in use while it answers.
    let is_steady = || window(|_| organza_macos::is_steady());
    assert!(!is_steady(), "a window at rest");
    for round in 1..=2 {
        println!("round {round}");
        let turning = turn();
        steps("the first frames of the animation", 5);
        wait("an animation that goes on has Metal's link", is_steady);
        steps("frames from Metal's link", 30);
        click(80., 100.);
        wait("a click in the animation", || CLICKS.load(Ordering::SeqCst) == round);

        page(|ui| ui.toggle_maximize_window());
        wait("a page of another size", || laid_out() != (400., 300.) && frame() != SIZE);
        steps("frames after the new size", 5);
        wait("Metal's link again", is_steady);
        page(|ui| ui.toggle_maximize_window());
        wait("a page of the old size", || laid_out() == (400., 300.));
        wait("Metal's link once more", is_steady);

        page(move |ui| ui.remove(turning));
        wait("the view's own link at the end", || !is_steady());
        let last = STEPS.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(STEPS.load(Ordering::SeqCst), last, "no frame at rest");
    }
    on_main(|ui| ui.close_window());
    std::thread::sleep(LIMIT);
    panic!("the window does not close");
}

/// The buttons of the system over the page: where the app wants them, before and after the system lays out the window
/// again, with the page around them.
fn use_window_with_buttons() {
    wait("a page as large as the window, under the buttons", || laid_out() == (400., 300.) && frame() == SIZE);
    let there = system_buttons();
    println!("the buttons are at {there:?}");
    assert_eq!(there.len(), 3);
    assert_eq!((there[0][0], there[0][1]), BUTTONS, "the first button");
    assert!(there.windows(2).all(|two| two[1][0] > two[0][0] + two[0][2] && two[1][1] == two[0][1]), "side by side");
    let right = there[2][0] + there[2][2];
    let place = Rect::new(20., 19., (right - BUTTONS.0) as f32, there[0][3] as f32);
    assert_eq!(page(|ui| ui.window_buttons()), Some(place), "what the page is told");

    let page_view = hit(80., 200.);
    for [x, y, w, h] in there.iter().copied() {
        assert_ne!(hit(x + w / 2., y + h / 2.), page_view, "a button takes its press");
        assert_ne!(hit(x + w / 2., y + h - 2.), page_view, "a button takes its press down to its lower edge");
    }
    for (x, y) in [(8., 26.), (right + 6., 26.), (240., 16.), (240., 40.), (20., 60.)] {
        assert_eq!(hit(x, y), page_view, "the page takes a press beside the buttons, at {x}, {y}");
    }
    click(240., 16.);
    wait("a click beside the buttons", || CLICKS.load(Ordering::SeqCst) == 1);

    page(|ui| ui.toggle_maximize_window());
    wait("a window as large as the screen lets it be", || page(|ui| ui.window_maximized()) && frame() != SIZE);
    wait("the buttons at their place in a large window", || system_buttons() == there);
    page(|ui| ui.toggle_maximize_window());
    wait("a window of its own size", || !page(|ui| ui.window_maximized()) && frame() == SIZE);
    wait("the buttons at their place again", || system_buttons() == there);
    assert_eq!(page(|ui| ui.window_buttons()), Some(place));

    let [width, height] = [there[0][2], there[0][3]];
    page(|ui| ui.set_zoom(2.));
    let zoomed = (BUTTONS.0 * 2. + width / 2., BUTTONS.1 * 2. + height / 2.);
    let is_there = |x: f64, y: f64| (x - zoomed.0).abs() <= 0.5 && (y - zoomed.1).abs() <= 0.5;
    wait("the buttons where the larger page has them", || {
        let first = system_buttons()[0];
        is_there(first[0], first[1])
    });
    let larger = system_buttons();
    assert_eq!((larger[0][2], larger[2][0] - larger[0][0]), (width, there[2][0] - there[0][0]), "as large as before");
    wait("a page that knows it", || {
        let told = page(|ui| ui.window_buttons()).expect("the buttons");
        is_there(f64::from(told.x * 2.), f64::from(told.y * 2.))
    });
    page(|ui| ui.set_zoom(1.));
    wait("the buttons at their place without the zoom", || system_buttons() == there);
    assert_eq!(page(|ui| ui.window_buttons()), Some(place));
    on_main(|ui| ui.close_window());
    std::thread::sleep(LIMIT);
    panic!("the window does not close");
}

const SECOND: &str = "Another window";
const THIRD: &str = "A window that the second one opened as it closed";

/// The page of another window. It says that it closes, and the second one opens a third then.
struct Another(&'static str);

impl App for Another {
    fn closing(&mut self, ui: &mut Ui) {
        println!("closes: {}", self.0);
        if self.0 == SECOND {
            open_another(ui, THIRD);
        }
    }
}

/// Opens a window with one button, of 80 by 40 at (40, 80).
fn open_another(ui: &mut Ui, title: &'static str) -> WindowId {
    let options =
        WindowOptions { title: title.into(), width: 300., height: 200., activate: false, ..Default::default() };
    ui.open_window(options, move |ui| {
        unseen::hide(title);
        let button = div().absolute().left(40.).top(80.).w(80.).h(40.).on_click(|_, _| {
            CLICKS.fetch_add(10, Ordering::SeqCst);
        });
        ui.append(ui.root(), div().size_full().bg(rgb(0x602040)).child(button));
        Box::new(Another(title))
    })
}

/// What `f` finds in the page of `window`.
fn page_of<T: Send + 'static>(window: WindowId, f: impl FnOnce(&mut Ui) -> T + Send + 'static) -> T {
    let (tell, hear) = mpsc::channel();
    on_window(window, move |ui| tell.send(f(ui)).expect("the test waits"));
    hear.recv_timeout(LIMIT).expect("the page of that window answers")
}

/// The titles of the windows that are open.
fn open_windows() -> Vec<&'static str> {
    let is_open = |title: &&str| window_named(title).is_some_and(|window| window.is_visible());
    on_main_thread(move || [TITLE, SECOND, THIRD].into_iter().filter(is_open).collect())
}

/// Two windows of one program: each has its own page, its own events and its own end, and the pages reach each other.
fn use_two_windows() {
    wait("a page as large as the window", || laid_out() == (400., 300.));
    let (first, second) = page(|ui| {
        let first = ui.window_id();
        let second = open_another(ui, SECOND);
        // The page is not there yet, and gets this once it is.
        ui.in_window(second, move |ui| {
            assert_ne!(ui.window_id(), first);
            ui.in_window(first, |_| _ = CLICKS.fetch_add(100, Ordering::SeqCst));
        });
        (first, second)
    });
    wait("two windows", || open_windows() == [TITLE, SECOND]);
    wait("a word from the first page to the second and back", || CLICKS.load(Ordering::SeqCst) == 100);
    let size = move || page_of(second, |ui| ui.bounds(ui.root()).map_or((0., 0.), |page| (page.w, page.h)));
    wait("a page of its own size", || size() == (300., 200.));
    let left = |title| on_main_thread(move || window_named(title).expect("the window").frame().origin.x);
    assert!(left(SECOND) > left(TITLE), "the second window leaves some of the first one free");

    click(80., 100.);
    wait("a click in the first window", || CLICKS.load(Ordering::SeqCst) == 101);
    click_in(SECOND, 80., 100.);
    wait("a click in the second one", || CLICKS.load(Ordering::SeqCst) == 111);

    on_window(first, |ui| ui.close_window());
    wait("the second window alone", || open_windows() == [SECOND]);
    assert_eq!(page(|ui| ui.window_id()), second, "the oldest window that is open");
    let closed = CLICKS.load(Ordering::SeqCst);
    on_window(first, |_| _ = CLICKS.fetch_add(1000, Ordering::SeqCst));
    on_window(second, |ui| ui.close_window());
    wait("a third window, which the second opened as it closed", || open_windows() == [THIRD]);
    assert_eq!(CLICKS.load(Ordering::SeqCst), closed, "a closed window gets nothing");
    println!("the last window closes");
    on_main(|ui| ui.close_window());
    std::thread::sleep(LIMIT);
    panic!("the program does not end");
}
