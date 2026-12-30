//! `NSFileManager` puts files in the Trash. Only the system knows which folder
//! that is on each disk, and writes down where a file came from.

use std::ffi::{CStr, OsStr, c_char, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use super::copy::c_path;
use super::sys::*;
use crate::unix::Held;

type Id = *mut c_void;

/// Sends the message `name` with the arguments and the answer that `F` says.
macro_rules! send {
    ($to:expr, $name:literal $(, $arg:expr => $ty:ty)* => $answer:ty) => {{
        let entry: unsafe extern "C-unwind" fn(Id, *const c_void $(, $ty)*) -> $answer =
            std::mem::transmute(objc_msgSend as unsafe extern "C-unwind" fn());
        entry($to, sel_registerName($name.as_ptr()) $(, $arg)*)
    }};
}

pub(crate) fn trash(path: &Path) -> io::Result<PathBuf> {
    let path = c_path(path)?;
    // SAFETY: each message has the arguments and the answer that Foundation declares for it. The objects live until
    // the pool ends, and what is read from them is copied before that.
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let moved = move_to_trash(path.as_ptr());
        objc_autoreleasePoolPop(pool);
        moved
    }
}

unsafe fn move_to_trash(path: *const c_char) -> io::Result<PathBuf> {
    // SAFETY: as `trash` says.
    unsafe {
        let class: Id = objc_getClass(c"NSURL".as_ptr());
        let url = send!(class, c"fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:",
            path => *const c_char, 0 => i8, null() => *const c_void => Id);
        let manager = send!(objc_getClass(c"NSFileManager".as_ptr()), c"defaultManager" => Id);
        let (mut there, mut error): (Id, Id) = (null_mut(), null_mut());
        let moved = send!(manager, c"trashItemAtURL:resultingItemURL:error:",
            url => Id, &mut there => *mut Id, &mut error => *mut Id => i8);
        if moved == 0 {
            let words = send!(error, c"localizedDescription" => Id);
            return Err(io::Error::other(text(send!(words, c"UTF8String" => *const c_char)).to_string_lossy()));
        }
        Ok(text(send!(there, c"fileSystemRepresentation" => *const c_char)).into())
    }
}

/// The system itself forgets where a file came from that is not in the Trash any more.
pub(crate) fn forget(_path: &Path) {}

pub(crate) fn forget_within(_files: &Held, _path: &Path) {}

/// # Safety
///
/// `text` is null, or has a 0 at its end and lives as long as the answer is used.
unsafe fn text<'a>(text: *const c_char) -> &'a OsStr {
    if text.is_null() {
        return OsStr::new("");
    }
    // SAFETY: as the caller says.
    OsStr::from_bytes(unsafe { CStr::from_ptr(text) }.to_bytes())
}
