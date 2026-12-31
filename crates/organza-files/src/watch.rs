//! Hearing of the changes in a folder.

use std::io;
use std::path::Path;

/// Tells of the changes in one folder until it is dropped.
///
/// ```no_run
/// use organza_files::Watch;
///
/// # fn main() -> std::io::Result<()> {
/// let watch = Watch::new("/Users/me/Documents".as_ref(), || println!("read it again"))?;
/// # Ok(())
/// # }
/// ```
pub struct Watch {
    #[expect(dead_code, reason = "it works until it is dropped")]
    system: System,
}

#[cfg(target_os = "macos")]
type System = crate::macos::Watch;
#[cfg(any(target_os = "linux", windows))]
type System = either::Watch;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
type System = polling::Watch;

impl Watch {
    /// Calls `changed` when something in the folder at `path` changed: a file
    /// came, went, has another name, or was written to. It is called when the
    /// folder itself goes or moves too. What is in the folders inside it does
    /// not count.
    ///
    /// The first change is told at once and those that follow at most five times a
    /// second, on a thread of the system, so do no more there than to wake
    /// the app. It may be called once more just after the watch is dropped.
    /// Not every call means a change that [`crate::list`] shows.
    ///
    /// macOS keeps a file descriptor for the folder and for each folder above it,
    /// and an app may have 256 of all kinds unless it asks for more. Linux gives
    /// a user a number of watches for all programs. So watch the folders in view
    /// and not all of a tree. Windows does not let a folder above a watched one
    /// get another name.
    ///
    /// Where the system tells nothing, as Linux of a disk on the network, a
    /// thread looks at the folder once a second. It does not see when a file was
    /// only written to.
    pub fn new(path: &Path, changed: impl Fn() + Send + 'static) -> io::Result<Watch> {
        // The system names folders by their real paths.
        let path = path.canonicalize()?;
        Ok(Watch { system: System::new(&path, Box::new(changed))? })
    }
}

#[cfg(any(target_os = "linux", windows))]
mod either {
    use std::io::{self, ErrorKind};
    use std::path::Path;

    use super::polling;
    use crate::system;

    pub(crate) enum Watch {
        Told(#[expect(dead_code, reason = "it works until it is dropped")] system::Running),
        Looks(#[expect(dead_code, reason = "it works until it is dropped")] polling::Watch),
    }

    impl Watch {
        pub(crate) fn new(path: &Path, changed: Box<dyn Fn() + Send>) -> io::Result<Watch> {
            match system::Watch::new(path) {
                Ok(watch) => watch.start(changed).map(Watch::Told),
                Err(error) if error.kind() == ErrorKind::NotFound => Err(error),
                Err(_) => polling::Watch::new(path, changed).map(Watch::Looks),
            }
        }
    }
}

#[cfg(any(not(target_os = "macos"), test))]
mod polling {
    use std::fs;
    use std::io;
    use std::path::Path;
    use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
    use std::thread;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    const PAUSE: Duration = Duration::from_secs(1);
    /// Longer than a step of the clock that a system gives its files. That of Windows takes up to 16 ms.
    const TICK: Duration = Duration::from_millis(50);

    pub(crate) struct Watch {
        /// The thread ends when this goes.
        _alive: Sender<()>,
    }

    impl Watch {
        pub(crate) fn new(path: &Path, changed: Box<dyn Fn() + Send>) -> io::Result<Watch> {
            let path = path.to_path_buf();
            // The time of a folder changes when a file in it comes, goes or gets another name.
            let look = move || -> Option<SystemTime> { fs::metadata(&path).ok()?.modified().ok() };
            // What comes later in a step of the clock does not change the time, and some disks count in steps of one
            // or two seconds.
            let in_step = |time: SystemTime| {
                let whole = time.duration_since(UNIX_EPOCH).is_ok_and(|time| time.subsec_nanos() == 0);
                let step = if whole { 2 * PAUSE } else { TICK };
                time.elapsed().is_ok_and(|past| past < step)
            };
            let mut last = look();
            let mut unsure = last.is_some_and(in_step);
            let (alive, ended) = channel();
            thread::Builder::new().name("organza-files".into()).spawn(move || {
                while ended.recv_timeout(PAUSE) == Err(RecvTimeoutError::Timeout) {
                    let now = look();
                    if now != last || unsure {
                        changed();
                    }
                    (last, unsure) = (now, now.is_some_and(in_step));
                }
            })?;
            Ok(Watch { _alive: alive })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    use super::*;
    use crate::list::tests::Scratch;

    /// Longer than any system takes to tell.
    const SOON: Duration = Duration::from_secs(10);

    fn told(start: impl FnOnce(Box<dyn Fn() + Send>)) -> Receiver<()> {
        let (tell, told) = channel();
        start(Box::new(move || {
            let _ = tell.send(());
        }));
        told
    }

    /// Waits until the changes made so far have been told.
    fn settle(told: &Receiver<()>) {
        while told.recv_timeout(Duration::from_millis(500)).is_ok() {}
    }

    #[test]
    fn a_change_in_the_folder_is_told_and_one_below_it_is_not() {
        let dir = Scratch::new();
        std::fs::create_dir(dir.0.join("sub")).unwrap();
        let mut watch = None;
        let told = told(|tell| watch = Some(Watch::new(&dir.0, tell).unwrap()));
        settle(&told);
        dir.write("new", "");
        told.recv_timeout(SOON).expect("a new file");
        settle(&told);
        if cfg!(any(target_os = "macos", target_os = "linux", windows)) {
            dir.write("new", "more");
            told.recv_timeout(SOON).expect("a file that was written to");
            settle(&told);
            dir.write("sub/below", "");
            assert!(told.recv_timeout(Duration::from_secs(1)).is_err(), "a change in a folder inside");
        }
        std::fs::remove_dir_all(&dir.0).unwrap();
        told.recv_timeout(SOON).expect("the folder itself went");
        settle(&told);
        drop(watch);
        // One more call may be under way as the watch goes, and a busy machine makes it late.
        settle(&told);
        std::fs::create_dir(&dir.0).unwrap();
        assert!(told.recv_timeout(Duration::from_secs(1)).is_err(), "nothing is told after the drop");
    }

    /// The files of the user are on a disk of their own, which macOS shows as a part of the root.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_folder_is_watched_by_its_path_on_the_disk_of_the_user_too() {
        let dir = Scratch::new();
        let real = dir.0.canonicalize().unwrap();
        let long = Path::new("/System/Volumes/Data").join(real.strip_prefix("/").unwrap());
        let mut watch = None;
        let told = told(|tell| watch = Some(Watch::new(&long, tell).unwrap()));
        settle(&told);
        dir.write("new", "");
        told.recv_timeout(SOON).expect("a new file");
        drop(watch);
    }

    #[test]
    fn a_call_may_drop_its_own_watch() {
        use std::sync::mpsc::RecvTimeoutError::Disconnected;
        use std::sync::{Arc, Mutex};
        let dir = Scratch::new();
        let own = Arc::new(Mutex::new(None));
        let mine = own.clone();
        let told = told(|tell| {
            let changed = move || {
                tell();
                drop(mine.lock().unwrap().take());
            };
            *own.lock().unwrap() = Some(Watch::new(&dir.0, changed).unwrap());
        });
        dir.write("new", "");
        told.recv_timeout(SOON).expect("a new file");
        // What was told of goes with the watch, and `tell` with it.
        while told.recv_timeout(SOON).is_ok() {}
        assert_eq!(told.recv_timeout(SOON), Err(Disconnected));
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "makes a disk image and mounts it, where the Finder does not show it"]
    fn a_disk_that_is_taken_out_is_told() {
        let dir = Scratch::new();
        let (image, disk) = (dir.0.join("disk.dmg"), dir.0.join("disk"));
        let (image, at) = (image.to_str().unwrap(), disk.to_str().unwrap());
        let hdiutil = |args: &[&str]| {
            let done = std::process::Command::new("hdiutil").args(args).output().unwrap();
            assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        };
        hdiutil(&["create", "-size", "4m", "-fs", "HFS+", "-volname", "watched", image]);
        hdiutil(&["attach", "-nobrowse", "-mountpoint", at, image]);
        std::fs::create_dir_all(disk.join("in/deeper")).unwrap();
        let mut watch = None;
        let told = told(|tell| watch = Some(Watch::new(&disk.join("in/deeper"), tell).unwrap()));
        settle(&told);
        // The watch does not keep it in.
        hdiutil(&["detach", at]);
        told.recv_timeout(SOON).expect("the disk went");
        drop(watch);
    }

    #[test]
    fn the_way_for_other_systems_tells_of_new_files() {
        let dir = Scratch::new();
        let mut watch = None;
        let told = told(|tell| watch = Some(polling::Watch::new(&dir.0, tell).unwrap()));
        dir.write("new", "");
        told.recv_timeout(SOON).expect("a new file");
        drop(watch);
    }

    #[cfg(unix)]
    #[test]
    fn the_way_for_other_systems_tells_of_a_file_that_came_in_the_same_step_of_the_clock() {
        let dir = Scratch::new();
        let folder = std::fs::File::open(&dir.0).unwrap();
        let mut watch = None;
        let told = told(|tell| {
            let now = std::time::SystemTime::now();
            folder.set_modified(now).unwrap();
            watch = Some(polling::Watch::new(&dir.0, tell).unwrap());
            dir.write("new", "");
            folder.set_modified(now).unwrap();
        });
        told.recv_timeout(SOON).expect("a new file");
        settle(&told);
        assert!(told.recv_timeout(Duration::from_secs(2)).is_err(), "it is told once");
        drop(watch);
    }

    #[test]
    fn a_folder_that_is_not_there_cannot_be_watched() {
        let dir = Scratch::new();
        assert!(Watch::new(&dir.0.join("gone"), || {}).is_err());
    }
}
