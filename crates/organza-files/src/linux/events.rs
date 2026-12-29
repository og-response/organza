//! `inotify`: the system tells what happened in a folder. A thread waits for it, and for the end of the watch.

use std::ffi::c_int;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;
use std::time::Duration;

use super::sys::*;

/// The least time between two calls.
const PAUSE: Duration = Duration::from_millis(200);

/// A folder that is watched, of which nobody is told yet.
pub(crate) struct Watch(File);

/// The thread ends when this goes.
pub(crate) struct Running {
    _alive: UnixStream,
}

impl Watch {
    /// Watches the folder at `path`, which has to be its real path.
    pub(crate) fn new(path: &Path) -> io::Result<Watch> {
        if is_elsewhere(path)? {
            return Err(io::ErrorKind::Unsupported.into());
        }
        // SAFETY: the answer is a file of this program, or no file.
        let events = unsafe { File::from_raw_fd(done(inotify_init1(IN_CLOEXEC | IN_NONBLOCK))? as c_int) };
        add(&events, path, IN_CHANGES | IN_GONE)?;
        for above in path.ancestors().skip(1).filter(|above| above.parent().is_some()) {
            // One that may not be read cannot be watched, and all else is told without it.
            let _ = add(&events, above, IN_GONE);
        }
        Ok(Watch(events))
    }

    /// Calls `changed` from now on.
    pub(crate) fn start(self, changed: Box<dyn Fn() + Send>) -> io::Result<Running> {
        let (alive, ended) = UnixStream::pair()?;
        let mut events = self.0;
        thread::Builder::new().name("organza-files".into()).spawn(move || {
            let mut some = [0; 4096];
            while let Ok(false) = wait(ended.as_raw_fd(), Some(events.as_raw_fd()), None) {
                // Only what was asked for is told, so it does not matter what it is.
                while events.read(&mut some).is_ok_and(|length| length > 0) {}
                changed();
                if !matches!(wait(ended.as_raw_fd(), None, Some(PAUSE)), Ok(false)) {
                    return;
                }
            }
        })?;
        Ok(Running { _alive: alive })
    }
}

/// Whether the disk is that of another computer or of a program, which change it without the kernel, so that it could
/// tell of no change but those from here.
fn is_elsewhere(path: &Path) -> io::Result<bool> {
    /// NFS, SMB three times, Ceph, AFS, 9P as Windows uses it for its own disks, and FUSE.
    const KINDS: [u32; 8] =
        [0x6969, 0x517b, 0xff53_4d42, 0xfe53_4d42, 0x00c3_6400, 0x5346_414f, 0x0102_1997, 0x6573_5546];
    let (path, mut disk) = (c_path(path)?, Disk::default());
    // SAFETY: the path is a text with a 0 at its end, and there is more room than the struct of any processor takes.
    done(unsafe { statfs(path.as_ptr(), &mut disk) })?;
    Ok(KINDS.contains(&(disk.kind as u32)))
}

fn add(events: &File, path: &Path, what: u32) -> io::Result<()> {
    let path = c_path(path)?;
    // SAFETY: the file is open, and the path is a text with a 0 at its end.
    done(unsafe { inotify_add_watch(events.as_raw_fd(), path.as_ptr(), what | IN_FOLDER) }).map(drop)
}

/// Sleeps until `ended` ends, `other` has something, or the time is over. Returns whether it is the end.
fn wait(ended: RawFd, other: Option<RawFd>, longest: Option<Duration>) -> io::Result<bool> {
    let watched = |file| Poll { file, wanted: POLLIN, came: 0 };
    // A file below zero is passed over.
    let mut files = [watched(ended), watched(other.unwrap_or(-1))];
    let longest = longest.map_or(-1, |longest| longest.as_millis() as c_int);
    loop {
        // SAFETY: there are two of them.
        match done(unsafe { poll(files.as_mut_ptr(), 2, longest) }) {
            Ok(_) => return Ok(files[0].came != 0),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}
