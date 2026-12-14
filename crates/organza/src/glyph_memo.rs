//! A small table of where glyphs sit in the atlas, read before the text backend is asked.

use crate::text::{AtlasGlyph, GlyphKey, ShapedGlyph};

/// A power of two. A page rarely shows more glyph, size and phase mixes at once.
const SLOTS: usize = 512;

/// One slot per hash: a new glyph replaces the one that shares its slot.
/// Only glyphs with a place are kept, so a refused one is asked for again.
pub(crate) struct GlyphMemo {
    slots: Vec<Option<(GlyphKey, AtlasGlyph)>>,
}

impl Default for GlyphMemo {
    fn default() -> Self {
        GlyphMemo { slots: vec![None; SLOTS] }
    }
}

impl GlyphMemo {
    /// The place of `key`, from the table or else from `ask`.
    pub fn get(&mut self, key: GlyphKey, ask: impl FnOnce(GlyphKey) -> Option<AtlasGlyph>) -> Option<AtlasGlyph> {
        let slot = &mut self.slots[slot_of(&key)];
        if let Some((held, place)) = slot
            && *held == key
        {
            return Some(*place);
        }
        let place = ask(key)?;
        *slot = Some((key, place));
        Some(place)
    }

    /// Forgets every place. The atlas no longer holds them.
    pub fn clear(&mut self) {
        self.slots.fill(None);
    }
}

/// Whether the text of `glyphs` is of a small alphabet: under three bytes a glyph, as Latin,
/// Greek and Cyrillic are. Chinese has more glyphs than slots, so the table would only cost time there.
pub(crate) fn small_alphabet(glyphs: &[ShapedGlyph]) -> bool {
    let (Some(first), Some(last)) = (glyphs.first(), glyphs.last()) else { return false };
    (first.cluster.abs_diff(last.cluster) as usize) < 3 * glyphs.len().saturating_sub(1).max(1)
}

fn slot_of(key: &GlyphKey) -> usize {
    let mixed = (key.glyph as u32).wrapping_mul(0x9E37)
        ^ (key.subpixel as u32).wrapping_mul(0x51)
        ^ (key.size_bits >> 8).wrapping_mul(0x85EB)
        ^ key.font.0;
    (mixed ^ (mixed >> 9)) as usize & (SLOTS - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::FontId;
    use std::collections::HashMap;

    fn key(glyph: u16, font: u32, size: f32, scale: f32, subpixel: u8) -> GlyphKey {
        GlyphKey { font: FontId(font), glyph, size_bits: size.to_bits(), scale_bits: scale.to_bits(), subpixel }
    }

    fn place(x: u16) -> AtlasGlyph {
        AtlasGlyph { atlas: [x, 0, 4, 8], ..Default::default() }
    }

    #[test]
    fn a_repeated_glyph_is_asked_for_once() {
        let mut memo = GlyphMemo::default();
        let mut asked = 0;
        for _ in 0..3 {
            memo.get(key(1, 0, 14., 2., 0), |_| {
                asked += 1;
                Some(place(7))
            });
        }
        assert_eq!(asked, 1);
    }

    #[test]
    fn small_alphabets_are_under_three_bytes_a_glyph() {
        let glyphs = |text: &str| -> Vec<ShapedGlyph> {
            text.char_indices()
                .map(|(i, _)| ShapedGlyph { id: 1, x: 0., y: 0., cluster: i as u32, font: FontId(0) })
                .collect()
        };
        for text in ["a", "Hello, 12", "\u{410}\u{411}\u{412}"] {
            assert!(small_alphabet(&glyphs(text)), "{text}");
        }
        for text in ["", "\u{4E00}\u{4E01}\u{4E02}", "\u{1F600}\u{1F601}"] {
            assert!(!small_alphabet(&glyphs(text)), "{text}");
        }
        let mut reversed = glyphs("\u{5D0}\u{5D1}\u{5D2}");
        reversed.reverse();
        assert!(small_alphabet(&reversed), "right to left");
    }

    #[test]
    fn a_refused_glyph_is_asked_for_again() {
        let mut memo = GlyphMemo::default();
        let k = key(1, 0, 14., 2., 0);
        assert_eq!(memo.get(k, |_| None), None);
        assert_eq!(memo.get(k, |_| Some(place(3))), Some(place(3)));
    }

    #[test]
    fn a_cleared_memo_asks_again() {
        let mut memo = GlyphMemo::default();
        let k = key(1, 0, 14., 2., 0);
        memo.get(k, |_| Some(place(1)));
        memo.clear();
        assert_eq!(memo.get(k, |_| Some(place(2))), Some(place(2)));
    }

    /// Far more keys than slots, so many share one, and keys that differ in one field only.
    #[test]
    fn keys_that_share_a_slot_never_get_each_others_place() {
        let mut memo = GlyphMemo::default();
        let mut places = HashMap::new();
        for round in 0..3 {
            for glyph in 0..400 {
                for (font, size, scale, subpixel) in
                    [(0, 14., 2., 0), (1, 14., 2., 0), (0, 14.5, 2., 0), (0, 14., 1., 0), (0, 14., 2., 3)]
                {
                    let k = key(glyph, font, size, scale, subpixel);
                    let next = places.len() as u16;
                    let want = *places.entry(k).or_insert(next);
                    assert_eq!(memo.get(k, |_| Some(place(want))), Some(place(want)), "round {round}");
                }
            }
        }
    }
}
