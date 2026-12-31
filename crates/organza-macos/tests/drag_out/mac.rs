//! See the test that this belongs to.

use std::ffi::c_void;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use organza::{Files, Ui, div, rgb};
use organza_macos::sys::MainThreadMarker;
use organza_macos::sys::appkit::{NSApplication, NSScreen, NSWindow};
use organza_macos::sys::dispatch::on_main_queue;
use organza_macos::sys::geometry::CGPoint;
use organza_macos::{App, WindowOptions, run};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, at: CGPoint, button: u32) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> *mut c_void;
    fn CGEventPost(tap: u32, event: *mut c_void);
    fn CFRelease(object: *mut c_void);
}

const DOWN: u32 = 1;
const UP: u32 = 2;
const MOVED: u32 = 5;
const DRAGGED: u32 = 6;
const ESCAPE: u16 = 53;

const LIMIT: Duration = Duration::from_secs(15);
const FROM: &str = "It has files";
const TO: &str = "It takes files";
/// The window of the other program that this one starts of itself, and what says so to it.
const OTHER: &str = "It is another program";
const IS_OTHER: &str = "ORGANZA_DRAG_OTHER";
/// The middle of the place that has files, and of the one that takes them.
const HAS: (f64, f64) = (60., 60.);
const TAKES: (f64, f64) = (280., 150.);

/// What the pages were told.
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Whether something is held over the place of a page that takes it.
static IS_OVER: AtomicBool = AtomicBool::new(false);

fn say(what: String) {
    SAID.lock().expect("no page panics").push(what);
}

/// What is dragged within a page.
struct Own;

struct Page;

impl App for Page {}

/// A file and a folder.
fn files() -> Vec<PathBuf> {
    ["a file.txt", "a folder"].map(|name| std::env::temp_dir().join("organza-drag").join(name)).into()
}

fn options(title: &str) -> WindowOptions {
    WindowOptions { title: title.into(), width: 400., height: 250., ..Default::default() }
}

fn build(ui: &mut Ui, name: &'static str) -> Box<dyn App> {
    let place = |(x, y): (f64, f64)| div().absolute().left(x as f32 - 40.).top(y as f32 - 40.).w(80.).h(80.);
    let source = place(HAS).bg(rgb(0xc04040)).drag_value(Own).on_drag_out(move |ui, _| {
        say(format!("{name}: out"));
        ui.drag_files_out(files());
    });
    let target = place(TAKES).bg(rgb(0x40c040)).on_drop(move |_, _, files: &Files, _| {
        say(format!("{name}: {:?}", files.0));
    });
    let target = target.on_drop(move |_, _, _: &Own, _| say(format!("{name}: its own")));
    let target = target.on_drop_over(|_, _, is_over| IS_OVER.store(is_over, Ordering::Relaxed));
    ui.append(ui.root(), div().size_full().bg(rgb(0x204060)).child(source).child(target));
    Box::new(Page)
}

pub fn main() {
    if std::env::var_os("ORGANZA_SHOW_WINDOWS").is_none() {
        return println!("it would take the pointer of whoever works at this Mac");
    }
    if std::env::var_os(IS_OTHER).is_some() {
        std::thread::spawn(|| std::process::exit(i32::from(std::panic::catch_unwind(take_files).is_err())));
        run(options(OTHER), |ui| build(ui, OTHER));
    }
    let [file, folder] = &files()[..] else { unreachable!("there are two") };
    std::fs::create_dir_all(folder).expect("a folder");
    std::fs::write(file, "text").expect("a file");
    std::thread::spawn(|| std::process::exit(i32::from(std::panic::catch_unwind(drag_files).is_err())));
    run(options(FROM), |ui| {
        ui.open_window(options(TO), |ui| build(ui, TO));
        build(ui, FROM)
    })
}

/// What `f` finds on the main thread.
fn on_main_thread<T: Send + 'static>(f: impl FnOnce(MainThreadMarker) -> T + Send + 'static) -> T {
    let (tell, hear) = mpsc::channel();
    on_main_queue(move || {
        tell.send(f(MainThreadMarker::new().expect("this is the main thread"))).expect("the test waits");
    });
    hear.recv_timeout(LIMIT).expect("the main thread answers")
}

/// Puts the upper left corner of a window at (x, y) of the screen, from its upper left corner, and answers where the
/// page begins there. None while there is no such window.
fn put(title: &'static str, x: f64, y: f64) -> Option<CGPoint> {
    on_main_thread(move |mtm| {
        let windows = NSApplication::shared(mtm).windows();
        let mut windows = windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok());
        let window = windows.find(|window| window.title().to_string() == title)?;
        let height = NSScreen::main(mtm)?.frame().size.height;
        window.cascade(CGPoint { x, y: height - y });
        window.make_key_and_order_front(None);
        let page = window.content_view()?;
        let page = window.rect_to_screen(page.rect_to(page.bounds(), None));
        Some(CGPoint { x: page.origin.x, y: height - page.origin.y - page.size.height })
    })
}

fn wait<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(start.elapsed() < LIMIT, "{what}: {:?}", SAID.lock().expect("no page panics"));
        sleep(Duration::from_millis(20));
    }
}

fn post(event: *mut c_void) {
    assert!(!event.is_null());
    // SAFETY: the event is new, and is let go of once.
    unsafe {
        CGEventPost(0, event);
        CFRelease(event);
    }
}

fn pointer(kind: u32, at: CGPoint) {
    // SAFETY: an event needs no source.
    post(unsafe { CGEventCreateMouseEvent(std::ptr::null(), kind, at, 0) });
}

/// Moves the pointer as a hand does, with the button down.
fn drag(from: CGPoint, to: CGPoint) {
    for step in 0..=25 {
        let part = f64::from(step) / 25.;
        pointer(DRAGGED, CGPoint { x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part });
        sleep(Duration::from_millis(20));
    }
}

/// Drags on to `to`, a place that takes what is dragged. The system takes its time to start a drag, more so on a busy
/// machine, so the hand stays there and trembles until the page knows.
fn drag_over(from: CGPoint, to: CGPoint, mut is_over: impl FnMut() -> bool) {
    drag(from, to);
    let mut aside = 0.;
    wait("nothing is over the place", || {
        aside = 1. - aside;
        pointer(DRAGGED, CGPoint { x: to.x + aside, y: to.y });
        sleep(Duration::from_millis(50));
        is_over().then_some(())
    });
}

/// Whether something is over the place of a page of this program.
fn over_ours() -> bool {
    IS_OVER.load(Ordering::Relaxed)
}

/// Looks at what the pages were told since the last time, once there is as much as is expected and some time later.
fn heard(expected: &[String]) {
    let all = || SAID.lock().expect("no page panics").clone();
    wait("it is not told", || (all().len() >= expected.len()).then_some(()));
    sleep(Duration::from_millis(300));
    assert_eq!(all(), expected);
    SAID.lock().expect("no page panics").clear();
}

/// The other program: it is in front, and takes the files.
fn take_files() {
    wait("the window", || put(OTHER, 160., 120.));
    on_main_thread(|mtm| {
        let app = NSApplication::shared(mtm);
        app.activate();
        let windows = app.windows();
        windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok()).for_each(|w| w.order_front_regardless());
    });
    sleep(Duration::from_secs(1));
    println!("in front");
    wait("nothing is over the place", || over_ours().then_some(()));
    println!("held over it");
    heard(&[format!("{OTHER}: {:?}", files())]);
}

fn drag_files() {
    let to = wait("the second window", || put(TO, 520., 60.));
    let from = wait("the first window", || put(FROM, 60., 60.));
    sleep(Duration::from_secs(1));
    let at = |page: CGPoint, (x, y): (f64, f64)| CGPoint { x: page.x + x, y: page.y + y };
    let (has, home, there) = (at(from, HAS), at(from, TAKES), at(to, TAKES));
    let hold = || {
        pointer(MOVED, has);
        sleep(Duration::from_millis(200));
        pointer(DOWN, has);
        sleep(Duration::from_millis(100));
    };
    let out = format!("{FROM}: out");

    hold();
    drag_over(has, there, over_ours);
    pointer(UP, there);
    heard(&[out.clone(), format!("{TO}: {:?}", files())]);

    hold();
    drag_over(has, there, over_ours);
    drag_over(there, home, over_ours);
    pointer(UP, home);
    heard(&[out.clone(), format!("{FROM}: its own")]);

    hold();
    drag_over(has, there, over_ours);
    for down in [true, false] {
        // SAFETY: as for the pointer.
        post(unsafe { CGEventCreateKeyboardEvent(std::ptr::null(), ESCAPE, down) });
    }
    sleep(Duration::from_millis(300));
    pointer(UP, there);
    heard(std::slice::from_ref(&out));

    // The other window covers a part of the first one, and takes files there.
    let there = at(wait("the second window", || put(TO, 160., 120.)), TAKES);
    assert!(there.x < from.x + 400. && there.y < from.y + 250., "it is over the first page");
    sleep(Duration::from_millis(500));
    hold();
    drag_over(has, there, over_ours);
    pointer(UP, there);
    heard(&[out.clone(), format!("{TO}: {:?}", files())]);

    // So does the window of a program that is in front of this one.
    put(TO, 520., 60.);
    put(FROM, 60., 60.);
    let this = std::env::current_exe().expect("it has a path");
    let mut other = Command::new(this).env(IS_OTHER, "1").stdout(Stdio::piped()).spawn().expect("it starts");
    let mut lines = BufReader::new(other.stdout.take().expect("it is piped")).lines().map_while(Result::ok);
    assert_eq!(lines.next().as_deref(), Some("in front"));
    let (tell, hear) = mpsc::channel();
    std::thread::spawn(move || lines.for_each(|line| tell.send(line).expect("the test waits")));
    hold();
    drag_over(has, there, || hear.try_recv().is_ok());
    pointer(UP, there);
    assert!(other.wait().expect("it ends").success(), "it did not take the files");
    heard(&[out]);
}
