//! Copies of one file, a link or the facts of a folder, and names that are only given when they are free.

use std::ffi::c_void;
use std::fs::{self, File, FileTimes, Metadata};
use std::io::{self, ErrorKind};
use std::os::windows::fs::{FileTimesExt, FileTypeExt, MetadataExt, OpenOptionsExt, symlink_dir, symlink_file};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use super::sys::*;
use crate::walk::{AHEAD, Job, side_by_side};

/// Opens a file, a folder or, unless it is followed, a link for no more than `access`.
fn open_for(path: &Path, access: u32, follow: bool) -> io::Result<File> {
    let itself = if follow { 0 } else { FILE_FLAG_OPEN_REPARSE_POINT };
    let mut how = File::options();
    how.access_mode(access).share_mode(FILE_SHARE_ALL).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | itself);
    how.open(path)
}

/// The disk and the number of a file: two paths with the same ones lead to one file. That of a link is its own, unless
/// it is followed.
pub(crate) fn id(path: &Path, follow: bool) -> io::Result<(u64, u64)> {
    let file = open_for(path, FILE_READ_ATTRIBUTES, follow)?;
    let mut facts = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file is open, and there is room for the facts.
    done(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut facts) })?;
    let number = u64::from(facts.nFileIndexHigh) << 32 | u64::from(facts.nFileIndexLow);
    Ok((facts.dwVolumeSerialNumber.into(), number))
}

/// Another disk stands in a folder as a link, so what is no link is on the disk of its folder.
pub(crate) fn disk(_facts: &Metadata) -> u64 {
    0
}

/// The times that change with a file. The last one does so with every change and cannot be set back by a program.
pub(crate) fn times(path: &Path, facts: &Metadata) -> [i64; 4] {
    let mut basic = FILE_BASIC_INFO::default();
    let size = size_of::<FILE_BASIC_INFO>() as u32;
    if let Ok(file) = open_for(path, FILE_READ_ATTRIBUTES, false) {
        // SAFETY: the file is open, and there is room for as much as is said. When it fails the zeros stay.
        unsafe {
            GetFileInformationByHandleEx(file.as_raw_handle(), FILE_BASIC_INFO_CLASS, (&raw mut basic).cast(), size)
        };
    }
    [facts.last_write_time() as i64, facts.creation_time() as i64, basic.ChangeTime, 0]
}

/// Copies a file with its attributes and all its streams.
pub(crate) fn copy_file(from: &Path, to: &Path, facts: &Metadata, job: &mut Job) -> io::Result<()> {
    let (old, new) = (wide(from)?, wide(to)?);
    let job = (&raw mut *job).cast();
    // SAFETY: both paths end with a zero, and the job outlives the call, which uses it only in the function given.
    done(unsafe {
        CopyFileExW(old.as_ptr(), new.as_ptr(), Some(happened), job, null_mut(), COPY_FILE_FAIL_IF_EXISTS)
    })?;
    // The call has kept the time of the last change, which the folder of the file may tell wrong when it has two names.
    set_times(to, made(facts)?)
}

/// Whether the copy of a file goes on.
unsafe extern "system" fn happened(
    _: i64,
    copied: i64,
    _: i64,
    _: i64,
    _: u32,
    _: u32,
    _: Handle,
    _: Handle,
    job: *mut c_void,
) -> u32 {
    // SAFETY: the job outlives the call that copies, which uses it only here.
    let job = unsafe { &mut *job.cast::<Job>() };
    if job.goes_on(copied as u64) { PROGRESS_CONTINUE } else { PROGRESS_CANCEL }
}

/// Makes the folder `to` with the attributes and the streams of `from`.
pub(crate) fn make_folder(from: &Path, to: &Path) -> io::Result<()> {
    let (old, new) = (wide(from)?, wide(to)?);
    // SAFETY: both paths end with a zero, and the security is that of the folder above.
    match done(unsafe { CreateDirectoryExW(old.as_ptr(), new.as_ptr(), null()) }) {
        // A disk that cannot hold all of it still holds the folder.
        Err(error) if error.kind() != ErrorKind::AlreadyExists => fs::create_dir(to),
        made => made,
    }
}

/// Gives the folder `to` the dates of `from`. The rest came with it.
pub(crate) fn copy_facts(_from: &Path, to: &Path, facts: &Metadata) -> io::Result<()> {
    keep_times(to, facts)
}

fn keep_times(to: &Path, facts: &Metadata) -> io::Result<()> {
    let times = made(facts)?;
    // A disk that does not know one says 0.
    let changed = facts.last_write_time() != 0;
    set_times(to, if changed { times.set_modified(facts.modified()?) } else { times })
}

/// The time when the file was made.
fn made(facts: &Metadata) -> io::Result<FileTimes> {
    let known = facts.creation_time() != 0;
    Ok(if known { FileTimes::new().set_created(facts.created()?) } else { FileTimes::new() })
}

fn set_times(to: &Path, times: FileTimes) -> io::Result<()> {
    match open_for(to, FILE_WRITE_ATTRIBUTES, false)?.set_times(times) {
        // A disk that cannot hold them still holds the file.
        Err(error) if matches!(error.kind(), ErrorKind::InvalidInput | ErrorKind::Unsupported) => Ok(()),
        set => set,
    }
}

/// Copies a link, which leads to where it led before. Not every user may make one.
pub(crate) fn copy_link(from: &Path, to: &Path, facts: &Metadata) -> io::Result<()> {
    let there = fs::read_link(from)?;
    if facts.file_type().is_symlink_dir() { symlink_dir(there, to) } else { symlink_file(there, to) }
}

/// Gives `from` the name `to`, unless something has it.
pub(crate) fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    // The system takes a second name of the same file for a free one, and then the file has one name less.
    let is_same = id(to, false).is_ok_and(|there| id(from, false).is_ok_and(|here| here == there));
    if is_same && !crate::change::is_same_name(from, to)? {
        return Err(ErrorKind::AlreadyExists.into());
    }
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both paths end with a zero. Without a flag nothing is written over, and nothing goes to another disk.
    done(unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) })
}

/// Every disk can do what `rename_to_free` asks.
pub(crate) fn is_unsupported(_error: &io::Error) -> bool {
    false
}

/// Gives a copy of ours its name, unless something has it.
pub(crate) fn name_copy(part: &Path, to: &Path) -> io::Result<()> {
    crate::rename(part, to)
}

/// The folder does not decide it alone: see `may_go`.
pub(crate) fn may_change(_folder: &Path) -> io::Result<()> {
    Ok(())
}

/// Whether the file may be removed. It may not when another program has it open and does not share it.
pub(crate) fn may_go(path: &Path, facts: &Metadata) -> io::Result<()> {
    if facts.file_type().is_symlink_dir()
        && fs::read_link(path).is_ok_and(|there| there.to_string_lossy().contains(r"?\Volume{"))
    {
        return Err(io::Error::other("it is another disk"));
    }
    open_for(path, DELETE, false).map(drop)
}

/// Lets a file be removed that is marked as not to be written to.
#[allow(clippy::permissions_set_readonly_false)]
pub(crate) fn open_up(path: &Path, facts: &Metadata) -> io::Result<()> {
    let mut allowed = facts.permissions();
    // The mark of a link would be set on what it leads to.
    if !allowed.readonly() || facts.is_symlink() {
        return Ok(());
    }
    allowed.set_readonly(false);
    fs::set_permissions(path, allowed)
}

/// Removes a file, a link or an empty folder.
pub(crate) fn remove(path: &Path, facts: &Metadata) -> io::Result<()> {
    open_up(path, facts)?;
    let is_folder = facts.is_dir() || facts.file_type().is_symlink_dir();
    let removed = if is_folder { fs::remove_dir(path) } else { fs::remove_file(path) };
    if removed.is_err() && facts.permissions().readonly() && !facts.is_symlink() {
        let _ = fs::set_permissions(path, facts.permissions());
    }
    removed
}

/// Waits until the copy at `path` is on its disk. Only an administrator may ask that of the whole disk at once.
pub(crate) fn settle(path: &Path) -> io::Result<()> {
    let (lanes, mut files) = (super::lanes(path, path), Vec::new());
    settle_all(lanes, path, &mut files)?;
    settle_files(lanes, &mut files)
}

/// Waits for the files in `path`, but may leave some in `files`. It takes no more than so many together, to hold a tree of
/// any size.
fn settle_all(lanes: usize, path: &Path, files: &mut Vec<(PathBuf, Metadata)>) -> io::Result<()> {
    let facts = fs::symlink_metadata(path)?;
    if facts.is_dir() {
        for file in fs::read_dir(path)? {
            settle_all(lanes, &file?.path(), files)?;
        }
    } else if facts.is_file() {
        files.push((path.into(), facts));
        if files.len() == AHEAD {
            settle_files(lanes, files)?;
        }
    }
    Ok(())
}

fn settle_files(lanes: usize, files: &mut Vec<(PathBuf, Metadata)>) -> io::Result<()> {
    side_by_side(lanes, files, |(path, facts)| settle_file(path, facts))?;
    files.clear();
    Ok(())
}

fn settle_file(path: &Path, facts: &Metadata) -> io::Result<()> {
    open_up(path, facts)?;
    let settled = File::options().write(true).open(path).and_then(|file| file.sync_all());
    if facts.permissions().readonly() {
        fs::set_permissions(path, facts.permissions())?;
    }
    settled
}
