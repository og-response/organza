//! The clock of the user.

/// Turns seconds since 1970 in UTC into those that the user's clock shows, so
/// that whole days of them are the user's days. It takes the time zone and the
/// summer time of that very moment. On other systems than Windows it needs one
/// of 64 bits, and gives `utc` back elsewhere.
pub fn local_time(utc: i64) -> i64 {
    utc + offset(utc)
}

#[cfg(not(any(windows, all(unix, target_pointer_width = "64"))))]
fn offset(_: i64) -> i64 {
    0
}

#[cfg(windows)]
use crate::windows::offset;
#[cfg(all(unix, target_pointer_width = "64"))]
use system::offset;

#[cfg(all(unix, target_pointer_width = "64"))]
#[allow(unsafe_code)]
mod system {
    use std::ffi::{c_char, c_int};
    use std::mem::MaybeUninit;

    /// `struct tm` of `time.h`, as macOS, Linux and the BSDs have it.
    #[repr(C)]
    pub(super) struct Parts {
        /// The second, the minute, the hour, the day, the month, the year, two more days, and the summer time.
        pub parts: [c_int; 9],
        /// The seconds that the clock is ahead of UTC.
        pub ahead: i64,
        pub zone: *const c_char,
    }

    unsafe extern "C" {
        /// `time_t` has 64 bits on all of these systems.
        fn localtime_r(utc: *const i64, parts: *mut Parts) -> *mut Parts;
    }

    pub(super) fn offset(utc: i64) -> i64 {
        // Zeros are a value of every field, so a system that has no `ahead` to write leaves UTC.
        let mut parts = MaybeUninit::<Parts>::zeroed();
        // SAFETY: the call reads `utc` and writes into `parts`, which has room for the struct of any of the systems.
        // Null, for a year it cannot hold, is not read.
        unsafe { localtime_r(&utc, parts.as_mut_ptr()).as_ref() }.map_or(0, |parts| parts.ahead)
    }
}

#[cfg(all(test, unix, target_pointer_width = "64"))]
mod tests {
    use super::*;

    /// By the headers of macOS and of 64-bit Linux, which agree.
    #[test]
    fn the_parts_of_a_moment_lie_as_in_the_headers() {
        use std::mem::{offset_of, size_of};
        let at = (offset_of!(system::Parts, ahead), offset_of!(system::Parts, zone));
        assert_eq!((size_of::<system::Parts>(), at), (56, (40, 48)));
    }

    #[test]
    fn a_moment_gets_the_offset_of_its_own_day() {
        for utc in [0, 1_700_000_000, 1_720_000_000] {
            // The clock and not the zone, which `date` gives as it is today.
            let shown = std::process::Command::new("date").args(["-r", &utc.to_string(), "+%H%M"]).output();
            // Only the `date` of BSD and macOS takes a moment like this.
            let Some(clock) = shown.ok().and_then(|o| String::from_utf8(o.stdout).ok()?.trim().parse::<i64>().ok())
            else {
                return;
            };
            assert_eq!(local_time(utc).rem_euclid(86_400) / 60, clock / 100 * 60 + clock % 100);
        }
        assert_eq!(local_time(i64::MAX / 2), i64::MAX / 2);
    }
}
