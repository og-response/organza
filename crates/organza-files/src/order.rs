//! Which entries are shown, and in what order.

use std::cmp::Reverse;

use crate::Listing;
use crate::names::fold;

/// What the entries of a [`Listing`] are ordered by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortKey {
    /// The name, as people read it.
    #[default]
    Name,
    /// The time of the last change.
    Modified,
    /// The length. Folders have none and stay in the order of their names.
    Size,
}

/// A key and its direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sort {
    /// What the entries are ordered by.
    pub key: SortKey,
    /// Whether the last name, the newest or the largest comes first.
    pub descending: bool,
}

impl Listing {
    /// The indices of the entries whose name holds `search`, in the order of
    /// `sort`. An empty `search` finds all. Letter case and accents do not
    /// count. Folders stay first, and entries that are equal stay in the order
    /// of their names.
    pub fn order(&self, sort: Sort, search: &str) -> Vec<u32> {
        let mut order = self.matching(search);
        let folders = order.partition_point(|&i| (i as usize) < self.folders());
        let (folders, files) = order.split_at_mut(folders);
        match sort.key {
            SortKey::Name if sort.descending => {
                folders.reverse();
                files.reverse();
            }
            SortKey::Name => {}
            SortKey::Modified => {
                arrange(folders, sort.descending, |i| self.get(i).modified);
                arrange(files, sort.descending, |i| self.get(i).modified);
            }
            SortKey::Size => arrange(files, sort.descending, |i| self.get(i).size),
        }
        order
    }

    fn matching(&self, search: &str) -> Vec<u32> {
        let all = 0..self.len() as u32;
        if search.is_empty() {
            return all.collect();
        }
        let (mut wanted, mut name) = (String::new(), String::new());
        fold(search, &mut wanted);
        all.filter(|&i| {
            fold(self.get(i as usize).name, &mut name);
            name.contains(&wanted)
        })
        .collect()
    }
}

/// Sorts `part` by `key` and keeps equal entries as they are.
fn arrange<K: Ord>(part: &mut [u32], descending: bool, key: impl Fn(usize) -> K) {
    if descending {
        part.sort_by_cached_key(|&i| Reverse(key(i as usize)));
    } else {
        part.sort_by_cached_key(|&i| key(i as usize));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listing::tests::listing;

    fn shown(key: SortKey, descending: bool, search: &str) -> String {
        // By name: old, sub, a.txt, b.txt, C.md. Sizes and dates go up in this order.
        let l = listing(&["C.md", "sub/", "b.txt", "old/", "a.txt"]);
        let order = l.order(Sort { key, descending }, search);
        order.iter().map(|&i| l.get(i as usize).name).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn each_key_sorts_both_ways_with_folders_first() {
        assert_eq!(shown(SortKey::Name, false, ""), "old sub a.txt b.txt C.md");
        assert_eq!(shown(SortKey::Name, true, ""), "sub old C.md b.txt a.txt");
        assert_eq!(shown(SortKey::Modified, false, ""), "sub old C.md b.txt a.txt");
        assert_eq!(shown(SortKey::Modified, true, ""), "old sub a.txt b.txt C.md");
        assert_eq!(shown(SortKey::Size, false, ""), "old sub C.md b.txt a.txt");
        assert_eq!(shown(SortKey::Size, true, ""), "old sub a.txt b.txt C.md");
    }

    #[test]
    fn a_search_finds_a_part_of_the_name_in_any_letter_case() {
        assert_eq!(shown(SortKey::Name, false, "TXT"), "a.txt b.txt");
        assert_eq!(shown(SortKey::Name, false, "c."), "C.md");
        assert_eq!(shown(SortKey::Name, false, "nothing"), "");
        let l = listing(&["Е\u{308}лка.txt"]);
        assert_eq!((l.order(Sort::default(), "ёЛ"), l.order(Sort::default(), "ел")), (vec![0], vec![0]));
    }
}
