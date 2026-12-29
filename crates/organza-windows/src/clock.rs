//! How the window's thread sleeps: until a message, until the window can take
//! another frame, or until a time, whichever comes first. While it sleeps it
//! uses no processor time.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::time::{Duration, Instant};

use crate::sys::Handle;
use crate::sys::win32::*;

/// The timer of a window's thread. The system's ordinary waits are up to 16
/// milliseconds late, which is four frames of a fast display.
pub(crate) struct Clock {
    timer: Option<OwnedHandle>,
}

impl Clock {
    pub(crate) fn new() -> Clock {
        // Windows before 10 1803 has only ordinary timers.
        let timer = [CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, 0].into_iter().find_map(|kind| {
            // SAFETY: the timer needs neither a name nor rights of its own.
            let made = unsafe { CreateWaitableTimerExW(ptr::null(), ptr::null(), kind, TIMER_ALL_ACCESS) };
            // SAFETY: the timer was just made, and nothing else owns it.
            (!made.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(made) })
        });
        Clock { timer }
    }

    /// Sleeps until a message waits, one of `signals` is given, or it is `until`.
    /// Returns the signal that was given, which takes it.
    pub(crate) fn sleep(&self, signals: [Option<Handle>; 2], until: Option<Instant>) -> Option<Handle> {
        let left = until.map(|at| at.saturating_duration_since(Instant::now()));
        let timer = left.and_then(|left| self.set(left));
        let handles: Vec<Handle> = signals.into_iter().flatten().chain(timer).collect();
        let milliseconds = match left {
            Some(left) if timer.is_none() => whole_milliseconds(left),
            _ => INFINITE,
        };
        // SAFETY: the handles are as many as told, and they stay open: the timer is
        // this clock's, and whoever gives a signal keeps it.
        let woken = unsafe {
            let count = handles.len() as u32;
            MsgWaitForMultipleObjectsEx(count, handles.as_ptr(), milliseconds, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        let given = handles.get(woken.wrapping_sub(WAIT_OBJECT_0) as usize).copied();
        given.filter(|given| signals.contains(&Some(*given)))
    }

    /// Sets the timer to go off after `left`, if there is one.
    fn set(&self, left: Duration) -> Option<Handle> {
        let timer = self.timer.as_ref()?.as_raw_handle();
        // A negative number counts from now, in tenths of a microsecond.
        let due = -i64::try_from(left.as_nanos() / 100).unwrap_or(i64::MAX);
        // SAFETY: the timer is open, and no routine is called.
        let set = unsafe { SetWaitableTimer(timer, &due, 0, ptr::null(), ptr::null(), 0) };
        (set != 0).then_some(timer)
    }
}

/// Waits for `signal`, and for no message. Returns whether it was given in time, which takes it.
pub(crate) fn wait_for(signal: Handle, longest: Duration) -> bool {
    WaitForSingleObject(signal, whole_milliseconds(longest)) == WAIT_OBJECT_0
}

fn whole_milliseconds(time: Duration) -> u32 {
    u32::try_from(time.as_nanos().div_ceil(1_000_000)).unwrap_or(INFINITE - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sleep_ends_at_its_time_and_not_before() {
        let (clock, start) = (Clock::new(), Instant::now());
        for step in 1..=5 {
            let until = start + Duration::from_millis(3 * step);
            while Instant::now() < until {
                assert_eq!(clock.sleep([None; 2], Some(until)), None, "nothing was signalled");
            }
        }
        assert!(start.elapsed() < Duration::from_millis(500), "{:?}", start.elapsed());
    }

    #[test]
    fn a_time_that_passed_does_not_wait() {
        let start = Instant::now();
        assert_eq!(Clock::new().sleep([None; 2], Some(start)), None);
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn milliseconds_are_rounded_up_so_that_nothing_wakes_too_early() {
        assert_eq!(whole_milliseconds(Duration::from_micros(1)), 1);
        assert_eq!(whole_milliseconds(Duration::from_millis(4)), 4);
        assert_eq!(whole_milliseconds(Duration::MAX), INFINITE - 1);
    }
}
