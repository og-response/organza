//! Removing files for good.

use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::vec;

use crate::change::folder_of;
use crate::system::{self, Held};

/// Removes the file or the folder at `path` for good, with all that is in it. [`trash`](crate::trash) is the way that
/// the user can take back. It waits for the disk, so call it on a thread of its own.
///
/// `told` hears of each file and each folder that is gone, and of each that could not be removed with the reason. It
/// answers whether to go on. What cannot be removed does not keep the rest. The folders around it stay too, and are not
/// told. The answer is whether all of it is gone.
///
/// A link is removed and never followed, also one that another program puts in the place of a folder in the meantime: so
/// nothing outside of `path` is removed, whoever may write in there. A disk that is mounted in the folder stays, with
/// the folder that it is in. On Windows such a disk is behind a link.
pub fn delete(path: &Path, told: &mut dyn FnMut(&Path, io::Result<()>) -> bool) -> bool {
    let start = folder_of(path).and_then(|folder| {
        let around = Held::at(if folder.as_os_str().is_empty() { ".".as_ref() } else { folder })?;
        Ok((folder, around.disk()?, around))
    });
    let (folder, disk, around) = match start {
        Ok(start) => start,
        Err(error) => {
            told(path, Err(error));
            return false;
        }
    };
    let name = path.file_name().unwrap_or_default().to_os_string();
    let mut at = folder.to_path_buf();
    // Each folder in the one before it. The first is the one around the file, with only that in it.
    let first = Level { name: OsString::new(), folder: around, rest: vec![(name, true)].into_iter(), kept: false };
    let mut open = vec![first];
    while let Some(level) = open.last_mut() {
        let removed = if let Some((name, may_be_folder)) = level.rest.next() {
            at.push(&name);
            match level.enter(name, may_be_folder, disk) {
                Ok(Some(inside)) => {
                    open.push(inside);
                    continue;
                }
                done => done.map(drop),
            }
        } else {
            let Some(Level { name, folder, kept, .. }) = open.pop() else { break };
            let Some(level) = open.last_mut() else { return !kept };
            // On Windows some disks keep the name of a folder as long as it is open.
            drop(folder);
            if kept {
                level.kept = true;
                at.pop();
                continue;
            }
            level.folder.remove(&name, true)
        };
        let is_all = open.len() == 1;
        let removed = match removed {
            // Somebody else was faster.
            Err(error) if error.kind() == ErrorKind::NotFound && !is_all => Ok(()),
            removed => removed,
        };
        let gone = removed.is_ok();
        if let Some(level) = open.last_mut() {
            level.kept |= !gone;
            if gone && is_all {
                system::forget_within(&level.folder, path);
            }
        }
        let goes_on = told(&at, removed);
        if !goes_on || is_all {
            return is_all && gone;
        }
        at.pop();
    }
    false
}

/// A folder that is being emptied.
struct Level {
    name: OsString,
    folder: Held,
    /// What is still in it, each name with whether it may be that of a folder.
    rest: vec::IntoIter<(OsString, bool)>,
    /// Whether something in it could not be removed.
    kept: bool,
}

impl Level {
    /// Removes the file or the link `name`, or opens the folder of that name, which has to be emptied first.
    fn enter(&self, name: OsString, may_be_folder: bool, disk: u64) -> io::Result<Option<Level>> {
        let folder = if may_be_folder { self.folder.open(&name)? } else { None };
        let Some(folder) = folder else { return self.folder.remove(&name, false).map(|()| None) };
        if folder.disk()? != disk {
            return Err(io::Error::other("another disk is mounted there"));
        }
        let rest = folder.names()?.into_iter();
        Ok(Some(Level { name, folder, rest, kept: false }))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::list::tests::Scratch;

    /// Makes a link to the folder `to`, for which Windows asks for no right.
    pub fn link(to: &Path, at: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(to, at).unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut shell = std::process::Command::new("cmd");
            shell.raw_arg(format!("/c mklink /J \"{}\" \"{}\"", at.display(), to.display()));
            assert!(shell.output().unwrap().status.success());
        }
    }

    /// Writes files of these names, with the folders that they are in.
    fn write(dir: &Scratch, files: &[&str]) {
        for file in files {
            fs::create_dir_all(dir.0.join(file).parent().unwrap()).unwrap();
            dir.write(file, "text");
        }
    }

    /// Deletes and gives the answer, how many are gone, and what stays by name with the reason.
    fn run(path: &Path) -> (bool, usize, Vec<(PathBuf, ErrorKind)>) {
        let (mut gone, mut stays) = (0, Vec::new());
        let all = delete(path, &mut |path, removed| {
            match removed {
                Ok(()) => gone += 1,
                Err(error) => stays.push((path.to_path_buf(), error.kind())),
            }
            true
        });
        (all, gone, stays)
    }

    #[test]
    fn a_file_and_a_folder_go_with_all_that_is_in_them() {
        let dir = Scratch::new();
        write(&dir, &["tree/in/deep/a", "tree/in/ё", "tree/.b", "c", "d"]);
        fs::create_dir(dir.0.join("tree/none")).unwrap();
        // More names than the system tells in one call.
        for number in 0..600 {
            dir.write(&format!("tree/none/{number:0>100}"), "");
        }
        assert_eq!(run(&dir.0.join("tree")), (true, 607, vec![]));
        assert_eq!(run(&dir.0.join("c")), (true, 1, vec![]));
        let left: Vec<_> = fs::read_dir(&dir.0).unwrap().map(|file| file.unwrap().file_name()).collect();
        assert_eq!(left, ["d"]);
    }

    #[test]
    fn what_is_not_there_or_has_no_name_is_told() {
        let dir = Scratch::new();
        let gone = dir.0.join("gone");
        assert_eq!(run(&gone), (false, 0, vec![(gone, ErrorKind::NotFound)]));
        let folder = dir.0.join("no/file");
        assert_eq!(run(&folder), (false, 0, vec![(folder, ErrorKind::NotFound)]));
        assert_eq!(run("..".as_ref()), (false, 0, vec![("..".into(), ErrorKind::InvalidInput)]));
    }

    #[test]
    fn a_link_goes_and_what_it_leads_to_stays() {
        let dir = Scratch::new();
        write(&dir, &["far/a", "tree/b"]);
        link(&dir.0.join("far"), &dir.0.join("tree/link"));
        link(&dir.0.join("far"), &dir.0.join("link"));
        link(&dir.0.join("nowhere"), &dir.0.join("tree/broken"));
        assert_eq!(run(&dir.0.join("tree")), (true, 4, vec![]));
        assert_eq!(run(&dir.0.join("link")), (true, 1, vec![]));
        assert!(dir.0.join("far/a").exists() && fs::symlink_metadata(dir.0.join("link")).is_err());
    }

    #[test]
    fn a_link_that_takes_the_place_of_a_folder_is_not_followed() {
        let dir = Scratch::new();
        write(&dir, &["far/1", "far/2", "far/3", "tree/x/1", "tree/x/2", "tree/x/3"]);
        let (inside, moved) = (dir.0.join("tree/x"), dir.0.join("moved"));
        let (mut told, mut stays) = (0, Vec::new());
        let all = delete(&dir.0.join("tree"), &mut |path, removed| {
            // The first file is gone, and the names of the others are known.
            if told == 0 {
                fs::rename(&inside, &moved).unwrap();
                link(&dir.0.join("far"), &inside);
            }
            told += 1;
            stays.extend(removed.err().map(|_| path.to_path_buf()));
            true
        });
        assert_eq!(fs::read_dir(dir.0.join("far")).unwrap().count(), 3, "it is outside of the tree");
        assert_eq!(fs::read_dir(&moved).unwrap().count(), 0, "these were in the tree");
        // Windows removes the link, and the others see that it is no folder.
        assert_eq!((all, stays), if cfg!(windows) { (true, vec![]) } else { (false, vec![inside]) });
    }

    #[test]
    fn a_link_that_takes_the_place_of_a_folder_before_its_turn_is_not_followed() {
        let dir = Scratch::new();
        write(&dir, &["far/1", "tree/x/1", "tree/y/1"]);
        let mut told = 0;
        let all = delete(&dir.0.join("tree"), &mut |path, removed| {
            removed.unwrap();
            if told == 0 {
                let other = if path.parent().unwrap().ends_with("x") { "y" } else { "x" };
                fs::remove_dir_all(dir.0.join("tree").join(other)).unwrap();
                link(&dir.0.join("far"), &dir.0.join("tree").join(other));
            }
            told += 1;
            true
        });
        assert!(all && !dir.0.join("tree").exists() && dir.0.join("far/1").exists());
    }

    #[test]
    fn what_cannot_be_removed_stays_with_its_folders_and_the_rest_goes() {
        let dir = Scratch::new();
        write(&dir, &["tree/in/kept/a", "tree/in/b", "tree/c/d"]);
        let kept = dir.0.join("tree/in/kept");
        #[cfg(unix)]
        let allow = |mode| fs::set_permissions(&kept, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        #[cfg(unix)]
        allow(0o555);
        #[cfg(windows)]
        let held = std::os::windows::fs::OpenOptionsExt::share_mode(fs::File::options().read(true), 0)
            .open(kept.join("a"))
            .unwrap();
        let (all, gone, stays) = run(&dir.0.join("tree"));
        #[cfg(unix)]
        allow(0o755);
        #[cfg(windows)]
        drop(held);
        assert_eq!((all, gone), (false, 3));
        assert_eq!(stays.iter().map(|(path, _)| path).collect::<Vec<_>>(), [&kept.join("a")]);
        assert!(kept.join("a").exists() && !dir.0.join("tree/in/b").exists() && !dir.0.join("tree/c").exists());
        assert_eq!(run(&dir.0.join("tree")), (true, 4, vec![]));
    }

    #[test]
    fn a_stop_keeps_the_rest() {
        let dir = Scratch::new();
        write(&dir, &["tree/a", "tree/b", "tree/c"]);
        assert!(!delete(&dir.0.join("tree"), &mut |_, _| false));
        assert_eq!(fs::read_dir(dir.0.join("tree")).unwrap().count(), 2);
        // There was nothing left to stop.
        assert!(delete(&dir.0.join("tree/a"), &mut |_, _| false) || delete(&dir.0.join("tree/b"), &mut |_, _| false));
    }

    #[test]
    fn a_folder_on_another_disk_is_not_entered() {
        let dir = Scratch::new();
        write(&dir, &["tree/a"]);
        let folder = Held::at(&dir.0).unwrap();
        let disk = folder.disk().unwrap();
        let level = Level { name: OsString::new(), folder, rest: vec![].into_iter(), kept: false };
        assert!(level.enter("tree".into(), true, disk + 1).is_err());
        assert!(level.enter("tree".into(), true, disk).unwrap().is_some());
        assert!(dir.0.join("tree/a").exists());
    }
}
