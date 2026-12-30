//! The closures that other threads queue for the page of a window. They run in order, on the window's Ui, when the
//! window next turns. One that names no window is for the oldest one that is open, and waits for the first.

use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use organza::{Ui, WindowId};

/// A closure for the window's Ui.
pub type Job = Box<dyn FnOnce(&mut Ui) + Send>;

/// Wakes the loop of the windows' thread, from any thread.
type Wake = Arc<dyn Fn() + Send + Sync>;

/// The queued closures, the windows they are for, and what wakes the loop of those.
struct Queue {
    jobs: VecDeque<(Option<WindowId>, Job)>,
    /// The windows that are open, the oldest first.
    open: Vec<WindowId>,
    /// Those that were.
    closed: BTreeSet<WindowId>,
    wake: Option<Wake>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());

/// The queue of another copy of this code in the same program, which this one uses instead of its own.
static SHARED: OnceLock<Shared> = OnceLock::new();

/// The queue that the windows of the program take from. `organza-reload` hands it to the code that it loads, which has a
/// copy of this module.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct Shared(&'static Mutex<Queue>);

/// The queue in use.
#[doc(hidden)]
pub fn shared() -> Shared {
    SHARED.get().copied().unwrap_or(Shared(&QUEUE))
}

/// Uses the queue of another copy of this code from now on.
#[doc(hidden)]
pub fn share(other: Shared) {
    // Every copy gets the same one, so a second time changes nothing.
    let _ = SHARED.set(other);
}

impl Queue {
    const fn new() -> Queue {
        Queue { jobs: VecDeque::new(), open: Vec::new(), closed: BTreeSet::new(), wake: None }
    }

    /// Whether a window can still come for a closure that is for `window`.
    fn waits_for(&self, window: Option<WindowId>) -> bool {
        match window {
            Some(window) => !self.closed.contains(&window),
            None => !self.open.is_empty() || self.closed.is_empty(),
        }
    }

    /// Whether a closure for `to` runs on the page of `window`.
    fn is_for(&self, window: WindowId, to: Option<WindowId>) -> bool {
        to.or(self.open.first().copied()) == Some(window)
    }

    fn push(&mut self, to: Option<WindowId>, job: Job) {
        if self.waits_for(to) {
            self.jobs.push_back((to, job));
        }
    }

    fn take(&mut self, window: WindowId) -> Vec<Job> {
        let (taken, rest) = std::mem::take(&mut self.jobs).into_iter().partition(|(to, _)| self.is_for(window, *to));
        self.jobs = rest;
        VecDeque::into_iter(taken).map(|(_, job)| job).collect()
    }

    fn close(&mut self, window: WindowId) {
        self.open.retain(|open| *open != window);
        self.closed.insert(window);
        let jobs = std::mem::take(&mut self.jobs);
        self.jobs = jobs.into_iter().filter(|(to, _)| self.waits_for(*to)).collect();
    }
}

fn lock() -> MutexGuard<'static, Queue> {
    shared().0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Queues `job` for the oldest window and wakes the loop, when there is one. When all windows have closed, it is dropped.
pub fn push(job: Job) {
    push_all([(None, job)]);
}

/// Queues `job` for `window`. When that has closed, it is dropped.
pub fn push_to(window: WindowId, job: Job) {
    push_all([(Some(window), job)]);
}

/// Queues `job` for every window that is open.
pub fn push_to_each(job: impl Fn(&mut Ui) + Clone + Send + 'static) {
    let open = lock().open.clone();
    push_all(open.into_iter().map(|window| (Some(window), Box::new(job.clone()) as Job)));
}

fn push_all(jobs: impl IntoIterator<Item = (Option<WindowId>, Job)>) {
    let wake = {
        let mut queue = lock();
        jobs.into_iter().for_each(|(to, job)| queue.push(to, job));
        queue.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

/// Every closure for `window` queued so far, oldest first. A closure queued after this
/// call waits for the next one, so a closure that queues one does not loop.
pub fn take(window: WindowId) -> Vec<Job> {
    let mut queue = lock();
    if queue.jobs.is_empty() { Vec::new() } else { queue.take(window) }
}

/// Whether closures for `window` are waiting to be taken.
pub fn pending(window: WindowId) -> bool {
    let queue = lock();
    queue.jobs.iter().any(|(to, _)| queue.is_for(window, *to))
}

/// Whether a window is open.
#[doc(hidden)]
pub fn has_window() -> bool {
    !lock().open.is_empty()
}

/// Says that `window` is open and takes closures from now on.
pub fn open(window: WindowId) {
    let mut queue = lock();
    if !queue.open.contains(&window) {
        queue.open.push(window);
    }
}

/// Says that `window` closed, or never opened. The closures for it are dropped.
pub fn close(window: WindowId) {
    lock().close(window);
}

/// Gives the queue what wakes the loop of the windows. It is called from the thread
/// that queues a closure, after the closure is queued.
pub fn attach(wake: impl Fn() + Send + Sync + 'static) {
    lock().wake = Some(Arc::new(wake));
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;

    fn page() -> Ui {
        Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div().size_full())
    }

    /// One test, because the queue is shared by every test of the process.
    #[test]
    fn closures_run_in_order_and_a_closure_queued_by_one_waits_for_the_next_take() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut ui = page();
        let window = ui.window_id();
        for n in 1..=2 {
            let seen = seen.clone();
            push(Box::new(move |_: &mut Ui| seen.lock().expect("lock").push(n.to_string())));
        }
        assert!(!pending(window), "they wait for a window that is open");
        open(window);
        let batch = take(window);
        assert_eq!(batch.len(), 2);
        for job in batch {
            job(&mut ui);
        }
        assert_eq!(*seen.lock().expect("lock"), vec!["1", "2"]);
        let inner = seen.clone();
        push(Box::new(move |_: &mut Ui| {
            let queued = inner.clone();
            push(Box::new(move |_: &mut Ui| queued.lock().expect("lock").push("second".into())));
            inner.lock().expect("lock").push("first".into());
        }));
        let batch = take(window);
        assert_eq!(batch.len(), 1);
        for job in batch {
            job(&mut ui);
        }
        assert!(pending(window), "the closure queued by the closure waits");
        assert_eq!(*seen.lock().expect("lock"), vec!["1", "2", "first"]);
        for job in take(window) {
            job(&mut ui);
        }
        assert_eq!(*seen.lock().expect("lock"), vec!["1", "2", "first", "second"]);
        assert!(!pending(window));
    }

    #[test]
    fn each_window_takes_its_own_closures_and_the_oldest_those_for_none() {
        let mut queue = Queue::new();
        let [first, second, third] = [page(), page(), page()].map(|ui| ui.window_id());
        let nothing = || Box::new(|_: &mut Ui| {}) as Job;
        queue.push(Some(second), nothing());
        queue.open.extend([first, second]);
        queue.push(None, nothing());
        queue.push(Some(first), nothing());
        queue.push(Some(third), nothing());
        assert_eq!((queue.take(second).len(), queue.take(first).len()), (1, 2));

        // The oldest one closes, so the next is the oldest.
        queue.push(None, nothing());
        queue.push(Some(first), nothing());
        queue.close(first);
        queue.push(Some(first), nothing());
        assert_eq!((queue.take(first).len(), queue.take(second).len()), (0, 1));

        queue.close(second);
        queue.push(None, nothing());
        assert_eq!(queue.jobs.len(), 1, "only the one for the window that is still to open waits");
        queue.open.push(third);
        assert_eq!(queue.take(third).len(), 1);
    }
}
