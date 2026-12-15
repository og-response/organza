//! Grand Central Dispatch: the counting semaphore and the main queue.

use std::ffi::c_void;
use std::marker::{PhantomData, PhantomPinned};
use std::ptr::NonNull;

use super::rc::{Counted, Retained};
use super::runtime::called_by_system;

// Dispatch is in libSystem, which every program links.
unsafe extern "C-unwind" {
    static _dispatch_main_q: Queue;
    fn dispatch_async_f(queue: *const Queue, context: *mut c_void, work: extern "C-unwind" fn(*mut c_void));
    fn dispatch_semaphore_create(value: isize) -> *mut Semaphore;
    fn dispatch_semaphore_wait(semaphore: *const Semaphore, timeout: u64) -> isize;
    fn dispatch_semaphore_signal(semaphore: *const Semaphore) -> isize;
    fn dispatch_retain(object: *mut c_void);
    fn dispatch_release(object: *mut c_void);
}

/// `DISPATCH_TIME_FOREVER`.
pub(super) const FOREVER: u64 = !0;

/// `dispatch_queue_s`, which only Dispatch looks into.
#[repr(C)]
struct Queue {
    bytes: [u8; 0],
    rules: PhantomData<PhantomPinned>,
}

/// A counting semaphore, for any thread.
#[repr(C)]
pub struct Semaphore {
    bytes: [u8; 0],
    rules: PhantomData<(*mut u8, PhantomPinned)>,
}

// SAFETY: a semaphore is made to be used from many threads at once.
unsafe impl Send for Semaphore {}
// SAFETY: as above.
unsafe impl Sync for Semaphore {}

// SAFETY: the two functions are Dispatch's own pair.
unsafe impl Counted for Semaphore {
    unsafe fn retain(this: NonNull<Self>) {
        // SAFETY: the caller has a live semaphore.
        unsafe { dispatch_retain(this.as_ptr().cast()) };
    }

    unsafe fn release(this: NonNull<Self>) {
        // SAFETY: the caller gives up a reference it owns.
        unsafe { dispatch_release(this.as_ptr().cast()) };
    }
}

impl Semaphore {
    /// A semaphore that lets `count` callers of [`Semaphore::wait`] through. It
    /// must be signalled as often as it was waited on before it goes.
    pub fn new(count: u8) -> Retained<Semaphore> {
        // SAFETY: the count is not negative. The answer is owned.
        unsafe { Retained::from_owned(dispatch_semaphore_create(isize::from(count))) }
            .expect("no memory for a semaphore")
    }

    /// Takes one, or waits until there is one.
    pub fn wait(&self) {
        // SAFETY: the semaphore is live.
        unsafe { dispatch_semaphore_wait(self, FOREVER) };
    }

    /// Takes one if there is one now. Returns whether it did.
    #[cfg(test)]
    pub fn try_wait(&self) -> bool {
        // SAFETY: the semaphore is live. A time of 0 is now.
        unsafe { dispatch_semaphore_wait(self, 0) == 0 }
    }

    /// Gives one back, and wakes a caller that waits.
    pub fn signal(&self) {
        // SAFETY: the semaphore is live.
        unsafe { dispatch_semaphore_signal(self) };
    }
}

/// Runs `work` on the main thread after the current event, from any thread. A
/// panic in it ends the process. A closure that captures nothing, as a function
/// is, takes no memory.
pub fn on_main_queue<F: FnOnce() + Send + 'static>(work: F) {
    extern "C-unwind" fn run<F: FnOnce()>(context: *mut c_void) {
        called_by_system(|| {
            // SAFETY: the context is the box below, and the queue runs its work once.
            let work = unsafe { Box::from_raw(context.cast::<F>()) };
            work();
        });
    }
    // SAFETY: the main queue is always there, and `run` takes the box over.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, Box::into_raw(Box::new(work)).cast(), run::<F>) };
}
