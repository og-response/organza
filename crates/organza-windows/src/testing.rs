//! Places for the tests of windows, away from the user: a desktop that nobody
//! sees, and a program of its own.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use std::{env, process, ptr, thread};

use crate::sys::Handle;
use crate::sys::win32::wide;

const GENERIC_ALL: u32 = 0x1000_0000;

/// The variable that names the test which a program was started for.
const CHILD: &str = "ORGANZA_TEST_OF_ITS_OWN";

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
}

/// Moves this thread to a new desktop, which the user does not see.
fn leave_the_desktop() {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let name = wide(&format!("organza-{}-{number}", process::id()));
    // SAFETY: the name ends with a zero, and the rest may be null. The desktop
    // lives until the program ends.
    let desktop = unsafe { CreateDesktopW(name.as_ptr(), ptr::null(), ptr::null(), 0, GENERIC_ALL, ptr::null()) };
    assert_ne!(SetThreadDesktop(desktop), 0, "{}", std::io::Error::last_os_error());
}

/// Runs `test` on a thread of its own, on a desktop that nobody sees. The thread
/// stays afterwards: one that had a window may never end, as the system's text
/// services wait in it.
pub(crate) fn on_hidden_desktop(test: impl FnOnce() + Send + 'static) {
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        leave_the_desktop();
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

/// Runs `test` in a program of its own, on such a desktop, and gives what it said
/// and how it ended. `name` is the full name of the test that calls this.
pub(crate) fn in_own_program(name: &str, test: impl FnOnce()) -> Option<Output> {
    if env::var_os(CHILD).is_none_or(|child| child != name) {
        let program = env::current_exe().expect("the tests are a program");
        let args = [name, "--exact", "--nocapture", "--test-threads=1"];
        return Some(Command::new(program).args(args).env(CHILD, name).output().expect("it starts"));
    }
    leave_the_desktop();
    test();
    None
}
