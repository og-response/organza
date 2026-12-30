//! Which instances of a layer changed at which version. A renderer asks for
//! the ranges that changed since the version its buffer holds, and copies
//! only those.

use std::collections::VecDeque;
use std::ops::Range;

use crate::order::sort_by_key;

/// How many entries a layer keeps. The oldest is dropped beyond it. A buffer
/// is up to three frames old, so this is room for 85 patches per frame.
#[cfg(not(kani))]
pub(crate) const MAX_ENTRIES: usize = 256;
/// Under the model checker the cap is 1, so that a few `add` calls reach the drop.
#[cfg(kani)]
pub(crate) const MAX_ENTRIES: usize = 1;

#[derive(Default)]
pub(crate) struct Changes {
    /// A version below this has no answer: entries of versions up to it may be gone.
    pub(crate) known_from: u64,
    /// `(version, range)` in version order: the instances in `range` were written at `version`.
    pub(crate) log: VecDeque<(u64, Range<u32>)>,
}

impl Changes {
    /// Forgets every entry. Versions before `version` have no answer after it.
    pub(crate) fn reset(&mut self, version: u64) {
        self.known_from = version;
        self.log.clear();
    }

    /// Logs that the instances in `range` were written at `version`. A range
    /// that touches or overlaps the newest entry of the same version joins it.
    pub(crate) fn add(&mut self, version: u64, range: Range<u32>) {
        if range.is_empty() {
            return;
        }
        if let Some((last, span)) = self.log.back_mut()
            && *last == version
            && span.start <= range.end
            && range.start <= span.end
        {
            span.start = span.start.min(range.start);
            span.end = span.end.max(range.end);
            return;
        }
        self.log.push_back((version, range));
        if self.log.len() > MAX_ENTRIES
            && let Some((dropped, _)) = self.log.pop_front()
        {
            self.known_from = self.known_from.max(dropped);
        }
    }

    /// The ranges written after `version`, sorted, merged and cut to `len`.
    /// `None` when `version` is older than what is kept.
    pub(crate) fn since(&self, version: u64, len: u32) -> Option<Vec<Range<u32>>> {
        let mut ranges = Vec::new();
        self.since_into(version, len, &mut ranges).then_some(ranges)
    }

    /// [`Changes::since`] into a vector that the caller keeps. False, with no
    /// ranges, for `None`.
    pub(crate) fn since_into(&self, version: u64, len: u32, ranges: &mut Vec<Range<u32>>) -> bool {
        ranges.clear();
        if version < self.known_from {
            return false;
        }
        ranges.extend(self.log.iter().filter(|(v, _)| *v > version).map(|(_, r)| r.clone()));
        sort_by_key(ranges, |r| r.start as u64);
        ranges.dedup_by(|r, last| {
            let joins = r.start <= last.end;
            if joins {
                last.end = last.end.max(r.end);
            }
            joins
        });
        for r in ranges.iter_mut() {
            r.end = r.end.min(len);
        }
        ranges.retain(|r| r.start < r.end);
        true
    }
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_log_has_no_answer_before_its_version() {
        let mut c = Changes::default();
        c.reset(1);
        assert_eq!(c.since(0, 10), None);
        assert_eq!(c.since(1, 10), Some(vec![]));
    }

    #[test]
    fn ranges_after_a_version_come_back_sorted_and_merged() {
        let mut c = Changes::default();
        c.reset(1);
        c.add(2, 5..8);
        c.add(3, 0..2);
        c.add(4, 7..10);
        assert_eq!(c.since(1, 20), Some(vec![0..2, 5..10]));
    }

    #[test]
    fn only_versions_after_the_asked_one_count() {
        let mut c = Changes::default();
        c.reset(1);
        c.add(2, 0..4);
        c.add(3, 4..8);
        assert_eq!(c.since(2, 10), Some(vec![4..8]));
        assert_eq!(c.since(3, 10), Some(vec![]));
    }

    #[test]
    fn ranges_are_cut_to_the_length() {
        let mut c = Changes::default();
        c.reset(1);
        c.add(2, 4..12);
        assert_eq!(c.since(1, 6), Some(vec![4..6]));
        assert_eq!(c.since(1, 3), Some(vec![]));
    }

    #[test]
    fn a_kept_vector_gets_the_same_answer_whatever_it_held() {
        let mut c = Changes::default();
        c.reset(1);
        c.add(2, 5..8);
        c.add(3, 0..2);
        let mut kept = vec![7..9, 40..50];
        assert!(c.since_into(1, 20, &mut kept));
        assert_eq!(kept, [0..2, 5..8]);
        assert!(!c.since_into(0, 20, &mut kept));
        assert_eq!(kept, []);
    }

    #[test]
    fn a_reset_forgets_what_came_before_it() {
        let mut c = Changes::default();
        c.reset(1);
        c.add(2, 0..1);
        c.reset(5);
        assert_eq!(c.since(4, 10), None);
        assert_eq!(c.since(5, 10), Some(vec![]));
    }

    #[test]
    fn empty_ranges_are_not_logged() {
        let mut c = Changes::default();
        c.reset(1);
        c.add(2, 3..3);
        assert!(c.log.is_empty());
        assert_eq!(c.since(1, 10), Some(vec![]));
    }

    #[test]
    fn touching_ranges_of_one_version_share_an_entry() {
        let mut c = Changes::default();
        c.reset(1);
        c.add(2, 0..4);
        c.add(2, 4..6);
        c.add(2, 10..12);
        assert_eq!(c.log.len(), 2);
        assert_eq!(c.since(1, 20), Some(vec![0..6, 10..12]));
    }

    #[test]
    fn the_log_is_bounded_and_drops_the_oldest_version_first() {
        let mut c = Changes::default();
        c.reset(1);
        let last = 2 * MAX_ENTRIES as u64;
        for version in 2..=last {
            c.add(version, version as u32..version as u32 + 1);
        }
        assert_eq!(c.log.len(), MAX_ENTRIES);
        let oldest = last - MAX_ENTRIES as u64;
        assert_eq!(c.since(oldest - 1, 1000), None);
        assert_eq!(c.since(oldest, 1000), Some(vec![oldest as u32 + 1..last as u32 + 1]));
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    const ADDS: usize = 2;
    /// Versions and range ends stay at or below this: the bound of the harnesses.
    const TOP: u64 = 6;

    /// A log built by `reset(base)` and `ADDS` adds, as the layer does: versions do not go down.
    fn any_log() -> (Changes, [Option<u64>; ADDS]) {
        let base: u64 = kani::any();
        kani::assume(base <= TOP);
        let mut c = Changes { known_from: base, log: VecDeque::with_capacity(4) };
        let mut at = base;
        let mut added = [None; ADDS];
        for slot in &mut added {
            let version: u64 = kani::any();
            kani::assume(version >= at && version <= TOP);
            at = version;
            let range = kani::any::<u32>()..kani::any::<u32>();
            kani::assume(u64::from(range.end) <= TOP);
            if range.start < range.end {
                *slot = Some(version);
            }
            c.add(version, range);
        }
        (c, added)
    }

    /// CHG-1: after a reset and 2 adds with a cap of 1 entry, any versions and ranges: the log is
    /// in version order, no entry is older than `known_from`, every range is non-empty, the log is
    /// within the cap, and every version added is still in the log or at most `known_from` (CHG-3's premise:
    /// a dropped entry moves `known_from` up to its version).
    #[kani::proof]
    #[kani::unwind(6)]
    fn changes_log_stays_ordered() {
        let (c, added) = any_log();
        assert!(c.log.len() <= MAX_ENTRIES);
        for version in added.into_iter().flatten() {
            assert!(c.known_from >= version || c.log.iter().any(|(v, _)| *v == version));
        }
        let mut prev = c.known_from;
        for (version, range) in &c.log {
            assert!(*version >= prev);
            assert!(range.start < range.end);
            prev = *version;
        }
    }

    /// CHG-2, its first clause: for a log with no entries, any `known_from`, `since` version and
    /// length: the answer is `None` exactly when the version is below `known_from`, and otherwise
    /// no range. With entries, `since` calls `sort_by_key` and grows a `Vec`, and the model checker
    /// did not decide it in 10 minutes (see docs/INVARIANTS.md).
    #[kani::proof]
    #[kani::unwind(4)]
    fn changes_since_answers_exactly_from_known_from() {
        let c = Changes { known_from: kani::any(), log: VecDeque::with_capacity(4) };
        let (v, len): (u64, u32) = (kani::any(), kani::any());
        match c.since(v, len) {
            None => assert!(v < c.known_from),
            Some(ranges) => assert!(v >= c.known_from && ranges.is_empty()),
        }
    }
}
