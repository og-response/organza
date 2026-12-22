//! The files of one folder, held so that a folder of 100,000 files stays small.

use std::cmp::Ordering;

use crate::names::{END, compare, fold, push_key};

/// A file or a folder in a [`Listing`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry<'a> {
    /// Its name in the folder. What is not Unicode in it stands as `U+FFFD`.
    pub name: &'a str,
    /// Whether it is a folder, or a link to one.
    pub folder: bool,
    /// Whether it is a symbolic link.
    pub link: bool,
    /// Whether the system hides it: its name starts with a dot, or its flags say so.
    pub hidden: bool,
    /// Its length in bytes, or 0 for a folder.
    pub size: u64,
    /// When its content last changed, in seconds since 1970 in UTC. See [`crate::local_time`].
    pub modified: i64,
}

/// An entry without its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Facts {
    size: u64,
    modified: i64,
    /// Where the name ends in the text of all names. It starts where the last one ends.
    end: u32,
    folder: bool,
    link: bool,
    hidden: bool,
}

/// The entries of a folder in the order of their names: folders first, letter
/// case and accents do not count, and `file 9` comes before `file 10`.
///
/// All names lie in one text, so an entry costs its name and 24 bytes, and no
/// allocation. Two listings are equal when they show the same entries, so a
/// folder that is read again need not be drawn again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    names: Box<str>,
    facts: Box<[Facts]>,
    folders: usize,
}

/// Collects entries in any order for a [`Listing`]. [`crate::list`] does it for
/// a folder on a disk; use this for one that comes from elsewhere, such as a server.
#[derive(Default)]
pub struct ListingBuilder {
    names: String,
    facts: Vec<Facts>,
}

impl ListingBuilder {
    /// Adds an entry. One that no longer fits, past 4 GB of names, is left out.
    pub fn push(&mut self, entry: Entry) {
        let Ok(end) = u32::try_from(self.names.len() + entry.name.len()) else { return };
        self.names.push_str(entry.name);
        let Entry { folder, link, hidden, modified, .. } = entry;
        let size = if folder { 0 } else { entry.size };
        self.facts.push(Facts { size, modified, end, folder, link, hidden });
    }

    /// Puts the entries in order. For a large folder this takes milliseconds,
    /// so do it on the thread that collected them.
    pub fn build(self) -> Listing {
        let mut keys = Vec::with_capacity(self.names.len() + 4 * self.facts.len());
        let (mut folders, mut files) = (Vec::new(), Vec::with_capacity(self.facts.len()));
        let mut folded = String::new();
        for (index, facts) in self.facts.iter().enumerate() {
            fold(name_in(&self.names, &self.facts, index), &mut folded);
            let part = if facts.folder { &mut folders } else { &mut files };
            part.push(Rank { head: 0, key: keys.len(), index });
            push_key(&folded, &mut keys);
        }
        let mut names = String::with_capacity(self.names.len());
        let mut facts = Vec::with_capacity(self.facts.len());
        for part in [&mut folders, &mut files] {
            self.sort(part, &keys);
            for rank in part {
                names.push_str(name_in(&self.names, &self.facts, rank.index));
                facts.push(Facts { end: names.len() as u32, ..self.facts[rank.index] });
            }
        }
        Listing { names: names.into(), facts: facts.into(), folders: folders.len() }
    }

    fn sort(&self, ranks: &mut [Rank], keys: &[u8]) {
        // The files of a camera all start alike, so the heads are taken from where the keys differ.
        let alike = |a: &Rank, b: &Rank| {
            let pairs = keys[a.key..].iter().zip(&keys[b.key..]);
            pairs.take_while(|(a, b)| a == b && **a != END).count()
        };
        let shared = ranks.iter().skip(1).map(|rank| alike(&ranks[0], rank)).min().unwrap_or(0);
        for rank in ranks.iter_mut() {
            rank.key += shared;
            rank.head = head(&keys[rank.key..]);
        }
        let name = |rank: &Rank| name_in(&self.names, &self.facts, rank.index);
        ranks.sort_unstable_by(|a, b| {
            let by_key = a.head.cmp(&b.head).then_with(|| compare(&keys[a.key..], &keys[b.key..]));
            // Two files may show one name, and then keep the order that they came in.
            by_key.then_with(|| name(a).cmp(name(b))).then(a.index.cmp(&b.index))
        });
    }
}

/// What an entry is ordered by.
struct Rank {
    /// The start of its key as a number. It settles most comparisons without a
    /// look at the key itself.
    head: u64,
    /// Where its key starts.
    key: usize,
    index: usize,
}

impl Listing {
    /// How many entries there are.
    pub fn len(&self) -> usize {
        self.facts.len()
    }

    /// Whether the folder has nothing in it.
    pub fn is_empty(&self) -> bool {
        self.facts.is_empty()
    }

    /// How many of the entries are folders. They are the first ones.
    pub fn folders(&self) -> usize {
        self.folders
    }

    /// The entry at `index`. Panics past the end, as a slice does.
    pub fn get(&self, index: usize) -> Entry<'_> {
        let Facts { size, modified, folder, link, hidden, .. } = self.facts[index];
        Entry { name: name_in(&self.names, &self.facts, index), folder, link, hidden, size, modified }
    }

    /// The entries in the order of their names.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Entry<'_>> + DoubleEndedIterator {
        (0..self.len()).map(|i| self.get(i))
    }

    /// The index of the entry with this very name.
    pub fn position(&self, name: &str) -> Option<usize> {
        self.iter().position(|entry| entry.name == name)
    }

    /// Where each entry is in a `newer` listing of the folder, for what an app
    /// keeps about an entry, such as a selection. `None` is for an entry that is
    /// gone, has another name, or was a folder and is a file now, or the other way
    /// round, as a link is when the disk of its folder goes. Takes one walk along both.
    pub fn places_in(&self, newer: &Listing) -> Vec<Option<u32>> {
        let mut places = vec![None; self.len()];
        let mut keys = Keys::default();
        let (mut old, mut new) = (0, 0);
        while old < self.len() && new < newer.len() {
            let order = keys.compare(self.get(old), newer.get(new));
            if order == Ordering::Equal {
                places[old] = Some(new as u32);
            }
            old += order.is_le() as usize;
            new += order.is_ge() as usize;
        }
        places
    }
}

/// The room to compare entries in, one pair at a time.
#[derive(Default)]
struct Keys {
    folded: String,
    keys: Vec<u8>,
}

impl Keys {
    /// Which entry comes first in a listing. Equal are only those of one name.
    fn compare(&mut self, a: Entry, b: Entry) -> Ordering {
        if (a.folder, a.name) == (b.folder, b.name) {
            return Ordering::Equal;
        }
        self.keys.clear();
        let [a_key, b_key] = [a.name, b.name].map(|name| {
            let start = self.keys.len();
            fold(name, &mut self.folded);
            push_key(&self.folded, &mut self.keys);
            start
        });
        let by_key = compare(&self.keys[a_key..], &self.keys[b_key..]);
        b.folder.cmp(&a.folder).then(by_key).then(a.name.cmp(b.name))
    }
}

fn name_in<'a>(names: &'a str, facts: &[Facts], index: usize) -> &'a str {
    let start = index.checked_sub(1).map_or(0, |i| facts[i].end);
    &names[start as usize..facts[index].end as usize]
}

/// The first eight bytes of a key as a number that compares as they do.
fn head(key: &[u8]) -> u64 {
    // What follows the end of a key is the next one, and must not count.
    let n = key.iter().take(8).position(|&b| b == END).unwrap_or(key.len().min(8));
    let mut bytes = [0; 8];
    bytes[..n].copy_from_slice(&key[..n]);
    u64::from_be_bytes(bytes)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A listing from names. A name that ends in `/` is a folder. The size and
    /// the date count up in the order given.
    pub(crate) fn listing(names: &[&str]) -> Listing {
        let mut found = ListingBuilder::default();
        for (i, name) in names.iter().enumerate() {
            found.push(Entry {
                name: name.trim_end_matches('/'),
                folder: name.ends_with('/'),
                size: i as u64 * 1000,
                modified: i as i64 * 60,
                ..Entry::default()
            });
        }
        found.build()
    }

    fn sorted(names: &[&str]) -> Vec<String> {
        listing(names).iter().map(|e| e.name.to_string()).collect()
    }

    #[test]
    fn folders_come_first_and_names_sort_as_people_read_them() {
        let names = ["b.txt", "File 10", "file 9", "Zoo/", "apple/", "A.txt", "file 09", "ёлка", "Яма", "жук", "État"];
        let wanted = ["apple", "Zoo", "A.txt", "b.txt", "État", "file 09", "file 9", "File 10", "ёлка", "жук", "Яма"];
        assert_eq!(sorted(&names), wanted);
        assert_eq!(listing(&names).folders(), 2);
    }

    #[test]
    fn a_name_comes_before_a_longer_one_that_starts_with_it() {
        assert_eq!(sorted(&["ab", "a", "a b", "a1", "a01b"]), ["a", "a b", "a1", "a01b", "ab"]);
        assert_eq!(sorted(&["same", "Same", "same.txt"]), ["Same", "same", "same.txt"]);
        assert_eq!(sorted(&[]), [""; 0]);
    }

    #[test]
    fn long_numbers_and_common_beginnings_still_sort() {
        let names = ["photo-00000000000000000010.jpg", "photo-2.jpg", "photo-1.jpg", "photo-.jpg"];
        assert_eq!(sorted(&names), ["photo-.jpg", "photo-1.jpg", "photo-2.jpg", "photo-00000000000000000010.jpg"]);
        let long = "9".repeat(250);
        assert_eq!(sorted(&[&format!("1{long}"), &long]), [long.clone(), format!("1{long}")]);
    }

    #[test]
    fn an_entry_keeps_its_facts_when_it_moves() {
        let l = listing(&["b", "a/", "c"]);
        assert_eq!(l.get(0), Entry { name: "a", folder: true, modified: 60, ..Entry::default() });
        assert_eq!(l.get(2), Entry { name: "c", size: 2000, modified: 120, ..Entry::default() });
        assert_eq!((l.position("b"), l.position("d")), (Some(1), None));
    }

    #[test]
    fn files_that_show_one_name_stay_in_the_order_they_came_in() {
        let same = ["caf\u{fffd}.txt", "caf\u{fffd}.txt"];
        for count in 0..60 {
            let others: Vec<String> = (0..count).map(|i| format!("f{}", i * 7919 % 1009)).collect();
            for at in 0..=count {
                let mut names: Vec<&str> = others.iter().map(String::as_str).collect();
                names.insert(at, same[0]);
                names.push(same[1]);
                let sizes: Vec<u64> = listing(&names).iter().filter(|e| e.name == same[0]).map(|e| e.size).collect();
                assert_eq!(sizes, [at as u64 * 1000, (count + 1) as u64 * 1000], "{count} others");
            }
        }
    }

    #[test]
    fn the_places_in_a_newer_listing_are_those_of_the_same_names() {
        let (old, new) = (["b/", "d/", "B", "b", "a", "file 10", "z"], ["a/", "d", "b", "a", "file 9", "file 10", "Ä"]);
        for (old, new) in [(&old[..], &new[..]), (&new, &old), (&old, &old), (&old, &[]), (&[], &new)] {
            let (old, new) = (listing(old), listing(new));
            let same = |e: Entry| new.iter().position(|n| (n.name, n.folder) == (e.name, e.folder)).map(|i| i as u32);
            assert_eq!(old.places_in(&new), old.iter().map(same).collect::<Vec<_>>());
        }
    }

    #[test]
    fn listings_are_equal_when_they_show_the_same() {
        let of = |entries: [(&str, u64); 2]| {
            let mut found = ListingBuilder::default();
            for (name, size) in entries {
                found.push(Entry { name, size, ..Entry::default() });
            }
            found.build()
        };
        assert_eq!(of([("a", 1), ("b", 2)]), of([("b", 2), ("a", 1)]));
        assert_ne!(of([("a", 1), ("b", 2)]), of([("a", 1), ("b", 3)]));
    }
}
