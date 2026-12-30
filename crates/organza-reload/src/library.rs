//! A library of the new code, loaded into the running program.

use std::ffi::{CStr, c_char, c_void};
use std::io;
use std::path::Path;

use crate::page::Answer;

/// A loaded library. It stays for as long as the program runs: the page holds handlers and values whose code is in it.
#[derive(Clone, Copy)]
pub struct Library(*mut c_void);

// SAFETY: the handle is a number for the system's loader, which may be asked from any thread, and it is never closed.
unsafe impl Send for Library {}

#[cfg(unix)]
#[cfg_attr(target_os = "linux", link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(path: *const c_char, how: i32) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

impl Library {
    /// Loads the library at `path`. A path that was loaded before gives the library from then, so each needs its own.
    #[cfg(unix)]
    pub fn load(path: &Path) -> io::Result<Library> {
        use std::os::unix::ffi::OsStrExt;

        /// Every symbol is found now and not when it is used, and no other library sees them.
        const NOW: i32 = 2;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: the path ends with a zero. The library is a copy of this program's code: it runs nothing when it loads.
        let library = unsafe { dlopen(path.as_ptr(), NOW) };
        if !library.is_null() {
            return Ok(Library(library));
        }
        // SAFETY: after a `dlopen` that failed the message is there, and it is copied before another call.
        let said = unsafe { dlerror().as_ref().map(|said| CStr::from_ptr(said).to_string_lossy().into_owned()) };
        Err(io::Error::other(said.unwrap_or_default()))
    }

    /// Loads the library at `path`. A path that was loaded before gives the library from then, so each needs its own.
    #[cfg(windows)]
    pub fn load(path: &Path) -> io::Result<Library> {
        use std::os::windows::ffi::OsStrExt;

        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the path ends with a zero. The library is a copy of this program's code: it runs nothing when it loads.
        let library = unsafe { LoadLibraryW(path.as_ptr()) };
        if library.is_null() { Err(io::Error::last_os_error()) } else { Ok(Library(library)) }
    }

    /// The function that answers for a page. `name` is what [`view!`](crate::view) made of the page's `draw`.
    pub fn answer(self, name: &str) -> Option<Answer> {
        let name = CStr::from_bytes_with_nul(name.as_bytes()).ok()?;
        // SAFETY: the library is loaded and the name ends with a zero.
        #[cfg(unix)]
        let found = unsafe { dlsym(self.0, name.as_ptr()) };
        // SAFETY: as above.
        #[cfg(windows)]
        let found = unsafe { GetProcAddress(self.0, name.as_ptr()) };
        // SAFETY: only `view!` exports a function with the path of a `draw` for its name, and it is always an `Answer`.
        (!found.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, Answer>(found) })
    }
}
