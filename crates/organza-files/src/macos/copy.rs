//! `copyfile`: the system copies a file with all that belongs to it, and shares
//! its blocks where the disk can. `std` leaves out the dates and the attributes.
//!
//! The system would copy whole folders too, but stops at one that may not be
//! written to. So the walk is here.

use std::ffi::{CStr, CString, OsStr, c_char, c_int, c_void};
use std::fs::{self, File, Metadata, Permissions};
use std::io::{self, ErrorKind};
use std::os::darwin::fs::MetadataExt;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::sys::*;

/// A copy that runs.
struct Job<'a> {
    told: &'a mut dyn FnMut(u64) -> bool,
    /// The bytes that are there, without those of the file that is on its way.
    done: u64,
    stopped: bool,
    /// Why the attributes of the file at hand could not be written.
    failed: Option<io::Error>,
    /// Whether the disk that is read keeps attributes in files of their own.
    notes: bool,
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
    let notes = !keeps_attributes(from);
    walk(from, to, &mut Job { told, done: 0, stopped: false, failed: None, notes })
}

fn walk(from: &Path, to: &Path, job: &mut Job) -> io::Result<()> {
    let named = |error: io::Error| {
        let name = from.file_name().unwrap_or_default().display();
        match error.kind() {
            // Such as "a" and "A". It is not the name of the whole copy that is taken.
            ErrorKind::AlreadyExists => io::Error::other(format!("{name}: the disk has another file by that name")),
            kind => io::Error::new(kind, format!("{name}: {error}")),
        }
    };
    let facts = fs::symlink_metadata(from).map_err(named)?;
    if facts.is_dir() {
        let files = fs::read_dir(from).map_err(named)?;
        fs::create_dir(to).map_err(named)?;
        for file in files {
            let name = file.map_err(named)?.file_name();
            let (from, to) = (from.join(&name), to.join(&name));
            // Attributes come with their file. Where the other disk has none, the system has just written this one.
            if beside(&from).is_some() && (job.notes || fs::symlink_metadata(&to).is_ok()) {
                continue;
            }
            walk(&from, &to, job)?;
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
        job.failed.take().map_or(copied, Err)
    }
}

/// Gives the folder `to` the dates, the permissions, the flags and the attributes of `from`.
fn copy_facts(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (File::open(from)?, File::open(to)?);
    for facts in [COPYFILE_XATTR, COPYFILE_STAT] {
        // SAFETY: both files are open, and no state is needed.
        let copied = done(unsafe { fcopyfile(from.as_raw_fd(), to.as_raw_fd(), std::ptr::null_mut(), facts) });
        // A disk that cannot hold them still holds the folder.
        let holds = if facts == COPYFILE_STAT { is_unsupported } else { is_not_for_here };
        if copied.as_ref().is_err_and(|error| !holds(error)) {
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
    from: *const c_char,
    to: *const c_char,
    job: *mut c_void,
) -> c_int {
    // What is called below may change it.
    let error = io::Error::last_os_error();
    let fail = |error| {
        // SAFETY: the job outlives the call that copies, which uses it only in this function.
        unsafe { (*job.cast::<Job>()).failed = Some(error) };
        COPYFILE_QUIT
    };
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
        (COPYFILE_COPY_XATTR, COPYFILE_ERR) if !is_not_for_here(&error) => fail(error),
        // Some disks take a part of it and say nothing.
        // SAFETY: the system gives the state of the file and its two paths.
        (COPYFILE_COPY_XATTR, COPYFILE_FINISH) if unsafe { is_cut(state, from, to) } => {
            fail(io::Error::from_raw_os_error(ENOSPC))
        }
        _ => COPYFILE_CONTINUE,
    }
}

/// Whether the attribute that was just copied is the large one and shorter than it was.
///
/// # Safety
///
/// `state` is that of a copy that runs, and the paths are texts with a 0 at their end.
unsafe fn is_cut(state: *mut c_void, from: *const c_char, to: *const c_char) -> bool {
    let mut name: *const c_char = std::ptr::null();
    // SAFETY: this fact of a state is a text that lives as long as the attribute is copied.
    unsafe {
        copyfile_state_get(state, COPYFILE_STATE_XATTRNAME, (&raw mut name).cast());
        if name.is_null() || CStr::from_ptr(name) != RESOURCE_FORK {
            return false;
        }
    }
    // SAFETY: with no place to write to, it answers only the size.
    let size = |path| unsafe { getxattr(path, RESOURCE_FORK.as_ptr(), std::ptr::null_mut(), 0, 0, XATTR_NOFOLLOW) };
    size(to) < size(from)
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

/// Whether an attribute could not be written since the disk or the system does
/// not take it. The file is whole without it, which it is not on a full disk.
fn is_not_for_here(error: &io::Error) -> bool {
    is_unsupported(error) || matches!(error.raw_os_error(), Some(EPERM | EACCES | E2BIG | ENAMETOOLONG | ENOATTR))
}

/// Whether the disk of `path` keeps the attributes of a file with the file. If
/// not the system writes those of `name` into a file `._name`.
pub(crate) fn keeps_attributes(path: &Path) -> bool {
    /// How long the answer is, what the disk can do, and which of these bits mean something.
    #[repr(C)]
    #[derive(Default)]
    struct Answer(u32, [u32; 4], [u32; 4]);
    let Ok(path) = c_path(path) else {
        return true;
    };
    let mut wanted = attrlist {
        bitmapcount: ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: 0,
        volattr: ATTR_VOL_CAPABILITIES,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    let mut answer = Answer::default();
    let size = size_of::<Answer>();
    // SAFETY: the path is a text with a 0 at its end, and the answer has room for `size` bytes.
    let asked = done(unsafe { getattrlist(path.as_ptr(), &mut wanted, (&raw mut answer).cast(), size, 0) });
    let has = |bits: [u32; 4]| bits[VOL_CAPABILITIES_INTERFACES] & VOL_CAP_INT_EXTENDED_ATTR != 0;
    asked.is_err() || !has(answer.2) || has(answer.1)
}

/// The file beside `path` whose attributes it may hold: that of `._name` is `name`.
pub(crate) fn beside(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.as_bytes().strip_prefix(b"._").filter(|name| !name.is_empty())?;
    let file = path.with_file_name(OsStr::from_bytes(name));
    fs::symlink_metadata(&file).is_ok().then_some(file)
}

/// Whether files may be put into the folder and taken out of it.
pub(crate) fn may_change(folder: &Path) -> io::Result<()> {
    let folder = c_path(folder)?;
    // SAFETY: the path is a text with a 0 at its end.
    done(unsafe { access(folder.as_ptr(), W_OK | X_OK) })
}

/// Waits until all that was written to the disk of `path` is on it, also if the
/// disk is then pulled out.
pub(crate) fn settle(path: &Path) -> io::Result<()> {
    let path = c_path(path)?;
    // SAFETY: the path is a text with a 0 at its end.
    match done(unsafe { sync_volume_np(path.as_ptr(), SYNC_VOLUME_FULLSYNC | SYNC_VOLUME_WAIT) }) {
        // Not every disk on the network can.
        Err(error) if !is_unsupported(&error) => Err(error),
        _ => Ok(()),
    }
}

/// Whether nothing about the file itself keeps it in its place.
pub(crate) fn may_go(_path: &Path, facts: &Metadata) -> io::Result<()> {
    if facts.st_flags() & KEPT != 0 { Err(io::Error::other("it is locked")) } else { Ok(()) }
}

/// Gives a copy of ours its name, unless something has it.
pub(crate) fn name_copy(part: &Path, to: &Path) -> io::Result<()> {
    // A locked file cannot get another name.
    let flags = fs::symlink_metadata(part)?.st_flags();
    set_flags(part, flags & !LOCKED)?;
    crate::rename(part, to)?;
    if flags & LOCKED != 0 { set_flags(to, flags) } else { Ok(()) }
}

/// Lets a copy of ours be removed, also one that is locked or may not be written to.
pub(crate) fn open_up(path: &Path, facts: &Metadata) -> io::Result<()> {
    set_flags(path, 0)?;
    if facts.is_dir() { fs::set_permissions(path, Permissions::from_mode(0o700)) } else { Ok(()) }
}

/// Sets the flags of a file, such as that it is locked. Those of a link are its own.
pub(crate) fn set_flags(path: &Path, flags: u32) -> io::Result<()> {
    if fs::symlink_metadata(path)?.st_flags() == flags {
        return Ok(());
    }
    // SAFETY: the path is a text with a 0 at its end.
    done(unsafe { lchflags(c_path(path)?.as_ptr(), flags) })
}
