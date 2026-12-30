//! Which parts of one piece of memory are free. A renderer that makes few pieces and shares each out needs it.

use std::iter;
use std::ops::Range;

/// The free parts of something `size` units long.
pub struct Ranges {
    size: u64,
    /// Sorted, with something taken between each two.
    free: Vec<Range<u64>>,
}

impl Ranges {
    /// All of it is free.
    pub fn new(size: u64) -> Ranges {
        Ranges { size, free: iter::once(0..size).collect() }
    }

    /// Whether nothing is taken.
    pub fn is_untouched(&self) -> bool {
        self.free.iter().map(|range| range.end - range.start).sum::<u64>() == self.size
    }

    /// Takes the first `size` units that are free in a row, from a multiple of
    /// `alignment` on. `None` when there are none.
    pub fn take(&mut self, size: u64, alignment: u64) -> Option<u64> {
        let start = |range: &Range<u64>| range.start.next_multiple_of(alignment);
        let fits = |range: &Range<u64>| start(range).checked_add(size).is_some_and(|end| end <= range.end);
        let index = self.free.iter().position(fits)?;
        let range = self.free[index].clone();
        let at = start(&range);
        let left = [range.start..at, at + size..range.end];
        self.free.splice(index..=index, left.into_iter().filter(|part| !part.is_empty()));
        Some(at)
    }

    /// Gives back what [`Ranges::take`] took.
    pub fn give(&mut self, at: u64, size: u64) {
        if size == 0 {
            return;
        }
        let index = self.free.partition_point(|range| range.start < at);
        self.free.insert(index, at..at + size);
        if self.free.get(index + 1).is_some_and(|next| next.start == at + size) {
            self.free[index].end = self.free.remove(index + 1).end;
        }
        if index > 0 && self.free[index - 1].end == at {
            self.free[index - 1].end = self.free.remove(index).end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start and the end of each free part.
    fn free(ranges: &Ranges) -> Vec<(u64, u64)> {
        ranges.free.iter().map(|range| (range.start, range.end)).collect()
    }

    #[test]
    fn what_is_given_back_joins_what_is_free_on_both_sides() {
        let mut ranges = Ranges::new(100);
        let taken = [ranges.take(10, 1), ranges.take(20, 1), ranges.take(30, 1)];
        assert_eq!(taken, [Some(0), Some(10), Some(30)]);
        assert_eq!(free(&ranges), [(60, 100)]);
        ranges.give(0, 10);
        ranges.give(30, 30);
        assert_eq!(free(&ranges), [(0, 10), (30, 100)]);
        assert!(!ranges.is_untouched());
        ranges.give(10, 20);
        assert_eq!(free(&ranges), [(0, 100)]);
        assert!(ranges.is_untouched());
    }

    #[test]
    fn a_place_starts_at_a_multiple_and_what_it_skips_stays_free() {
        let mut ranges = Ranges::new(64);
        assert_eq!(ranges.take(3, 1), Some(0));
        assert_eq!(ranges.take(8, 16), Some(16));
        assert_eq!(free(&ranges), [(3, 16), (24, 64)]);
        assert_eq!(ranges.take(13, 1), Some(3), "the first place that is large enough");
        assert_eq!(ranges.take(41, 1), None);
        assert_eq!(ranges.take(40, 8), Some(24));
        assert!(ranges.free.is_empty());
        assert_eq!(ranges.take(1, 1), None);
    }

    #[test]
    fn places_taken_and_given_in_any_order_never_overlap() {
        let (mut ranges, mut taken, mut seed) = (Ranges::new(4096), Vec::<Range<u64>>::new(), 7u64);
        let mut next = |below: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % below
        };
        for _ in 0..20_000 {
            if taken.is_empty() || next(5) < 3 {
                let (size, alignment) = (1 + next(200), 1 << next(6));
                if let Some(at) = ranges.take(size, alignment) {
                    assert!(at % alignment == 0 && at + size <= 4096);
                    assert!(taken.iter().all(|other| other.end <= at || at + size <= other.start));
                    taken.push(at..at + size);
                }
            } else {
                let given = taken.swap_remove(next(taken.len() as u64) as usize);
                ranges.give(given.start, given.end - given.start);
            }
            let used: u64 = taken.iter().map(|range| range.end - range.start).sum();
            let free: u64 = ranges.free.iter().map(|range| range.end - range.start).sum();
            assert_eq!(used + free, 4096);
            assert!(ranges.free.windows(2).all(|pair| pair[0].end < pair[1].start), "free neighbours are one");
        }
    }
}
