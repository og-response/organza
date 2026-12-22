//! `copyfile`: the system copies a file with all that belongs to it, and shares
//! its blocks where the disk can. `std` leaves out the dates and the attributes.
//!
//! The system would copy whole folders too, but stops at one that may not be
//! written to. So the walk is here.

use std::ffi::{CString, c_char, c_int, c_void};
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::os::darwin::fs::MetadataExt;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::sys::*;

/// A copy that runs.
struct Job<'a> {
    told: &'a mut dyn FnMut(u64) -> bool,
    /// The bytes that are there, without those of the file that is on its way.
    done: u64,
    stopped: bool,
}

impl Job<'_> {
    /// Says that `file` more bytes are there, and answers whether to go on.
    fn goes_on(&mut self, file: u64) -> bool {
        self.stopped = self.stopped || !(self.told)(self.done + file);
        !self.stopped
    }
}

pub(super) fn c_path(path: &Path) -> io::Result<CString> {
    Ok(CString::new(path.as_os_str().as_bytes())?)
}

fn done(code: c_int) -> io::Result<()> {
    if code == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Copies the tree at `from` to `to`, where nothing is.
pub(crate) fn copy(from: &Path, to: &Path, told: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    walk(from, to, &mut Job { told, done: 0, stopped: false })
}

fn walk(from: &Path, to: &Path, job: &mut Job) -> io::Result<()> {
    let named = |error: io::Error| {
        let name = from.file_name().unwrap_or_default();
        io::Error::new(error.kind(), format!("{}: {error}", name.display()))
    };
    let facts = fs::symlink_metadata(from).map_err(named)?;
    if facts.is_dir() {
        let files = fs::read_dir(from).map_err(named)?;
        fs::create_dir(to).map_err(named)?;
        for file in files {
            let name = file.map_err(named)?.file_name();
            walk(&from.join(&name), &to.join(&name), job)?;
        }
        // Last, since what is put into a folder changes its time, and it may be one that takes nothing in.
        copy_facts(from, to).map_err(named)?;
    } else {
        let copied = copy_file(from, to, job);
        if !job.stopped {
            copied.map_err(named)?;
            job.done += facts.len();
        }
    }
    if job.goes_on(0) { Ok(()) } else { Err(ErrorKind::Interrupted.into()) }
}

/// Copies a file or a link.
fn copy_file(from: &Path, to: &Path, job: &mut Job) -> io::Result<()> {
    let (from, to) = (c_path(from)?, c_path(to)?);
    let call: CopyCallback = happened;
    // SAFETY: the state lives until it is freed below, and the job longer. A callback is set by its own address and a
    // context as the pointer itself.
    unsafe {
        let state = copyfile_state_alloc();
        copyfile_state_set(state, COPYFILE_STATE_STATUS_CB, call as *const c_void);
        copyfile_state_set(state, COPYFILE_STATE_STATUS_CTX, (&raw mut *job).cast());
        let copied = done(copyfile(from.as_ptr(), to.as_ptr(), state, COPYFILE_CLONE));
        copyfile_state_free(state);
        copied
    }
}

/// Gives the folder `to` the dates, the permissions, the flags and the attributes of `from`.
fn copy_facts(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (File::open(from)?, File::open(to)?);
    for facts in [COPYFILE_XATTR, COPYFILE_STAT] {
        // SAFETY: both files are open, and no state is needed.
        let copied = done(unsafe { fcopyfile(from.as_raw_fd(), to.as_raw_fd(), std::ptr::null_mut(), facts) });
        // A disk that cannot hold them still holds the folder.
        if facts == COPYFILE_STAT && copied.as_ref().is_err_and(|error| !is_unsupported(error)) {
            return copied;
        }
    }
    Ok(())
}

/// Whether the copy of a file goes on after `stage` of `what`.
extern "C" fn happened(
    what: c_int,
    stage: c_int,
    state: *mut c_void,
    _from: *const c_char,
    _to: *const c_char,
    job: *mut c_void,
) -> c_int {
    match (what, stage) {
        (COPYFILE_COPY_DATA, COPYFILE_PROGRESS) => {
            let mut copied: i64 = 0;
            // SAFETY: the system gives the state of the file, and this fact of it is an `off_t`.
            unsafe { copyfile_state_get(state, COPYFILE_STATE_COPIED, (&raw mut copied).cast()) };
            // SAFETY: the job outlives the call that copies, which uses it only here.
            let job = unsafe { &mut *job.cast::<Job>() };
            if job.goes_on(copied as u64) { COPYFILE_CONTINUE } else { COPYFILE_QUIT }
        }
        (COPYFILE_COPY_DATA, COPYFILE_ERR) => COPYFILE_QUIT,
        // A disk that cannot hold an attribute still holds the file.
        _ => COPYFILE_CONTINUE,
    }
}

/// Gives `from` the name `to`, unless something has it.
pub(crate) fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (c_path(from)?, c_path(to)?);
    // SAFETY: both paths are texts with a 0 at their end.
    done(unsafe { renameatx_np(AT_FDCWD, from.as_ptr(), AT_FDCWD, to.as_ptr(), RENAME_EXCL) })
}

/// Whether the disk cannot do what was asked of it.
pub(crate) fn is_unsupported(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(ENOTSUP | EINVAL))
}

/// Sets the flags of a file, such as that it is locked. Those of a link are its own.
pub(crate) fn set_flags(path: &Path, flags: u32) -> io::Result<()> {
    if fs::symlink_metadata(path)?.st_flags() == flags {
        return Ok(());
    }
    // SAFETY: the path is a text with a 0 at its end.
    done(unsafe { lchflags(c_path(path)?.as_ptr(), flags) })
}
