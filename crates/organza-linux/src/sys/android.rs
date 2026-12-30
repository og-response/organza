//! What the page asks of the libraries of Android: a window to draw into, the refreshes of the display, a rest until
//! something happens, and the log.

use std::cell::Cell;
use std::ffi::{CString, c_char, c_int, c_void};
use std::io::{BufRead, BufReader};
use std::os::fd::{AsRawFd, IntoRawFd};
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{Duration, Instant};

use super::java::Env;

#[link(name = "android")]
unsafe extern "C" {
    fn ALooper_prepare(options: c_int) -> *mut c_void;
    fn ALooper_pollOnce(timeout: c_int, file: *mut c_int, events: *mut c_int, data: *mut *mut c_void) -> c_int;
    fn ALooper_acquire(looper: *mut c_void);
    fn ALooper_wake(looper: *mut c_void);
    fn AChoreographer_getInstance() -> *mut c_void;
    fn AChoreographer_postFrameCallback64(
        choreographer: *mut c_void,
        callback: extern "C" fn(i64, *mut c_void),
        data: *mut c_void,
    );
    fn ANativeWindow_fromSurface(env: *const c_void, surface: *mut c_void) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
}

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

unsafe extern "C" {
    fn dup2(file: c_int, number: c_int) -> c_int;
}

/// A window to draw into, which is kept as long as this is.
#[derive(Debug, PartialEq)]
pub struct Window(*mut c_void);

// SAFETY: any thread may use a window and give it back.
unsafe impl Send for Window {}

impl Window {
    /// The window of a `Surface` of Java. `None` for null.
    ///
    /// # Safety
    ///
    /// The surface is one of Java or null, and `env` is that of this thread.
    pub unsafe fn of(env: Env, surface: *mut c_void) -> Option<Window> {
        if surface.is_null() {
            return None;
        }
        // SAFETY: the caller vouches for the surface. The window is ours to give back.
        let window = unsafe { ANativeWindow_fromSurface(env.raw(), surface) };
        (!window.is_null()).then_some(Window(window))
    }

    /// The `ANativeWindow`.
    pub fn raw(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window was kept by this.
        unsafe { ANativeWindow_release(self.0) };
    }
}

/// The looper of the page's thread, for the threads that wake it.
static LOOPER: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

thread_local! {
    /// Whether the display refreshed since a frame was asked for.
    static REFRESHED: Cell<bool> = const { Cell::new(false) };
}

/// The rests of the page's thread. It stays on that thread.
pub struct Rest {
    choreographer: *mut c_void,
}

impl Rest {
    /// Makes this the thread that [`wake`] wakes.
    pub fn new() -> Rest {
        // SAFETY: the thread has a looper from the first call on, which is kept for ever. The choreographer is that of
        // this looper.
        unsafe {
            let looper = ALooper_prepare(0);
            ALooper_acquire(looper);
            LOOPER.store(looper, Ordering::Release);
            Rest { choreographer: AChoreographer_getInstance() }
        }
    }

    /// Has the next refresh of the display end a rest.
    pub fn ask_for_refresh(&self) {
        extern "C" fn refreshed(_: i64, _: *mut c_void) {
            REFRESHED.set(true);
        }
        // SAFETY: the choreographer is that of this thread, and the function takes what it is given.
        unsafe { AChoreographer_postFrameCallback64(self.choreographer, refreshed, ptr::null_mut()) };
    }

    /// Rests until something happens or the time comes. Returns whether the display refreshed as asked.
    pub fn until(&self, at: Option<Instant>) -> bool {
        // A rest that ends too soon would be followed by another.
        let left = |at: Instant| at.saturating_duration_since(Instant::now()) + Duration::from_micros(999);
        let most = at.map_or(-1, |at| left(at).as_millis().min(1 << 30) as c_int);
        // SAFETY: this thread has a looper, and the answers may be left out.
        unsafe { ALooper_pollOnce(most, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) };
        REFRESHED.take()
    }
}

/// Ends the rest of the page's thread, or its next one.
pub fn wake() {
    let looper = LOOPER.load(Ordering::Acquire);
    if !looper.is_null() {
        // SAFETY: the looper is kept for ever, and any thread may wake it.
        unsafe { ALooper_wake(looper) };
    }
}

/// Sends what the program prints to the log of the system, where it would go nowhere otherwise.
pub fn log_output() {
    const INFO: c_int = 4;
    let Ok((from, to)) = std::io::pipe() else { return };
    // SAFETY: the file is open, and the two numbers are those of what a program prints.
    let is_set = unsafe { dup2(to.as_raw_fd(), 1) >= 0 && dup2(to.as_raw_fd(), 2) >= 0 };
    _ = to.into_raw_fd();
    if !is_set {
        return;
    }
    let write = move || {
        for line in BufReader::new(from).lines().map_while(Result::ok) {
            let Ok(line) = CString::new(line) else { continue };
            // SAFETY: both texts end with a zero.
            unsafe { __android_log_write(INFO, c"organza".as_ptr(), line.as_ptr()) };
        }
    };
    _ = std::thread::Builder::new().name("log".into()).spawn(write);
}
