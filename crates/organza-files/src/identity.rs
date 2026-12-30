//! Which file a path leads to.

use std::io;
use std::path::Path;

use crate::system;

/// A file as its disk knows it: by a number that it keeps under another name and
/// in another folder of the disk. Once it is removed another file may get that
/// number, so an app that keeps one looks at the size and the time as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId {
    disk: u64,
    number: u64,
}

impl FileId {
    /// That of the file or the folder at `path`. A link has its own.
    pub fn of(path: &Path) -> io::Result<FileId> {
        let (disk, number) = system::id(path, false)?;
        Ok(FileId { disk, number })
    }

    /// Whether both are on one disk, where [`rename`](crate::rename) moves a file.
    pub fn is_on_disk_of(self, other: FileId) -> bool {
        self.disk == other.disk
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::list::tests::Scratch;

    #[test]
    fn a_file_keeps_its_number_under_another_name() {
        let dir = Scratch::new();
        let (a, b) = (dir.0.join("a"), dir.0.join("b"));
        fs::write(&a, "1").unwrap();
        fs::write(&b, "1").unwrap();
        let (first, second) = (FileId::of(&a).unwrap(), FileId::of(&b).unwrap());
        assert!(first != second && first.is_on_disk_of(second));
        fs::rename(&a, dir.0.join("c")).unwrap();
        assert_eq!(FileId::of(&dir.0.join("c")).unwrap(), first);
        assert!(FileId::of(&a).is_err());
        assert_ne!(FileId::of(&dir.0).unwrap(), second, "a folder has one too");
    }
}
