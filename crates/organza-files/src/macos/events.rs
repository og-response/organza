//! `FSEvents`: the system tells which folders something changed in. It is the
//! one way to hear that a file in a folder was written to without holding
//! every file open. A source of the kind `vnode` tells when the folder itself
//! goes, since `FSEvents` says nothing when its disk is taken out.

use std::ffi::{CStr, c_char, c_void};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use super::sys::*;

/// The least time between two calls, in seconds.
const PAUSE: f64 = 0.2;

pub(crate) struct Watch {
    /// The stream and the source call on this queue, one call at a time.
    queue: *mut c_void,
    /// It belongs to the queue once the watch is dropped.
    stream: *mut Stream,
}

// SAFETY: queues may be used from any thread, and the stream is touched only
// at the start and, on the queue, at the end.
unsafe impl Send for Watch {}

struct Stream {
    system: *mut c_void,
    /// The source that tells when the folder goes.
    gone: *mut c_void,
    path: PathBuf,
    changed: Box<dyn Fn() + Send>,
    /// The folder, open for the source until that has ended.
    _folder: File,
}

impl Watch {
    /// Watches the folder at `path`, which has to be its real path.
    pub(crate) fn new(path: &Path, changed: Box<dyn Fn() + Send>) -> io::Result<Watch> {
        let failed = || io::Error::other("the system does not tell of changes");
        let bytes = path.as_os_str().as_encoded_bytes();
        let folder = File::options().read(true).custom_flags(O_EVTONLY).open(path)?;
        let handle = folder.as_raw_fd() as usize;
        // SAFETY: each object made here is released once: the text and the list
        // when the stream holds them, the queue, the source and the stream by
        // `Drop`, which runs on every way out once there is a `Watch`.
        unsafe {
            let queue = dispatch_queue_create(c"organza-files".as_ptr(), null());
            let gone = dispatch_source_create(&raw const _dispatch_source_type_vnode, handle, VNODE_GONE, queue);
            if gone.is_null() {
                dispatch_release(queue);
                return Err(failed());
            }
            let stream = Stream { system: null_mut(), gone, path: path.into(), changed, _folder: folder };
            let stream = Box::into_raw(Box::new(stream));
            let watch = Watch { queue, stream };
            dispatch_set_context(gone, stream.cast());
            dispatch_source_set_event_handler_f(gone, went);
            dispatch_source_set_cancel_handler_f(gone, free);
            dispatch_resume(gone);
            let text = CFStringCreateWithBytes(null(), bytes.as_ptr(), bytes.len() as isize, UTF8, 0);
            if text.is_null() {
                return Err(failed());
            }
            let paths = CFArrayCreate(null(), &text, 1, &raw const kCFTypeArrayCallBacks);
            let info = stream.cast();
            let context = FSEventStreamContext { version: 0, info, retain: null(), release: null(), describe: null() };
            let flags = CREATE_FLAG_NO_DEFER | CREATE_FLAG_WATCH_ROOT;
            let system = FSEventStreamCreate(null(), happened, &context, paths, EVENT_ID_SINCE_NOW, PAUSE, flags);
            CFRelease(paths);
            CFRelease(text);
            if system.is_null() {
                return Err(failed());
            }
            (*stream).system = system;
            FSEventStreamSetDispatchQueue(system, queue);
            if FSEventStreamStart(system) == 0 {
                return Err(failed());
            }
            Ok(watch)
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // On the queue, so that it waits for a call that is running, and a
        // call may drop its own watch.
        // SAFETY: the stream belongs to `end` from here on, and the queue lives until its last work is done.
        unsafe {
            dispatch_async_f(self.queue, self.stream.cast(), end);
            dispatch_release(self.queue);
        }
    }
}

/// Ends a stream and its source, on their queue.
extern "C" fn end(stream: *mut c_void) {
    // SAFETY: the stream lives until `free`, which the queue runs after this.
    unsafe {
        let stream = &*stream.cast::<Stream>();
        if !stream.system.is_null() {
            FSEventStreamStop(stream.system);
            FSEventStreamInvalidate(stream.system);
            FSEventStreamRelease(stream.system);
        }
        dispatch_source_cancel(stream.gone);
        dispatch_release(stream.gone);
    }
}

/// Frees a stream once its source has ended, and closes the folder with it.
extern "C" fn free(stream: *mut c_void) {
    // SAFETY: `Watch` gave its box away, and no call of the stream or the source follows.
    drop(unsafe { Box::from_raw(stream.cast::<Stream>()) });
}

/// The folder itself went: it was removed or renamed, or its disk is gone.
extern "C" fn went(stream: *mut c_void) {
    // SAFETY: the stream lives until `free`. This may run while `Watch::new` still fills in `system`, so only
    // `changed` is borrowed.
    let changed = unsafe { &(*stream.cast::<Stream>()).changed };
    changed();
}

/// The path of a folder as the system tells it: without the disk that the user's files are on, and without a `/` at
/// its end.
fn plain(path: &[u8]) -> &[u8] {
    let path = path.strip_suffix(b"/").unwrap_or(path);
    path.strip_prefix(b"/System/Volumes/Data").unwrap_or(path)
}

/// Something changed in the folders at `paths`, or below them where the flags say so.
extern "C" fn happened(
    _: *const c_void,
    stream: *const c_void,
    count: usize,
    paths: *const *const c_char,
    flags: *const u32,
    _: *const u64,
) {
    // SAFETY: the stream lives until `free`, which waits for this call, and the
    // system gives `count` paths and flags.
    let (stream, paths, flags) = unsafe {
        (&*stream.cast::<Stream>(), std::slice::from_raw_parts(paths, count), std::slice::from_raw_parts(flags, count))
    };
    let folder = plain(stream.path.as_os_str().as_encoded_bytes());
    let mine = |(&path, &flags): (&*const c_char, &u32)| {
        // SAFETY: as above, each path is a text with a 0 at its end.
        let path = unsafe { CStr::from_ptr(path) }.to_bytes();
        flags & EVENT_FLAGS_UNSURE != 0 || plain(path) == folder
    };
    if paths.iter().zip(flags).any(mine) {
        (stream.changed)();
    }
}
