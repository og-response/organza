//! The closures that `on_main` queues for the window's thread. They run in
//! order, on the window's Ui, when the window next turns. A closure queued
//! before the window exists waits for it.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use organza::Ui;

/// A closure for the window's Ui.
pub type Job = Box<dyn FnOnce(&mut Ui) + Send>;

/// Wakes the loop of the window's thread, from any thread.
type Wake = Arc<dyn Fn() + Send + Sync>;

/// The queued closures, and what wakes the window's loop.
struct Queue {
    jobs: VecDeque<Job>,
    wake: Option<Wake>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue { jobs: VecDeque::new(), wake: None });

fn lock() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Queues `job` and wakes the window's loop, when there is one.
pub fn push(job: Job) {
    let wake = {
        let mut queue = lock();
        queue.jobs.push_back(job);
        queue.wake.clone()
    };
    if let Some(wake) = wake {
        wake();
    }
}

/// Every closure queued so far, oldest first. A closure queued after this
/// call waits for the next one, so a closure that queues one does not loop.
pub fn take_all() -> Vec<Job> {
    lock().jobs.drain(..).collect()
}

/// Whether closures are waiting to be taken.
pub fn pending() -> bool {
    !lock().jobs.is_empty()
}

/// Gives the queue what wakes the window's loop. It is called from the thread
/// that queues a closure, after the closure is queued.
pub fn attach(wake: impl Fn() + Send + Sync + 'static) {
    lock().wake = Some(Arc::new(wake));
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;

    /// One test, because the queue is shared by every test of the process.
    #[test]
    fn closures_run_in_order_and_a_closure_queued_by_one_waits_for_the_next_take() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        for n in 1..=2 {
            let seen = seen.clone();
            push(Box::new(move |_: &mut Ui| seen.lock().expect("lock").push(n.to_string())));
        }
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div().size_full());
        let inner = seen.clone();
        let mut batch = take_all();
        assert_eq!(batch.len(), 2);
        for job in batch.drain(..) {
            job(&mut ui);
        }
        assert_eq!(*seen.lock().expect("lock"), vec!["1", "2"]);
        push(Box::new(move |_: &mut Ui| {
            let queued = inner.clone();
            push(Box::new(move |_: &mut Ui| queued.lock().expect("lock").push("second".into())));
            inner.lock().expect("lock").push("first".into());
        }));
        let batch = take_all();
        assert_eq!(batch.len(), 1);
        for job in batch {
            job(&mut ui);
        }
        assert!(pending(), "the closure queued by the closure waits");
        assert_eq!(*seen.lock().expect("lock"), vec!["1", "2", "first"]);
        for job in take_all() {
            job(&mut ui);
        }
        assert_eq!(*seen.lock().expect("lock"), vec!["1", "2", "first", "second"]);
        assert!(!pending());
    }
}
