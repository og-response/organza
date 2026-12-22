//! Copying and moving files, and putting them in the Trash.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::os::darwin::fs::MetadataExt as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::macos;
use crate::original::{Original, changed};

/// Copies the file or the folder `from`, with all that is in it, to `to`. It
/// waits for the disk, so call it on a thread of its own.
///
/// `to` is the new name and not the folder it goes into. Where something has
/// that name already nothing is changed and the error is `AlreadyExists`. The
/// copy has another, hidden name until it is whole. So nobody sees half of a
/// file, and a copy that fails or is stopped leaves nothing behind.
///
/// Dates, tags, permissions and other attributes come along, and a link stays a
/// link. On a disk that can do so (APFS) the copy shares its blocks with the
/// original until one of them changes, which takes no time and no room.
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
        return Err(io::Error::new(ErrorKind::InvalidInput, "a folder cannot go into itself"));
    }
    let part = Part::new(folder);
    macos::copy(from, &part.0, told)?;
    Ok(part)
}

/// Gives the file or the folder `from` the name `to`, on the same disk. That
/// takes no time, whatever its size.
///
/// Where something has that name already nothing is changed and the error is
/// `AlreadyExists`. A name that differs only in its capital letters is a new
/// name. On another disk the error is `CrossesDevices`: see [`relocate`].
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    match macos::rename_to_free(from, to) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists && is_same_name(from, to)? => fs::rename(from, to),
        // The disk cannot do both at once.
        Err(error) if macos::is_unsupported(&error) => match fs::symlink_metadata(to) {
            Ok(_) if !is_same_name(from, to)? => Err(ErrorKind::AlreadyExists.into()),
            _ => fs::rename(from, to),
        },
        done => done,
    }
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
    Ok(match macos::settle(to).and_then(|()| original.remove()) {
        Ok(()) => Moved::Whole,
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

/// Puts the file or the folder at `path` in the Trash of its disk, and gives
/// the path it has there. A disk without a Trash, such as one on the network,
/// gives an error, and the file stays.
pub fn trash(path: &Path) -> io::Result<PathBuf> {
    // The system follows no link here, but says nothing of a file that is not there.
    fs::symlink_metadata(path)?;
    macos::trash(path)
}

fn folder_of(path: &Path) -> io::Result<&Path> {
    let folder = path.parent().filter(|_| path.file_name().is_some());
    folder.ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "the path has no name"))
}

fn id(facts: &Metadata) -> (u64, u64) {
    (facts.dev(), facts.ino())
}

/// Whether `folder` is `from` or somewhere in it.
fn holds(from: &Path, folder: &Path) -> io::Result<bool> {
    let from = fs::symlink_metadata(from)?;
    let folder = folder.canonicalize()?;
    Ok(from.is_dir() && folder.ancestors().any(|above| fs::metadata(above).is_ok_and(|above| id(&above) == id(&from))))
}

/// Whether `to` is only another way to write the name that `from` has, on a
/// disk that takes "a" and "A" for one name.
fn is_same_name(from: &Path, to: &Path) -> io::Result<bool> {
    if id(&fs::symlink_metadata(from)?) != id(&fs::symlink_metadata(to)?) {
        return Ok(false);
    }
    // Another name of the same file stands in the folder as it is written.
    let name = to.file_name();
    let taken = |file: io::Result<fs::DirEntry>| file.is_ok_and(|file| Some(file.file_name().as_os_str()) == name);
    Ok(!fs::read_dir(folder_of(to)?)?.any(taken))
}

/// Removes a copy of ours, also one that is locked or may not be written to.
fn clear(path: &Path) -> io::Result<()> {
    let facts = fs::symlink_metadata(path)?;
    macos::set_flags(path, 0)?;
    if !facts.is_dir() {
        return fs::remove_file(path);
    }
    fs::set_permissions(path, PermissionsExt::from_mode(0o700))?;
    for file in fs::read_dir(path)? {
        match clear(&file?.path()) {
            // A note of the system goes with the file that it stands beside.
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            done => done?,
        }
    }
    fs::remove_dir(path)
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
        // A locked file cannot get another name.
        let flags = fs::symlink_metadata(&self.0)?.st_flags();
        macos::set_flags(&self.0, flags & !macos::LOCKED)?;
        rename(&self.0, to)?;
        if flags & macos::LOCKED != 0 {
            macos::set_flags(to, flags)?;
        }
        Ok(())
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
    use std::ffi::OsStr;
    use std::os::unix::fs::symlink;
    use std::process::Command;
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

    fn run(program: &str, args: &[&OsStr]) -> String {
        let done = Command::new(program).args(args).output().unwrap();
        assert!(done.status.success(), "{program}: {}", String::from_utf8_lossy(&done.stderr));
        String::from_utf8(done.stdout).unwrap()
    }

    /// A folder with a file, a link, a file that may not be written to and an empty folder.
    fn tree(dir: &Scratch) -> PathBuf {
        let tree = dir.0.join("tree");
        fs::create_dir_all(tree.join("in/empty")).unwrap();
        dir.write("tree/a.txt", "one");
        dir.write("tree/in/b.txt", "three");
        fs::set_permissions(tree.join("in/b.txt"), PermissionsExt::from_mode(0o444)).unwrap();
        symlink("a.txt", tree.join("link")).unwrap();
        symlink("nowhere", tree.join("in/broken")).unwrap();
        tree
    }

    #[test]
    fn a_copy_has_all_that_the_original_has() {
        let dir = Scratch::new();
        let (from, to) = (tree(&dir), dir.0.join("copy"));
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        fs::File::open(from.join("a.txt")).unwrap().set_modified(old).unwrap();
        run("xattr", &["-w".as_ref(), "a.note".as_ref(), "seen".as_ref(), from.join("a.txt").as_ref()]);
        // Without write access a folder takes nothing in, also not from the copy.
        fs::set_permissions(from.join("in"), PermissionsExt::from_mode(0o555)).unwrap();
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
        assert_eq!(run("xattr", &["-p".as_ref(), "a.note".as_ref(), to.join("a.txt").as_ref()]), "seen\n");
        let mode = |path: &str| fs::metadata(to.join(path)).unwrap().mode() & 0o777;
        assert_eq!((mode("in"), mode("in/b.txt")), (0o555, 0o444));
        assert_eq!(names(&dir.0), ["copy", "tree"], "nothing else is left");
        assert!(told.is_sorted() && *told.last().unwrap() >= 8, "{told:?}");
        for tree in [&from, &to] {
            fs::set_permissions(tree.join("in"), PermissionsExt::from_mode(0o755)).unwrap();
        }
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
        fs::set_permissions(from.join("a.txt"), PermissionsExt::from_mode(0o000)).unwrap();
        let failed = copy(&from, &to, &mut on).unwrap_err();
        assert_eq!(failed.kind(), ErrorKind::PermissionDenied);
        assert!(failed.to_string().starts_with("a.txt: "), "{failed}");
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

    #[test]
    fn a_locked_file_is_copied_with_its_lock_and_does_not_move() {
        let dir = Scratch::new();
        let (from, to) = (tree(&dir), dir.0.join("copy"));
        let locked = [from.join("a.txt"), from.clone()];
        for path in &locked {
            macos::set_flags(path, 0x2).unwrap();
        }
        let copied = copy(&from, &to, &mut on);
        let stopped = copy(&from, &dir.0.join("other"), &mut |bytes| bytes == 0);
        let moved = rename(&from, &dir.0.join("moved"));
        let flags = |path: &Path| fs::symlink_metadata(path).unwrap().st_flags() & macos::LOCKED;
        let seen = (flags(&to), flags(&to.join("a.txt")), names(&dir.0));
        for path in locked.iter().rev() {
            macos::set_flags(path, 0).unwrap();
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
        fs::write(from.join(".DS_Store"), "x").unwrap();
        assert!(first.is_unchanged() && first.is_in(&to), "the look of a folder does not count");
        fs::write(from.join("in/new"), "").unwrap();
        assert!(!first.is_unchanged() && first.is_in(&to) && !look().is_in(&to), "a file more");
        fs::remove_file(from.join("in/new")).unwrap();
        assert!(first.is_unchanged());
        // The same size, and the date that it had.
        let date = fs::metadata(from.join("a.txt")).unwrap().modified().unwrap();
        fs::write(from.join("a.txt"), "two").unwrap();
        fs::File::open(from.join("a.txt")).unwrap().set_modified(date).unwrap();
        assert!(!first.is_unchanged(), "other bytes");
        fs::remove_file(to.join("in/broken")).unwrap();
        assert!(!first.is_in(&to), "a link less");
        // What came or changed since stays, and all else goes.
        fs::write(from.join("in/new"), "").unwrap();
        assert_eq!(first.remove().unwrap_err().kind(), ErrorKind::DirectoryNotEmpty);
        assert_eq!(
            (names(&from), names(&from.join("in"))),
            (vec![".DS_Store".into(), "a.txt".into(), "in".into()], vec!["new".into()])
        );
        fs::write(from.join("in/.DS_Store"), "x").unwrap();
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
        macos::set_flags(&from.join("in/b.txt"), 0x2).unwrap();
        let locked = why();
        macos::set_flags(&from.join("in/b.txt"), 0).unwrap();
        assert_eq!(locked.unwrap(), "b.txt: it is locked");
        fs::set_permissions(from.join("in"), PermissionsExt::from_mode(0o555)).unwrap();
        let closed = why();
        fs::set_permissions(from.join("in"), PermissionsExt::from_mode(0o755)).unwrap();
        assert!(closed.unwrap().starts_with("in: "));
        assert_eq!(Original::look("/".as_ref()).err().unwrap().kind(), ErrorKind::InvalidInput);
        let disk = Original::look("/dev".as_ref()).err().unwrap();
        assert_eq!(disk.to_string(), "dev: a disk cannot be moved");
    }

    #[test]
    fn copies_that_a_process_left_are_cleared_and_nothing_else() {
        let dir = Scratch::new();
        for name in
            [".copy-7-0.part/in/a", ".copy-7-12.part/a", ".copy-8-0.part/a", ".copy-7-x.part/a", "copy-7-0.part/a"]
        {
            fs::create_dir_all(dir.0.join(name)).unwrap();
        }
        fs::set_permissions(dir.0.join(".copy-7-0.part/in"), PermissionsExt::from_mode(0o555)).unwrap();
        clear_unfinished(&dir.0, 7).unwrap();
        assert_eq!(names(&dir.0), [".copy-7-x.part", ".copy-8-0.part", "copy-7-0.part"]);
    }

    /// A disk of its own, where the Finder does not show it.
    struct Disk(PathBuf);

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

        fn copies(&self) -> usize {
            names(&self.0).into_iter().filter(|name| name.contains("copy-")).count()
        }
    }

    impl Drop for Disk {
        fn drop(&mut self) {
            let _ = Command::new("hdiutil").args(["detach", "-force"]).arg(&self.0).output();
        }
    }

    fn whole(moved: io::Result<Moved>) {
        assert!(matches!(moved, Ok(Moved::Whole)), "{moved:?}");
    }

    #[test]
    #[ignore = "makes disk images and mounts them, where the Finder does not show them"]
    fn between_disks_a_move_is_a_copy_and_each_disk_has_its_trash() {
        for system in ["APFS", "HFS+", "ExFAT"] {
            let dir = Scratch::new();
            let disk = Disk::new(&dir, system, "24m");
            let from = tree(&dir);
            fs::write(from.join("in/large"), vec![7; 5_000_000]).unwrap();
            // Some disks know no time before 1980.
            fs::File::open(from.join("a.txt")).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
            let to = disk.0.join("there");
            assert_eq!(rename(&from, &to).unwrap_err().kind(), ErrorKind::CrossesDevices, "{system}");
            // It is told of on the way, and can be stopped there.
            let mut told = Vec::new();
            let stopped = relocate(&from, &to, &mut |bytes| {
                told.push(bytes);
                bytes < 2_000_000
            });
            assert_eq!(stopped.unwrap_err().kind(), ErrorKind::Interrupted, "{system}");
            assert!(told.is_sorted() && *told.last().unwrap() < 5_000_000, "{system}: {told:?}");
            assert!(!to.exists() && from.join("in/large").exists(), "{system}");
            assert_eq!(disk.copies(), 0, "{system}: {:?}", names(&disk.0));
            // What changes or comes on the way stays where it is, with all else.
            for late in ["a.txt", "in/late"] {
                let changed = relocate(&from, &to, &mut |_| fs::write(from.join(late), "new").is_ok());
                assert_eq!(changed.unwrap_err().kind(), ErrorKind::ResourceBusy, "{system}");
                assert!(!to.exists() && disk.copies() == 0 && read(&from.join(late)) == "new", "{system}");
            }
            let all = facts(&from);
            whole(relocate(&from, &to, &mut on));
            let notes =
                |facts: &(PathBuf, _, _)| facts.0.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"._"));
            let there: Vec<_> = facts(&to).into_iter().filter(|facts| !notes(facts)).collect();
            assert_eq!((from.exists(), there), (false, all.clone()), "{system}");
            // Into the Trash of that disk, and back.
            let gone = trash(&to).unwrap();
            assert!(!to.exists() && gone.starts_with(disk.0.canonicalize().unwrap()), "{}", gone.display());
            rename(&gone, &to).unwrap();
            assert_eq!(trash(&disk.0.join("nothing")).unwrap_err().kind(), ErrorKind::NotFound);
            // A copy on the disk itself, and the way back, with no notes of the system left on either side.
            let again = disk.0.join("again");
            copy(&to, &again, &mut on).unwrap();
            whole(relocate(&again, &from, &mut on));
            assert_eq!(facts(&from), all, "{system}");
            fs::remove_dir_all(&to).unwrap();
            let rest: Vec<_> =
                names(&disk.0).into_iter().filter(|name| name.contains("there") || name.contains("again")).collect();
            assert_eq!(rest, [""; 0], "{system}");
        }
    }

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
        assert!(!small.0.join("font").exists() && small.copies() == 0);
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
