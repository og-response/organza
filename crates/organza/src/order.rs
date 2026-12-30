//! One way to sort for all types.
//!
//! The standard library compiles its sort for each type and each comparison again, and each copy takes 3 to 10 KB of a
//! program. Here the keys are sorted as plain numbers, so there is one copy of the large part. For the few lists that a
//! frame sorts without memory of its own, such as the tracks of a grid, the standard one is still the right one.

/// Up to this many are sorted in their place, without memory.
const FEW: usize = 16;

/// Sorts `items` by `key`, the smallest first. Equal ones stay in the order they had.
pub fn sort_by_key<T>(items: &mut Vec<T>, key: impl Fn(&T) -> u64) {
    if items.len() <= FEW {
        for end in 1..items.len() {
            let own = key(&items[end]);
            let mut at = end;
            while at > 0 && key(&items[at - 1]) > own {
                items.swap(at - 1, at);
                at -= 1;
            }
        }
        return;
    }
    let mut places: Vec<u128> =
        items.iter().enumerate().map(|(i, item)| (key(item) as u128) << 64 | i as u128).collect();
    if places.is_sorted() {
        return;
    }
    places.sort_unstable();
    let mut from: Vec<Option<T>> = items.drain(..).map(Some).collect();
    items.extend(places.iter().filter_map(|&place| from[place as u64 as usize].take()));
}

/// A key that sorts up to four numbers as a tuple of them sorts.
pub(crate) fn pack(parts: &[u16]) -> u64 {
    parts.iter().fold(0, |key, &part| key << 16 | part as u64)
}

/// A key that sorts numbers as [`f32::total_cmp`] does.
pub fn key_of(x: f32) -> u64 {
    let bits = x.to_bits();
    (if bits >> 31 == 0 { bits | 1 << 31 } else { !bits }) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Rng;

    #[test]
    fn it_sorts_as_the_standard_library_does() {
        let mut rng = Rng(7);
        for round in 0..400 {
            let kinds = [2, 20, 1 << 20][round % 3];
            let items: Vec<(usize, usize)> = (0..rng.below(60)).map(|i| (rng.below(kinds), i)).collect();
            let (mut ours, mut theirs) = (items.clone(), items);
            sort_by_key(&mut ours, |&(key, _)| key as u64);
            theirs.sort_by_key(|&(key, _)| key);
            assert_eq!(ours, theirs);
        }
    }

    #[test]
    fn the_key_of_a_number_has_its_order() {
        let mut numbers = vec![
            0.,
            -0.,
            1.,
            -1.,
            0.1,
            -0.1,
            f32::MAX,
            f32::MIN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
            -f32::NAN,
            1e-40,
        ];
        sort_by_key(&mut numbers, |&x| key_of(x));
        assert!(numbers.is_sorted_by(|a, b| a.total_cmp(b).is_le()), "{numbers:?}");
    }
}
