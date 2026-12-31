//! Places for the tests of windows, away from the user: a desktop that nobody
//! sees, and a program of its own with another clipboard.
//!
//! The user's screen stands still for a fifth of a second when a window shows on
//! a new desktop. So all the tests have one, and take turns on it.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::time::Duration;
use std::{env, process, ptr, thread};

use crate::sys::win32::{CreateWindowExW, INFINITE, RECT, WaitForSingleObject, wide};
use crate::sys::{Handle, Hwnd};

const GENERIC_ALL: u32 = 0x1000_0000;

/// The variable that names the test which a program was started for.
const CHILD: &str = "ORGANZA_TEST_OF_ITS_OWN";

/// The variable that names the desktop for such a program.
const DESKTOP: &str = "ORGANZA_TEST_DESKTOP";

#[allow(non_snake_case)]
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateDesktopW(
        name: *const u16,
        device: *const u16,
        mode: *const c_void,
        flags: u32,
        access: u32,
        security: *const c_void,
    ) -> Handle;
    safe fn SetThreadDesktop(desktop: Handle) -> i32;
    safe fn GetThreadDesktop(thread: u32) -> Handle;
    fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: *const c_void) -> Handle;
    safe fn SetProcessWindowStation(station: Handle) -> i32;
}

#[allow(non_snake_case)]
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    safe fn GetCurrentThreadId() -> u32;
    fn CreateMutexW(security: *const c_void, owned: i32, name: *const u16) -> Handle;
}

/// The one desktop of the tests, which the user does not see: its handle and its name.
fn desktop() -> &'static (usize, String) {
    static MADE: OnceLock<(usize, String)> = OnceLock::new();
    MADE.get_or_init(|| {
        let name = env::var(DESKTOP).unwrap_or_else(|_| format!("organza-{}", process::id()));
        let text = wide(&name);
        // SAFETY: the name ends with a zero, and the rest may be null. A desktop
        // that is there already is opened. It lives until the program ends.
        let handle = unsafe { CreateDesktopW(text.as_ptr(), ptr::null(), ptr::null(), 0, GENERIC_ALL, ptr::null()) };
        assert!(!handle.is_null(), "{}", std::io::Error::last_os_error());
        (handle as usize, name)
    })
}

/// The turn of a test on the desktop.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Moves this thread to the desktop of the tests.
fn leave_the_desktop() {
    assert_ne!(SetThreadDesktop(desktop().0 as Handle), 0, "{}", std::io::Error::last_os_error());
}

/// `work` for another thread, which does it on the desktop of this one.
pub(crate) fn on_this_desktop(work: impl FnOnce() + Send) -> impl FnOnce() + Send {
    let desktop = GetThreadDesktop(GetCurrentThreadId()) as usize;
    move || {
        assert_ne!(SetThreadDesktop(desktop as Handle), 0, "{}", std::io::Error::last_os_error());
        work();
    }
}

/// Runs `test` on a thread of its own, on a desktop that nobody sees. The thread
/// stays afterwards, and so does a window of it: the system's text services stop
/// with the last window or with the thread, and may wait for themselves then.
pub(crate) fn on_hidden_desktop(test: impl FnOnce() + Send + 'static) {
    on_a_thread(leave_the_desktop, test);
}

/// The same on the desktop that the user sees. Only there does the system take frames of a GPU.
/// Such a test is ignored unless it is asked for, and its windows must not take the keyboard.
pub(crate) fn on_the_users_desktop(test: impl FnOnce() + Send + 'static) {
    on_a_thread(|| (), test);
}

fn on_a_thread(first: fn(), test: impl FnOnce() + Send + 'static) {
    let _turn = turn();
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        first();
        plain_window(RECT::default());
        let _ = tell.send(catch_unwind(AssertUnwindSafe(test)));
        loop {
            thread::park();
        }
    });
    match told.recv_timeout(Duration::from_secs(60)) {
        Ok(Ok(())) => {}
        Ok(Err(panic)) => resume_unwind(panic),
        Err(err) => panic!("the window's thread gives no answer: {err}"),
    }
}

/// An ordinary window of the system, and not one of Organza: for `place` empty it is not shown.
pub(crate) fn plain_window(place: RECT) -> Hwnd {
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    /// Without it the window lets the pointer through, as a label does.
    const SS_NOTIFY: u32 = 0x0100;
    let (class, none) = (wide("Static"), ptr::null_mut());
    let style = WS_POPUP | SS_NOTIFY | if place.width() > 0 { WS_VISIBLE } else { 0 };
    let RECT { left, top, .. } = place;
    // SAFETY: the class is the system's, and its name ends with a zero.
    let window = unsafe {
        let (width, height) = (place.width(), place.height());
        CreateWindowExW(0, class.as_ptr(), class.as_ptr(), style, left, top, width, height, none, none, none, none)
    };
    assert!(!window.is_null(), "{}", std::io::Error::last_os_error());
    window
}

/// Where a program of its own works.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Place {
    /// On a desktop that nobody sees.
    Desktop,
    /// With no user at all: it has another clipboard, and one program at a time.
    Station,
}

/// Runs `test` in a program of its own, and gives what it said and how it
/// ended. `name` is the full name of the test that calls this.
pub(crate) fn in_own_program(name: &str, place: Place, test: impl FnOnce()) -> Option<Output> {
    if env::var_os(CHILD).is_none_or(|child| child != name) {
        let program = env::current_exe().expect("the tests are a program");
        let args = [name, "--exact", "--nocapture", "--test-threads=1"];
        let _turn = turn();
        let mut child = Command::new(program);
        child.args(args).env(CHILD, name).env(DESKTOP, &desktop().1);
        return Some(child.output().expect("it starts"));
    }
    if place == Place::Station {
        // All programs of the user share the station without a name, so they take turns.
        let name = wide(r"Local\organza-test-station");
        // SAFETY: the name ends with a zero. A station needs none, and both live
        // until the program ends, which gives the turn to the next one.
        let (turn, station) = unsafe {
            (
                CreateMutexW(ptr::null(), 0, name.as_ptr()),
                CreateWindowStationW(ptr::null(), 0, GENERIC_ALL, ptr::null()),
            )
        };
        WaitForSingleObject(turn, INFINITE);
        assert_ne!(SetProcessWindowStation(station), 0, "{}", std::io::Error::last_os_error());
    }
    leave_the_desktop();
    test();
    None
}

/// Runs `test` in a program of its own, and fails as it does.
pub(crate) fn passes_in_own_program(name: &str, place: Place, test: impl FnOnce()) {
    if let Some(output) = in_own_program(name, place, test) {
        let said = [output.stdout, output.stderr].map(|text| String::from_utf8_lossy(&text).into_owned());
        assert!(output.status.success() && said[0].contains("1 passed"), "{}\n{}", said[0], said[1]);
    }
}
