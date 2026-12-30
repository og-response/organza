//! What macOS and Linux tell of a file in the same way.

mod sys;
mod within;

use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

#[cfg(target_os = "macos")]
pub(crate) use sys::O_DIRECTORY;
pub(crate) use within::Held;

/// The disk and the number of a file: two paths with the same ones lead to one file. That of a link is its own, unless
/// it is followed.
pub(crate) fn id(path: &Path, follow: bool) -> io::Result<(u64, u64)> {
    let facts = if follow { fs::metadata(path)? } else { fs::symlink_metadata(path)? };
    Ok((facts.dev(), facts.ino()))
}

/// The number of the disk that a file is on.
pub(crate) fn disk(facts: &Metadata) -> u64 {
    facts.dev()
}

/// The times that change with a file.
pub(crate) fn times(_path: &Path, facts: &Metadata) -> [i64; 4] {
    [facts.mtime(), facts.mtime_nsec(), facts.ctime(), facts.ctime_nsec()]
}

/// Removes a file, a link or an empty folder.
pub(crate) fn remove(path: &Path, facts: &Metadata) -> io::Result<()> {
    if facts.is_dir() { fs::remove_dir(path) } else { fs::remove_file(path) }
}
