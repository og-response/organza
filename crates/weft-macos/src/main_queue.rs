//! Work for the main thread: [`crate::on_main`] queues a closure from any
//! thread, and the main thread runs the queue in order with the window's Ui.
//! The decision of what to do with each job is a plain function, tested
//! without a window.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use weft::Ui;

/// A closure for the window's Ui, run on the main thread.
pub type Job = Box<dyn FnOnce(&mut Ui) + Send>;

/// Where the window stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// `run` has not made the window yet.
    Pending,
    Open,
    Closed,
}

/// What to do with the next job.
#[derive(Debug, PartialEq, Eq)]
pub enum Turn {
    /// Run it now.
    Run,
    /// Keep it for later: the window is not there yet.
    Wait,
    /// Post the drain again: the window's state is borrowed by an event or a frame.
    PostAgain,
    /// Drop it: the window has closed.
    Drop,
}

/// What to do with a job, given the window and whether its state is borrowed.
pub fn turn(window: Window, busy: bool) -> Turn {
    match window {
        Window::Pending => Turn::Wait,
        Window::Closed => Turn::Drop,
        Window::Open if busy => Turn::PostAgain,
        Window::Open => Turn::Run,
    }
}

/// The jobs in the order they were queued.
static JOBS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());

/// The queue's lock. A panic in a job leaves the queue usable.
fn jobs() -> MutexGuard<'static, VecDeque<Job>> {
    JOBS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Queues `job` and asks the main thread to run the queue.
pub fn push(job: Job) {
    jobs().push_back(job);
    schedule();
}

/// Asks the main thread to run the queue after the current event.
pub fn schedule() {
    dispatch2::DispatchQueue::main().exec_async(crate::view::drain_main_queue);
}

pub fn pop() -> Option<Job> {
    jobs().pop_front()
}

/// Puts a job back at the front, so it is the next one out.
pub fn put_back(job: Job) {
    jobs().push_front(job);
}

pub fn clear() {
    jobs().clear();
}

pub fn len() -> usize {
    jobs().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_waits_until_the_window_exists_and_is_dropped_after_it_closes() {
        assert_eq!(turn(Window::Pending, false), Turn::Wait);
        assert_eq!(turn(Window::Closed, false), Turn::Drop);
        assert_eq!(turn(Window::Closed, true), Turn::Drop);
    }

    #[test]
    fn an_open_window_runs_the_job_unless_its_state_is_busy() {
        assert_eq!(turn(Window::Open, false), Turn::Run);
    }

    #[test]
    fn a_job_that_finds_the_state_busy_is_posted_again_and_not_lost() {
        assert_eq!(turn(Window::Open, true), Turn::PostAgain);
    }

    #[test]
    fn jobs_come_out_in_the_order_they_went_in_and_a_held_job_goes_back_to_the_front() {
        let mut queue = VecDeque::new();
        for n in 1..=3 {
            queue.push_back(n);
        }
        let first = queue.pop_front().expect("a first job");
        queue.push_front(first);
        let mut seen = Vec::new();
        while let Some(job) = queue.pop_front() {
            seen.push(job);
        }
        assert_eq!(seen, vec![1, 2, 3]);
    }

    #[test]
    fn clearing_the_queue_drops_every_job() {
        let mut queue = VecDeque::new();
        queue.push_back(1);
        queue.clear();
        assert!(queue.pop_front().is_none());
    }
}
