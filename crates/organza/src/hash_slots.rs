//! A hash table for things that lie in a list of their own: it holds where in the list each one is.

/// Where the things with a hash are in their list. It holds eight bytes for each, next to one another, so that a
/// search reads one or two cache lines and touches the list only at a thing with the hash.
///
/// The table is open: a thing is at the slot its hash names or at the next free one after it, and no slot between
/// the two is free.
#[derive(Default)]
pub(crate) struct HashSlots {
    /// None, or a power of two, of which at most three quarters are taken.
    slots: Vec<Slot>,
    len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    hash: u32,
    /// The place in the list, or `NOTHING`.
    at: u32,
}

const NOTHING: u32 = u32::MAX;
const FREE: Slot = Slot { hash: 0, at: NOTHING };
/// The slots of the smallest table that holds something.
const LEAST: usize = 16;

/// The slots a table of `len` things has.
fn room_for(len: usize) -> usize {
    if len == 0 { 0 } else { (len * 4).div_ceil(3).next_power_of_two().max(LEAST) }
}

impl HashSlots {
    /// The place of the thing with this hash that `is_it` says yes to.
    pub fn find(&self, hash: u32, mut is_it: impl FnMut(u32) -> bool) -> Option<u32> {
        let mask = self.slots.len().checked_sub(1)?;
        let mut i = hash as usize & mask;
        loop {
            let slot = self.slots[i];
            if slot.at == NOTHING {
                return None;
            }
            if slot.hash == hash && is_it(slot.at) {
                return Some(slot.at);
            }
            i = (i + 1) & mask;
        }
    }

    /// Notes a thing with this hash at `at`.
    pub fn insert(&mut self, hash: u32, at: u32) {
        self.len += 1;
        if room_for(self.len) > self.slots.len() {
            self.rebuild();
        }
        self.put(Slot { hash, at });
    }

    /// Forgets the thing with this hash at `at`.
    pub fn remove(&mut self, hash: u32, at: u32) {
        let mask = self.slots.len() - 1;
        let mut free = self.slot_of(hash, at);
        let mut i = (free + 1) & mask;
        // Each one after it, up to a free slot, moves back into the gap, unless its hash names a slot past the gap.
        while self.slots[i].at != NOTHING {
            let from_home = i.wrapping_sub(self.slots[i].hash as usize) & mask;
            if from_home >= i.wrapping_sub(free) & mask {
                self.slots[free] = self.slots[i];
                free = i;
            }
            i = (i + 1) & mask;
        }
        self.slots[free] = FREE;
        self.len -= 1;
    }

    /// Notes that the thing with this hash at `from` is now at `to`.
    pub fn moved(&mut self, hash: u32, from: u32, to: u32) {
        let slot = self.slot_of(hash, from);
        self.slots[slot].at = to;
    }

    pub fn shrink_to_fit(&mut self) {
        if room_for(self.len) < self.slots.len() {
            self.rebuild();
        }
    }

    /// The slot that holds `at`, which has this hash.
    fn slot_of(&self, hash: u32, at: u32) -> usize {
        let mask = self.slots.len() - 1;
        let mut i = hash as usize & mask;
        while self.slots[i].at != at {
            debug_assert!(self.slots[i].at != NOTHING, "the table holds the thing");
            i = (i + 1) & mask;
        }
        i
    }

    /// Puts `slot` in the first free one from the slot its hash names.
    fn put(&mut self, slot: Slot) {
        let mask = self.slots.len() - 1;
        let mut i = slot.hash as usize & mask;
        while self.slots[i].at != NOTHING {
            i = (i + 1) & mask;
        }
        self.slots[i] = slot;
    }

    /// Moves to a table with the room `len` things need.
    fn rebuild(&mut self) {
        let old = std::mem::replace(&mut self.slots, vec![FREE; room_for(self.len)]);
        for slot in old.into_iter().filter(|s| s.at != NOTHING) {
            self.put(slot);
        }
    }

    /// The places noted, in the order of the slots, with their hashes.
    #[cfg(test)]
    pub fn iter(&self) -> impl Iterator<Item = (u32, u32)> {
        self.slots.iter().filter(|s| s.at != NOTHING).map(|s| (s.hash, s.at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Rng;

    /// Checks that the table finds each of `list`, holds nothing else, and has the room it should.
    fn check(slots: &HashSlots, list: &[(u32, u32)]) {
        for (at, &(hash, name)) in list.iter().enumerate() {
            let found = slots.find(hash, |at| {
                assert_eq!(list[at as usize].0, hash, "only things with the hash are looked at");
                list[at as usize].1 == name
            });
            assert_eq!(found, Some(at as u32), "{name} is found");
        }
        let mut held: Vec<(u32, u32)> = slots.iter().collect();
        held.sort_unstable_by_key(|&(_, at)| at);
        let listed: Vec<(u32, u32)> = list.iter().enumerate().map(|(at, &(hash, _))| (hash, at as u32)).collect();
        assert_eq!(held, listed);
        assert_eq!(slots.len, list.len());
        assert!(slots.slots.len() * 3 >= slots.len * 4, "a quarter is free");
    }

    #[test]
    fn a_table_that_things_come_to_and_go_from_finds_each_one_and_nothing_else() {
        // Few hashes and hashes near the end, so that things share them, crowd each other and go round.
        let spreads: [fn(&mut Rng) -> u32; 4] = [
            |rng| rng.below(5) as u32,
            |rng| (rng.below(40) as u32).wrapping_sub(20),
            |rng| rng.below(1 << 30) as u32 * 4,
            |rng| rng.below(3) as u32 * 64 + 60,
        ];
        for (seed, spread) in spreads.into_iter().enumerate() {
            let mut rng = Rng(seed as u64 + 1);
            let (mut slots, mut list, mut names) = (HashSlots::default(), Vec::new(), 0);
            for step in 0..3000 {
                // It grows for a while, then shrinks.
                if rng.below(10) < if step % 1000 < 500 { 7 } else { 3 } {
                    let hash = spread(&mut rng);
                    names += 1;
                    slots.insert(hash, list.len() as u32);
                    list.push((hash, names));
                } else if !list.is_empty() {
                    let at = rng.below(list.len());
                    let (hash, _) = list.swap_remove(at);
                    slots.remove(hash, at as u32);
                    if let Some(&(hash, _)) = list.get(at) {
                        slots.moved(hash, list.len() as u32, at as u32);
                    }
                }
                if step % 97 == 0 {
                    slots.shrink_to_fit();
                    assert_eq!(slots.slots.len(), room_for(list.len()));
                }
                check(&slots, &list);
                assert_eq!(slots.find(spread(&mut rng), |_| false), None);
            }
        }
    }

    #[test]
    fn a_table_of_nothing_takes_no_memory() {
        let mut slots = HashSlots::default();
        assert_eq!(slots.find(1, |_| true), None);
        slots.insert(1, 0);
        assert_eq!(slots.slots.len(), LEAST);
        slots.remove(1, 0);
        slots.shrink_to_fit();
        assert_eq!(slots.slots.capacity(), 0);
    }

    #[test]
    fn a_table_in_balance_makes_no_new_room() {
        let mut slots = HashSlots::default();
        for i in 0..96 {
            slots.insert(i * 7, i);
        }
        assert_eq!(slots.slots.len(), 128);
        let before = slots.slots.as_ptr();
        for i in 0..1000 {
            slots.remove((i % 96) * 7, i % 96);
            slots.insert((i % 96) * 7, i % 96);
        }
        assert_eq!(slots.slots.as_ptr(), before);
    }
}
