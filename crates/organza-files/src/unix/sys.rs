//! The functions and the numbers that macOS and Linux both have, by the names and with the numbers of the headers.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_int, c_void};
use std::io;

const MAC: bool = cfg!(target_os = "macos");
/// The processors for which Linux has other numbers for the ways to open.
const ARM: bool = cfg!(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64",
    target_arch = "m68k"
));

/// The ways to open in `fcntl.h`: only a folder, not what a link leads to, and not for the programs that are started.
pub(crate) const O_DIRECTORY: c_int = match (MAC, ARM) {
    (true, _) => 0x10_0000,
    (_, true) => 0x4000,
    _ => 0x1_0000,
};
pub(super) const O_NOFOLLOW: c_int = match (MAC, ARM) {
    (true, _) => 0x100,
    (_, true) => 0x8000,
    _ => 0x2_0000,
};
pub(super) const O_CLOEXEC: c_int = if MAC { 0x100_0000 } else { 0x8_0000 };
/// A folder whose files are reached by their names. It need not be one that may be read: `O_EXEC` and `O_PATH`.
pub(super) const O_SEARCH: c_int = O_DIRECTORY | if MAC { 0x4000_0000 } else { 0x20_0000 };
/// Removes an empty folder, and nothing else.
pub(super) const AT_REMOVEDIR: c_int = if MAC { 0x80 } else { 0x200 };

/// The errors of `errno.h` for a name that is no folder, and for one that is a link.
pub(super) const ENOTDIR: i32 = 20;
pub(super) const ELOOP: i32 = if MAC { 62 } else { 40 };

/// The kinds of files in `dirent.h`: one that the disk does not tell, and a folder.
pub(super) const DT_UNKNOWN: u8 = 0;
pub(super) const DT_DIR: u8 = 4;

/// `struct dirent`, up to the name, which has a zero at its end.
#[repr(C)]
pub(super) struct Entry {
    number: u64,
    place: u64,
    size: u16,
    #[cfg(target_os = "macos")]
    length: u16,
    pub kind: u8,
    pub name: [c_char; 0],
}

unsafe extern "C" {
    pub(super) fn openat(folder: c_int, name: *const c_char, how: c_int, ...) -> c_int;
    pub(super) fn unlinkat(folder: c_int, name: *const c_char, how: c_int) -> c_int;
    #[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), link_name = "fdopendir$INODE64")]
    pub(super) fn fdopendir(folder: c_int) -> *mut c_void;
    #[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), link_name = "readdir$INODE64")]
    #[cfg_attr(all(target_os = "linux", target_env = "gnu"), link_name = "readdir64")]
    pub(super) fn readdir(files: *mut c_void) -> *mut Entry;
    pub(super) fn closedir(files: *mut c_void) -> c_int;
    /// Where the error of this thread is.
    #[cfg_attr(target_os = "macos", link_name = "__error")]
    #[cfg_attr(target_os = "linux", link_name = "__errno_location")]
    pub(super) safe fn errno() -> *mut c_int;
}

/// The answer of a call that says -1 when it failed. It is made again when a signal came in between.
pub(super) fn done(mut call: impl FnMut() -> c_int) -> io::Result<c_int> {
    loop {
        match call() {
            -1 => match io::Error::last_os_error() {
                error if error.kind() == io::ErrorKind::Interrupted => {}
                error => return Err(error),
            },
            answer => return Ok(answer),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    /// The numbers of the headers: those of the SDK of macOS, and of Linux for the processors that CI has.
    #[test]
    fn every_number_is_the_one_of_the_headers() {
        let ways = [O_DIRECTORY, O_NOFOLLOW, O_CLOEXEC, O_SEARCH, AT_REMOVEDIR, ELOOP];
        let right = match (MAC, ARM) {
            (true, _) => [1_048_576, 256, 16_777_216, 1_074_790_400, 128, 62],
            (_, true) => [16_384, 32_768, 524_288, 2_113_536, 512, 40],
            _ => [65_536, 131_072, 524_288, 2_162_688, 512, 40],
        };
        assert_eq!(ways, right);
        let places = (offset_of!(Entry, kind), offset_of!(Entry, name));
        assert_eq!(places, if MAC { (20, 21) } else { (18, 19) });
        assert_eq!((ENOTDIR, DT_UNKNOWN, DT_DIR), (20, 0, 4));
    }
}
