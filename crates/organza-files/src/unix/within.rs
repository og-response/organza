//! What is done in a folder that is held open. A name in it is looked up in that very folder, whatever has the path of
//! the folder by now, and a link is never followed.
#![allow(unsafe_code)]

use std::ffi::{CStr, CString, OsStr, OsString, c_void};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::ptr::NonNull;

use super::sys::*;

/// A folder that is open.
pub(crate) struct Held(File);

impl Held {
    /// Opens the folder at `path`, also through a link.
    pub fn at(path: &Path) -> io::Result<Held> {
        File::options().read(true).custom_flags(O_SEARCH).open(path).map(Held)
    }

    /// Opens a folder in this one to read it. `None` when the name is that of a file or of a link.
    pub fn open(&self, name: &OsStr) -> io::Result<Option<Held>> {
        let name = CString::new(name.as_bytes())?;
        let how = O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC;
        // SAFETY: the folder is open, and the name ends with a zero.
        match done(|| unsafe { openat(self.0.as_raw_fd(), name.as_ptr(), how) }) {
            // SAFETY: the number is that of the folder that was just opened, and nothing else has it.
            Ok(folder) => Ok(Some(Held(unsafe { File::from_raw_fd(folder) }))),
            Err(error) if matches!(error.raw_os_error(), Some(ENOTDIR | ELOOP)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The disk that the folder is on.
    pub fn disk(&self) -> io::Result<u64> {
        Ok(self.0.metadata()?.dev())
    }

    /// The names in the folder, each with whether it may be that of a folder.
    pub fn names(&self) -> io::Result<Vec<(OsString, bool)>> {
        let files = Files::of(self.0.try_clone()?.into())?;
        let mut names = Vec::new();
        loop {
            // SAFETY: the place is that of this thread's error. The call leaves it when there is no more to read.
            unsafe { errno().write(0) };
            // SAFETY: the folder is open for reading, and nothing else reads this stream.
            let entry = unsafe { readdir(files.0.as_ptr()) };
            if entry.is_null() {
                // SAFETY: as above.
                let error = unsafe { errno().read() };
                return if error == 0 { Ok(names) } else { Err(io::Error::from_raw_os_error(error)) };
            }
            // SAFETY: the entry is whole until the next call, and its name ends with a zero. The name is longer than
            // the struct says, so it is reached from the entry and not through a reference to the field.
            let (name, kind) = unsafe { (CStr::from_ptr((&raw const (*entry).name).cast()), (*entry).kind) };
            if !matches!(name.to_bytes(), b"." | b"..") {
                names.push((OsString::from_vec(name.to_bytes().to_vec()), matches!(kind, DT_DIR | DT_UNKNOWN)));
            }
        }
    }

    /// Removes the empty folder of that name, or else the file or the link.
    pub fn remove(&self, name: &OsStr, folder: bool) -> io::Result<()> {
        let name = CString::new(name.as_bytes())?;
        let how = if folder { AT_REMOVEDIR } else { 0 };
        // SAFETY: the folder is open, and the name ends with a zero.
        done(|| unsafe { unlinkat(self.0.as_raw_fd(), name.as_ptr(), how) }).map(drop)
    }
}

/// The stream that the C library reads a folder with.
struct Files(NonNull<c_void>);

impl Files {
    fn of(folder: OwnedFd) -> io::Result<Files> {
        // SAFETY: the folder is open.
        let files = unsafe { fdopendir(folder.as_raw_fd()) };
        let files = NonNull::new(files).ok_or_else(io::Error::last_os_error)?;
        // It is the stream that closes the folder now.
        let _ = folder.into_raw_fd();
        Ok(Files(files))
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        // SAFETY: the stream is open, and nothing uses it after this.
        unsafe { closedir(self.0.as_ptr()) };
    }
}
