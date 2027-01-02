//! A real window on a desktop that nobody sees gets the messages that the system
//! would send. A stand-in for the renderer writes down what it is asked to draw.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use organza::text::{FakeText, TextBackend};
use organza::{Files, FrameInfo, Key, NodeId, Size, Slot, text_input};

mod drags;
mod drawn;
mod services;

use super::*;
use crate::messages::WM_TITLE_MENU;
use crate::testing::{
    Place, in_own_program, on_hidden_desktop, on_the_users_desktop, passes_in_own_program, plain_window,
};

#[allow(non_snake_case)]
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    safe fn SetKeyboardState(keys: &[u8; 256]) -> i32;
    safe fn GetWindowRect(window: Hwnd, rect: &mut RECT) -> i32;
    safe fn GetActiveWindow() -> Hwnd;
    safe fn GetCapture() -> Hwnd;
    safe fn GetWindowTextLengthW(window: Hwnd) -> i32;
    safe fn GetGUIThreadInfo(thread: u32, info: &mut GUITHREADINFO) -> i32;
    safe fn GetKeyboardLayoutList(count: i32, layouts: &mut [Handle; 32]) -> i32;
    safe fn ActivateKeyboardLayout(layout: Handle, flags: u32) -> Handle;
}

#[allow(non_snake_case)]
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateSemaphoreW(security: *const u16, first: i32, most: i32, name: *const u16) -> Handle;
    fn ReleaseSemaphore(semaphore: Handle, count: i32, last: *mut i32) -> i32;
    safe fn GetCurrentThreadId() -> u32;
}

#[repr(C)]
#[allow(clippy::upper_case_acronyms)]
struct GUITHREADINFO {
    size: u32,
    flags: u32,
    windows: [usize; 6],
    caret: RECT,
}

#[allow(non_snake_case)]
#[link(name = "imm32", kind = "raw-dylib")]
unsafe extern "system" {
    safe fn ImmGetCandidateWindow(context: Handle, index: u32, form: &mut CANDIDATEFORM) -> i32;
}

const WM_XBUTTONUP: u32 = 0x020c;
const VK_F4: u16 = 0x73;
const VK_NUMPAD0: u16 = 0x60;
const SWP_NOSIZE: u32 = 0x0001;
const VK_LBUTTON: u16 = 0x01;
const SC_KEYMENU: usize = 0xf100;

/// What the page and the canvas were asked for.
#[derive(Default)]
struct Log {
    /// The sizes that the canvas got, in device pixels.
    sizes: Vec<(u32, u32)>,
    /// The size of the page in each frame that was drawn, and whether the window was shown then.
    frames: Vec<(Size, bool)>,
    trims: Vec<Trim>,
    keys: Vec<Key>,
    clicks: u32,
    dropped: Vec<PathBuf>,
    /// How often the page's own files were let go over the place that takes files, and how often they went out.
    came_back: u32,
    went_out: u32,
    closings: u32,
    /// How often the page still wants to stay open.
    stays: u32,
    /// How many frames the canvas still refuses.
    refuses: u32,
    /// How often the canvas was told that it lost what it drew.
    replaced: u32,
    /// Whether the canvas says that the processor draws.
    software: bool,
}

type SharedLog = Rc<RefCell<Log>>;

/// What the page does in each frame.
type OnFrame = Box<dyn FnMut(&mut Ui)>;

struct Page {
    log: SharedLog,
    on_frame: Rc<RefCell<Option<OnFrame>>>,
}

impl App for Page {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        if let Some(run) = self.on_frame.borrow_mut().as_mut() {
            run(ui);
        }
    }

    fn key(&mut self, _: &mut Ui, key: &Key) -> bool {
        self.log.borrow_mut().keys.push(key.clone());
        true
    }

    fn may_close(&mut self, _: &mut Ui) -> bool {
        let mut log = self.log.borrow_mut();
        let stays = log.stays > 0;
        log.stays = log.stays.saturating_sub(1);
        !stays
    }

    fn closing(&mut self, _: &mut Ui) {
        self.log.borrow_mut().closings += 1;
    }
}

struct Stand {
    window: Hwnd,
    log: SharedLog,
    signal: Option<Rc<OwnedHandle>>,
    lost: Option<Rc<OwnedHandle>>,
}

impl Canvas for Stand {
    fn set_clear(&mut self, _: organza::Color) {}

    fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
        self.log.borrow_mut().sizes.push((width, height));
        Ok(())
    }

    fn frame_ready(&self) -> Option<Handle> {
        self.signal.as_ref().map(|signal| signal.as_raw_handle())
    }

    fn lost(&self) -> Option<Handle> {
        self.lost.as_ref().map(|lost| lost.as_raw_handle())
    }

    fn replace_lost(&mut self) -> io::Result<()> {
        self.log.borrow_mut().replaced += 1;
        Ok(())
    }

    fn present(&mut self, ui: &Ui) -> io::Result<bool> {
        let mut log = self.log.borrow_mut();
        if log.refuses > 0 {
            log.refuses -= 1;
            return Ok(false);
        }
        log.frames.push((ui.viewport(), IsWindowVisible(self.window) != 0));
        Ok(true)
    }

    fn is_software(&mut self) -> bool {
        self.log.borrow().software
    }

    fn capture(&mut self, _: &Ui, (width, height): (usize, usize)) -> io::Result<Vec<u8>> {
        Ok(vec![255; width * height * 4])
    }

    fn trim(&mut self, how: Trim) {
        self.log.borrow_mut().trims.push(how);
    }
}

/// A window with its page: a bar of 30 points that moves the window, with a
/// button of 40 points at its right end, then a text input, 40 high and 200
/// wide, and then a place of 50 that takes files. In the last corner is a place
/// of 60 by 40 that files are dragged from.
struct Stage {
    opened: Opened,
    log: SharedLog,
    on_frame: Rc<RefCell<Option<OnFrame>>>,
    input: NodeId,
    signal: Option<Rc<OwnedHandle>>,
}

const BUTTON: (f32, f32) = (380., 15.);
const BAR: (f32, f32) = (100., 15.);
const INPUT: (f32, f32) = (100., 50.);
const TAKES_FILES: (f32, f32) = (100., 95.);
const HAS_FILES: (f32, f32) = (370., 280.);
const EMPTY: (f32, f32) = (300., 200.);

/// The files that are dragged out of the page.
const FILES_OUT: [&str; 2] = [r"C:\Windows\explorer.exe", r"C:\Windows\System32\drivers\etc\hosts"];

/// What is dragged within the page.
struct Own;

fn options() -> WindowOptions {
    WindowOptions { width: 400., height: 300., activate: false, ..Default::default() }
}

fn bare() -> WindowOptions {
    WindowOptions { decorations: false, ..options() }
}

impl Stage {
    fn new(options: WindowOptions) -> Stage {
        Stage::with_signal(options, None)
    }

    fn with_signal(options: WindowOptions, signal: Option<Rc<OwnedHandle>>) -> Stage {
        let given = signal.clone();
        let stage = Stage::drawn_by(options, |window, log| {
            (Box::new(Stand { window, log, signal: given, lost: None }), Box::new(FakeText::default()))
        });
        Stage { signal, ..stage }
    }

    /// The window with what `made` gives for it: what draws it, and what makes its letters.
    fn drawn_by(
        options: WindowOptions,
        made: impl FnOnce(Hwnd, SharedLog) -> (Box<dyn Canvas>, Box<dyn TextBackend>),
    ) -> Stage {
        let (log, on_frame, slot) = (SharedLog::default(), Rc::<RefCell<Option<OnFrame>>>::default(), Slot::default());
        let opened = Opened::new(&options).expect("a window");
        let (canvas, letters) = made(opened.window.handle(), log.clone());
        opened.start(options, canvas, letters, |ui| {
            let (clicks, dropped) = (log.clone(), log.clone());
            let button = div().absolute().right(0.).top(0.).w(40.).h(30.);
            let button = button.window_maximize_button().on_click(move |_, _| clicks.borrow_mut().clicks += 1);
            let takes = div().w(200.).h(50.).on_drop(move |_, _, files: &Files, _| {
                dropped.borrow_mut().dropped.extend_from_slice(&files.0);
            });
            let (back, out) = (log.clone(), log.clone());
            let takes = takes.on_drop(move |_, _, _: &Own, _| back.borrow_mut().came_back += 1);
            let source = div().absolute().right(0.).bottom(0.).w(60.).h(40.).drag_value(Own);
            let source = source.on_drag_out(move |ui, _| {
                out.borrow_mut().went_out += 1;
                assert!(ui.drag_files_out(FILES_OUT.map(PathBuf::from).into()));
            });
            let bar = div().w_full().h(30.).window_drag().child(button);
            let input = text_input("").w(200.).h(40.).slot(&slot);
            ui.append(ui.root(), div().size_full().flex_col().child(bar).child(input).child(takes).child(source));
            Box::new(Page { log: log.clone(), on_frame: on_frame.clone() })
        });
        let input = slot.get().expect("the page has an input");
        let stage = Stage { opened, log, on_frame, input, signal: None };
        stage.settle();
        stage
    }

    fn window(&self) -> &Window {
        &self.opened.window
    }

    fn handle(&self) -> Hwnd {
        self.window().handle()
    }

    /// Runs the loop until it would sleep, and says for what.
    fn settle(&self) -> Rest {
        loop {
            program::dispatch();
            match self.window().step() {
                Rest::Not => {}
                rest => return rest,
            }
        }
    }

    /// Lets the page hear what the window knows already, and leaves the messages that wait.
    fn steps(&self) {
        while matches!(self.window().step(), Rest::Not) {}
    }

    /// Runs the loop with its sleeps until `done`, for no more than ten seconds.
    fn run_until(&self, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < end, "it never happened");
            program::dispatch();
            let rest = self.window().step();
            let soon = Instant::now() + Duration::from_millis(20);
            self.sleep(match rest {
                Rest::Until(at) => Rest::Until(at.min(soon)),
                Rest::Forever => Rest::Until(soon),
                other => other,
            });
        }
    }

    /// Sleeps as a step of the window said.
    fn sleep(&self, rest: Rest) {
        program::sleep(&self.window().clock, std::iter::once((self.window(), rest)));
    }

    fn send(&self, message: u32, w: usize, l: isize) -> isize {
        // SAFETY: the tests give the arguments that the system would.
        unsafe { SendMessageW(self.handle(), message, w, l) }
    }

    fn post(&self, message: u32, w: usize, l: isize) {
        // SAFETY: as in `send`, and no pointer is posted.
        assert_ne!(unsafe { PostMessageW(self.handle(), message, w, l) }, 0);
    }

    fn scale(&self) -> f32 {
        border::scale(GetDpiForWindow(self.handle())) as f32
    }

    /// A place of the page in a message.
    fn at(&self, (x, y): (f32, f32)) -> isize {
        let scale = self.scale();
        argument_of(POINT { x: (x * scale).round() as i32, y: (y * scale).round() as i32 })
    }

    fn move_to(&self, place: (f32, f32), buttons: usize) {
        self.send(WM_MOUSEMOVE, buttons, self.at(place));
        // The system knows that the real pointer is not there, and says so.
        PeekMessageW(&mut MSG::default(), self.handle(), WM_MOUSELEAVE, WM_MOUSELEAVE, PM_REMOVE);
    }

    fn click(&self, place: (f32, f32)) {
        self.move_to(place, 0);
        self.send(WM_LBUTTONDOWN, MK_LBUTTON, self.at(place));
        self.send(WM_LBUTTONUP, 0, self.at(place));
        self.settle();
    }

    /// Asks the page something.
    fn ask<T>(&self, ask: impl FnOnce(&mut Ui) -> T) -> T {
        ask(self.window().live.borrow_mut().as_mut().expect("a page").shell.ui())
    }

    fn typed(&self) -> String {
        self.ask(|ui| ui.input_text(self.input).unwrap_or_default().to_string())
    }

    /// Presses a key and lets it go, with these keys held.
    fn press(&self, key: u16, scan: u8, held: &[u16]) {
        self.press_as(WM_KEYDOWN, key, scan, held);
    }

    fn press_as(&self, message: u32, key: u16, scan: u8, held: &[u16]) {
        let mut keys = [0; 256];
        for held in held {
            keys[usize::from(*held)] = 0x80;
        }
        SetKeyboardState(&keys);
        // A system key says that Alt is down.
        let alt = if message == WM_SYSKEYDOWN { 1 << 29 } else { 0 };
        let place = isize::from(scan) << 16 | 1;
        self.post(message, usize::from(key), place | alt);
        self.settle();
        SetKeyboardState(&[0; 256]);
        self.post(message + 1, usize::from(key), place | 0xc000_0000);
        self.settle();
    }

    fn frames(&self) -> usize {
        self.log.borrow().frames.len()
    }

    /// Draws a frame each time, from now on.
    fn animate(&self) {
        self.on_frame.replace(Some(Box::new(Ui::request_frame)));
        self.ask(Ui::request_frame);
    }

    fn place(&self) -> RECT {
        let mut place = RECT::default();
        GetWindowRect(self.handle(), &mut place);
        place
    }

    fn page(&self) -> RECT {
        let (mut page, mut corner) = (RECT::default(), POINT::default());
        GetClientRect(self.handle(), &mut page);
        ClientToScreen(self.handle(), &mut corner);
        RECT { left: corner.x, top: corner.y, right: corner.x + page.right, bottom: corner.y + page.bottom }
    }

    fn has_a_dark_title(&self) -> bool {
        let mut dark = 0_i32;
        // SAFETY: the attribute is a BOOL, and the size is its own.
        let told = unsafe {
            DwmGetWindowAttribute(self.handle(), DWMWA_USE_IMMERSIVE_DARK_MODE, ptr::from_mut(&mut dark).cast(), 4)
        };
        assert_eq!(told.0, 0);
        dark != 0
    }

    /// Whether the page is as large as this in points, but for a part of a pixel.
    fn page_is(&self, width: f32, height: f32) -> bool {
        let (page, scale) = (self.page(), self.scale());
        let near = |pixels: i32, points: f32| (pixels as f32 - points * scale).abs() <= 1.;
        near(page.width(), width) && near(page.height(), height)
    }
}

/// A signal that is given as often as it is asked for, one at a time.
fn signal() -> Rc<OwnedHandle> {
    // SAFETY: a semaphore without a name, which only its handle owns.
    unsafe { Rc::new(OwnedHandle::from_raw_handle(CreateSemaphoreW(ptr::null(), 0, 1, ptr::null()))) }
}

fn give(signal: &OwnedHandle) {
    // SAFETY: the semaphore is open, and nobody asks for its last count.
    unsafe { ReleaseSemaphore(signal.as_raw_handle(), 1, ptr::null_mut()) };
}

/// Has the system open the menu of the oldest window soon. It need not be the active one: whether the system
/// activates a window depends on what else runs.
fn open_the_menu() {
    let window = program::windows()[0].handle();
    // SAFETY: the message opens a menu, and has no pointers.
    unsafe { PostMessageW(window, WM_SYSCOMMAND, SC_KEYMENU, isize::from(b' ')) };
}

/// Whether this thread shows a menu.
fn in_a_menu() -> bool {
    const GUI_INMENUMODE: u32 = 0x0004;
    let mut info =
        GUITHREADINFO { size: size_of::<GUITHREADINFO>() as u32, flags: 0, windows: [0; 6], caret: RECT::default() };
    assert_ne!(GetGUIThreadInfo(GetCurrentThreadId(), &mut info), 0);
    info.flags & GUI_INMENUMODE != 0
}

fn key(name: &str) -> Key {
    Key { name: name.into(), ..Default::default() }
}

#[test]
fn a_window_has_the_size_of_its_page_and_shows_its_first_frame() {
    on_hidden_desktop(|| {
        for decorations in [true, false] {
            let icon = organza::WindowIcon::new(1, 1, vec![255; 4]);
            let stage = Stage::new(WindowOptions { title: "Окно".into(), decorations, icon, ..options() });
            for size in [ICON_SMALL, ICON_BIG] {
                assert_ne!(stage.send(WM_GETICON, size, 0), 0);
            }
            assert_eq!(stage.has_a_dark_title(), dark_appearance());
            assert!(stage.page_is(400., 300.), "{:?}", stage.page());
            assert_eq!(GetWindowTextLengthW(stage.handle()), 4);
            let log = stage.log.borrow();
            let page = stage.page();
            assert_eq!(log.sizes[0], (page.width() as u32, page.height() as u32));
            assert!(!log.frames[0].1, "the first frame is drawn before the window is shown");
            assert_ne!(IsWindowVisible(stage.handle()), 0);
            assert_eq!(stage.place() == page, !decorations, "a window without decorations is its page");
        }
    });
}

#[test]
fn a_window_follows_the_look_of_the_system_while_it_is_open() {
    let name = "window::tests::a_window_follows_the_look_of_the_system_while_it_is_open";
    passes_in_own_program(name, Place::Desktop, || {
        let stage = Stage::new(options());
        let (dark, drawn) = (dark_appearance(), stage.frames());
        stage.send(WM_SETTINGCHANGE, 0, 0);
        stage.settle();
        assert_eq!(stage.frames(), drawn, "another setting changed");
        theme::take_for_the_other();
        stage.send(WM_SETTINGCHANGE, 0, 0);
        stage.settle();
        assert_eq!((dark_appearance(), stage.has_a_dark_title()), (dark, dark));
        assert_eq!(stage.frames(), drawn + 1, "the app sees it in its next frame");
    });
}

#[test]
fn a_window_has_the_glass_of_its_page_as_dark_as_the_page_says() {
    let name = "window::tests::a_window_has_the_glass_of_its_page_as_dark_as_the_page_says";
    passes_in_own_program(name, Place::Desktop, || {
        for options in [options(), bare()] {
            let stage = Stage::new(WindowOptions { clear: organza::rgb(0x101010), ..options });
            let system = dark_appearance();
            let behind = || {
                let material = stage.window().material.get();
                (material.map(|material| (material.dark, material.shows)), stage.has_a_dark_title())
            };
            assert_eq!(behind(), (None, system));
            if !stage.ask(|ui| ui.has_glass()) {
                continue;
            }
            let back = div().absolute().size_full().glass(organza::Glass::Window);
            let back = stage.ask(|ui| ui.append(ui.root(), back)).expect("the root is there");
            stage.settle();
            assert_eq!(behind(), (Some((true, true)), true), "as the colour below the page");
            for dark in [false, true, !system] {
                stage.ask(|ui| ui.set_dark_glass(dark));
                stage.settle();
                assert_eq!(behind(), (Some((dark, true)), dark));
            }
            stage.send(WM_SETTINGCHANGE, 0, 0);
            stage.settle();
            assert_eq!(stage.has_a_dark_title(), !system, "the page says how it looks, and not the system");
            stage.ask(|ui| ui.remove(back));
            stage.settle();
            assert_eq!(behind(), (Some((!system, false)), !system), "it may have glass again");
        }
    });
}

#[test]
fn only_a_window_that_asks_for_it_is_activated() {
    on_hidden_desktop(|| {
        for maximized in [false, true] {
            let quiet = Stage::new(WindowOptions { maximized, ..options() });
            assert!(GetActiveWindow().is_null(), "maximized: {maximized}");
            assert_eq!(IsZoomed(quiet.handle()) != 0, maximized);
        }
        for maximized in [false, true] {
            let active = Stage::new(WindowOptions { maximized, activate: true, ..options() });
            assert_eq!(GetActiveWindow(), active.handle(), "maximized: {maximized}");
            assert_eq!(IsZoomed(active.handle()) != 0, maximized);
        }
    });
}

#[test]
fn a_window_is_no_smaller_than_its_least_size() {
    on_hidden_desktop(|| {
        for decorations in [true, false] {
            let stage = Stage::new(WindowOptions { min_size: Some((320., 200.)), decorations, ..options() });
            SetWindowPos(stage.handle(), ptr::null_mut(), 0, 0, 10, 10, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            stage.settle();
            assert!(stage.page_is(320., 200.), "{:?}", stage.page());
        }
    });
}

#[test]
fn a_maximized_window_fills_the_free_part_of_the_screen_and_gets_its_size_back() {
    on_hidden_desktop(|| {
        for decorations in [true, false] {
            let stage = Stage::new(WindowOptions { maximized: true, decorations, ..options() });
            assert!(stage.ask(|ui| ui.window_maximized()));
            let mut info = MONITORINFO { size: size_of::<MONITORINFO>() as u32, ..Default::default() };
            // SAFETY: the size is that of the structure.
            unsafe { GetMonitorInfoW(MonitorFromWindow(stage.handle(), MONITOR_DEFAULTTONEAREST), &mut info) };
            let (page, work) = (stage.page(), info.work);
            assert!(page.left >= work.left && page.top >= work.top, "{page:?} on {work:?}");
            assert!(page.right <= work.right && page.bottom <= work.bottom, "{page:?} on {work:?}");
            assert!(page.width() >= work.width() - 4 && page.height() >= work.height() - 80, "{page:?} on {work:?}");
            let last = *stage.log.borrow().sizes.last().expect("a size");
            assert_eq!(last, (page.width() as u32, page.height() as u32));
            stage.ask(|ui| ui.toggle_maximize_window());
            stage.settle();
            assert!(!stage.ask(|ui| ui.window_maximized()));
            assert!(stage.page_is(400., 300.), "{:?}", stage.page());
            stage.ask(|ui| ui.toggle_maximize_window());
            stage.settle();
            assert_eq!(stage.page(), page, "and back again");
        }
    });
}

#[test]
fn a_window_that_does_not_fit_the_screen_is_maximized_when_it_asks_for_it() {
    on_hidden_desktop(|| {
        let large = |fit_screen| WindowOptions { width: 90_000., height: 300., fit_screen, ..options() };
        assert_ne!(IsZoomed(Stage::new(large(true)).handle()), 0);
        assert_eq!(IsZoomed(Stage::new(large(false)).handle()), 0);
        assert_eq!(IsZoomed(Stage::new(WindowOptions { fit_screen: true, ..options() }).handle()), 0);
    });
}

#[test]
fn a_new_size_is_drawn_before_the_system_goes_on() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        let scale = stage.scale();
        for width in [500, 501, 700] {
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(stage.handle(), ptr::null_mut(), 0, 0, width, 400, flags);
            let log = stage.log.borrow();
            assert_eq!(log.sizes.last(), Some(&(width as u32, 400)));
            let (page, _) = *log.frames.last().expect("a frame");
            assert_eq!(page, Size { w: width as f32 / scale, h: 400. / scale });
        }
    });
}

#[test]
fn a_minimized_window_draws_nothing_and_comes_back() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        stage.animate();
        stage.ask(|ui| ui.minimize_window());
        stage.settle();
        assert_ne!(IsIconic(stage.handle()), 0);
        assert_eq!(stage.log.borrow().sizes.last(), Some(&(0, 0)));
        let drawn = stage.frames();
        stage.settle();
        assert_eq!(stage.frames(), drawn);
        stage.run_until(|| stage.log.borrow().trims.contains(&Trim::Hidden));
        assert_eq!(stage.frames(), drawn, "nothing is drawn for as long as it is minimized");
        stage.on_frame.take();
        ShowWindow(stage.handle(), SW_RESTORE);
        stage.settle();
        assert!(stage.frames() > drawn && stage.page_is(400., 300.));
    });
}

#[test]
fn a_covered_window_stands_still_until_it_can_be_seen() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        let place = stage.place();
        let RECT { left, top, right, bottom } = place;
        let above = plain_window(RECT { left: left - 9, top: top - 9, right: right + 9, bottom: bottom + 9 });
        let cover = |left: i32| {
            SetWindowPos(above, ptr::null_mut(), left, top - 9, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            stage.send(messages::WM_LOOK, 0, 0);
            stage.settle();
        };
        cover(left - 9);
        stage.animate();
        assert!(stage.window().covered.get());
        let drawn = stage.frames();
        stage.run_until(|| stage.log.borrow().trims.contains(&Trim::Hidden));
        assert_eq!(stage.frames(), drawn);
        stage.on_frame.take();
        cover(left + 20);
        assert!(!stage.window().covered.get());
        assert!(stage.frames() > drawn);
        DestroyWindow(above);
    });
}

#[test]
fn a_frame_waits_for_the_signal_of_the_canvas_and_no_longer_than_a_second() {
    on_hidden_desktop(|| {
        let stage = Stage::with_signal(options(), Some(signal()));
        let signal = stage.signal.clone().expect("a signal");
        stage.animate();
        for _ in 0..5 {
            let drawn = stage.frames();
            let rest = stage.settle();
            assert!(matches!(rest, Rest::Signal(..)), "{rest:?}");
            assert_eq!(stage.settle(), rest, "it does not draw without the signal");
            assert_eq!(stage.frames(), drawn);
            give(&signal);
            stage.sleep(rest);
            stage.settle();
            assert_eq!(stage.frames(), drawn + 1);
        }
        let (drawn, start) = (stage.frames(), Instant::now());
        stage.run_until(|| stage.frames() > drawn);
        assert!(start.elapsed() > LONGEST_FRAME / 2, "the screen was off for {:?}", start.elapsed());
    });
}

#[test]
fn a_page_that_stands_still_is_drawn_again_when_the_canvas_lost_what_it_drew() {
    on_hidden_desktop(|| {
        let lost = signal();
        let given = lost.clone();
        let stage = Stage::drawn_by(options(), |window, log| {
            (Box::new(Stand { window, log, signal: None, lost: Some(given) }), Box::new(FakeText::default()))
        });
        let (drawn, rest) = (stage.frames(), stage.settle());
        assert!(matches!(rest, Rest::Until(_)), "it gives memory back later: {rest:?}");
        give(&lost);
        stage.sleep(rest);
        stage.settle();
        assert_eq!((stage.log.borrow().replaced, stage.frames()), (1, drawn + 1));
    });
}

#[test]
fn a_page_learns_with_its_frames_what_draws_them() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        for software in [true, false] {
            let seen = Rc::new(Cell::new(!software));
            let told = seen.clone();
            *stage.on_frame.borrow_mut() = Some(Box::new(move |ui: &mut Ui| told.set(ui.is_drawn_in_software())));
            stage.log.borrow_mut().software = software;
            stage.ask(Ui::request_frame);
            stage.run_until(|| seen.get() == software);
        }
    });
}

#[test]
fn a_page_that_stands_still_lets_the_thread_sleep() {
    on_hidden_desktop(|| {
        let stage = Stage::with_signal(options(), Some(signal()));
        give(stage.signal.as_ref().expect("a signal"));
        let rest = stage.settle();
        stage.sleep(rest);
        stage.run_until(|| stage.log.borrow().trims.contains(&Trim::Idle));
        let drawn = stage.frames();
        assert_eq!(stage.settle(), Rest::Forever);
        assert_eq!(stage.frames(), drawn);
    });
}

#[test]
fn a_frame_that_the_window_refuses_is_tried_again_and_each_time_later() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.log.borrow_mut().refuses = 3;
        let drawn = stage.frames();
        stage.ask(Ui::request_frame);
        for wait in [RETRY, RETRY * 2, RETRY * 4] {
            let rest = stage.window().step();
            let Rest::Until(at) = rest else { panic!("{rest:?}") };
            let left = at.saturating_duration_since(Instant::now());
            assert!(left <= wait && left + RETRY / 2 > wait, "{left:?} of {wait:?}");
        }
        assert_eq!(stage.frames(), drawn);
        stage.settle();
        assert_eq!(stage.frames(), drawn + 1);
    });
}

#[test]
fn a_click_is_a_press_and_a_release_on_the_same_place() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.move_to(BUTTON, 0);
        stage.settle();
        assert_eq!(stage.window().shape.get(), pointer::shape(stage.ask(|ui| ui.cursor())));
        stage.send(WM_LBUTTONDOWN, MK_LBUTTON, stage.at(BUTTON));
        assert_eq!(GetCapture(), stage.handle(), "the window has the pointer until the button is up");
        stage.send(WM_LBUTTONUP, 0, stage.at(BUTTON));
        assert!(GetCapture().is_null());
        stage.settle();
        assert_eq!(stage.log.borrow().clicks, 1);
        stage.send(WM_LBUTTONDOWN, MK_LBUTTON, stage.at(BUTTON));
        stage.move_to((900., -40.), MK_LBUTTON);
        stage.send(WM_LBUTTONUP, 0, stage.at((900., -40.)));
        stage.settle();
        assert_eq!(stage.log.borrow().clicks, 1, "a release outside is no click");
        stage.send(WM_XBUTTONUP, 0, stage.at(BUTTON));
        stage.click(BUTTON);
        assert_eq!(stage.log.borrow().clicks, 2);
    });
}

#[test]
fn a_release_that_went_to_another_window_clicks_nothing() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.move_to(BUTTON, 0);
        stage.send(WM_LBUTTONDOWN, MK_LBUTTON, stage.at(BUTTON));
        stage.settle();
        stage.move_to(BUTTON, 0);
        stage.settle();
        assert_eq!(stage.log.borrow().clicks, 0);
        assert!(GetCapture().is_null());
        assert!(stage.ask(|ui| ui.pointer()).is_some(), "the pointer is on the page again");
        stage.click(BUTTON);
        assert_eq!(stage.log.borrow().clicks, 1);
    });
}

#[test]
fn the_pointer_leaves_the_page() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.move_to(INPUT, 0);
        stage.settle();
        assert_eq!(stage.window().shape.get(), IDC_IBEAM);
        assert_eq!(stage.send(WM_SETCURSOR, 0, HTCLIENT as isize), 1, "the page has its own shape");
        assert!(stage.ask(|ui| ui.pointer()).is_some());
        stage.send(WM_MOUSELEAVE, 0, 0);
        stage.settle();
        assert!(stage.ask(|ui| ui.pointer()).is_none());
        stage.move_to(INPUT, 0);
        stage.settle();
        assert!(stage.ask(|ui| ui.pointer()).is_some(), "the same place counts after it left");
    });
}

/// Sends a message about a part of the frame at a place of the page.
fn send_of_frame(stage: &Stage, message: u32, place: (f32, f32)) -> isize {
    let mut at = point_in(stage.at(place));
    ClientToScreen(stage.handle(), &mut at);
    stage.send(message, usize::from(HTMAXBUTTON), argument_of(at))
}

#[test]
fn the_system_knows_the_maximize_button_of_a_page_without_decorations() {
    on_hidden_desktop(|| {
        for decorations in [true, false] {
            let stage = Stage::new(WindowOptions { decorations, ..options() });
            let part = |place| send_of_frame(&stage, WM_NCHITTEST, place);
            let button = if decorations { HTCLIENT } else { HTMAXBUTTON };
            assert_eq!(part(BUTTON), button as isize, "decorations: {decorations}");
            assert_eq!(part(BAR), HTCLIENT as isize);
        }
    });
}

#[test]
fn a_maximize_button_that_the_system_knows_is_hovered_and_clicked_as_any_other() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        // Without the messages that wait, by which the system says that the real pointer is not there.
        let is_over = || {
            stage.steps();
            stage.ask(|ui| ui.pointer()).is_some()
        };
        stage.move_to(BAR, 0);
        send_of_frame(&stage, WM_NCMOUSEMOVE, BUTTON);
        stage.send(WM_MOUSELEAVE, 0, 0);
        assert!(is_over(), "it left the rest of the page, and went to the button");
        for (clicks, message) in [(1, WM_NCLBUTTONDOWN), (2, WM_NCLBUTTONDBLCLK)] {
            send_of_frame(&stage, message, BUTTON);
            assert_eq!(GetCapture(), stage.handle());
            stage.send(WM_LBUTTONUP, 0, stage.at(BUTTON));
            stage.steps();
            assert_eq!(stage.log.borrow().clicks, clicks);
        }
        send_of_frame(&stage, WM_NCMOUSEMOVE, BUTTON);
        stage.send(WM_NCMOUSELEAVE, 0, 0);
        assert!(!is_over());
    });
}

#[test]
fn an_edge_of_a_window_without_decorations_has_the_shape_that_resizes() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        stage.move_to((2., 150.), 0);
        stage.settle();
        assert_eq!(stage.window().shape.get(), IDC_SIZEWE);
        stage.ask(|ui| ui.toggle_maximize_window());
        stage.settle();
        stage.move_to((2., 151.), 0);
        stage.settle();
        assert_eq!(stage.window().shape.get(), IDC_ARROW, "a maximized window has no edges");
    });
}

/// What ends the system's loop in a test.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// The fifth frame that is drawn inside it.
    Frames,
    /// A timer that comes after two such frames. The system gives it only when nothing else waits.
    Timer,
    /// The window closes in the third frame, and the button stays down.
    Close,
}

thread_local! {
    /// The window that a timer lets go of, once it may.
    static DRAGGED: Cell<Option<Hwnd>> = const { Cell::new(None) };
}

fn let_go(window: Hwnd) {
    // SAFETY: the release of the button has no pointer in its arguments.
    unsafe { PostMessageW(window, WM_LBUTTONUP, 0, 0) };
}

unsafe extern "system" fn let_go_in_time(_: Hwnd, _: u32, timer: usize, _: u32) {
    if let Some(window) = DRAGGED.take() {
        KillTimer(ptr::null_mut(), timer);
        let_go(window);
    }
}

/// Presses the button at a place, so that the system moves or resizes the
/// window. Returns how many frames were drawn inside the system's loop.
fn hand_over_at(stage: &Stage, from: (f32, f32), to: (f32, f32), end: End) -> u32 {
    let mut keys = [0; 256];
    keys[usize::from(VK_LBUTTON)] = 0x80;
    SetKeyboardState(&keys);
    let (window, inside) = (Rc::downgrade(&stage.opened.window), Rc::new(Cell::new(0)));
    let (count, signal) = (inside.clone(), stage.signal.clone());
    stage.on_frame.replace(Some(Box::new(move |ui| {
        let window = window.upgrade().expect("the window is there");
        if window.is_nested() {
            count.set(count.get() + 1);
            match (end, count.get()) {
                (End::Timer, 1) => {
                    // SAFETY: the function is there for as long as the program.
                    unsafe { SetTimer(ptr::null_mut(), 0, 20, let_go_in_time as *const std::ffi::c_void) };
                }
                (End::Timer, 2) => DRAGGED.set(Some(window.handle())),
                (End::Frames, 5) => let_go(window.handle()),
                // SAFETY: the message has no arguments.
                (End::Close, 3) => _ = unsafe { PostMessageW(window.handle(), WM_CLOSE, 0, 0) },
                _ => {}
            }
        }
        // The window can take the next frame as soon as this one is there.
        signal.iter().for_each(|signal| give(signal));
        ui.request_frame();
    })));
    stage.ask(Ui::request_frame);
    stage.move_to(from, 0);
    stage.send(WM_LBUTTONDOWN, MK_LBUTTON, stage.at(from));
    stage.move_to(to, MK_LBUTTON);
    // The system's loop runs inside a message, and is over when this goes on.
    stage.run_until(|| inside.get() >= 2);
    stage.on_frame.take();
    SetKeyboardState(&[0; 256]);
    stage.settle();
    inside.get()
}

#[test]
fn the_page_is_drawn_while_the_system_moves_and_resizes_the_window() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        for (from, to) in [(BAR, (110., 15.)), ((2., 150.), (2., 150.)), (BAR, (110., 15.))] {
            hand_over_at(&stage, from, to, End::Frames);
            assert!(!stage.window().pressed.get() && !stage.window().handed.get());
            assert_eq!(program::DEPTH.get(), 0);
            assert!(GetCapture().is_null());
        }
        // The system resized the window if the real pointer moved meanwhile. The button is at its right end.
        let page = stage.page();
        stage.click((page.width() as f32 / stage.scale() - 20., BUTTON.1));
        assert_eq!(stage.log.borrow().clicks, 1, "the page has the button again, in {page:?}");
    });
}

#[test]
fn a_page_may_keep_its_window_open() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.log.borrow_mut().stays = 2;
        stage.post(WM_CLOSE, 0, 0);
        stage.settle();
        stage.ask(Ui::close_window);
        stage.settle();
        assert!(!stage.window().closed.get());
        assert_eq!((stage.log.borrow().stays, stage.log.borrow().closings), (0, 0));
        stage.post(WM_CLOSE, 0, 0);
        stage.settle();
        assert!(stage.window().closed.get());
        assert_eq!(stage.log.borrow().closings, 1);
    });
}

/// Somebody closes the window while the user moves it, as the taskbar can.
fn close_while_it_moves(stage: &Stage) {
    hand_over_at(stage, BAR, (110., 15.), End::Close);
    let window = stage.window();
    assert!(window.closed.get(), "the system's loop is over, with the button still down");
    assert_eq!((program::DEPTH.get(), window.handed.get(), window.pressed.get()), (0, false, false));
    assert!(GetCapture().is_null());
    assert_eq!(stage.log.borrow().closings, 1);
}

#[test]
fn a_window_that_is_closed_while_it_moves_ends_the_loop_of_the_system() {
    on_hidden_desktop(|| close_while_it_moves(&Stage::new(bare())));
}

#[test]
fn the_page_is_drawn_while_the_menu_of_the_window_is_open() {
    on_hidden_desktop(|| {
        let stage = Stage::new(WindowOptions { activate: true, ..options() });
        let (window, inside) = (Rc::downgrade(&stage.opened.window), Rc::new(Cell::new(0)));
        let count = inside.clone();
        stage.on_frame.replace(Some(Box::new(move |ui| {
            let window = window.upgrade().expect("the window is there");
            if window.is_nested() {
                count.set(count.get() + 1);
                if count.get() == 5 {
                    // SAFETY: the message has no arguments. It closes the menu.
                    unsafe { PostMessageW(window.handle(), WM_CANCELMODE, 0, 0) };
                }
            }
            ui.request_frame();
        })));
        stage.ask(Ui::request_frame);
        stage.send(WM_SYSCOMMAND, SC_KEYMENU, isize::from(b' '));
        assert!(inside.get() >= 5, "{} frames", inside.get());
    });
}

/// Whether what `ask` does opens a menu, which is closed again at its first frame.
fn opens_a_menu(stage: &Stage, ask: impl FnOnce()) -> bool {
    let (window, seen) = (Rc::downgrade(&stage.opened.window), Rc::new(Cell::new(false)));
    let menu = seen.clone();
    stage.on_frame.replace(Some(Box::new(move |ui| {
        let window = window.upgrade().expect("the window is there");
        if in_a_menu() {
            menu.set(true);
            // SAFETY: the message has no arguments. It closes the menu.
            unsafe { PostMessageW(window.handle(), WM_CANCELMODE, 0, 0) };
        } else if !menu.get() {
            ui.request_frame();
        }
    })));
    stage.ask(Ui::request_frame);
    ask();
    let end = Instant::now() + Duration::from_millis(500);
    while !seen.get() && Instant::now() < end {
        program::dispatch();
        stage.window().step();
    }
    stage.on_frame.replace(None);
    seen.get()
}

/// Whether a press of the secondary button there asks the system for the menu of the window. On a
/// hidden desktop it does not open for this, so the live case `chrome` looks at the menu itself.
fn asks_for_the_menu(stage: &Stage, place: (f32, f32)) -> bool {
    stage.move_to(place, 0);
    stage.send(WM_RBUTTONDOWN, 0, stage.at(place));
    stage.steps();
    PeekMessageW(&mut MSG::default(), stage.handle(), WM_TITLE_MENU, WM_TITLE_MENU, PM_REMOVE) != 0
}

#[test]
fn the_menu_of_the_window_opens_by_its_keys_and_by_a_press_on_the_bar() {
    on_hidden_desktop(|| {
        for decorations in [true, false] {
            let stage = Stage::new(WindowOptions { activate: true, decorations, ..options() });
            assert!(opens_a_menu(&stage, || stage.press_as(WM_SYSKEYDOWN, VK_SPACE, 0x39, &[VK_MENU])));
            assert_eq!(asks_for_the_menu(&stage, BAR), !decorations);
            assert!(!asks_for_the_menu(&stage, INPUT));
        }
    });
}

#[test]
fn what_is_queued_runs_while_a_menu_is_open_and_closing_ends_the_menu() {
    let name = "window::tests::what_is_queued_runs_while_a_menu_is_open_and_closing_ends_the_menu";
    let output = in_own_program(name, Place::Desktop, || {
        run(WindowOptions { activate: true, ..options() }, |_| {
            std::thread::spawn(|| {
                on_main(|_| open_the_menu());
                let end = Instant::now() + Duration::from_secs(10);
                let is_open = || {
                    let (tell, told) = std::sync::mpsc::channel();
                    on_main(move |_| tell.send(in_a_menu()).expect("somebody waits"));
                    told.recv_timeout(end - Instant::now()).unwrap_or_else(|_| process::exit(2))
                };
                while !is_open() {}
                for _ in 0..3 {
                    // Long enough for the menu to sleep until it is woken.
                    std::thread::sleep(Duration::from_millis(50));
                    println!("in a menu: {}", is_open());
                }
                on_main(|ui| ui.close_window());
            });
            Box::new(Page { log: SharedLog::default(), on_frame: Rc::default() })
        });
    });
    let output = output.expect("this is the program that waits");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(said.matches("in a menu: true").count(), 3, "{said}");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn a_page_that_draws_all_the_time_leaves_the_system_its_timers() {
    on_hidden_desktop(|| {
        for signal in [None, Some(signal())] {
            let stage = Stage::with_signal(bare(), signal);
            assert!(hand_over_at(&stage, BAR, (110., 15.), End::Timer) > 1);
        }
    });
}

#[test]
fn a_press_that_ended_already_is_not_given_to_the_system() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        stage.move_to(BAR, 0);
        stage.send(WM_LBUTTONDOWN, MK_LBUTTON, stage.at(BAR));
        stage.move_to((110., 15.), MK_LBUTTON);
        stage.send(WM_LBUTTONUP, 0, stage.at((110., 15.)));
        stage.settle();
        assert!(!stage.window().handed.get(), "the system would wait for a release that came before");
    });
}

#[test]
fn a_double_press_on_the_bar_maximizes_the_window() {
    on_hidden_desktop(|| {
        let stage = Stage::new(bare());
        stage.click(BAR);
        stage.click(BAR);
        assert_ne!(IsZoomed(stage.handle()), 0);
        assert!(stage.ask(|ui| ui.window_maximized()));
    });
}

#[test]
fn a_window_goes_to_a_screen_with_another_scale() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let page = stage.page();
        let mut size = POINT::default();
        assert_eq!(stage.send(WM_GETDPISCALEDSIZE, 192, ptr::from_mut(&mut size) as isize), 1);
        let ratio = 192. / GetDpiForWindow(stage.handle()) as f32;
        assert!(size.x as f32 >= page.width() as f32 * ratio && size.y as f32 > page.height() as f32 * ratio);
        // The system makes no window larger than its screen, which may be a small one.
        let place = RECT { left: 50, top: 60, right: 750, bottom: 660 };
        stage.send(WM_DPICHANGED, 192 | 192 << 16, ptr::from_ref(&place) as isize);
        assert_eq!(stage.place(), place);
        let page = stage.page();
        assert_eq!(stage.log.borrow().sizes.last(), Some(&(page.width() as u32, page.height() as u32)));
    });
}

#[test]
fn an_input_takes_the_place_of_the_candidates_with_it() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.click(INPUT);
        let caret = stage.ask(|ui| ui.caret_rect(stage.input).map(|rect| ui.page_to_window(rect)));
        let caret = caret.expect("the input has the focus");
        let context = ImmGetContext(stage.handle());
        let zero = POINT::default();
        let mut form = CANDIDATEFORM { index: 0, style: 0, at: zero, area: RECT::default() };
        assert_ne!(ImmGetCandidateWindow(context, 0, &mut form), 0);
        ImmReleaseContext(stage.handle(), context);
        assert_eq!(form.at.x, (caret.x * stage.scale()).round() as i32);
        assert_eq!(form.at.y, (caret.y * stage.scale()).round() as i32);
        assert!(form.area.bottom > form.at.y, "the candidates stay off the caret");
    });
}

#[test]
#[ignore = "shows a window on the user's desktop"]
fn a_password_has_no_input_method_and_the_next_input_has_one_again() {
    on_the_users_desktop(|| {
        let stage = Stage::new(options());
        let has_one = || {
            let context = ImmGetContext(stage.handle());
            ImmReleaseContext(stage.handle(), context);
            !context.is_null()
        };
        let password = stage.ask(|ui| ui.append(ui.root(), text_input("").password().w(50.)).unwrap());
        assert!(has_one());
        for _ in 0..2 {
            stage.ask(|ui| ui.focus(password));
            stage.settle();
            assert!(!has_one());
            stage.click(INPUT);
            assert!(has_one());
        }
        stage.ask(|ui| ui.focus(password));
        stage.settle();
        stage.ask(Ui::blur);
        stage.settle();
        assert!(has_one());
    });
}

#[test]
fn a_composition_is_marked_then_committed_and_a_press_beside_it_ends_it() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.click(INPUT);
        let method = |step| stage.window().tell(Event::Method(step));
        method(ime::Step::Compose("に".into(), Some((3, 3))));
        stage.settle();
        assert_eq!(stage.ask(|ui| ui.input_marked(stage.input)), Some(0..3));
        method(ime::Step::Compose(String::new(), None));
        method(ime::Step::Commit("日".into()));
        stage.settle();
        assert_eq!(stage.typed(), "日");
        method(ime::Step::Compose("ほ".into(), Some((3, 3))));
        stage.settle();
        stage.move_to(EMPTY, 0);
        stage.send(WM_LBUTTONDOWN, MK_LBUTTON, stage.at(EMPTY));
        method(ime::Step::Commit("本".into()));
        stage.send(WM_LBUTTONUP, 0, stage.at(EMPTY));
        stage.settle();
        assert_eq!(stage.typed(), "日ほ", "the page kept the text, so the old one is not typed too");
        assert_eq!(stage.ask(|ui| ui.input_marked(stage.input)), None);
    });
}

#[test]
fn closing_runs_once_however_the_window_is_closed() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.post(WM_CLOSE, 0, 0);
        stage.post(WM_CLOSE, 0, 0);
        assert_eq!(stage.settle(), Rest::Forever);
        stage.send(WM_CLOSE, 0, 0);
        stage.settle();
        assert!(stage.window().closed.get());
        assert_eq!(stage.log.borrow().closings, 1);

        let stage = Stage::new(WindowOptions { activate: true, ..options() });
        stage.press_as(WM_SYSKEYDOWN, VK_F4, 0x3e, &[VK_MENU]);
        assert_eq!(stage.log.borrow().closings, 1, "Alt and F4");

        let stage = Stage::new(options());
        stage.ask(|ui| ui.close_window());
        stage.settle();
        assert_eq!((stage.window().closed.get(), stage.log.borrow().closings), (true, 1));

        let stage = Stage::new(options());
        stage.send(WM_ENDSESSION, 0, 0);
        assert_eq!(stage.log.borrow().closings, 0, "the user stays after all");
        stage.send(WM_ENDSESSION, 1, 0);
        assert_eq!(stage.log.borrow().closings, 1, "before the system goes on");
    });
}

/// A key: its virtual code and its place.
type KeyAt = (u16, u8);

const C: KeyAt = (0x43, 0x2e);
const X: KeyAt = (0x58, 0x2d);
const EIGHT: KeyAt = (0x38, 0x09);

/// Uses the layout of a language on this thread, when the user has it. No layout
/// is loaded for a test: that would change the user's list.
fn use_layout(language: u16) -> bool {
    let mut layouts = [ptr::null_mut(); 32];
    let count = GetKeyboardLayoutList(32, &mut layouts);
    let found = layouts.iter().take(count as usize).find(|layout| halves(layout.addr()).0 == language);
    found.is_some_and(|layout| !ActivateKeyboardLayout(*layout, 0).is_null())
}

#[test]
fn keys_have_their_names_and_the_letters_of_the_layout() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let keys = || std::mem::take(&mut stage.log.borrow_mut().keys);
        let command = |name: &str| Key { command: true, ..key(name) };
        stage.press(VK_LEFT, 0x4b, &[VK_SHIFT]);
        stage.press(VK_NEXT, 0x51, &[]);
        assert_eq!(keys(), [Key { shift: true, ..key("left") }, key("pagedown")]);
        stage.press(VK_INSERT, 0x52, &[]);
        stage.press(VK_INSERT, 0x52, &[VK_SHIFT]);
        assert_eq!(keys(), [key("insert"), Key { shift: true, ..key("insert") }], "no input has the keyboard");
        stage.press(VK_NUMPAD0, 0x52, &[]);
        assert_eq!(keys(), [key("0")], "the number pad with Num Lock");
        if use_layout(0x409) {
            stage.press(C.0, C.1, &[]);
            stage.press(C.0, C.1, &[VK_SHIFT]);
            stage.press(C.0, C.1, &[VK_CONTROL]);
            assert_eq!(keys(), [key("c"), Key { shift: true, ..key("C") }, command("c")]);
            stage.press_as(WM_SYSKEYDOWN, C.0, C.1, &[VK_MENU]);
            assert_eq!(keys(), [Key { option: true, ..key("c") }]);
        }
        if use_layout(0x419) {
            stage.press(C.0, C.1, &[]);
            stage.press(C.0, C.1, &[VK_CONTROL]);
            assert_eq!(keys(), [key("с"), command("c")], "a shortcut works on every layout");
            stage.press(EIGHT.0, EIGHT.1, &[VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU]);
            assert_eq!(keys(), [key("₽")], "with AltGr, neither Control nor Alt is held");
        }
    });
}

#[test]
fn text_that_comes_in_parts_is_typed_whole() {
    /// A key that types nothing by itself, so that the test gives its characters.
    const F24: u16 = 0x87;
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.click(INPUT);
        let types = |message: u32, text: &str| {
            stage.post(WM_KEYDOWN, F24.into(), 0x76 << 16 | 1);
            for unit in text.encode_utf16() {
                stage.post(message, unit.into(), 1);
            }
            stage.settle();
        };
        types(WM_DEADCHAR, "´");
        assert_eq!(stage.typed(), "", "an accent waits for its letter");
        types(WM_CHAR, "é");
        types(WM_DEADCHAR, "´");
        types(WM_CHAR, "´x");
        assert_eq!(stage.typed(), "é´x");
        stage.press(VK_BACK, 0x0e, &[]);
        assert_eq!(stage.typed(), "é´");
        types(WM_CHAR, "😀");
        // Characters that no key typed, one of them in two halves.
        for unit in "ß😀".encode_utf16() {
            stage.post(WM_CHAR, unit.into(), 1);
        }
        stage.settle();
        assert_eq!(stage.typed(), "é´😀ß😀");
        assert_eq!(stage.log.borrow().keys, [], "the input takes them all");
    });
}

#[test]
fn a_held_key_types_again_and_again() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        stage.click(INPUT);
        use_layout(0x409);
        let place = isize::from(X.1) << 16 | 1;
        stage.post(WM_KEYDOWN, X.0.into(), place);
        for _ in 0..3 {
            stage.post(WM_KEYDOWN, X.0.into(), place | 1 << 30);
        }
        stage.settle();
        assert_eq!(stage.typed().chars().count(), 4);
    });
}

#[test]
fn modifiers_are_let_go_with_the_focus() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let mut keys = [0; 256];
        keys[usize::from(VK_CONTROL)] = 0x80;
        SetKeyboardState(&keys);
        stage.send(WM_SETFOCUS, 0, 0);
        stage.settle();
        assert!(stage.ask(|ui| ui.modifiers()).command, "they may be held already");
        stage.send(WM_KILLFOCUS, 0, 0);
        stage.settle();
        assert_eq!(stage.ask(|ui| ui.modifiers()), Default::default());
        SetKeyboardState(&[0; 256]);
    });
}

#[test]
fn files_go_to_the_node_under_the_pointer() {
    use crate::files::shell_data;
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let target = stage.opened._target.clone().expect("the window takes files");
        let data = shell_data(r"C:\Windows", &["explorer.exe", "System32"]);
        let at = |place| {
            let mut at = point_in(stage.at(place));
            ClientToScreen(stage.handle(), &mut at);
            POINTL { x: at.x, y: at.y }
        };
        let offered = DROPEFFECT_COPY | DROPEFFECT_LINK | 2;
        // SAFETY: the data lives until the end, and the effect is a place for a number.
        unsafe {
            let mut effect = offered;
            assert_eq!(target.DragEnter(data.as_ptr(), 1, at(EMPTY), &mut effect).0, 0);
            assert_eq!(effect, DROPEFFECT_NONE, "nothing takes them here");
            effect = offered;
            assert_eq!(target.DragOver(1, at(TAKES_FILES), &mut effect).0, 0);
            assert_eq!(effect, DROPEFFECT_COPY);
            assert_eq!(target.DragLeave().0, 0);
            effect = offered;
            assert_eq!(target.DragOver(1, at(TAKES_FILES), &mut effect).0, 0);
            assert_eq!(effect, DROPEFFECT_NONE, "they left");
            assert_eq!(target.DragEnter(data.as_ptr(), 1, at(TAKES_FILES), &mut offered.clone()).0, 0);
            effect = offered;
            assert_eq!(target.Drop(data.as_ptr(), 0, at(TAKES_FILES), &mut effect).0, 0);
            assert_eq!(effect, DROPEFFECT_COPY);
        }
        let files = [r"C:\Windows\explorer.exe", r"C:\Windows\System32"].map(PathBuf::from);
        assert_eq!(stage.log.borrow().dropped, files);
    });
}

#[test]
fn run_ends_the_program_with_zero_after_one_closing_and_runs_what_was_queued() {
    struct Talks(u32);

    impl App for Talks {
        fn closing(&mut self, _: &mut Ui) {
            println!("closing after {} jobs", self.0);
        }
    }

    let name = "window::tests::run_ends_the_program_with_zero_after_one_closing_and_runs_what_was_queued";
    let output = in_own_program(name, Place::Desktop, || {
        on_main(|_| println!("job 0"));
        run(options(), |ui| {
            println!("built {} by {}", ui.viewport().w, ui.viewport().h);
            std::thread::spawn(|| {
                for job in 1..=3 {
                    // Long enough for the window to sleep until it is woken.
                    std::thread::sleep(Duration::from_millis(30));
                    on_main(move |_| println!("job {job}"));
                }
                on_main(|ui| ui.close_window());
            });
            Box::new(Talks(3))
        });
    });
    let output = output.expect("this is the program that waits");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let lines: Vec<&str> = said.lines().filter(|line| !line.is_empty() && !line.starts_with("running")).collect();
    let expected = ["built 400 by 300", "job 0", "job 1", "job 2", "job 3", "closing after 3 jobs"];
    let found: Vec<&str> = expected.into_iter().filter(|text| lines.iter().any(|line| line.ends_with(text))).collect();
    assert_eq!(found, expected, "{said}\n{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(said.matches("closing").count(), 1 + said.matches("one_closing").count(), "{said}");
    assert_eq!(output.status.code(), Some(0));
}

/// Has `then` run on the page of `window` and gives what it answers.
fn answer_of<T: Send + 'static>(window: WindowId, then: impl FnOnce(&mut Ui) -> T + Send + 'static) -> T {
    let (tell, told) = std::sync::mpsc::channel();
    on_window(window, move |ui| _ = tell.send(then(ui)));
    told.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| process::exit(2))
}

#[test]
fn two_windows_share_the_program_and_go_on_while_one_of_them_has_a_menu_open() {
    struct Says(&'static str);

    impl App for Says {
        fn closing(&mut self, ui: &mut Ui) {
            println!("{} closes", self.0);
            if self.0 == "the second" {
                ui.open_window(options(), |ui| {
                    println!("the third opens");
                    ui.close_window();
                    Box::new(Says("the third"))
                });
            }
        }
    }

    let name = "window::tests::two_windows_share_the_program_and_go_on_while_one_of_them_has_a_menu_open";
    let output = in_own_program(name, Place::Desktop, || {
        run(WindowOptions { activate: true, ..options() }, |ui| {
            let first = ui.window_id();
            let second = ui.open_window(options(), |_| Box::new(Says("the second")));
            ui.in_window(second, move |ui| {
                println!("told the second: {}", ui.window_id() != first);
                ui.in_window(first, move |ui| println!("told the first: {}", ui.window_id() == first));
            });
            std::thread::spawn(move || {
                on_window(first, |_| open_the_menu());
                let end = Instant::now() + Duration::from_secs(10);
                while !answer_of(second, |_| in_a_menu()) {
                    if Instant::now() > end {
                        println!("no menu opened");
                        process::exit(2);
                    }
                }
                // Long enough for the menu to sleep until it is woken.
                std::thread::sleep(Duration::from_millis(50));
                println!("in a menu: {}", answer_of(second, |_| in_a_menu()));
                on_window(second, |ui| ui.close_window());
                std::thread::sleep(Duration::from_millis(50));
                println!("still in a menu: {}", answer_of(first, |_| in_a_menu()));
                // The one that closed gets nothing any more.
                on_window(second, |_| println!("too late"));
                on_main(|ui| ui.close_window());
            });
            Box::new(Says("the first"))
        });
    });
    let output = output.expect("this is the program that waits");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    for part in [
        "told the second: true",
        "told the first: true",
        "\nin a menu: true",
        "still in a menu: true",
        "the second closes",
        "the third opens",
        "the first closes",
        "the third closes",
    ] {
        assert_eq!(said.matches(part).count(), 1, "{part}\n{said}\n{}", String::from_utf8_lossy(&output.stderr));
    }
    assert!(!said.contains("too late"), "{said}");
    assert_eq!(output.status.code(), Some(0));
}
