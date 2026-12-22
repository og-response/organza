//! Reading a folder.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Entry, Listing, ListingBuilder};

/// Reads the folder at `path` and puts the entries that `keep` wants in the
/// order of their names. It waits for the disk, so call it on a thread of its own.
///
/// What is dropped by `keep` costs no memory: `|file| !file.hidden` leaves out
/// what the system hides, and `|_| true` keeps all. An entry that goes away
/// while the folder is read is left out. One that the system names and says
/// nothing else of, as in a folder that may be read and not entered, has the
/// size and the time 0.
pub fn list(path: &Path, mut keep: impl FnMut(&Entry) -> bool) -> io::Result<Listing> {
    let mut found = ListingBuilder::default();
    let mut push = |entry: Entry| {
        if keep(&entry) {
            found.push(entry);
        }
    };
    #[cfg(target_os = "macos")]
    if crate::macos::read(path, &mut push)? {
        return Ok(found.build());
    }
    read(path, &mut push)?;
    Ok(found.build())
}

/// Reads a folder with `std`, which asks the system for each entry on its own.
fn read(path: &Path, push: &mut dyn FnMut(Entry)) -> io::Result<()> {
    for file in fs::read_dir(path)? {
        let file = file?;
        let facts = match file.metadata() {
            Ok(facts) => Some(facts),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => None,
        };
        let kind = facts.as_ref().map(fs::Metadata::file_type).or_else(|| file.file_type().ok());
        let link = kind.is_some_and(|kind| kind.is_symlink());
        let bytes = file.file_name();
        let name = bytes.to_string_lossy();
        push(Entry {
            name: &name,
            folder: kind.is_some_and(|kind| kind.is_dir()) || link && leads_to_folder(path, &bytes),
            link,
            hidden: name.starts_with('.') || facts.as_ref().is_some_and(has_hidden_flag),
            size: facts.as_ref().map_or(0, fs::Metadata::len),
            modified: facts.and_then(|facts| facts.modified().ok()).map_or(0, seconds),
        });
    }
    Ok(())
}

/// The seconds from 1970 to `at`, down to the second before, as the systems count.
pub(crate) fn seconds(at: SystemTime) -> i64 {
    match at.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64) - i64::from(before.duration().subsec_nanos() > 0),
    }
}

/// Whether the link `name` in the folder `parent` leads to a folder. The name is the one on the disk, not the one shown.
pub(crate) fn leads_to_folder(parent: &Path, name: &OsStr) -> bool {
    fs::metadata(parent.join(name)).is_ok_and(|facts| facts.is_dir())
}

#[cfg(target_os = "macos")]
fn has_hidden_flag(facts: &fs::Metadata) -> bool {
    std::os::macos::fs::MetadataExt::st_flags(facts) & crate::macos::UF_HIDDEN != 0
}

#[cfg(windows)]
fn has_hidden_flag(facts: &fs::Metadata) -> bool {
    const HIDDEN: u32 = 2;
    std::os::windows::fs::MetadataExt::file_attributes(facts) & HIDDEN != 0
}

#[cfg(not(any(target_os = "macos", windows)))]
fn has_hidden_flag(_: &fs::Metadata) -> bool {
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use super::*;

    /// A folder of its own for a test. It goes when the test ends.
    pub(crate) struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new() -> Scratch {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let count = COUNT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("organza-files-{}-{count}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Scratch(path)
        }

        pub fn write(&self, name: &str, text: &str) {
            fs::write(self.0.join(name), text).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_folder_is_read_with_the_facts_of_its_files() {
        let dir = Scratch::new();
        dir.write("ten.txt", "0123456789");
        dir.write(".secret", "");
        dir.write("Ёлка", "ель");
        fs::create_dir(dir.0.join("sub")).unwrap();
        let ten = fs::File::options().write(true).open(dir.0.join("ten.txt")).unwrap();
        ten.set_modified(UNIX_EPOCH + Duration::from_millis(1_234_567_999)).unwrap();

        let all = list(&dir.0, |_| true).unwrap();
        assert_eq!(all.iter().map(|e| e.name).collect::<Vec<_>>(), ["sub", ".secret", "ten.txt", "Ёлка"]);
        let ten = Entry { name: "ten.txt", size: 10, modified: 1_234_567, ..Entry::default() };
        assert_eq!(all.get(2), ten);
        assert_eq!((all.get(3).size, all.get(0).folder, all.get(0).size), (6, true, 0));
        assert_eq!(all.iter().filter(|e| e.hidden).count(), 1);
        assert_eq!(list(&dir.0, |e| !e.hidden).unwrap().len(), 3);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_is_a_folder_and_a_broken_one_is_not() {
        let dir = Scratch::new();
        fs::create_dir(dir.0.join("sub")).unwrap();
        for (to, name) in [("sub", "good"), ("gone", "broken")] {
            std::os::unix::fs::symlink(to, dir.0.join(name)).unwrap();
        }
        let l = list(&dir.0, |e| e.link).unwrap();
        assert_eq!(l.iter().map(|e| (e.name, e.folder)).collect::<Vec<_>>(), [("good", true), ("broken", false)]);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_may_be_read_and_not_entered_shows_its_names() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Scratch::new();
        dir.write("file", "12345");
        fs::create_dir(dir.0.join("sub")).unwrap();
        let allow = |mode| fs::set_permissions(&dir.0, fs::Permissions::from_mode(mode)).unwrap();
        allow(0o444);
        let l = list(&dir.0, |_| true);
        allow(0o755);
        assert_eq!(l.unwrap().iter().map(|e| (e.name, e.folder)).collect::<Vec<_>>(), [("sub", true), ("file", false)]);
    }

    #[test]
    fn a_folder_that_cannot_be_read_says_why() {
        let dir = Scratch::new();
        dir.write("file", "");
        assert_eq!(list(&dir.0.join("gone"), |_| true).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(list(&dir.0.join("file"), |_| true).unwrap_err().kind(), io::ErrorKind::NotADirectory);
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_that_nobody_writes_to_is_no_folder() {
        let dir = Scratch::new();
        let pipe = dir.0.join("pipe");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || tell.send(list(&pipe, |_| true).unwrap_err().kind()));
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(io::ErrorKind::NotADirectory));
    }

    /// What the fast way of a system finds is what `std` finds.
    #[cfg(target_os = "macos")]
    #[test]
    fn both_ways_of_reading_find_the_same() {
        let dir = Scratch::new();
        for i in 0..3000 {
            dir.write(&format!("a rather long name, so that they do not fit into one answer {i}"), &"x".repeat(i % 7));
        }
        for folder in [&dir.0, Path::new("/"), Path::new("/usr/lib"), Path::new("/dev")] {
            let (mut fast, mut plain) = (ListingBuilder::default(), ListingBuilder::default());
            assert!(crate::macos::read(folder, &mut |e| fast.push(e)).unwrap());
            read(folder, &mut |e| plain.push(e)).unwrap();
            let (fast, plain) = (fast.build(), plain.build());
            // Terminals come and go between the two, and the clocks in /dev run on.
            let time = |e: &Entry| if folder == Path::new("/dev") { 0 } else { e.modified };
            let shown = |l: &Listing| {
                let entries = l.iter().filter(|e| !e.name.starts_with("ttys"));
                entries.map(|e| (e.name.to_string(), e.folder, e.link, e.hidden, time(&e))).collect::<Vec<_>>()
            };
            assert_eq!(shown(&fast), shown(&plain), "{}", folder.display());
            if folder == dir.0 {
                assert_eq!((fast.len(), &fast), (3000, &plain));
            }
        }
    }
}
