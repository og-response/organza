//! What two lists have in common: the lines of two texts, or the words of two lines.

use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;

/// The most cells of the table that finds what two lists have in common when no item stands in each of them only once.
/// Longer ones count as all different, so that the time for them has a limit.
const TABLE: usize = 1 << 20;
/// The longest line, in bytes, of which the words are compared.
const LONGEST: usize = 2000;
/// The least share of two lines that has to be the same for their words to be compared.
const ALIKE: f32 = 0.4;

/// Items that both lists have: `len` of them, from `before` in the first list and from `after` in the second one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Common {
    pub before: usize,
    pub after: usize,
    pub len: usize,
}

/// Finds what `before` and `after` have in common, in order. No two parts of it touch in both lists.
///
/// Items that each list has only once are found first, as those say the most, and then what is between them.
pub(crate) fn common<T: Eq + Hash>(before: &[T], after: &[T]) -> Vec<Common> {
    let (a, b) = numbered(before, after);
    let mut found = Vec::new();
    let mut add = |before, after, len| found.push(Common { before, after, len });
    let mut rest = vec![(0..a.len(), 0..b.len())];
    while let Some((mut x, mut y)) = rest.pop() {
        let start = a[x.clone()].iter().zip(&b[y.clone()]).take_while(|(p, q)| p == q).count();
        add(x.start, y.start, start);
        (x.start, y.start) = (x.start + start, y.start + start);
        let end = a[x.clone()].iter().rev().zip(b[y.clone()].iter().rev()).take_while(|(p, q)| p == q).count();
        (x.end, y.end) = (x.end - end, y.end - end);
        add(x.end, y.end, end);
        if x.is_empty() || y.is_empty() {
            continue;
        }
        let once = in_order(&once_in_each(&a[x.clone()], &b[y.clone()]));
        if once.is_empty() {
            if x.len().saturating_mul(y.len()) <= TABLE {
                longest(&a[x.clone()], &b[y.clone()], |i, j| add(x.start + i, y.start + j, 1));
            }
            continue;
        }
        let mut from = (x.start, y.start);
        for (i, j) in once {
            let (i, j) = (x.start + i, y.start + j);
            add(i, j, 1);
            rest.push((from.0..i, from.1..j));
            from = (i + 1, j + 1);
        }
        rest.push((from.0..x.end, from.1..y.end));
    }
    found.retain(|part| part.len > 0);
    found.sort_unstable_by_key(|part| part.before);
    found.dedup_by(|next, last| {
        let touch = (last.before + last.len, last.after + last.len) == (next.before, next.after);
        last.len += if touch { next.len } else { 0 };
        touch
    });
    found
}

/// Gives equal items the same number, as numbers are fast to compare.
fn numbered<T: Eq + Hash>(before: &[T], after: &[T]) -> (Vec<u32>, Vec<u32>) {
    let mut numbers = HashMap::new();
    let mut number = |item| {
        let next = numbers.len() as u32;
        *numbers.entry(item).or_insert(next)
    };
    (before.iter().map(&mut number).collect(), after.iter().map(&mut number).collect())
}

/// The places of the items that each list has exactly once, in the order of the first list.
fn once_in_each(a: &[u32], b: &[u32]) -> Vec<(usize, usize)> {
    // How often each list has it, and where.
    let mut seen: HashMap<u32, ([u32; 2], [usize; 2])> = HashMap::new();
    for (list, items) in [a, b].into_iter().enumerate() {
        for (at, &item) in items.iter().enumerate() {
            let (counts, places) = seen.entry(item).or_default();
            counts[list] += 1;
            places[list] = at;
        }
    }
    let mut out: Vec<_> =
        seen.into_values().filter(|(counts, _)| *counts == [1, 1]).map(|(_, [i, j])| (i, j)).collect();
    out.sort_unstable();
    out
}

/// The most of `pairs` whose second numbers rise as the first ones do.
fn in_order(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // For each length, the pair with the least second number that ends a rising row of that length.
    let mut ends: Vec<usize> = Vec::new();
    let mut previous = vec![usize::MAX; pairs.len()];
    for (at, pair) in pairs.iter().enumerate() {
        let len = ends.partition_point(|&end| pairs[end].1 < pair.1);
        if len > 0 {
            previous[at] = ends[len - 1];
        }
        if len == ends.len() { ends.push(at) } else { ends[len] = at }
    }
    let mut out = Vec::with_capacity(ends.len());
    let mut at = ends.last().copied().unwrap_or(usize::MAX);
    while let Some(&pair) = pairs.get(at) {
        out.push(pair);
        at = previous[at];
    }
    out.reverse();
    out
}

/// Calls `found` with the places of the longest list that both have in common.
fn longest(a: &[u32], b: &[u32], mut found: impl FnMut(usize, usize)) {
    let wide = b.len() + 1;
    // How long what is in common is from each place to the ends.
    let mut left = vec![0u16; (a.len() + 1) * wide];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            left[i * wide + j] = if a[i] == b[j] {
                left[(i + 1) * wide + j + 1] + 1
            } else {
                left[(i + 1) * wide + j].max(left[i * wide + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            found(i, j);
            (i, j) = (i + 1, j + 1);
        } else if left[(i + 1) * wide + j] >= left[i * wide + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// The bytes of two lines that differ, by whole words. None when the lines have too little in common for that to say
/// something, or are very long.
pub(crate) fn changed_words(before: &str, after: &str) -> Option<[Vec<Range<usize>>; 2]> {
    if before.len().max(after.len()) > LONGEST {
        return None;
    }
    let lists = [words(before), words(after)];
    let mut same = common(&lists[0], &lists[1]);
    let is_space =
        |part: &Common| lists[0][part.before..part.before + part.len].iter().all(|word| word.trim().is_empty());
    // A space between two changes belongs to them.
    same.retain(|part| part.before == 0 && part.after == 0 || !is_space(part));
    let solid = |words: &[&str]| words.iter().map(|word| word.trim().len()).sum::<usize>() as f32;
    let kept: f32 = same.iter().map(|part| solid(&lists[0][part.before..part.before + part.len])).sum();
    if kept < ALIKE * (solid(&lists[0]) + solid(&lists[1])) / 2. {
        return None;
    }
    let changed = |list: usize| {
        let words = &lists[list];
        let mut starts = vec![0];
        starts.extend(words.iter().scan(0, |at, word| {
            *at += word.len();
            Some(*at)
        }));
        let (mut out, mut from) = (Vec::new(), 0);
        for part in &same {
            let at = if list == 0 { part.before } else { part.after };
            out.push(starts[from]..starts[at]);
            from = at + part.len;
        }
        out.push(starts[from]..starts[words.len()]);
        out.retain(|range: &Range<usize>| !range.is_empty());
        out
    };
    Some([changed(0), changed(1)])
}

/// The words, the runs of spaces and the single signs that `line` consists of.
fn words(line: &str) -> Vec<&str> {
    let class = |c: char| match c {
        c if c.is_alphanumeric() || c == '_' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    };
    let (mut out, mut rest) = (Vec::new(), line);
    while let Some(first) = rest.chars().next() {
        let end = match class(first) {
            2 => first.len_utf8(),
            kind => rest.find(|c| class(c) != kind).unwrap_or(rest.len()),
        };
        let (word, tail) = rest.split_at(end);
        out.push(word);
        rest = tail;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two lists as one: what only the first has with a minus, and what only the second has with a plus.
    fn joined(before: &str, after: &str) -> String {
        let (a, b): (Vec<&str>, Vec<&str>) = (before.split(' ').collect(), after.split(' ').collect());
        let (mut out, mut at) = (Vec::new(), (0, 0));
        let end = Common { before: a.len(), after: b.len(), len: 0 };
        for part in common(&a, &b).into_iter().chain([end]) {
            out.extend(a[at.0..part.before].iter().map(|item| format!("-{item}")));
            out.extend(b[at.1..part.after].iter().map(|item| format!("+{item}")));
            out.extend(a[part.before..part.before + part.len].iter().map(|item| item.to_string()));
            at = (part.before + part.len, part.after + part.len);
        }
        out.join(" ")
    }

    #[test]
    fn what_both_have_stays_and_the_rest_is_removed_and_added() {
        assert_eq!(joined("a b c d", "a x c d e"), "a -b +x c d +e");
        assert_eq!(joined("a b", "a b"), "a b");
        assert_eq!(joined("a b", "x y"), "-a -b +x +y");
        // One that moved is removed and added, and what stays is the most.
        assert_eq!(joined("f a b c d", "a b c d f"), "-f a b c d +f");
        // No item is there only once.
        assert_eq!(joined("{ } { } x x", "x x { } { }"), "+x +x { } { } -x -x");
        assert_eq!(joined("a } } b", "a } b"), "a } -} b");
    }

    #[test]
    fn an_item_that_is_there_once_says_more_than_many_that_are_not() {
        let before = "one { } two { }";
        assert_eq!(joined(before, "two { }"), "-one -{ -} two { }");
        assert_eq!(joined(before, "one { } new { } two { }"), "one { } +new +{ +} two { }");
    }

    #[test]
    fn whatever_the_lists_are_the_parts_are_the_same_in_both_and_in_order() {
        let mut seed = 7u64;
        let mut below = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for round in 0..400 {
            let kinds = 1 + round % 40;
            let mut list = |len: u64| (0..len).map(|_| below(kinds)).collect::<Vec<u64>>();
            let (a, b) = (list(round % 60), list(round % 37));
            let mut at = (0, 0);
            for (index, part) in common(&a, &b).into_iter().enumerate() {
                let Common { before, after, len } = part;
                assert!(len > 0 && before >= at.0 && after >= at.1, "{a:?} {b:?}");
                assert!(index == 0 || (before, after) != at, "two parts touch: {a:?} {b:?}");
                assert_eq!(a[before..before + len], b[after..after + len]);
                at = (before + len, after + len);
            }
            // Next to each other in both, and yet not found.
            assert_eq!(common(&a, &a).len(), usize::from(!a.is_empty()));
        }
    }

    #[test]
    fn very_long_lists_of_a_few_items_count_as_different_and_take_no_table() {
        let (a, b): (Vec<u32>, Vec<u32>) = ((0..5000).map(|i| i % 2).collect(), (0..5001).map(|i| 2 + i % 2).collect());
        assert!(common(&a, &b).is_empty());
    }

    #[test]
    fn the_changed_words_of_two_lines_that_are_alike() {
        let changed = |before: &str, after: &str| {
            let ranges = changed_words(before, after)?;
            let of = |line: &str, ranges: &[Range<usize>]| ranges.iter().map(|r| line[r.clone()].into()).collect();
            Some([of(before, &ranges[0]), of(after, &ranges[1])])
        };
        let some = |before: &[&str], after: &[&str]| {
            Some([before, after].map(|list| list.iter().map(|s| s.to_string()).collect::<Vec<String>>()))
        };
        assert_eq!(changed("  let a = one(2);", "  let b = one(2, 3);"), some(&["a"], &["b", ", 3"]));
        assert_eq!(changed("say hello world now ok", "say good bye now ok"), some(&["hello world"], &["good bye"]));
        assert_eq!(changed("é = 1;", "é = 2;"), some(&["1"], &["2"]));
        assert_eq!(changed("Ok(text)", "Ok(text.trim().to_string())"), some(&[], &[".trim().to_string()"]));
        assert_eq!(changed("    one", "    two"), None, "only the indent is the same");
        assert_eq!(changed("", ""), some(&[], &[]));
        assert_eq!(changed_words(&"a ".repeat(1500), "a"), None);
    }
}
