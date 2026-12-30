//! The chosen rows of a list, kept as ranges: all of a million rows are one range.

use std::ops::Range;

/// A set of row numbers. Its ranges are in order, not empty, and do not touch each other.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ranges(Vec<Range<usize>>);

impl Ranges {
    pub fn of(range: Range<usize>) -> Ranges {
        let mut ranges = Ranges::default();
        ranges.add(range);
        ranges
    }

    /// The numbers of `rows`, which may be in any order and there more than once.
    pub fn from_rows(rows: impl IntoIterator<Item = usize>) -> Ranges {
        let mut rows: Vec<usize> = rows.into_iter().collect();
        rows.sort_unstable();
        let mut ranges = Ranges::default();
        for row in rows {
            match ranges.0.last_mut() {
                Some(last) if row <= last.end => last.end = last.end.max(row + 1),
                _ => ranges.0.push(row..row + 1),
            }
        }
        ranges
    }

    /// The place of the first range that ends after `row`.
    fn after(&self, row: usize) -> usize {
        self.0.partition_point(|range| range.end <= row)
    }

    pub fn contains(&self, row: usize) -> bool {
        self.0.get(self.after(row)).is_some_and(|range| range.start <= row)
    }

    /// Adds the rows of `range` to those that are there.
    pub fn add(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        // The ranges that it touches become one with it.
        let first = self.0.partition_point(|other| other.end < range.start);
        let last = self.0.partition_point(|other| other.start <= range.end);
        let start = self.0.get(first).map_or(range.start, |other| other.start.min(range.start));
        let end = self.0[..last].last().map_or(range.end, |other| other.end.max(range.end));
        self.0.splice(first..last, std::iter::once(start..end));
    }

    /// Adds `row`, or takes it out when it is there.
    pub fn toggle(&mut self, row: usize) {
        let at = self.after(row);
        match self.0.get(at).cloned().filter(|range| range.start <= row) {
            Some(Range { start, end }) => {
                let left = [start..row, row + 1..end];
                self.0.splice(at..at + 1, left.into_iter().filter(|range| !range.is_empty()));
            }
            None => self.add(row..row + 1),
        }
    }

    /// Takes out the rows from `count` on.
    pub fn clip(&mut self, count: usize) {
        self.0.truncate(self.0.partition_point(|range| range.start < count));
        if let Some(last) = self.0.last_mut() {
            last.end = last.end.min(count);
        }
    }

    pub fn first(&self) -> Option<usize> {
        self.0.first().map(|range| range.start)
    }

    pub fn last(&self) -> Option<usize> {
        self.0.last().map(|range| range.end - 1)
    }

    pub fn len(&self) -> usize {
        self.0.iter().map(Range::len).sum()
    }

    /// How many of them are before `row`.
    pub fn before(&self, row: usize) -> usize {
        self.0.iter().map(|range| range.end.min(row).saturating_sub(range.start)).sum()
    }

    /// Whether they follow each other with none left out.
    pub fn is_run(&self) -> bool {
        self.0.len() == 1
    }

    /// The rows from the first to the last.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().cloned().flatten()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::Ranges;

    /// Numbers that look random and are the same in each run.
    fn numbers(mut seed: u64) -> impl FnMut(usize) -> usize {
        move |below| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % below
        }
    }

    #[test]
    fn it_holds_what_a_set_of_the_same_rows_holds() {
        for seed in 0..200 {
            let mut next = numbers(seed);
            let (mut ranges, mut set) = (Ranges::default(), BTreeSet::new());
            for _ in 0..40 {
                match next(8) {
                    0 => {
                        let count = next(30);
                        ranges.clip(count);
                        set.retain(|&row| row < count);
                    }
                    1 | 2 => {
                        let start = next(30);
                        let range = start..start + next(6);
                        ranges.add(range.clone());
                        set.extend(range);
                    }
                    _ => {
                        let row = next(30);
                        ranges.toggle(row);
                        if !set.remove(&row) {
                            set.insert(row);
                        }
                    }
                }
                assert!(ranges.iter().eq(set.iter().copied()), "{ranges:?} is not {set:?}");
                assert!((0..40).all(|row| ranges.contains(row) == set.contains(&row)));
                assert!((0..40).all(|row| ranges.before(row) == set.range(..row).count()));
                assert_eq!((ranges.first(), ranges.last()), (set.first().copied(), set.last().copied()));
                assert_eq!(ranges.len(), set.len());
                assert_eq!(ranges, Ranges::from_rows(set.iter().rev().copied()), "it has one form");
            }
        }
    }

    #[test]
    fn rows_that_follow_each_other_are_a_run() {
        assert!(Ranges::from_rows([4, 2, 3, 3]).is_run());
        assert!(!Ranges::from_rows([4, 2]).is_run() && !Ranges::default().is_run());
    }
}
