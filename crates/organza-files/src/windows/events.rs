//! The changes of a folder as the system signals them. A thread waits for them, and for the end of the watch.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::Arc;
use std::thread;

use super::sys::*;

/// The least time between two calls, in milliseconds.
const PAUSE: u32 = 200;

/// A folder that is watched, of which nobody is told yet.
pub(crate) struct Watch {
    path: PathBuf,
    own: Changes,
    /// The folder above, which tells when this one goes.
    above: Option<Changes>,
}

/// The thread ends when this goes.
pub(crate) struct Running(Arc<OwnedHandle>);

impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY: the event is open.
        unsafe { SetEvent(self.0.as_raw_handle()) };
    }
}

/// What the system signals of one folder.
struct Changes(Handle);

// SAFETY: the system takes it from any thread.
unsafe impl Send for Changes {}

impl Changes {
    fn of(folder: &Path, what: u32) -> io::Result<Changes> {
        let folder = wide(folder)?;
        // SAFETY: the path ends with a zero.
        let changes = unsafe { FindFirstChangeNotificationW(folder.as_ptr(), 0, what) };
        if changes == INVALID_HANDLE { Err(io::Error::last_os_error()) } else { Ok(Changes(changes)) }
    }

    /// Has the next change signalled. Returns whether that is possible.
    fn again(&self) -> bool {
        // SAFETY: it is open until it is dropped.
        unsafe { FindNextChangeNotification(self.0) != 0 }
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        // SAFETY: it is closed once.
        unsafe { FindCloseChangeNotification(self.0) };
    }
}

impl Watch {
    /// Watches the folder at `path`, which has to be its real path.
    pub(crate) fn new(path: &Path) -> io::Result<Watch> {
        const OWN: u32 = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_ATTRIBUTES
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let own = Changes::of(path, OWN)?;
        let above = path.parent().and_then(|above| Changes::of(above, FILE_NOTIFY_CHANGE_DIR_NAME).ok());
        Ok(Watch { path: path.into(), own, above })
    }

    /// Calls `changed` from now on.
    pub(crate) fn start(self, changed: Box<dyn Fn() + Send>) -> io::Result<Running> {
        // SAFETY: an event without a name, which stays set. The answer is an object of this program, or null.
        let ended = unsafe {
            let event = CreateEventW(null(), 1, 0, null());
            if event.is_null() {
                return Err(io::Error::last_os_error());
            }
            Arc::new(OwnedHandle::from_raw_handle(event))
        };
        let end = ended.clone();
        thread::Builder::new().name("organza-files".into()).spawn(move || {
            let watch = self;
            let mut handles = vec![end.as_raw_handle(), watch.own.0];
            handles.extend(watch.above.as_ref().map(|above| above.0));
            loop {
                let goes_on = match wait(&handles, INFINITE) {
                    1 => watch.own.again(),
                    2 if watch.path.exists() => {
                        if !watch.above.as_ref().is_some_and(Changes::again) {
                            handles.truncate(2);
                        }
                        continue;
                    }
                    // The folder itself went.
                    2 => false,
                    _ => return,
                };
                changed();
                if !goes_on || wait(&handles[..1], PAUSE) != WAIT_TIMEOUT {
                    return;
                }
            }
        })?;
        Ok(Running(ended))
    }
}

/// Sleeps until one of `handles` is signalled, whose place it returns, or the time is over.
fn wait(handles: &[Handle], milliseconds: u32) -> u32 {
    // SAFETY: there are as many as the call is told, and all are open.
    unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, milliseconds) }
}
