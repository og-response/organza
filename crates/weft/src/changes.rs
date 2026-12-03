//! Which instances of a layer changed at which version. A renderer asks for
//! the ranges that changed since the version its buffer holds, and copies
//! only those.

use std::collections::VecDeque;
use std::ops::Range;

/// How many entries a layer keeps. The oldest is dropped beyond it. A buffer
/// is up to three frames old, so this is room for 85 patches per frame.
pub(crate) const MAX_ENTRIES: usize = 256;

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
        if version < self.known_from {
            return None;
        }
        let mut found: Vec<Range<u32>> = self.log.iter().filter(|(v, _)| *v > version).map(|(_, r)| r.clone()).collect();
        found.sort_by_key(|r| r.start);
        let mut merged: Vec<Range<u32>> = Vec::with_capacity(found.len());
        for r in found {
            match merged.last_mut() {
                Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
                _ => merged.push(r),
            }
        }
        for r in &mut merged {
            r.end = r.end.min(len);
        }
        merged.retain(|r| r.start < r.end);
        Some(merged)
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
