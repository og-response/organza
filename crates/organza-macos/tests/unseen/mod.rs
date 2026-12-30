//! Keeps the window of a test from whoever works at this Mac: it is wholly transparent, lets the pointer through, and
//! leaves the keyboard, the menu bar and the Dock alone. For the system it is a window on the screen like any other.
//!
//! With `ORGANZA_SHOW_WINDOWS` set the tests show their windows, as they do in CI, where nobody looks.

use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

use organza_macos::sys::appkit::{NSApplication, NSApplicationActivationPolicy, NSWindow};
use organza_macos::sys::runtime::{Bool, ObjectType};
use organza_macos::sys::{MainThreadMarker, Object, Sel, selector};

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    fn objc_msgSend();
    fn objc_getClass(name: *const c_char) -> *const c_void;
    fn class_getInstanceMethod(class: *const c_void, name: Sel) -> *mut c_void;
    fn method_setImplementation(method: *mut c_void, implementation: *const c_void) -> *const c_void;
}

pub fn is_unseen() -> bool {
    std::env::var_os("ORGANZA_SHOW_WINDOWS").is_none()
}

/// Hides the window with this title, and keeps this process from ever being the active one: the system may make a
/// program active that did not ask for it, and it then has the keyboard. Called where the page is built: the window is
/// made by then and not shown yet.
pub fn hide(title: &str) {
    if !is_unseen() {
        return;
    }
    let mtm = MainThreadMarker::new().expect("a page is built on the main thread");
    let app = NSApplication::shared(mtm);
    app.set_activation_policy(NSApplicationActivationPolicy::Prohibited);
    let windows = app.windows();
    let mut windows = windows.iter().filter_map(|window| window.downcast::<NSWindow>().ok());
    let window = windows.find(|window| window.title().to_string() == title).expect("the window, before it is shown");
    // SAFETY: the messages take and answer what the types say: a `CGFloat`, a `BOOL`, and a `CGFloat` back.
    let alpha = unsafe {
        let send = objc_msgSend as unsafe extern "C-unwind" fn();
        let set_alpha: unsafe extern "C-unwind" fn(*const Object, Sel, f64) = std::mem::transmute(send);
        set_alpha(window.as_object(), selector!("setAlphaValue:"), 0.);
        let let_through: unsafe extern "C-unwind" fn(*const Object, Sel, Bool) = std::mem::transmute(send);
        let_through(window.as_object(), selector!("setIgnoresMouseEvents:"), Bool::from(true));
        let alpha: unsafe extern "C-unwind" fn(*const Object, Sel) -> f64 = std::mem::transmute(send);
        alpha(window.as_object(), selector!("alphaValue"))
    };
    assert_eq!(alpha, 0., "nothing of the window may show");
}

static MINIMIZED: AtomicBool = AtomicBool::new(false);

/// Notes that a window was asked to go to the Dock, where it would show, and leaves it where it is.
extern "C-unwind" fn note(_window: *const Object, _name: Sel, _sender: *const Object) {
    MINIMIZED.store(true, Ordering::SeqCst);
}

/// Keeps the windows of this process out of the Dock from now on. See [`was_minimized`].
pub fn stay_out_of_the_dock() {
    const WINDOW: &CStr = c"NSWindow";
    // SAFETY: the class is there once AppKit is linked, and `note` takes what `miniaturize:` does.
    unsafe {
        let method = class_getInstanceMethod(objc_getClass(WINDOW.as_ptr()), selector!("miniaturize:"));
        assert!(!method.is_null(), "a window can be minimized");
        method_setImplementation(method, note as *const c_void);
    }
}

/// Whether a window was asked to go to the Dock since [`stay_out_of_the_dock`].
pub fn was_minimized() -> bool {
    MINIMIZED.load(Ordering::SeqCst)
}
