//! Simple text shaped with harfrust directly. cosmic-text builds a line, finds
//! the break points and lays the line out, and for text that is only words,
//! digits and single spaces, that all comes down to this: shape each word and
//! each space on its own, and add the advances in the order cosmic-text adds
//! them. The result has the same bits.
//!
//! Text that does not qualify, and any text where a check below fails, is left
//! to the caller, which shapes it with cosmic-text as before.

use std::sync::Arc;

use cosmic_text::fallback::FontFallbackIter;
use cosmic_text::{AttrsList, Font, FontSystem, fontdb};
use harfrust::{Direction, Feature, Script, ShapePlan, Tag, UnicodeBuffer};
use organza::text::FontId;
use unicode_script::Script as TextScript;

/// What a script (a face, a kind of word) may need at most: Latin, Greek,
/// Cyrillic, and the script of a word with no letter. More means the text is
/// left to cosmic-text.
const MOST_PLANS: usize = 8;

/// The glyphs that the buffer keeps between texts. A text that needed more
/// gives its room back at the next one.
const MOST_KEPT_GLYPHS: usize = 1 << 14;

/// A shaped glyph of the direct path, before it knows its font.
pub(crate) struct Glyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    pub cluster: u32,
}

/// The result of [`Direct::shape`]: the glyphs are in [`Direct::glyphs`].
pub(crate) struct Shaped {
    /// The face of the database that every glyph comes from.
    pub face: fontdb::ID,
    pub width: f32,
}

/// The kinds of word, by the scripts cosmic-text looks for fonts with.
const LATIN: usize = 0;
const GREEK: usize = 1;
const CYRILLIC: usize = 2;

/// The face that cosmic-text picks for one kind of word of a font, with the
/// shape plans that were made for it.
struct Ready {
    font: Arc<Font>,
    units_per_em: f32,
    plans: Vec<(Script, ShapePlan)>,
}

enum Kind {
    Unchecked,
    /// cosmic-text has no font for this kind of word.
    Refused,
    Ready(Ready),
}

/// What is kept for one font of the text: the features of its spec and what
/// each kind of word resolved to.
struct Entry {
    features: Vec<Feature>,
    kinds: [Kind; 3],
}

/// What shaping directly keeps between calls: the buffer of harfrust, the
/// glyphs of the last text, and, for each font, its shape plans.
#[derive(Default)]
pub(crate) struct Direct {
    buffer: Option<UnicodeBuffer>,
    pub glyphs: Vec<Glyph>,
    entries: Vec<Option<Entry>>,
}

/// The kind of a letter that qualifies, or `None`.
fn letter_kind(c: char) -> Option<usize> {
    match c as u32 {
        0x41..=0x5a | 0x61..=0x7a => Some(LATIN),
        0xaa | 0xb5 | 0xba | 0xc0..=0xd6 | 0xd8..=0xf6 | 0xf8..=0xff => Some(LATIN),
        0x386 | 0x388..=0x38a | 0x38c | 0x38e..=0x3a1 | 0x3a3..=0x3ce => Some(GREEK),
        0x400..=0x481 | 0x48a..=0x52f => Some(CYRILLIC),
        _ => None,
    }
}

/// What a character is to [`qualifies`].
const OTHER: u8 = 0;
const LATIN_LETTER: u8 = 1;
const DIGIT: u8 = 2;
const SPACE: u8 = 3;
/// '.' or ','.
const MARK: u8 = 4;
const GREEK_LETTER: u8 = 5;
const CYRILLIC_LETTER: u8 = 6;

/// The classes after which a space may come: a word or a number ends.
const ENDS_A_WORD: u8 = 1 << LATIN_LETTER | 1 << DIGIT | 1 << GREEK_LETTER | 1 << CYRILLIC_LETTER;
const GREEK_AND_CYRILLIC: u8 = 1 << GREEK_LETTER | 1 << CYRILLIC_LETTER;

/// The class of each ASCII character.
const ASCII: [u8; 128] = {
    let mut table = [OTHER; 128];
    let mut c = 0;
    while c < 128 {
        table[c] = match c as u8 {
            b'A'..=b'Z' | b'a'..=b'z' => LATIN_LETTER,
            b'0'..=b'9' => DIGIT,
            b' ' => SPACE,
            b'.' | b',' => MARK,
            _ => OTHER,
        };
        c += 1;
    }
    table
};

fn class_of_letter(c: char) -> u8 {
    match letter_kind(c) {
        Some(LATIN) => LATIN_LETTER,
        Some(GREEK) => GREEK_LETTER,
        Some(_) => CYRILLIC_LETTER,
        None => OTHER,
    }
}

/// Whether `c` is a letter that qualifies.
#[cfg(test)]
pub(crate) fn qualifying_letter(c: char) -> bool {
    letter_kind(c).is_some()
}

/// Whether `text` is of the shape that this module shapes: letters of ASCII,
/// Latin-1, Greek and Cyrillic, ASCII digits, one space between words, and
/// '.' or ',' between digits. No word has both Greek and Cyrillic letters.
/// A text that does not qualify is refused at its first character that does
/// not fit, or at once when it ends in a space or a mark.
pub(crate) fn qualifies(text: &str) -> bool {
    let bytes = text.as_bytes();
    if matches!(bytes.last(), None | Some(b' ' | b'.' | b',')) {
        return false;
    }
    let (mut last, mut word, mut at) = (SPACE, 0u8, 0);
    while at < bytes.len() {
        let byte = bytes[at];
        let this = if byte < 128 {
            at += 1;
            ASCII[byte as usize]
        } else {
            let c = text[at..].chars().next().unwrap_or('\0');
            at += c.len_utf8();
            class_of_letter(c)
        };
        match this {
            OTHER => return false,
            DIGIT => {}
            SPACE => {
                if ENDS_A_WORD >> last & 1 == 0 {
                    return false;
                }
                word = 0;
            }
            MARK => {
                if last != DIGIT {
                    return false;
                }
            }
            letter => {
                if last == MARK {
                    return false;
                }
                word |= 1 << letter;
                if word & GREEK_AND_CYRILLIC == GREEK_AND_CYRILLIC {
                    return false;
                }
            }
        }
        if last == MARK && this != DIGIT {
            return false;
        }
        last = this;
    }
    true
}

/// The kind of a word that qualifies.
fn word_kind(word: &str) -> usize {
    if word.is_ascii() {
        return LATIN;
    }
    word.chars().filter_map(letter_kind).find(|&k| k != LATIN).unwrap_or(LATIN)
}

impl Direct {
    /// How many shape plans are kept, over all fonts.
    #[cfg(test)]
    pub(crate) fn plans(&self) -> usize {
        self.entries
            .iter()
            .flatten()
            .flat_map(|e| &e.kinds)
            .map(|k| if let Kind::Ready(r) = k { r.plans.len() } else { 0 })
            .sum()
    }

    /// Shapes `text`, which must qualify, into [`Direct::glyphs`], or `None`
    /// when cosmic-text would not shape it with the one face that the font
    /// resolves to. `font` is the key of the font in the text and
    /// `list` its attributes.
    pub(crate) fn shape(
        &mut self,
        system: &mut FontSystem,
        font: FontId,
        list: &AttrsList,
        size: f32,
        text: &str,
    ) -> Option<Shaped> {
        debug_assert!(qualifies(text));
        let at = font.0 as usize;
        if self.entries.len() <= at {
            self.entries.resize_with(at + 1, || None);
        }
        let entry = self.entries[at].get_or_insert_with(|| Entry {
            features: list
                .defaults()
                .font_features
                .features
                .iter()
                .map(|f| Feature::new(Tag::new(f.tag.as_bytes()), f.value, 0..usize::MAX))
                .collect(),
            kinds: [Kind::Unchecked, Kind::Unchecked, Kind::Unchecked],
        });
        self.glyphs.clear();
        if self.glyphs.capacity() > MOST_KEPT_GLYPHS {
            self.glyphs = Vec::new();
        }
        let mut buffer = self.buffer.take().unwrap_or_default();
        let run = Run {
            entry,
            system,
            list,
            size,
            buffer: &mut buffer,
            glyphs: &mut self.glyphs,
            x: 0.,
            y: 0.,
            line: 0.,
            at: 0,
            face: None,
        };
        let shaped = run.text(text);
        buffer.clear();
        self.buffer = Some(buffer);
        if shaped.is_none() {
            self.glyphs.clear();
        }
        shaped
    }
}

/// The face of `kind` for `word`, found as cosmic-text finds the first font
/// of a run, or `None` when it has none.
fn resolve(system: &mut FontSystem, list: &AttrsList, kind: usize, word: &str) -> Option<Ready> {
    let attrs = list.defaults();
    let matches = system.get_font_matches(&attrs);
    let families = [&attrs.family];
    let scripts: &[TextScript] = match kind {
        LATIN => &[],
        GREEK => &[TextScript::Greek],
        _ => &[TextScript::Cyrillic],
    };
    let font = FontFallbackIter::new(system, &matches, &families, scripts, word, attrs.weight).next()?;
    let units_per_em = font.metrics().units_per_em as f32;
    (units_per_em > 0.).then_some(Ready { font, units_per_em, plans: Vec::new() })
}

/// One text being shaped: where the next glyph goes, as cosmic-text adds it
/// up, and what it is shaped with.
struct Run<'a> {
    entry: &'a mut Entry,
    system: &'a mut FontSystem,
    list: &'a AttrsList,
    size: f32,
    buffer: &'a mut UnicodeBuffer,
    glyphs: &'a mut Vec<Glyph>,
    x: f32,
    y: f32,
    /// The sum of the widths of the words so far.
    line: f32,
    /// The byte offset of the word that is next.
    at: usize,
    face: Option<fontdb::ID>,
}

impl Run<'_> {
    fn text(mut self, text: &str) -> Option<Shaped> {
        for (i, word) in text.split(' ').enumerate() {
            if i > 0 {
                self.word(" ", LATIN)?;
            }
            self.word(word, word_kind(word))?;
        }
        Some(Shaped { face: self.face?, width: 0. + self.line })
    }

    /// Shapes `word`, a word or one space, after the glyphs so far.
    fn word(&mut self, word: &str, kind: usize) -> Option<()> {
        if matches!(self.entry.kinds[kind], Kind::Unchecked) {
            self.entry.kinds[kind] = resolve(self.system, self.list, kind, word).map_or(Kind::Refused, Kind::Ready);
        }
        let Kind::Ready(ready) = &mut self.entry.kinds[kind] else { return None };
        if *self.face.get_or_insert(ready.font.id()) != ready.font.id() {
            return None;
        }
        self.buffer.set_direction(Direction::LeftToRight);
        self.buffer.push_str(word);
        self.buffer.guess_segment_properties();
        let script = self.buffer.script();
        let plan = match ready.plans.iter().position(|(s, _)| *s == script) {
            Some(plan) => plan,
            None => {
                if ready.plans.len() >= MOST_PLANS {
                    return None;
                }
                let plan = ShapePlan::new(
                    ready.font.shaper(),
                    Direction::LeftToRight,
                    Some(script),
                    None,
                    &self.entry.features,
                );
                ready.plans.push((script, plan));
                ready.plans.len() - 1
            }
        };
        let out = ready.font.shaper().shape_with_plan(
            &ready.plans[plan].1,
            std::mem::take(self.buffer),
            &self.entry.features,
        );
        let (em, size) = (ready.units_per_em, self.size);
        let mut width = 0f32;
        let mut complete = !out.glyph_infos().is_empty();
        self.glyphs.reserve(out.len());
        for (info, pos) in out.glyph_infos().iter().zip(out.glyph_positions()) {
            if info.glyph_id == 0 {
                complete = false;
                break;
            }
            let step = size * (pos.x_advance as f32 / em);
            width += step;
            self.glyphs.push(Glyph {
                id: info.glyph_id as u16,
                x: 0. + self.x + (pos.x_offset as f32 / em) * size,
                y: (pos.y_offset as f32 / em) * size - self.y,
                cluster: (self.at as u32) + info.cluster,
            });
            self.x += step;
            self.y += size * (pos.y_advance as f32 / em);
        }
        *self.buffer = out.clear();
        self.line += width;
        self.at += word.len();
        complete.then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_of_words_digits_and_single_spaces_qualifies() {
        for text in [
            "a",
            "1234.56",
            "1,234.56",
            "Hello world",
            "a1 b2",
            "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442} mir",
            "\u{3b1}\u{3b2}\u{3b3} 12",
            "\u{e9}t\u{e9}",
            "1.5.5",
            "3D",
        ] {
            assert!(qualifies(text), "{text:?}");
        }
    }

    #[test]
    fn everything_else_is_left_to_cosmic_text() {
        for text in [
            "",
            " ",
            "a ",
            " a",
            "a  b",
            "a.b",
            "a,b",
            ".5",
            "5.",
            "1..2",
            "1.,2",
            "1. 2",
            "$5",
            "-1",
            "50%",
            "a-b",
            "it's",
            "a\tb",
            "a\nb",
            "e\u{301}",
            "\u{5e9}\u{5dc}",
            "\u{645}",
            "\u{1f600}",
            "\u{4f60}",
            "\u{3b1}\u{43f}",
            "ab \u{3b1}\u{43f}",
            "\u{d7}",
            "\u{f7}",
            "\u{a0}",
            "\u{387}",
            "\u{482}",
            "\u{483}",
            "\u{345}",
            "\u{3cf}",
            "\u{37e}",
            "a\u{200b}b",
            "1\u{660}",
        ] {
            assert!(!qualifies(text), "{text:?}");
        }
    }

    #[test]
    fn what_qualifies_has_the_scripts_that_the_kinds_stand_for() {
        use unicode_script::UnicodeScript;
        let mut seen = [0usize; 3];
        for c in (0..0x600).filter_map(char::from_u32) {
            let Some(kind) = letter_kind(c) else { continue };
            seen[kind] += 1;
            let script = c.script();
            match kind {
                LATIN => assert!(
                    matches!(script, TextScript::Latin | TextScript::Common) && c.is_alphabetic(),
                    "{c:?} {script:?}"
                ),
                GREEK => assert!(script == TextScript::Greek && c.is_alphabetic(), "{c:?} {script:?}"),
                _ => assert!(script == TextScript::Cyrillic && c.is_alphabetic(), "{c:?} {script:?}"),
            }
        }
        assert!(seen.iter().all(|&n| n > 50), "{seen:?}");
    }
}
