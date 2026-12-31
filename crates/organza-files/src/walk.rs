//! The walk of a copy on the systems whose own copies are of one file.

use std::fs::{self, Metadata};
use std::io::{self, ErrorKind};
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
#[cfg(any(windows, test))]
use std::sync::{PoisonError, atomic::AtomicUsize};
use std::thread::{self, Scope};

use crate::system;

/// The largest file that a lane takes. A larger one is copied by the walk itself, which says how far it is.
const SMALL: u64 = 1 << 20;
/// The most files that wait for a lane, and the most folders that wait for theirs. The walk goes no further ahead than that.
pub(crate) const AHEAD: usize = 1024;

/// The most files that go to a lane together. To wake it for each small file costs about as much as to copy the file.
const TOGETHER: usize = 16;

/// A copy that runs.
pub(crate) struct Job<'a> {
    told: &'a mut dyn FnMut(u64) -> bool,
    /// The bytes that are there, without those of the file that is on its way.
    done: u64,
    /// The bytes of the file that is on its way. All that belongs to it may be more.
    size: u64,
    stopped: bool,
}

impl<'a> Job<'a> {
    fn new(told: &'a mut dyn FnMut(u64) -> bool) -> Job<'a> {
        Job { told, done: 0, size: 0, stopped: false }
    }

    /// Says that `file` more bytes are there, and answers whether to go on.
    pub fn goes_on(&mut self, file: u64) -> bool {
        self.stopped = self.stopped || !(self.told)(self.done + file.min(self.size));
        !self.stopped
    }

    /// Copies a file, and counts it once it is there.
    fn copy(&mut self, file: &File) -> io::Result<()> {
        self.size = file.facts.len();
        let copied = system::copy_file(&file.from, &file.to, &file.facts, self);
        if !self.stopped {
            copied.map_err(|error| named(&file.from, error))?;
            self.done += file.facts.len();
        }
        if self.goes_on(0) { Ok(()) } else { Err(ErrorKind::Interrupted.into()) }
    }
}

/// A file or a folder on its way.
struct File {
    from: PathBuf,
    to: PathBuf,
    facts: Metadata,
}

/// Copies the tree at `from` to `to`, where nothing is.
pub(crate) fn copy(from: &Path, to: &Path, told: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    let facts = fs::symlink_metadata(from).map_err(|error| named(from, error))?;
    let lanes = if facts.is_dir() { system::lanes(from, to) } else { 1 };
    copy_in(lanes, File { from: from.into(), to: to.into(), facts }, told)
}

/// Copies the tree with so many small files at a time.
fn copy_in(lanes: usize, tree: File, told: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    let ended = AtomicBool::new(false);
    thread::scope(|scope| {
        let lanes = if lanes > 1 { Lanes::open(scope, lanes, &ended) } else { None };
        let mut walk = Walk { job: Job::new(told), lanes, folders: Vec::new() };
        let copied = walk.take(tree).and_then(|()| walk.finish());
        // The lanes still have files after an error. Nobody needs these any more.
        ended.store(true, Ordering::Relaxed);
        copied
    })
}

struct Walk<'a> {
    job: Job<'a>,
    lanes: Option<Lanes>,
    /// The folders whose files may not all be there yet, each after those in it.
    folders: Vec<File>,
}

impl Walk<'_> {
    fn take(&mut self, file: File) -> io::Result<()> {
        let File { from, to, facts } = &file;
        if facts.is_dir() {
            let files = fs::read_dir(from).map_err(|error| named(from, error))?;
            system::make_folder(from, to).map_err(|error| named(from, error))?;
            for inner in files {
                let inner = inner.map_err(|error| named(from, error))?;
                let (from, to) = (inner.path(), to.join(inner.file_name()));
                let facts = inner.metadata().map_err(|error| named(&from, error))?;
                self.take(File { from, to, facts })?;
            }
            // Last, since what is put into a folder changes its time, and it may be one that takes nothing in.
            match self.lanes {
                Some(_) => {
                    self.folders.push(file);
                    // So a tree of any size takes no more memory than so many folders.
                    if self.folders.len() == AHEAD {
                        self.finish()?;
                    }
                }
                None => keep_facts(&file)?,
            }
        } else if facts.is_symlink() {
            system::copy_link(from, to, facts).map_err(|error| named(from, error))?;
        } else if !facts.is_file() {
            return Err(named(from, io::Error::other("a pipe, a socket or a device cannot be copied")));
        } else if let Some(lanes) = self.lanes.as_mut().filter(|_| facts.len() <= SMALL) {
            lanes.give(file);
        } else {
            self.job.copy(&file)?;
        }
        self.hear(AHEAD)
    }

    /// Hears of the files that the lanes have copied, and waits until no more than `left` are with them.
    fn hear(&mut self, left: usize) -> io::Result<()> {
        if let Some(lanes) = &mut self.lanes {
            while let Some(copied) = lanes.next(left) {
                self.job.done += copied?.bytes;
                self.job.size = 0;
                if !self.job.goes_on(0) {
                    break;
                }
            }
        }
        self.job.size = 0;
        if self.job.goes_on(0) { Ok(()) } else { Err(ErrorKind::Interrupted.into()) }
    }

    /// Waits for the lanes, and gives the folders that are whole by then their facts.
    fn finish(&mut self) -> io::Result<()> {
        self.hear(0)?;
        self.folders.drain(..).try_for_each(|folder| keep_facts(&folder))
    }
}

fn keep_facts(folder: &File) -> io::Result<()> {
    system::copy_facts(&folder.from, &folder.to, &folder.facts).map_err(|error| named(&folder.from, error))
}

/// Threads that copy small files side by side. They end when this goes.
struct Lanes {
    files: Sender<Vec<File>>,
    copied: Receiver<io::Result<Copied>>,
    /// Those that go to a lane next, and their bytes.
    next: Vec<File>,
    size: u64,
    /// How many files are with them.
    out: usize,
}

struct Copied {
    files: usize,
    bytes: u64,
}

impl Lanes {
    /// None when the system gives no thread.
    fn open<'s>(scope: &'s Scope<'s, '_>, count: usize, ended: &'s AtomicBool) -> Option<Lanes> {
        let ((files, given), (tell, copied)) = (channel(), channel());
        let given = Arc::new(Mutex::new(given));
        let open = |_: &usize| {
            let (given, tell) = (given.clone(), tell.clone());
            let lane = move || {
                while let Some(files) = take(&given).filter(|_| !ended.load(Ordering::Relaxed)) {
                    // The walk waits for word of all files, also of one that ended in a panic.
                    let copied = catch_unwind(AssertUnwindSafe(|| copy_all(&files, ended)))
                        .unwrap_or_else(|_| Err(io::Error::other("the copy broke off")));
                    if tell.send(copied).is_err() {
                        return;
                    }
                }
            };
            thread::Builder::new().spawn_scoped(scope, lane).is_ok()
        };
        let opened = (0..count).filter(open).count();
        (opened > 0).then_some(Lanes { files, copied, next: Vec::new(), size: 0, out: 0 })
    }

    fn give(&mut self, file: File) {
        self.size += file.facts.len();
        self.next.push(file);
        if self.next.len() == TOGETHER || self.size >= SMALL {
            self.send();
        }
    }

    fn send(&mut self) {
        let files = mem::take(&mut self.next);
        self.size = 0;
        self.out += files.len();
        // The lanes take files until the sender goes, so they are received.
        let _ = self.files.send(files);
    }

    /// The next files that are copied, if there are some or if more than `left` are not.
    fn next(&mut self, left: usize) -> Option<io::Result<Copied>> {
        if self.out + self.next.len() > left && !self.next.is_empty() {
            self.send();
        }
        let copied = match self.out > left {
            true => self.copied.recv().ok(),
            false => self.copied.try_recv().ok(),
        }?;
        self.out -= copied.as_ref().map_or(0, |copied| copied.files);
        Some(copied)
    }
}

fn copy_all(files: &[File], ended: &AtomicBool) -> io::Result<Copied> {
    let mut goes_on = |_| !ended.load(Ordering::Relaxed);
    let mut job = Job::new(&mut goes_on);
    files.iter().try_for_each(|file| job.copy(file))?;
    Ok(Copied { files: files.len(), bytes: job.done })
}

/// Does the work with each of the items, so many at a time, and gives the first error. After one it begins no more.
#[cfg(any(windows, test))]
pub(crate) fn side_by_side<T: Sync>(
    lanes: usize,
    items: &[T],
    work: impl Fn(&T) -> io::Result<()> + Sync,
) -> io::Result<()> {
    let (next, first) = (AtomicUsize::new(0), Mutex::new(Ok(())));
    let lane = || {
        while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
            if let Err(error) = work(item) {
                next.store(items.len(), Ordering::Relaxed);
                let mut first = first.lock().unwrap_or_else(PoisonError::into_inner);
                if first.is_ok() {
                    *first = Err(error);
                }
            }
        }
    };
    thread::scope(|scope| {
        for _ in 1..lanes.min(items.len()) {
            // This thread does it all when the system gives no other.
            let _ = thread::Builder::new().spawn_scoped(scope, lane);
        }
        lane();
    });
    first.into_inner().unwrap_or_else(PoisonError::into_inner)
}

fn take(files: &Mutex<Receiver<Vec<File>>>) -> Option<Vec<File>> {
    files.lock().ok()?.recv().ok()
}

fn named(path: &Path, error: io::Error) -> io::Error {
    let name = path.file_name().unwrap_or_default().display();
    match error.kind() {
        // Such as "a" and "A". It is not the name of the whole copy that is taken.
        ErrorKind::AlreadyExists => io::Error::other(format!("{name}: the disk has another file by that name")),
        kind => io::Error::new(kind, format!("{name}: {error}")),
    }
}

/// The system writes no files for itself among those of the user.
pub(crate) const LOOK: &str = "";

/// Every disk keeps the attributes of a file with the file, or has none.
pub(crate) fn keeps_attributes(_path: &Path) -> bool {
    true
}

/// So no file holds those of another one.
pub(crate) fn beside(_path: &Path) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::list::tests::Scratch;

    const LANES: usize = 4;

    /// A tree with more small files than may wait, two large ones and an empty folder.
    fn tree(dir: &Scratch) -> File {
        let from = dir.0.join("tree");
        fs::create_dir_all(from.join("empty")).unwrap();
        for folder in 0..12 {
            let folder = from.join(folder.to_string());
            fs::create_dir(&folder).unwrap();
            for file in 0..100 {
                fs::write(folder.join(file.to_string()), format!("{file} in {}", folder.display())).unwrap();
            }
        }
        for large in ["0/large", "large"] {
            fs::write(from.join(large), vec![7; SMALL as usize + 1]).unwrap();
        }
        let facts = fs::symlink_metadata(&from).unwrap();
        File { to: dir.0.join("copy"), from, facts }
    }

    fn set_date(path: &Path, date: SystemTime) {
        let mut how = fs::File::options();
        #[cfg(unix)]
        how.read(true);
        // Only with this flag a folder can be opened.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::custom_flags(how.write(true), 0x0200_0000);
        how.open(path).unwrap().set_modified(date).unwrap();
    }

    fn files(tree: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let (mut found, mut open) = (Vec::new(), vec![tree.to_path_buf()]);
        while let Some(path) = open.pop() {
            let under = path.strip_prefix(tree).unwrap().to_path_buf();
            if path.is_dir() {
                open.extend(fs::read_dir(&path).unwrap().map(|file| file.unwrap().path()));
                found.push((under, Vec::new()));
            } else {
                found.push((under, fs::read(&path).unwrap()));
            }
        }
        found.sort();
        found
    }

    #[test]
    fn files_that_are_copied_side_by_side_are_all_there_with_the_dates_of_their_folders() {
        let dir = Scratch::new();
        let tree = tree(&dir);
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        for path in [tree.from.join("3"), tree.from.join("3/5")] {
            set_date(&path, old);
        }
        let (from, to) = (tree.from.clone(), tree.to.clone());
        let mut told = Vec::new();
        copy_in(LANES, tree, &mut |bytes| {
            told.push(bytes);
            true
        })
        .unwrap();
        let there = files(&to);
        assert_eq!(there, files(&from));
        let size: usize = there.iter().map(|(_, bytes)| bytes.len()).sum();
        assert!(told.is_sorted() && told.last() == Some(&(size as u64)));
        for path in [to.join("3"), to.join("3/5")] {
            assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), old);
        }
    }

    #[test]
    fn a_tree_with_more_folders_than_may_wait_keeps_all_their_dates() {
        let dir = Scratch::new();
        let (from, to) = (dir.0.join("tree"), dir.0.join("copy"));
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        for folder in 0..AHEAD / 2 {
            let folder = from.join(folder.to_string());
            for inner in ["a", "b"] {
                fs::create_dir_all(folder.join(inner)).unwrap();
                fs::write(folder.join(inner).join("file"), inner).unwrap();
                set_date(&folder.join(inner), old);
            }
            set_date(&folder, old);
        }
        set_date(&from, old);
        let facts = fs::symlink_metadata(&from).unwrap();
        copy_in(LANES, File { from: from.clone(), to: to.clone(), facts }, &mut |_| true).unwrap();
        let there = files(&to);
        assert_eq!(there, files(&from));
        for (path, _) in there.iter().filter(|(path, _)| !path.ends_with("file")) {
            assert_eq!(fs::metadata(to.join(path)).unwrap().modified().unwrap(), old, "{}", path.display());
        }
    }

    #[test]
    fn a_stop_ends_all_lanes() {
        let dir = Scratch::new();
        let tree = tree(&dir);
        for last in [1, 50, 1100] {
            let mut asked = 0;
            let mut goes_on = |_| {
                asked += 1;
                asked < last
            };
            let (from, to) = (tree.from.clone(), tree.to.clone());
            let facts = tree.facts.clone();
            let stopped = copy_in(LANES, File { from, to, facts }, &mut goes_on).unwrap_err();
            assert_eq!(stopped.kind(), ErrorKind::Interrupted);
            assert_eq!(asked, last, "nobody is asked again");
            fs::remove_dir_all(dir.0.join("copy")).unwrap();
        }
    }

    #[test]
    fn a_file_that_a_lane_cannot_copy_ends_the_copy_with_its_name() {
        let dir = Scratch::new();
        let tree = tree(&dir);
        let folders: Vec<_> = (0..12).map(|folder| tree.to.join(folder.to_string())).collect();
        // It asks after each file, so only the first one of a folder can be there already.
        let failed = copy_in(LANES, tree, &mut |_| {
            for folder in folders.iter().filter(|folder| folder.exists()) {
                for file in 0..100 {
                    let _ = fs::File::create_new(folder.join(file.to_string()));
                }
            }
            true
        });
        let error = failed.unwrap_err().to_string();
        assert!(error.ends_with(": the disk has another file by that name"), "{error}");
    }

    #[test]
    fn work_side_by_side_is_done_with_each_item_or_ends_with_the_first_error() {
        let items: Vec<usize> = (0..500).collect();
        for lanes in [1, LANES] {
            let sum = AtomicUsize::new(0);
            let add = |item: &usize| {
                sum.fetch_add(*item, Ordering::Relaxed);
                Ok(())
            };
            side_by_side(lanes, &items, add).unwrap();
            assert_eq!(sum.into_inner(), 499 * 250);
            let done = AtomicUsize::new(0);
            let fail = |_: &usize| match done.fetch_add(1, Ordering::Relaxed) {
                10.. => Err(io::Error::other("full")),
                _ => Ok(()),
            };
            assert_eq!(side_by_side(lanes, &items, fail).unwrap_err().to_string(), "full");
            assert!(done.into_inner() < 11 + lanes);
        }
        side_by_side(LANES, &[] as &[usize], |_| Ok(())).unwrap();
    }
}
