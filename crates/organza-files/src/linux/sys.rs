//! The functions and the numbers of the C library and of the kernel that the crate uses.

use std::ffi::{CString, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub(super) const AT_FDCWD: c_int = -100;
pub(super) const AT_SYMLINK_NOFOLLOW: c_int = 0x100;
/// Fails where something has the new name.
pub(super) const RENAME_NOREPLACE: c_uint = 1;
/// The number of `renameat2`, which older C libraries have no function for. `None` for a processor that is not known.
pub(super) const RENAMEAT2: Option<c_long> = if cfg!(target_arch = "x86_64") {
    Some(316)
} else if cfg!(any(target_arch = "aarch64", target_arch = "riscv64")) {
    Some(276)
} else {
    None
};
/// Has a file share the blocks of another one until one of them changes.
pub(super) const FICLONE: c_ulong = 0x4004_9409;

pub(super) const W_OK: c_int = 2;
pub(super) const X_OK: c_int = 1;

pub(super) const EPERM: i32 = 1;
pub(super) const EBADF: i32 = 9;
pub(super) const EXDEV: i32 = 18;
pub(super) const EINVAL: i32 = 22;
pub(super) const ENOSPC: i32 = 28;
pub(super) const ENOSYS: i32 = 38;
pub(super) const EOPNOTSUPP: i32 = 95;
pub(super) const EDQUOT: i32 = 122;

pub(super) const IN_CLOEXEC: c_int = 0o2000000;
pub(super) const IN_NONBLOCK: c_int = 0o4000;
/// A file in the folder came, went, got another name, was written to, or got other permissions or dates.
pub(super) const IN_CHANGES: u32 = 0x2 | 0x4 | 0x8 | 0x40 | 0x80 | 0x100 | 0x200;
/// The folder itself went or got another name.
pub(super) const IN_GONE: u32 = 0x400 | 0x800;
/// Only a folder, and no longer the files that went from it while they were open.
pub(super) const IN_FOLDER: u32 = 0x0100_0000 | 0x0400_0000;

pub(super) const POLLIN: i16 = 1;

#[repr(C)]
pub(super) struct Timespec {
    pub seconds: i64,
    pub nanoseconds: c_long,
}

/// `struct statfs`: the kind of a disk, and all else of it.
#[repr(C)]
#[derive(Default)]
pub(super) struct Disk {
    pub kind: c_long,
    rest: [u64; 24],
}

#[repr(C)]
pub(super) struct Poll {
    pub file: c_int,
    pub wanted: i16,
    pub came: i16,
}

unsafe extern "C" {
    pub(super) fn syscall(number: c_long, ...) -> c_long;
    pub(super) fn ioctl(file: c_int, request: c_ulong, ...) -> c_int;
    pub(super) fn copy_file_range(
        from: c_int,
        from_at: *mut i64,
        to: c_int,
        to_at: *mut i64,
        length: usize,
        flags: c_uint,
    ) -> isize;
    pub(super) fn syncfs(file: c_int) -> c_int;
    pub(super) fn access(path: *const c_char, mode: c_int) -> c_int;
    pub(super) fn utimensat(folder: c_int, path: *const c_char, times: *const Timespec, flags: c_int) -> c_int;
    pub(super) fn flistxattr(file: c_int, names: *mut c_char, size: usize) -> isize;
    pub(super) fn fgetxattr(file: c_int, name: *const c_char, value: *mut c_void, size: usize) -> isize;
    pub(super) fn fsetxattr(file: c_int, name: *const c_char, value: *const c_void, size: usize, flags: c_int)
    -> c_int;
    pub(super) fn statfs(path: *const c_char, facts: *mut Disk) -> c_int;
    pub(super) safe fn getuid() -> u32;
    pub(super) safe fn inotify_init1(flags: c_int) -> c_int;
    pub(super) fn inotify_add_watch(file: c_int, path: *const c_char, what: u32) -> c_int;
    pub(super) fn poll(files: *mut Poll, count: c_ulong, milliseconds: c_int) -> c_int;
}

pub(super) fn c_path(path: &Path) -> io::Result<CString> {
    Ok(CString::new(path.as_os_str().as_bytes())?)
}

/// The answer of a call that says -1 when it failed.
pub(super) fn done(answer: impl Into<i64>) -> io::Result<i64> {
    let answer = answer.into();
    if answer < 0 { Err(io::Error::last_os_error()) } else { Ok(answer) }
}
