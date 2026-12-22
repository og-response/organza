//! What goes to another disk, as it was when the move began. Only what is still
//! the same when the copy is whole is removed.

use std::ffi::OsStr;
use std::fs::{self, FileType, Metadata};
use std::io::{self, ErrorKind};
use std::os::darwin::fs::MetadataExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use crate::macos;

/// The files of a tree, each folder before what is in it.
pub(crate) struct Original {
    root: PathBuf,
    files: Vec<File>,
    /// Whether the disk keeps the attributes of a file in another one, `._name`.
    notes: bool,
}

struct File {
    /// Where it is under the root. Empty for the root.
    path: PathBuf,
    /// None for what the system writes for itself, which comes and goes.
    stamp: Option<Stamp>,
}

#[derive(PartialEq)]
struct Stamp {
    kind: FileType,
    /// The size and the times. A folder has another time after each file that comes or goes: the list knows better.
    facts: Option<(u64, [i64; 4])>,
}

impl Stamp {
    fn of(facts: &Metadata) -> Stamp {
        let times = [facts.mtime(), facts.mtime_nsec(), facts.ctime(), facts.ctime_nsec()];
        Stamp { kind: facts.file_type(), facts: (!facts.is_dir()).then_some((facts.len(), times)) }
    }
}

impl Original {
    /// Notes what is at `root`. The error says what could not be removed later.
    pub fn look(root: &Path) -> io::Result<Original> {
        let facts = fs::symlink_metadata(root)?;
        let folder = root.parent().filter(|_| root.file_name().is_some());
        let folder = folder.ok_or(ErrorKind::InvalidInput)?.canonicalize()?;
        if facts.dev() != fs::metadata(&folder)?.dev() {
            return Err(refused(root, "a disk cannot be moved"));
        }
        macos::may_change(&folder).map_err(|error| named(&folder, &error))?;
        let mut original = Original { root: root.into(), files: Vec::new(), notes: !macos::keeps_attributes(root) };
        original.walk(PathBuf::new(), &facts, facts.dev())?;
        Ok(original)
    }

    fn walk(&mut self, path: PathBuf, facts: &Metadata, disk: u64) -> io::Result<()> {
        let whole = at(&self.root, &path);
        if facts.st_flags() & macos::KEPT != 0 {
            return Err(refused(&whole, "it is locked"));
        }
        if facts.dev() != disk {
            return Err(refused(&whole, "it is another disk"));
        }
        let own = path.file_name().is_some_and(|name| is_note(&whole, name, self.notes));
        self.files.push(File { path: path.clone(), stamp: (!own).then(|| Stamp::of(facts)) });
        if !facts.is_dir() {
            return Ok(());
        }
        let names: io::Result<Vec<_>> = fs::read_dir(&whole)?.map(|file| Ok(file?.file_name())).collect();
        let mut names = names.map_err(|error| named(&whole, &error))?;
        names.sort_unstable();
        if !names.is_empty() {
            macos::may_change(&whole).map_err(|error| named(&whole, &error))?;
        }
        for name in names {
            let path = path.join(name);
            match fs::symlink_metadata(at(&self.root, &path)) {
                Ok(facts) => self.walk(path, &facts, disk)?,
                // It went in the meantime.
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(named(&path, &error)),
            }
        }
        Ok(())
    }

    /// The files that count, without what the system writes for itself.
    fn stamps(&self) -> impl Iterator<Item = (&Path, &Stamp)> {
        self.files.iter().filter_map(|file| Some((file.path.as_path(), file.stamp.as_ref()?)))
    }

    /// Whether nothing came, went or changed.
    pub fn is_unchanged(&self) -> bool {
        Original::look(&self.root).is_ok_and(|now| now.stamps().eq(self.stamps()))
    }

    /// Whether all of it is in `copy` too, by the names, the kinds and the sizes.
    pub fn is_in(&self, copy: &Path) -> bool {
        self.stamps().all(|(path, stamp)| {
            let there = at(copy, path);
            fs::symlink_metadata(&there).is_ok_and(|facts| {
                facts.file_type() == stamp.kind
                    && (!facts.is_file() || stamp.facts.is_some_and(|(size, _)| size == facts.len()))
                    && (!facts.is_symlink() || fs::read_link(&there).ok() == fs::read_link(at(&self.root, path)).ok())
            })
        })
    }

    /// Removes what was noted. What came or changed since stays, with the
    /// folders that it is in, and the error is the first one of these.
    pub fn remove(self) -> io::Result<()> {
        let mut first = Ok(());
        for file in self.files.iter().rev() {
            let path = at(&self.root, &file.path);
            let removed = match &file.stamp {
                Some(stamp) if stamp.kind.is_dir() => remove_folder(&path),
                Some(stamp) => fs::symlink_metadata(&path).and_then(|facts| {
                    if Stamp::of(&facts) == *stamp { fs::remove_file(&path) } else { Err(changed()) }
                }),
                None => fs::remove_file(&path),
            };
            match removed {
                Err(error) if error.kind() != ErrorKind::NotFound && first.is_ok() => first = Err(named(&path, &error)),
                _ => {}
            }
        }
        first
    }
}

/// The error of a move whose original did not stay as it was.
pub(crate) fn changed() -> io::Error {
    io::Error::new(ErrorKind::ResourceBusy, "it changed while it was moved")
}

/// Removes a folder in which nothing is but its look, which the Finder may write at any time.
fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir(path) {
        Err(error) if error.kind() == ErrorKind::DirectoryNotEmpty => {
            // Its look alone does not keep a folder, but goes with nothing else than it.
            let mut files = fs::read_dir(path)?;
            if files.any(|file| file.map_or(true, |file| file.file_name() != LOOK)) {
                return Err(error);
            }
            fs::remove_file(path.join(LOOK))?;
            fs::remove_dir(path)
        }
        done => done,
    }
}

/// Where the Finder writes how a folder looks.
const LOOK: &str = ".DS_Store";

/// Whether the system wrote the file `path` for itself: the look of a folder or,
/// where the disk has `notes`, the attributes of the file that it stands beside.
fn is_note(path: &Path, name: &OsStr, notes: bool) -> bool {
    name == LOOK || (notes && macos::beside(path).is_some())
}

fn at(root: &Path, path: &Path) -> PathBuf {
    // An empty path would add a "/", which only a folder may have.
    if path.as_os_str().is_empty() { root.into() } else { root.join(path) }
}

fn refused(path: &Path, why: &str) -> io::Error {
    io::Error::other(format!("{}: {why}", path.file_name().unwrap_or(path.as_os_str()).display()))
}

fn named(path: &Path, error: &io::Error) -> io::Error {
    let name = path.file_name().unwrap_or(path.as_os_str());
    io::Error::new(error.kind(), format!("{}: {error}", name.display()))
}
