//! The walk of a copy on the systems whose own copies are of one file.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::system;

/// A copy that runs.
pub(crate) struct Job<'a> {
    told: &'a mut dyn FnMut(u64) -> bool,
    /// The bytes that are there, without those of the file that is on its way.
    done: u64,
    /// The bytes of the file that is on its way. All that belongs to it may be more.
    size: u64,
    stopped: bool,
}

impl Job<'_> {
    /// Says that `file` more bytes are there, and answers whether to go on.
    pub fn goes_on(&mut self, file: u64) -> bool {
        self.stopped = self.stopped || !(self.told)(self.done + file.min(self.size));
        !self.stopped
    }
}

/// Copies the tree at `from` to `to`, where nothing is.
pub(crate) fn copy(from: &Path, to: &Path, told: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    walk(from, to, &mut Job { told, done: 0, size: 0, stopped: false })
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
        system::make_folder(from, to).map_err(named)?;
        for file in files {
            let name = file.map_err(named)?.file_name();
            walk(&from.join(&name), &to.join(&name), job)?;
        }
        // Last, since what is put into a folder changes its time, and it may be one that takes nothing in.
        system::copy_facts(from, to, &facts).map_err(named)?;
    } else if facts.is_symlink() {
        system::copy_link(from, to, &facts).map_err(named)?;
    } else if facts.is_file() {
        job.size = facts.len();
        let copied = system::copy_file(from, to, &facts, job);
        if !job.stopped {
            copied.map_err(named)?;
            job.done += facts.len();
        }
    } else {
        return Err(named(io::Error::other("a pipe, a socket or a device cannot be copied")));
    }
    if job.goes_on(0) { Ok(()) } else { Err(ErrorKind::Interrupted.into()) }
}

/// The system writes no files for itself among those of the user.
pub(crate) const LOOK: &str = "";

/// Every disk keeps the attributes of a file with the file, or has none.
pub(crate) fn keeps_attributes(_path: &Path) -> bool {
    true
}

/// So no file holds those of another one.
pub(crate) fn beside(_path: &Path) -> Option<PathBuf> {
    None
}
