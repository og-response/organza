//! Copies of one file, a link or the facts of a folder, and names that are only given when they are free.

use std::ffi::{CStr, c_long};
use std::fs::{self, DirBuilder, File, FileTimes, Metadata, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::Path;
use std::ptr::null_mut;

use super::sys::*;
use crate::walk::Job;

/// How much is copied between two looks at whether to go on.
const PART: usize = 1 << 20;

/// Copies a file. On a disk that can do so (Btrfs, XFS) it shares the blocks of the original.
pub(crate) fn copy_file(from: &Path, to: &Path, facts: &Metadata, job: &mut Job) -> io::Result<()> {
    let source = File::open(from)?;
    let target = File::options().write(true).create_new(true).mode(0o600).open(to)?;
    // SAFETY: both files are open, and this request takes the number of one.
    if done(unsafe { ioctl(target.as_raw_fd(), FICLONE, source.as_raw_fd()) }).is_err() {
        copy_bytes(&source, &target, job)?;
    }
    copy_facts_of(&source, &target, facts)
}

fn copy_bytes(mut source: &File, mut target: &File, job: &mut Job) -> io::Result<()> {
    let (mut copied, mut buffer) = (0, Vec::new());
    loop {
        let part = if buffer.is_empty() {
            let (from, to) = (source.as_raw_fd(), target.as_raw_fd());
            // SAFETY: both files are open, and each is read or written where it stands.
            let part = done(unsafe { copy_file_range(from, null_mut(), to, null_mut(), PART, 0) } as i64);
            match &part {
                // Some files of the system say that they are empty and are not.
                Ok(0) if copied == 0 => buffer = vec![0; 1 << 18],
                Err(error) if copied == 0 && cannot_copy(error) => buffer = vec![0; 1 << 18],
                _ => {}
            }
            if !buffer.is_empty() {
                continue;
            }
            part.map(|part| part as u64)
        } else {
            let part = source.read(&mut buffer);
            part.and_then(|part| target.write_all(&buffer[..part]).map(|()| part as u64))
        };
        match part {
            Ok(0) => return Ok(()),
            Ok(part) => copied += part,
            // A signal came. Nothing was copied, and nobody asked to stop.
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
        if !job.goes_on(copied) {
            return Err(ErrorKind::Interrupted.into());
        }
    }
}

/// Whether the system cannot copy between these two files by itself.
fn cannot_copy(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(EXDEV | EINVAL | ENOSYS | EOPNOTSUPP | EPERM | EBADF))
}

/// Makes the folder `to` for what is in `from`. Nobody else sees into it until it has the permissions of that one.
pub(crate) fn make_folder(_from: &Path, to: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(to)
}

/// Gives the folder `to` the attributes, the permissions and the dates of `from`.
pub(crate) fn copy_facts(from: &Path, to: &Path, facts: &Metadata) -> io::Result<()> {
    copy_facts_of(&File::open(from)?, &File::open(to)?, facts)
}

/// A disk that cannot hold some of it still holds the file.
fn copy_facts_of(from: &File, to: &File, facts: &Metadata) -> io::Result<()> {
    let for_here = |done: io::Result<()>| match done {
        Err(error) if is_unsupported(&error) || error.kind() == ErrorKind::PermissionDenied => Ok(()),
        done => done,
    };
    // First, since a file that may not be written to takes none.
    copy_attributes(from, to)?;
    // Whoever may run a file as its owner may not do so with that of somebody else.
    let own = to.metadata()?;
    let kept = if (own.uid(), own.gid()) == (facts.uid(), facts.gid()) { 0o7777 } else { 0o1777 };
    for_here(to.set_permissions(Permissions::from_mode(facts.mode() & kept)))?;
    for_here(to.set_times(FileTimes::new().set_accessed(facts.accessed()?).set_modified(facts.modified()?)))
}

/// Copies the notes of programs and the access lists. What else a file has belongs to the system.
fn copy_attributes(from: &File, to: &File) -> io::Result<()> {
    let from = from.as_raw_fd();
    // SAFETY: with no room the call answers the size, and with some it writes at most that.
    let names = read_all(|to, size| unsafe { flistxattr(from, to.cast(), size) });
    for name in names.unwrap_or_default().split_inclusive(|&byte| byte == 0) {
        let Ok(name) = CStr::from_bytes_with_nul(name) else { continue };
        if !(name.to_bytes().starts_with(b"user.") || name.to_bytes().starts_with(b"system.posix_acl_")) {
            continue;
        }
        // SAFETY: as above, and the name ends with a zero.
        let Ok(value) = read_all(|to, size| unsafe { fgetxattr(from, name.as_ptr(), to.cast(), size) }) else {
            continue;
        };
        // SAFETY: the value is as long as the call is told.
        let set = done(unsafe { fsetxattr(to.as_raw_fd(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0) });
        match set {
            Err(error) if matches!(error.raw_os_error(), Some(ENOSPC | EDQUOT)) => return Err(error),
            // The disk or the system does not take it, and the file is whole without it.
            _ => {}
        }
    }
    Ok(())
}

/// What a call writes that is first asked for the size of it.
fn read_all(call: impl Fn(*mut u8, usize) -> isize) -> io::Result<Vec<u8>> {
    let size = done(call(null_mut(), 0) as i64)?;
    let mut all = vec![0; size as usize];
    let size = done(call(all.as_mut_ptr(), all.len()) as i64)?;
    all.truncate(size as usize);
    Ok(all)
}

/// Copies a link, which leads to where it led before.
pub(crate) fn copy_link(from: &Path, to: &Path, facts: &Metadata) -> io::Result<()> {
    symlink(fs::read_link(from)?, to)?;
    let time = |seconds, nanoseconds| Timespec { seconds, nanoseconds: nanoseconds as c_long };
    let times = [time(facts.atime(), facts.atime_nsec()), time(facts.mtime(), facts.mtime_nsec())];
    let to = c_path(to)?;
    // SAFETY: the path ends with a zero, and there are two times. A disk that keeps no dates of links still has the link.
    unsafe { utimensat(AT_FDCWD, to.as_ptr(), times.as_ptr(), AT_SYMLINK_NOFOLLOW) };
    Ok(())
}

/// Gives `from` the name `to`, unless something has it.
pub(crate) fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (c_path(from)?, c_path(to)?);
    let number = RENAMEAT2.ok_or_else(|| io::Error::from_raw_os_error(ENOSYS))?;
    // SAFETY: both paths are texts with a 0 at their end, and the call takes these five.
    done(unsafe { syscall(number, AT_FDCWD, from.as_ptr(), AT_FDCWD, to.as_ptr(), RENAME_NOREPLACE) }).map(drop)
}

/// Whether the disk or the system cannot do what was asked of it.
pub(crate) fn is_unsupported(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(EINVAL | ENOSYS | EOPNOTSUPP))
}

/// Gives a copy of ours its name, unless something has it.
pub(crate) fn name_copy(part: &Path, to: &Path) -> io::Result<()> {
    crate::rename(part, to)
}

/// Whether files may be put into the folder and taken out of it.
pub(crate) fn may_change(folder: &Path) -> io::Result<()> {
    let folder = c_path(folder)?;
    // SAFETY: the path is a text with a 0 at its end.
    done(unsafe { access(folder.as_ptr(), W_OK | X_OK) }).map(drop)
}

/// Whether nothing about the file itself keeps it in its place. That is up to its folder.
pub(crate) fn may_go(_path: &Path, _facts: &Metadata) -> io::Result<()> {
    Ok(())
}

/// Lets a copy of ours be removed.
pub(crate) fn open_up(path: &Path, facts: &Metadata) -> io::Result<()> {
    if facts.is_dir() { fs::set_permissions(path, Permissions::from_mode(0o700)) } else { Ok(()) }
}

/// Waits until all that was written to the disk of `path` is on it.
pub(crate) fn settle(path: &Path) -> io::Result<()> {
    let folder = File::open(path.parent().unwrap_or(path))?;
    // SAFETY: the folder is open.
    done(unsafe { syncfs(folder.as_raw_fd()) }).map(drop)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::list::tests::Scratch;

    /// Writes an attribute, on a disk that takes it.
    pub fn set_note(path: &Path, text: &str) -> bool {
        let file = File::open(path).unwrap();
        // SAFETY: the name ends with a zero, and the value is as long as the call is told.
        done(unsafe { fsetxattr(file.as_raw_fd(), c"user.note".as_ptr(), text.as_ptr().cast(), text.len(), 0) }).is_ok()
    }

    pub fn note(path: &Path) -> Option<String> {
        let file = File::open(path).unwrap();
        // SAFETY: with no room the call answers the size, and with some it writes at most that.
        let read = |to: *mut u8, size| unsafe { fgetxattr(file.as_raw_fd(), c"user.note".as_ptr(), to.cast(), size) };
        read_all(read).ok().and_then(|note| String::from_utf8(note).ok())
    }

    #[test]
    fn a_file_that_says_it_is_empty_is_copied_whole() {
        let dir = Scratch::new();
        let to = dir.0.join("copy");
        let from = Path::new("/proc/self/limits");
        crate::copy(from, &to, &mut |_| true).unwrap();
        assert_eq!(fs::read(&to).unwrap(), fs::read(from).unwrap());
        assert!(fs::metadata(&to).unwrap().len() > 0);
    }

    #[test]
    fn what_is_no_file_is_not_waited_for() {
        let dir = Scratch::new();
        let pipe = dir.0.join("pipe");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let failed = crate::copy(&pipe, &dir.0.join("copy"), &mut |_| true).unwrap_err();
        assert_eq!(failed.to_string(), "pipe: a pipe, a socket or a device cannot be copied");
        assert!(!dir.0.join("copy").exists());
    }
}
