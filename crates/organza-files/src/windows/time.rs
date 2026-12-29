//! The clock of the user.

use std::ptr::null;

use super::sys::*;

/// The seconds from 1601, where Windows starts to count, to 1970.
const TO_1970: i64 = 11_644_473_600;
/// The parts of a second that Windows counts.
const PARTS: i64 = 10_000_000;

/// The seconds that the clock of the user is ahead at the moment `utc`, with the summer time of its own day.
pub(crate) fn offset(utc: i64) -> i64 {
    let count = utc.checked_add(TO_1970).and_then(|seconds| seconds.checked_mul(PARTS)).filter(|count| *count >= 0);
    let Some(count) = count else { return 0 };
    let from = FILETIME { low: count as u32, high: (count >> 32) as u32 };
    let (mut world, mut own, mut to) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    // SAFETY: each call reads one struct and writes another, and no zone stands for that of the user.
    let is_known = unsafe {
        FileTimeToSystemTime(&from, &mut world) != 0
            && SystemTimeToTzSpecificLocalTimeEx(null(), &world, &mut own) != 0
            && SystemTimeToFileTime(&own, &mut to) != 0
    };
    if !is_known {
        return 0;
    }
    let to = i64::from(to.high) << 32 | i64::from(to.low);
    to.div_euclid(PARTS) - count.div_euclid(PARTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_is_ahead_by_whole_minutes_and_less_than_a_day() {
        for utc in [0, 1_700_000_000, 1_720_000_000, -5_000_000_000] {
            let ahead = offset(utc);
            assert!(ahead % 60 == 0 && ahead.abs() < 86_400, "{ahead} at {utc}");
        }
        assert_eq!((offset(i64::MAX), offset(i64::MIN)), (0, 0));
    }
}
