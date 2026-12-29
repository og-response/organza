//! Where the user keeps things, and opening them with the programs for them.

use std::io;
use std::path::{Component, Path, PathBuf, Prefix};

use crate::system;

/// A disk, a stick or a drive of the network, as the user sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Disk {
    /// What the system calls it, such as `Macintosh HD` or `Windows (C:)`.
    pub name: String,
    /// The folder that all of it is in.
    pub path: PathBuf,
}

/// A folder that every user has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum UserFolder {
    /// What lies on the desktop.
    Desktop,
    /// Their documents.
    Documents,
    /// What came from the network.
    Downloads,
    /// Their pictures.
    Pictures,
}

/// The disks that are there now, that of the system first where it has no
/// letter. A drive with nothing in it is left out.
///
/// It may wait for a disk to wake up, so call it on a thread of its own.
pub fn disks() -> Vec<Disk> {
    system::disks()
}

/// Where the user has the folder `which`, which they may have moved and which
/// has another name in some languages. `None` when they have none.
pub fn user_folder(which: UserFolder) -> Option<PathBuf> {
    system::user_folder(which)
}

/// The path of `path` without links, `.` and `..` in it, as people write it:
/// on Windows without `\\?\` in front, unless the path needs that.
pub fn real_path(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize().map(plain)
}

/// Opens files and folders with the programs that the user has chosen for them,
/// as a double click does. The error says why the system opened nothing.
///
/// It waits for the system, so call it on a thread of its own. On Windows the
/// system also shows its own window about what it cannot open.
pub fn open(files: &[PathBuf]) -> io::Result<()> {
    system::open(files)
}

/// The path without the `\\?\` that Windows puts in front of a real path, unless it is another one without it.
pub(crate) fn plain(path: PathBuf) -> PathBuf {
    let mut parts = path.components();
    let start = match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::VerbatimDisk(letter) => format!("{}:", char::from(letter)).into(),
            Prefix::VerbatimUNC(server, share) => {
                let mut start = std::ffi::OsString::from(r"\\");
                start.push(server);
                start.push(r"\");
                start.push(share);
                start
            }
            _ => return path,
        },
        _ => return path,
    };
    let names: PathBuf = parts.clone().filter(|part| matches!(part, Component::Normal(_))).collect();
    if names.iter().any(|name| name.to_str().is_none_or(is_changed)) {
        return path;
    }
    let mut plain = start;
    plain.push(r"\");
    plain.push(names);
    plain.into()
}

/// Whether Windows takes the name for another one: it leaves out dots and spaces at the end, and has devices.
fn is_changed(name: &str) -> bool {
    let stem = name.split(['.', ':']).next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let numbered = |device| stem.strip_prefix(device).is_some_and(|rest: &str| rest.chars().count() == 1);
    name.ends_with(['.', ' '])
        || name.contains('/')
        || matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || numbered("COM")
        || numbered("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_windows_changes_are_known() {
        for name in ["a.", "a ", "nul", "Con.txt", "com1", "LPT9.tar.gz", "aux .c"] {
            assert!(is_changed(name), "{name}");
        }
        for name in ["a", ".a", "a.txt", "console", "com", "com10", "nullable", "..a"] {
            assert!(!is_changed(name), "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_real_path_is_written_as_people_do() {
        for (path, right) in [
            (r"\\?\C:\Users\a b", r"C:\Users\a b"),
            (r"\\?\C:\", r"C:\"),
            (r"\\?\UNC\server\share\in it", r"\\server\share\in it"),
            (r"\\?\C:\a.\b", r"\\?\C:\a.\b"),
            (r"\\?\Volume{1}\a", r"\\?\Volume{1}\a"),
            (r"C:\a", r"C:\a"),
        ] {
            assert_eq!(plain(path.into()), Path::new(right));
        }
        let own = real_path(&std::env::temp_dir()).unwrap();
        assert!(!own.to_str().unwrap().starts_with(r"\\") && own.is_dir(), "{}", own.display());
    }

    #[test]
    fn the_disk_of_the_system_is_there() {
        let root = real_path(&std::env::temp_dir()).unwrap().ancestors().last().unwrap().to_path_buf();
        let disks = disks();
        assert!(disks.iter().any(|disk| disk.path == root && !disk.name.is_empty()), "{disks:?}");
        assert!(!disks.iter().any(|disk| disk.path == Path::new("/Volumes/Recovery")), "the Finder hides it");
    }

    #[test]
    fn what_is_not_there_is_not_opened() {
        if cfg!(target_os = "macos") {
            let gone = std::env::temp_dir().join("organza-files is not there");
            assert!(open(&[gone]).unwrap_err().to_string().contains("not"));
        }
        open(&[]).unwrap();
    }
}
