//! The hash of Organza's own tables. The keys are small numbers and short
//! strings that the app itself makes, so the hash is made to be fast and
//! spread well. It is not made to withstand keys chosen to collide.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// A hash map with [`FastHasher`].
pub type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// A hash set with [`FastHasher`].
pub type FastSet<K> = HashSet<K, BuildHasherDefault<FastHasher>>;

/// 2^64 divided by the golden ratio, made odd: its multiples are spread evenly.
const STEP: u64 = 0x9e37_79b9_7f4a_7c15;

/// A hasher that takes in eight bytes with one multiplication.
#[derive(Clone, Debug, Default)]
pub struct FastHasher {
    state: u64,
}

impl FastHasher {
    /// Takes in one word. The 128-bit product is folded in half, so every bit
    /// of the word reaches both the low bits, which choose the bucket, and the
    /// high bits, which the table compares first.
    #[inline]
    fn word(&mut self, word: u64) {
        // The step added keeps a word of zero from leaving the state as it is.
        let product = u128::from(self.state.wrapping_add(STEP) ^ word) * u128::from(STEP);
        self.state = product as u64 ^ (product >> 64) as u64;
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.word(u64::from_le_bytes(*word));
        }
        // The length tells "a" from "a\0", and goes in even when it is zero.
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        self.word(u64::from_le_bytes(last));
        self.word(bytes.len() as u64);
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.word(u64::from(i));
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.word(u64::from(i));
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.word(u64::from(i));
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.word(i);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.word(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{BuildHasher, Hash};

    fn hash<T: Hash + ?Sized>(value: &T) -> u64 {
        BuildHasherDefault::<FastHasher>::default().hash_one(value)
    }

    /// The fullest of 4096 buckets and the fullest of the 128 values of the top seven bits.
    fn fullest(hashes: impl Iterator<Item = u64>) -> (u32, u32) {
        let (mut low, mut high) = (vec![0u32; 4096], [0u32; 128]);
        for h in hashes {
            low[(h & 4095) as usize] += 1;
            high[(h >> 57) as usize] += 1;
        }
        (low.into_iter().max().unwrap(), high.into_iter().max().unwrap())
    }

    #[test]
    fn small_numbers_shifted_numbers_and_pairs_spread_over_the_buckets() {
        // 4096 keys in 4096 buckets: a random hash fills none above about 9, and no top value above about 60.
        for shift in [0, 1, 8, 12, 20, 32, 40, 52] {
            let (low, high) = fullest((0..4096u64).map(|i| hash(&(i << shift))));
            assert!(low <= 14 && high <= 90, "shift {shift}: {low} {high}");
        }
        let (low, high) = fullest((0..64u32).flat_map(|a| (0..64u32).map(move |b| hash(&(a, b)))));
        assert!(low <= 14 && high <= 90, "pairs: {low} {high}");
        let (low, high) = fullest((0..4096u32).map(|i| hash(&(i as f32 * 0.5).to_bits())));
        assert!(low <= 14 && high <= 90, "float bits: {low} {high}");
        let (low, high) = fullest((0..4096).map(|i| hash(&format!("row {i}"))));
        assert!(low <= 14 && high <= 90, "strings: {low} {high}");
    }

    #[test]
    fn bytes_that_differ_only_in_length_or_place_hash_apart() {
        let keys: Vec<Vec<u8>> =
            (0..40).map(|n| vec![0; n]).chain((0..40).map(|n| [vec![0; n], vec![1]].concat())).collect();
        let hashes: FastSet<u64> = keys
            .iter()
            .map(|k| {
                let mut h = FastHasher::default();
                h.write(k);
                h.finish()
            })
            .collect();
        assert_eq!(hashes.len(), keys.len());
    }
}
