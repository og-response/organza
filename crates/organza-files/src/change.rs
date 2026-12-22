//! Copying and moving files, and putting them in the Trash.

use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::os::darwin::fs::MetadataExt as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::macos;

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
    let folder = folder_of(to)?;
    if fs::symlink_metadata(to).is_ok() {
        return Err(ErrorKind::AlreadyExists.into());
    }
    if holds(from, folder)? {
        return Err(io::Error::new(ErrorKind::InvalidInput, "a folder cannot go into itself"));
    }
    let part = Part::new(folder);
    macos::copy(from, &part.0, told)?;
    // A locked file cannot get another name.
    let flags = fs::symlink_metadata(&part.0)?.st_flags();
    macos::set_flags(&part.0, flags & !macos::LOCKED)?;
    rename(&part.0, to)?;
    if flags & macos::LOCKED != 0 {
        macos::set_flags(to, flags)?;
    }
    Ok(())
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

/// Moves the file or the folder `from` to `to`, to another disk too. There it is
/// a [`copy`], and the original is removed for good once the copy is whole.
///
/// If the original changed in the meantime the copy goes, the original stays,
/// and the error is `ResourceBusy`.
pub fn relocate(from: &Path, to: &Path, told: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    match rename(from, to) {
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {}
        done => return done,
    }
    copy(from, to, told)?;
    if !is_same(from, to).unwrap_or(false) {
        clear(to)?;
        return Err(io::Error::new(ErrorKind::ResourceBusy, "it changed while it was moved"));
    }
    if fs::symlink_metadata(from)?.is_dir() { fs::remove_dir_all(from) } else { fs::remove_file(from) }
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

/// Whether two files or folders hold the same, by their names, kinds, sizes and times.
fn is_same(a: &Path, b: &Path) -> io::Result<bool> {
    let (left, right) = (fs::symlink_metadata(a)?, fs::symlink_metadata(b)?);
    if left.file_type() != right.file_type() {
        return Ok(false);
    }
    if left.is_file() {
        // Some disks count the time in steps of two seconds.
        return Ok(left.len() == right.len() && (left.mtime() - right.mtime()).abs() <= 2);
    }
    if !left.is_dir() {
        return Ok(!left.is_symlink() || fs::read_link(a)? == fs::read_link(b)?);
    }
    let mut count = 0;
    for file in fs::read_dir(a)? {
        let name = file?.file_name();
        if is_note(&name) {
            continue;
        }
        count += 1;
        if !is_same(&a.join(&name), &b.join(&name)).unwrap_or(false) {
            return Ok(false);
        }
    }
    let others = fs::read_dir(b)?.filter(|file| file.as_ref().is_ok_and(|file| !is_note(&file.file_name())));
    Ok(others.count() == count)
}

/// Whether this is what the system writes beside files: the look of a folder,
/// and the attributes of a file on a disk that cannot hold them.
fn is_note(name: &OsStr) -> bool {
    name == ".DS_Store" || name.as_encoded_bytes().starts_with(b"._")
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
}

impl Drop for Part {
    fn drop(&mut self) {
        // Nothing has the name once the copy is whole.
        let _ = clear(&self.0);
    }
}

#[cfg(test)]
mod tests {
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
        assert!(is_same(&from, &to).unwrap());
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
        for change in [copy(&a, &b, &mut on), rename(&a, &b), relocate(&a, &b, &mut on)] {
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
    fn what_changed_is_not_the_same() {
        let dir = Scratch::new();
        let (from, to) = (tree(&dir), dir.0.join("copy"));
        copy(&from, &to, &mut on).unwrap();
        fs::write(to.join(".DS_Store"), "x").unwrap();
        assert!(is_same(&from, &to).unwrap(), "the notes of the system do not count");
        fs::write(from.join("in/new"), "").unwrap();
        assert!(!is_same(&from, &to).unwrap(), "a file more");
        fs::remove_file(from.join("in/new")).unwrap();
        assert!(is_same(&from, &to).unwrap());
        fs::remove_file(to.join("in/broken")).unwrap();
        assert!(!is_same(&from, &to).unwrap(), "a link less");
        copy(&from.join("in/broken"), &to.join("in/broken"), &mut on).unwrap();
        fs::write(from.join("a.txt"), "longer").unwrap();
        assert!(!is_same(&from, &to).unwrap(), "another size");
    }

    #[test]
    #[ignore = "makes a disk image and mounts it, where the Finder does not show it"]
    fn between_disks_a_move_is_a_copy_and_each_disk_has_its_trash() {
        for system in ["APFS", "HFS+", "ExFAT"] {
            let dir = Scratch::new();
            let (image, disk) = (dir.0.join("disk.dmg"), dir.0.join("disk"));
            let made = ["create", "-size", "24m", "-fs", system, "-volname", "other"].map(OsStr::new);
            run("hdiutil", &[&made[..], &[image.as_ref()]].concat());
            let put = ["attach", "-nobrowse", "-mountpoint"].map(OsStr::new);
            run("hdiutil", &[&put[..], &[disk.as_ref(), image.as_ref()]].concat());
            let result = std::panic::catch_unwind(|| {
                let from = tree(&dir);
                fs::write(from.join("in/large"), vec![7; 5_000_000]).unwrap();
                let to = disk.join("there");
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
                let left = names(&disk).into_iter().filter(|name| name.contains("copy-")).count();
                assert_eq!(left, 0, "{system}: {:?}", names(&disk));
                // What changes on the way stays where it is.
                let changed = relocate(&from, &to, &mut |bytes| {
                    if bytes > 5_000_000 {
                        fs::write(from.join("late"), "x").unwrap();
                    }
                    true
                });
                if from.exists() {
                    assert_eq!(changed.unwrap_err().kind(), ErrorKind::ResourceBusy, "{system}");
                    assert!(!to.exists(), "{system}");
                    relocate(&from, &to, &mut on).unwrap();
                }
                assert!(!from.exists() && read(&to.join("in/b.txt")) == "three", "{system}");
                assert_eq!(fs::metadata(to.join("in/large")).unwrap().len(), 5_000_000, "{system}");
                // Into the Trash of that disk, and back.
                let gone = trash(&to).unwrap();
                assert!(!to.exists() && gone.starts_with(disk.canonicalize().unwrap()), "{}", gone.display());
                rename(&gone, &to).unwrap();
                assert_eq!(read(&to.join("a.txt")), "one", "{system}");
                assert_eq!(trash(&disk.join("nothing")).unwrap_err().kind(), ErrorKind::NotFound);
            });
            run("hdiutil", &["detach".as_ref(), "-force".as_ref(), disk.as_ref()]);
            if let Err(panic) = result {
                std::panic::resume_unwind(panic);
            }
        }
    }
}
