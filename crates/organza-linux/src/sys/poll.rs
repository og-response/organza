//! Sleeping until something comes, over `ppoll`.

use std::ffi::{c_int, c_long, c_short, c_ulong, c_void};
use std::os::fd::RawFd;
use std::time::Instant;
use std::{io, ptr};

#[repr(C)]
struct Watched {
    file: c_int,
    events: c_short,
    came: c_short,
}

#[repr(C)]
struct Span {
    seconds: i64,
    nanoseconds: c_long,
}

unsafe extern "C" {
    fn ppoll(files: *mut Watched, count: c_ulong, longest: *const Span, signals: *const c_void) -> c_int;
}

const POLLIN: c_short = 1;
const POLLOUT: c_short = 4;

/// How long to sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Not at all.
    Not,
    Until(Instant),
    Forever,
}

impl Wait {
    /// The shorter of the two.
    pub fn sooner(self, other: Wait) -> Wait {
        match (self, other) {
            (Wait::Not, _) | (_, Wait::Not) => Wait::Not,
            (Wait::Until(one), Wait::Until(two)) => Wait::Until(one.min(two)),
            (Wait::Forever, until) | (until, Wait::Forever) => until,
        }
    }
}

/// Sleeps until `file` or one of `others` has something to read, or, when `writes`, until `file` takes something. True
/// when `file` can be read. A signal ends the sleep too.
pub fn poll(file: RawFd, writes: bool, others: &[RawFd], wait: Wait) -> io::Result<bool> {
    let first = Watched { file, events: POLLIN | if writes { POLLOUT } else { 0 }, came: 0 };
    let others = others.iter().map(|&file| Watched { file, events: POLLIN, came: 0 });
    let mut all: Vec<Watched> = std::iter::once(first).chain(others).collect();
    let span = match wait {
        Wait::Not => Some(Span { seconds: 0, nanoseconds: 0 }),
        Wait::Until(at) => {
            let left = at.saturating_duration_since(Instant::now());
            Some(Span { seconds: left.as_secs() as i64, nanoseconds: left.subsec_nanos().into() })
        }
        Wait::Forever => None,
    };
    let longest = span.as_ref().map_or(ptr::null(), ptr::from_ref);
    // SAFETY: the files are as many as said, and the time may be missing, as the signals may.
    let came = unsafe { ppoll(all.as_mut_ptr(), all.len() as c_ulong, longest, ptr::null()) };
    if came < 0 {
        let error = io::Error::last_os_error();
        return if error.kind() == io::ErrorKind::Interrupted { Ok(false) } else { Err(error) };
    }
    // Whatever came but room to write: a file that ended is read too, which says so.
    Ok(all[0].came & !POLLOUT != 0)
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_shorter_of_two_waits_is_taken() {
        let now = Instant::now();
        let [soon, late] = [1, 2].map(|seconds| Wait::Until(now + Duration::from_secs(seconds)));
        assert_eq!((soon.sooner(late), late.sooner(soon)), (soon, soon));
        assert_eq!((late.sooner(Wait::Forever), Wait::Forever.sooner(late)), (late, late));
        assert_eq!((soon.sooner(Wait::Not), Wait::Not.sooner(Wait::Forever)), (Wait::Not, Wait::Not));
        assert_eq!(Wait::Forever.sooner(Wait::Forever), Wait::Forever);
    }

    #[test]
    fn a_sleep_ends_with_what_comes_or_with_the_time() {
        let [(a, mut a_end), (b, mut b_end)] = [(); 2].map(|()| UnixStream::pair().unwrap());
        let (a, b) = (a.as_raw_fd(), b.as_raw_fd());
        let start = Instant::now();
        assert!(!poll(a, false, &[b], Wait::Not).unwrap());
        assert!(!poll(a, false, &[b], Wait::Until(start + Duration::from_millis(30))).unwrap());
        assert!(start.elapsed() >= Duration::from_millis(30));
        assert!(!poll(a, true, &[b], Wait::Forever).unwrap(), "it takes something, and has nothing");
        b_end.write_all(b"b").unwrap();
        assert!(!poll(a, false, &[b], Wait::Forever).unwrap());
        a_end.write_all(b"a").unwrap();
        assert!(poll(a, false, &[b], Wait::Forever).unwrap());
    }
}
