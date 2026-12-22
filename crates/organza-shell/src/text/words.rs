//! The runs of other scripts that were shaped before, most often words: the same characters in the same font, script
//! and direction always have the same glyphs. A system takes some microseconds for each of them.
//!
//! A run with a digit is not kept, since numbers seldom come twice, nor is a text that the fast path takes.

use organza::hash::FastMap;

use super::shape::{Glyph, Run};

/// The most UTF-16 units of a run that is kept.
const MAX_WORD: usize = 32;

/// The most runs kept. After more of them it starts over.
pub const MAX_WORDS: usize = 1 << 10;

/// The runs kept.
#[derive(Default)]
pub(super) struct Words {
    /// The glyphs by the key of the run. The cluster of a glyph is its first unit in the run.
    kept: FastMap<Box<[u16]>, Box<[Glyph]>>,
    /// The key of the run looked for last.
    key: Vec<u16>,
}

impl Words {
    /// The glyphs of `run`, whose characters are `units`, if they are kept.
    pub fn find(&mut self, run: &Run, units: &[u16]) -> Option<&[Glyph]> {
        self.key.clear();
        if units.len() > MAX_WORD || units.iter().any(|unit| (0x30..0x3A).contains(unit)) {
            return None;
        }
        let halves = |number: u32| [number as u16, (number >> 16) as u16];
        let [font, script] = [run.font.0, run.script.number].map(halves);
        let of = [font[0], font[1], script[0], script[1], u16::from(run.level % 2)];
        self.key.extend(of);
        self.key.extend_from_slice(units);
        self.kept.get(&self.key[..]).map(|glyphs| &glyphs[..])
    }

    /// Keeps `glyphs` for the run looked for last, if it is of those that are kept.
    pub fn keep(&mut self, glyphs: &[Glyph]) {
        if self.key.is_empty() {
            return;
        }
        if self.kept.len() == MAX_WORDS {
            self.kept.clear();
        }
        self.kept.insert(self.key[..].into(), glyphs.into());
    }

    /// How many runs are kept.
    pub fn len(&self) -> usize {
        self.kept.len()
    }
}
