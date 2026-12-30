//! Copying and moving files, and putting them in the Trash.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::original::{Original, changed};
use crate::system;

/// Copies the file or the folder `from`, with all that is in it, to `to`. It
/// waits for the disk, so call it on a thread of its own.
///
/// `to` is the new name and not the folder it goes into. Where something has
/// that name already nothing is changed and the error is `AlreadyExists`. The
/// copy has another, hidden name until it is whole. So nobody sees half of a
/// file, and a copy that fails or is stopped leaves nothing behind.
///
/// Dates, tags, permissions and other attributes come along, and a link stays a
/// link. On a disk that can do so (APFS, Btrfs, XFS) the copy shares its blocks
/// with the original until one of them changes, which takes no time and no room.
///
/// On Windows a file has the permissions of the folder that it is copied into, as
/// with the Explorer, only some users may make a link, and programs that show
/// hidden files show the copy before it is whole.
///
/// On Windows and Linux the small files of a folder go several at a time, unless
/// one of the disks has a head to move or does not say so. `told` is still only
/// called on the thread of the caller.
///
/// The system writes the copy to the disk when it suits it, as after a copy of a
/// file manager, so a power cut soon after may take a part of it. [`relocate`]
/// waits for the disk, since it removes the original.
///
/// `told` hears how many bytes are there so far, and answers whether to go on.
/// When it answers `false` the error is `Interrupted`.
pub fn copy(from: &Path, to: &Path, told: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    copy_aside(from, to, told)?.name(to)
}

/// Makes a copy that has a name of its own yet, in the folder of `to`.
fn copy_aside(from: &Path, to: &Path, told: &mut dyn FnMut(u64) -> bool) -> io::Result<Part> {
    let folder = folder_of(to)?;
    if fs::symlink_metadata(to).is_ok() {
        return Err(ErrorKind::AlreadyExists.into());
    }
    if holds(from, folder)? {
        return Err(into_itself());
    }
    let part = Part::new(folder);
    system::copy(from, &part.0, told)?;
    Ok(part)
}

fn into_itself() -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, "a folder cannot go into itself")
}

/// Gives the file or the folder `from` the name `to`, on the same disk. That
/// takes no time, whatever its size.
///
/// Where something has that name already nothing is changed and the error is
/// `AlreadyExists`. A name that differs only in its capital letters is a new
/// name. On another disk the error is `CrossesDevices`: see [`relocate`].
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let renamed = match system::rename_to_free(from, to) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists && is_same_name(from, to)? => fs::rename(from, to),
        // The disk cannot do both at once.
        Err(error) if system::is_unsupported(&error) => match fs::symlink_metadata(to) {
            Ok(_) if !is_same_name(from, to)? => Err(ErrorKind::AlreadyExists.into()),
            _ => fs::rename(from, to),
        },
        done => done,
    };
    match renamed {
        Ok(()) => system::forget(from),
        // Each system has other words for this.
        Err(_) if folder_of(to).and_then(|folder| holds(from, folder)).unwrap_or(false) => return Err(into_itself()),
        failed => return failed,
    }
    Ok(())
}

/// How a move ended.
#[derive(Debug)]
#[must_use]
pub enum Moved {
    /// The original is not in its old place any more.
    Whole,
    /// All of it is in the new place, but the original, or a part of it, could
    /// not be removed.
    Left(io::Error),
}

/// Moves the file or the folder `from` to `to`, to another disk too. There it is
/// a [`copy`], and the original is removed for good once the copy is on the disk.
///
/// Only what was copied is removed. If the original changes in the meantime the
/// copy goes, all of the original stays, and the error is `ResourceBusy`. An
/// original that cannot be removed, such as one with a locked file in it, is not
/// copied either.
pub fn relocate(from: &Path, to: &Path, told: &mut dyn FnMut(u64) -> bool) -> io::Result<Moved> {
    match rename(from, to) {
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
        done => return done.map(|()| Moved::Whole),
    }
    let original = Original::look(from)?;
    let part = copy_aside(from, to, told)?;
    if !original.is_unchanged() {
        return Err(changed());
    }
    if !original.is_in(&part.0) {
        return Err(io::Error::other("the disk did not take all of it"));
    }
    part.name(to)?;
    Ok(match system::settle(to).and_then(|()| original.remove()) {
        Ok(()) => {
            system::forget(from);
            Moved::Whole
        }
        Err(error) => Moved::Left(error),
    })
}

/// Removes the copies in `folder` that were not whole when the process with the
/// number `process` ended. Their names are hidden, so nobody else will.
pub fn clear_unfinished(folder: &Path, process: u32) -> io::Result<()> {
    for file in fs::read_dir(folder)? {
        let file = file?;
        let name = file.file_name();
        let number = name.to_str().and_then(|name| name.strip_prefix(&format!(".copy-{process}-")));
        let number = number.and_then(|rest| rest.strip_suffix(".part"));
        if number.is_some_and(|number| number.parse::<u32>().is_ok()) {
            clear(&file.path())?;
        }
    }
    Ok(())
}

/// Puts the file or the folder at `path` in the Trash of its disk, which Windows
/// calls the Recycle Bin, and gives the path it has there. [`rename`] takes it
/// back from that path. A disk without a Trash, such as one on the network, gives
/// an error, and the file stays.
pub fn trash(path: &Path) -> io::Result<PathBuf> {
    // The system follows no link here, but says nothing of a file that is not there.
    fs::symlink_metadata(path)?;
    system::trash(path)
}

pub(crate) fn folder_of(path: &Path) -> io::Result<&Path> {
    let folder = path.parent().filter(|_| path.file_name().is_some());
    folder.ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "the path has no name"))
}

/// Whether `folder` is `from` or somewhere in it.
fn holds(from: &Path, folder: &Path) -> io::Result<bool> {
    let is_folder = fs::symlink_metadata(from)?.is_dir();
    let folder = folder.canonicalize()?;
    let from = system::id(from, false)?;
    Ok(is_folder && folder.ancestors().any(|above| system::id(above, true).is_ok_and(|above| above == from)))
}

/// Whether `to` is only another way to write the name that `from` has, on a
/// disk that takes "a" and "A" for one name.
pub(crate) fn is_same_name(from: &Path, to: &Path) -> io::Result<bool> {
    if system::id(from, false)? != system::id(to, false)? {
        return Ok(false);
    }
    let (name, folder) = (to.file_name(), folder_of(to)?);
    if from.file_name() == name && system::id(folder_of(from)?, true)? == system::id(folder, true)? {
        return Ok(true);
    }
    // Another name of the same file stands in the folder as it is written.
    let taken = |file: io::Result<fs::DirEntry>| file.is_ok_and(|file| Some(file.file_name().as_os_str()) == name);
    Ok(!fs::read_dir(folder)?.any(taken))
}

/// Removes a copy of ours, also one that is locked or may not be written to.
fn clear(path: &Path) -> io::Result<()> {
    let facts = fs::symlink_metadata(path)?;
    system::open_up(path, &facts)?;
    let files = facts.is_dir().then(|| fs::read_dir(path)).transpose()?;
    for file in files.into_iter().flatten() {
        match clear(&file?.path()) {
            // A note of the system goes with the file that it stands beside.
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            done => done?,
        }
    }
    system::remove(path, &facts)
}

/// A name for a copy that is not whole. What still has it at the end is removed.
struct Part(PathBuf);

impl Part {
    fn new(folder: &Path) -> Part {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed);
        Part(folder.join(format!(".copy-{}-{number}.part", std::process::id())))
    }

    /// Gives the copy its name, unless something has it.
    fn name(&self, to: &Path) -> io::Result<()> {
        system::name_copy(&self.0, to)
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        // Nothing has the name once the copy is whole.
        let _ = clear(&self.0);
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    use std::{ffi::OsStr, os::darwin::fs::MetadataExt as _, process::Command};
    #[cfg(unix)]
    use std::{fs::Permissions, os::unix::fs::PermissionsExt};

    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::list::tests::Scratch;

    fn on(_: u64) -> bool {
        true
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> =
            fs::read_dir(folder).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// What is in a tree: each path under it, its size, and where it points to if it is a link.
    fn facts(tree: &Path) -> Vec<(PathBuf, Option<u64>, Option<PathBuf>)> {
        let (mut found, mut open) = (Vec::new(), vec![tree.to_path_buf()]);
        while let Some(path) = open.pop() {
            let facts = fs::symlink_metadata(&path).unwrap();
            if facts.is_dir() {
                open.extend(fs::read_dir(&path).unwrap().map(|file| file.unwrap().path()));
            }
            let under = path.strip_prefix(tree).unwrap().to_path_buf();
            found.push((under, (!facts.is_dir()).then_some(facts.len()), fs::read_link(&path).ok()));
        }
        found.sort();
        found
    }

    #[cfg(target_os = "macos")]
    fn run(program: &str, args: &[&OsStr]) -> String {
        let done = Command::new(program).args(args).output().unwrap();
        assert!(done.status.success(), "{program}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap()
    }

    #[cfg(unix)]
    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    }

    fn set_date(path: &Path, date: SystemTime) {
        fs::File::options().write(true).open(path).unwrap().set_modified(date).unwrap();
    }

    fn symlink(there: impl AsRef<Path>, at: PathBuf) -> io::Result<()> {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(there, at);
        #[cfg(windows)]
        return match at.with_file_name(there.as_ref()).is_dir() {
            true => std::os::windows::fs::symlink_dir(there, at),
            false => std::os::windows::fs::symlink_file(there, at),
        };
    }

    /// Has a file hold a text that is not in it. Returns whether the disk takes one.
    #[cfg(target_os = "macos")]
    fn set_note(path: &Path, text: &str) -> bool {
        run("xattr", &["-w".as_ref(), "a.note".as_ref(), text.as_ref(), path.as_ref()]);
        true
    }

    #[cfg(target_os = "macos")]
    fn note(path: &Path) -> Option<String> {
        Some(run("xattr", &["-p".as_ref(), "a.note".as_ref(), path.as_ref()]).trim_end().into())
    }

    #[cfg(target_os = "linux")]
    use crate::linux::{note, set_note};

    #[cfg(windows)]
    fn set_note(path: &Path, text: &str) -> bool {
        fs::write(format!("{}:note", path.display()), text).is_ok()
    }

    #[cfg(windows)]
    fn note(path: &Path) -> Option<String> {
        fs::read_to_string(format!("{}:note", path.display())).ok()
    }

    /// A folder with a file, a link, a file that may not be written to and an empty folder.
    fn tree(dir: &Scratch) -> PathBuf {
        let tree = dir.0.join("tree");
        fs::create_dir_all(tree.join("in/empty")).unwrap();
        dir.write("tree/a.txt", "one");
        dir.write("tree/in/b.txt", "three");
        let mut read_only = fs::metadata(tree.join("in/b.txt")).unwrap().permissions();
        read_only.set_readonly(true);
        fs::set_permissions(tree.join("in/b.txt"), read_only).unwrap();
        symlink("a.txt", tree.join("link")).unwrap();
        symlink("nowhere", tree.join("in/broken")).unwrap();
        tree
    }

    #[test]
    fn a_copy_has_all_that_the_original_has() {
        let dir = Scratch::new();
        let (from, to) = (tree(&dir), dir.0.join("copy"));
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let has_note = set_note(&from.join("a.txt"), "seen");
        set_date(&from.join("a.txt"), old);
        // Without write access a folder takes nothing in, also not from the copy.
        #[cfg(unix)]
        set_mode(&from.join("in"), 0o555);
        let mut told = Vec::new();
        copy(&from, &to, &mut |bytes| {
            told.push(bytes);
            true
        })
        .unwrap();
        assert_eq!(facts(&from), facts(&to));
        assert_eq!(
            (read(&to.join("link")), fs::read_link(to.join("in/broken")).unwrap()),
            ("one".into(), "nowhere".into())
        );
        assert_eq!(fs::metadata(to.join("a.txt")).unwrap().modified().unwrap(), old);
        assert_eq!(note(&to.join("a.txt")).as_deref(), has_note.then_some("seen"));
        let read_only = |path: &str| fs::metadata(to.join(path)).unwrap().permissions().readonly();
        assert_eq!((read_only("in/b.txt"), read_only("a.txt")), (true, false));
        assert_eq!(names(&dir.0), ["copy", "tree"], "nothing else is left");
        assert!(told.is_sorted() && *told.last().unwrap() >= 8, "{told:?}");
        #[cfg(unix)]
        for tree in [&from, &to] {
            assert_eq!(fs::metadata(tree.join("in")).unwrap().permissions().mode() & 0o777, 0o555);
            set_mode(&tree.join("in"), 0o755);
        }
    }

    /// Has a file be one that cannot be read, on Windows as long as the answer lives.
    fn keep_shut(path: &Path) -> Option<fs::File> {
        #[cfg(unix)]
        set_mode(path, 0o000);
        #[cfg(unix)]
        return None;
        #[cfg(windows)]
        return Some(std::os::windows::fs::OpenOptionsExt::share_mode(fs::File::options().read(true), 0).open(path))
            .transpose()
            .unwrap();
    }

    #[test]
    fn nothing_is_written_over() {
        let dir = Scratch::new();
        dir.write("a", "mine");
        dir.write("b", "yours");
        let (a, b) = (dir.0.join("a"), dir.0.join("b"));
        for change in [copy(&a, &b, &mut on), rename(&a, &b), relocate(&a, &b, &mut on).map(drop)] {
            assert_eq!(change.unwrap_err().kind(), ErrorKind::AlreadyExists);
        }
        // A name that a broken link has is not free either.
        symlink("nowhere", dir.0.join("link")).unwrap();
        for change in [copy(&a, &dir.0.join("link"), &mut on), rename(&a, &dir.0.join("link"))] {
            assert_eq!(change.unwrap_err().kind(), ErrorKind::AlreadyExists);
        }
        assert_eq!(
            (read(&a), read(&b), names(&dir.0)),
            ("mine".into(), "yours".into(), vec!["a".into(), "b".into(), "link".into()])
        );
    }

    #[test]
    fn a_name_that_is_taken_while_the_copy_runs_stays_and_the_copy_goes() {
        let dir = Scratch::new();
        dir.write("a", "mine");
        let to = dir.0.join("b");
        let late = copy(&dir.0.join("a"), &to, &mut |_| {
            fs::write(&to, "yours").unwrap();
            true
        });
        assert_eq!(late.unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!((read(&to), names(&dir.0)), ("yours".into(), vec!["a".into(), "b".into()]));
    }

    #[test]
    fn a_copy_that_is_stopped_or_fails_leaves_nothing() {
        let dir = Scratch::new();
        let (from, to) = (tree(&dir), dir.0.join("copy"));
        assert_eq!(copy(&from, &to, &mut |_| false).unwrap_err().kind(), ErrorKind::Interrupted);
        let mut files = 0;
        let stopped = copy(&from, &to, &mut |_| {
            files += 1;
            files < 6
        });
        assert_eq!(stopped.unwrap_err().kind(), ErrorKind::Interrupted);
        let _held = keep_shut(&from.join("a.txt"));
        let failed = copy(&from, &to, &mut on).unwrap_err();
        assert!(failed.to_string().starts_with("a.txt: "), "{failed}");
        #[cfg(unix)]
        assert_eq!(failed.kind(), ErrorKind::PermissionDenied);
        assert_eq!(names(&dir.0), ["tree"]);
        assert_eq!(copy(&dir.0.join("gone"), &to, &mut on).unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn a_folder_does_not_go_into_itself() {
        let dir = Scratch::new();
        let from = tree(&dir);
        symlink(from.join("in"), dir.0.join("way in")).unwrap();
        for to in [from.join("copy"), from.join("in/empty/copy"), dir.0.join("way in/copy")] {
            assert_eq!(copy(&from, &to, &mut on).unwrap_err().kind(), ErrorKind::InvalidInput, "{}", to.display());
            assert_eq!(rename(&from, &to).unwrap_err().kind(), ErrorKind::InvalidInput, "{}", to.display());
        }
        // A folder beside it whose name only starts the same is another one.
        fs::create_dir(dir.0.join("tree 2")).unwrap();
        copy(&from, &dir.0.join("tree 2/copy"), &mut on).unwrap();
        // A link to the folder is not the folder.
        copy(&dir.0.join("way in"), &from.join("in/way"), &mut on).unwrap();
        assert!(fs::symlink_metadata(from.join("in/way")).unwrap().is_symlink());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_locked_file_is_copied_with_its_lock_and_does_not_move() {
        let dir = Scratch::new();
        let (from, to) = (tree(&dir), dir.0.join("copy"));
        let locked = [from.join("a.txt"), from.clone()];
        for path in &locked {
            system::set_flags(path, 0x2).unwrap();
        }
        let copied = copy(&from, &to, &mut on);
        let stopped = copy(&from, &dir.0.join("other"), &mut |bytes| bytes == 0);
        let moved = rename(&from, &dir.0.join("moved"));
        let flags = |path: &Path| fs::symlink_metadata(path).unwrap().st_flags() & system::LOCKED;
        let seen = (flags(&to), flags(&to.join("a.txt")), names(&dir.0));
        for path in locked.iter().rev() {
            system::set_flags(path, 0).unwrap();
        }
        clear(&to).unwrap();
        copied.unwrap();
        assert_eq!(seen, (2, 2, vec!["copy".into(), "tree".into()]));
        assert_eq!(stopped.unwrap_err().kind(), ErrorKind::Interrupted);
        assert_eq!(moved.unwrap_err().kind(), ErrorKind::PermissionDenied);
    }

    #[test]
    fn a_name_can_change_only_its_capitals() {
        let dir = Scratch::new();
        dir.write("ёлка.txt", "a");
        rename(&dir.0.join("ёлка.txt"), &dir.0.join("Ёлка.txt")).unwrap();
        assert_eq!(names(&dir.0), ["Ёлка.txt"]);
        // Two names of one file are not that.
        fs::hard_link(dir.0.join("Ёлка.txt"), dir.0.join("b.txt")).unwrap();
        let taken = rename(&dir.0.join("Ёлка.txt"), &dir.0.join("b.txt"));
        assert_eq!(taken.unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(names(&dir.0), ["b.txt", "Ёлка.txt"]);
        // Its own name changes nothing.
        let own = dir.0.join("b.txt");
        rename(&own, &own).unwrap();
        assert_eq!(names(&dir.0), ["b.txt", "Ёлка.txt"]);
    }

    #[test]
    fn only_what_was_copied_and_stayed_the_same_is_removed() {
        let dir = Scratch::new();
        let (from, to) = (tree(&dir), dir.0.join("copy"));
        let look = || Original::look(&from).unwrap();
        copy(&from, &to, &mut on).unwrap();
        let first = look();
        let has_look = !system::LOOK.is_empty();
        if has_look {
            fs::write(from.join(system::LOOK), "x").unwrap();
            assert!(first.is_unchanged() && first.is_in(&to), "the look of a folder does not count");
        }
        fs::write(from.join("in/new"), "").unwrap();
        assert!(!first.is_unchanged() && first.is_in(&to) && !look().is_in(&to), "a file more");
        fs::remove_file(from.join("in/new")).unwrap();
        assert!(first.is_unchanged());
        // The same size, and the date that it had.
        let date = fs::metadata(from.join("a.txt")).unwrap().modified().unwrap();
        // A step of the clock that a system gives its files may take this long.
        std::thread::sleep(Duration::from_millis(50));
        fs::write(from.join("a.txt"), "two").unwrap();
        set_date(&from.join("a.txt"), date);
        assert!(!first.is_unchanged(), "other bytes");
        fs::remove_file(to.join("in/broken")).unwrap();
        assert!(!first.is_in(&to), "a link less");
        // What came or changed since stays, and all else goes.
        fs::write(from.join("in/new"), "").unwrap();
        assert_eq!(first.remove().unwrap_err().kind(), ErrorKind::DirectoryNotEmpty);
        let rest: &[&str] = if has_look { &[system::LOOK, "a.txt", "in"] } else { &["a.txt", "in"] };
        assert_eq!(
            (names(&from), names(&from.join("in"))),
            (rest.iter().map(|&name| name.into()).collect(), vec!["new".into()])
        );
        if has_look {
            fs::write(from.join("in").join(system::LOOK), "x").unwrap();
        }
        let rest = look();
        rest.remove().unwrap();
        assert!(!from.exists());
    }

    #[test]
    fn what_cannot_be_removed_is_told_before_anything_is_copied() {
        let dir = Scratch::new();
        let from = tree(&dir);
        let why = || Original::look(&from).err().map(|error| error.to_string());
        assert_eq!(why(), None);
        #[cfg(target_os = "macos")]
        {
            system::set_flags(&from.join("in/b.txt"), 0x2).unwrap();
            let locked = why();
            system::set_flags(&from.join("in/b.txt"), 0).unwrap();
            assert_eq!(locked.unwrap(), "b.txt: it is locked");
        }
        #[cfg(unix)]
        {
            set_mode(&from.join("in"), 0o555);
            let closed = why();
            set_mode(&from.join("in"), 0o755);
            assert!(closed.unwrap().starts_with("in: "));
            let disk = Original::look("/dev".as_ref()).err().unwrap();
            assert_eq!(disk.to_string(), "dev: a disk cannot be moved");
        }
        #[cfg(windows)]
        {
            let held = keep_shut(&from.join("in/b.txt"));
            assert!(why().unwrap().starts_with("b.txt: "));
            drop(held);
            assert_eq!(why(), None);
        }
        let root = dir.0.canonicalize().unwrap().ancestors().last().unwrap().to_path_buf();
        assert_eq!(Original::look(&root).err().unwrap().kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn copies_that_a_process_left_are_cleared_and_nothing_else() {
        let dir = Scratch::new();
        for name in
            [".copy-7-0.part/in/a", ".copy-7-12.part/a", ".copy-8-0.part/a", ".copy-7-x.part/a", "copy-7-0.part/a"]
        {
            fs::create_dir_all(dir.0.join(name)).unwrap();
        }
        #[cfg(unix)]
        set_mode(&dir.0.join(".copy-7-0.part/in"), 0o555);
        // One that may not be written to goes too.
        fs::rename(tree(&dir), dir.0.join(".copy-7-3.part")).unwrap();
        clear_unfinished(&dir.0, 7).unwrap();
        assert_eq!(names(&dir.0), [".copy-7-x.part", ".copy-8-0.part", "copy-7-0.part"]);
    }

    /// A disk of its own, where the Finder does not show it.
    #[cfg(target_os = "macos")]
    struct Disk(PathBuf);

    #[cfg(target_os = "macos")]
    impl Disk {
        fn new(dir: &Scratch, system: &str, size: &str) -> Disk {
            let (image, disk) =
                (dir.0.join(format!("{system} {size}.dmg")), dir.0.join(format!("disk {system} {size}")));
            let made = ["create", "-size", size, "-fs", system, "-volname", "other"].map(OsStr::new);
            run("hdiutil", &[&made[..], &[image.as_ref()]].concat());
            let put = ["attach", "-nobrowse", "-mountpoint"].map(OsStr::new);
            run("hdiutil", &[&put[..], &[disk.as_ref(), image.as_ref()]].concat());
            Disk(disk)
        }
    }

    #[cfg(target_os = "macos")]
    impl Drop for Disk {
        fn drop(&mut self) {
            let _ = Command::new("hdiutil").args(["detach", "-force"]).arg(&self.0).output();
        }
    }

    fn whole(moved: io::Result<Moved>) {
        assert!(matches!(moved, Ok(Moved::Whole)), "{moved:?}");
    }

    /// How many copies that are not whole lie in the folder.
    fn parts(folder: &Path) -> usize {
        names(folder).into_iter().filter(|name| name.contains("copy-")).count()
    }

    /// Moves a tree with a file of `large` bytes to the disk `system` in the folder `disk`, where it is `there`, and
    /// a copy of it back.
    fn move_between(dir: &Scratch, disk: &Path, system: &str, large: usize) {
        let from = tree(dir);
        fs::write(from.join("in/large"), vec![7; large]).unwrap();
        // Some disks know no time before 1980.
        set_date(&from.join("a.txt"), SystemTime::UNIX_EPOCH);
        let to = disk.join("there");
        assert_eq!(rename(&from, &to).unwrap_err().kind(), ErrorKind::CrossesDevices, "{system}");
        // It is told of on the way, and can be stopped there.
        let mut told = Vec::new();
        let stopped = relocate(&from, &to, &mut |bytes| {
            told.push(bytes);
            bytes < 2_000_000
        });
        assert_eq!(stopped.unwrap_err().kind(), ErrorKind::Interrupted, "{system}");
        assert!(told.is_sorted() && *told.last().unwrap() < large as u64, "{system}: {told:?}");
        assert!(!to.exists() && from.join("in/large").exists(), "{system}");
        assert_eq!(parts(disk), 0, "{system}: {:?}", names(disk));
        // What changes or comes on the way stays where it is, with all else.
        for late in ["a.txt", "in/late"] {
            let changed = relocate(&from, &to, &mut |_| {
                // Windows does not let it change while it is copied itself.
                let _ = fs::write(from.join(late), "new");
                true
            });
            assert_eq!(changed.unwrap_err().kind(), ErrorKind::ResourceBusy, "{system}");
            assert!(!to.exists() && parts(disk) == 0 && read(&from.join(late)) == "new", "{system}");
        }
        let all = facts(&from);
        whole(relocate(&from, &to, &mut on));
        let notes =
            |facts: &(PathBuf, _, _)| facts.0.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"._"));
        let there: Vec<_> = facts(&to).into_iter().filter(|facts| !notes(facts)).collect();
        assert_eq!((from.exists(), there), (false, all.clone()), "{system}");
        // A copy on the disk itself, and the way back, with no notes of the system left on either side.
        let again = disk.join("again");
        copy(&to, &again, &mut on).unwrap();
        whole(relocate(&again, &from, &mut on));
        assert_eq!(facts(&from), all, "{system}");
    }

    #[cfg(any(target_os = "linux", windows))]
    #[test]
    fn between_disks_a_move_is_a_copy() {
        // Computers that build have a second disk there for everybody. Others are left alone.
        let disk = Path::new(if cfg!(windows) { "D:\\" } else { "/dev/shm" });
        let number = |path: &Path| system::id(path, true).map(|id| id.0).ok();
        let other = Scratch(disk.join(format!("organza-files-other-{}", std::process::id())));
        let dir = Scratch::new();
        if number(disk) == number(&dir.0) || fs::create_dir(&other.0).is_err() {
            return;
        }
        move_between(&dir, &other.0, "the other disk", 40_000_000);
        assert_eq!(names(&other.0), ["there"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "makes disk images and mounts them, where the Finder does not show them"]
    fn between_disks_a_move_is_a_copy_and_each_disk_has_its_trash() {
        for system in ["APFS", "HFS+", "ExFAT"] {
            let dir = Scratch::new();
            let disk = Disk::new(&dir, system, "24m");
            move_between(&dir, &disk.0, system, 5_000_000);
            // Into the Trash of that disk, and back.
            let to = disk.0.join("there");
            let gone = trash(&to).unwrap();
            assert!(!to.exists() && gone.starts_with(disk.0.canonicalize().unwrap()), "{}", gone.display());
            rename(&gone, &to).unwrap();
            assert_eq!(trash(&disk.0.join("nothing")).unwrap_err().kind(), ErrorKind::NotFound);
            fs::remove_dir_all(&to).unwrap();
            let rest: Vec<_> =
                names(&disk.0).into_iter().filter(|name| name.contains("there") || name.contains("again")).collect();
            assert_eq!(rest, [""; 0], "{system}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "makes disk images and mounts them, where the Finder does not show them"]
    fn a_disk_that_does_not_take_all_of_it_gets_none_of_it() {
        let dir = Scratch::new();
        // All the bytes of this file are in an attribute.
        dir.write("font", "");
        let font = dir.0.join("font");
        fs::write(font.join("..namedfork/rsrc"), vec![7; 30_000_000]).unwrap();
        let small = Disk::new(&dir, "HFS+", "10m");
        for full in
            [copy(&font, &small.0.join("font"), &mut on), relocate(&font, &small.0.join("font"), &mut on).map(drop)]
        {
            assert_eq!(full.unwrap_err().kind(), ErrorKind::StorageFull);
        }
        assert_eq!(fs::metadata(font.join("..namedfork/rsrc")).unwrap().len(), 30_000_000);
        assert!(!small.0.join("font").exists() && parts(&small.0) == 0);
        // Two names that are one on another disk.
        let exact = Disk::new(&dir, "Case-sensitive APFS", "20m");
        let from = exact.0.join("tree");
        fs::create_dir(&from).unwrap();
        for name in ["Makefile", "makefile"] {
            fs::write(from.join(name), name).unwrap();
        }
        for one in [copy(&from, &dir.0.join("tree"), &mut on), relocate(&from, &dir.0.join("tree"), &mut on).map(drop)]
        {
            let error = one.unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Other, "{error}");
            assert!(error.to_string().ends_with("akefile: the disk has another file by that name"), "{error}");
        }
        assert_eq!((names(&from).len(), names(&dir.0).contains(&"tree".into())), (2, false));
        // A disk itself stays.
        assert!(relocate(&exact.0, &small.0.join("disk"), &mut on).is_err() && from.exists());
    }
}
