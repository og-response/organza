//! Organza's own shaping of simple text, which gives what a CTLine gives without
//! making one, and allocates nothing.
//!
//! The [`SimplePlan`] of a font's tables says which strings Core Text shapes
//! with no more than the font's own glyphs, the substitutions the plan follows
//! and the advances of pairs. For those strings the glyphs and their advances
//! are learned from Core Text's own lines, and a string all of whose pairs are
//! known is shaped from them:
//!
//! - A character's glyph is the one Core Text gives it alone, which has the
//!   features the face asks for, such as tabular figures, unless a context of
//!   the plan changes it.
//! - The advance of a glyph is known by its character, its glyph, the character
//!   and glyph after it, the script of the text, and whether any glyph of the
//!   line is not the font's own. Core Text gives one glyph a different advance
//!   for two characters, and all advances of a line shift a little when a glyph
//!   is substituted, so all of them are in the key.
//! - Core Text gives punctuation, digits and spaces the script of a letter near
//!   them, and a font may kern a pair otherwise in each script. A text of
//!   letters of one script, Latin, Greek or Cyrillic, gives every character of it
//!   that script, so its advances are known by it. A text of two scripts is not
//!   taken.
//! - Core Text gives a pair a slightly different advance in the first line that
//!   uses it than in every line after. The advances are learned from a second
//!   line of the same text, so they are those of every later line.
//! - A glyph's x is the sum of the advances before it, added in `f64` from 0 as
//!   Core Text adds them, then made an `f32`. The width is the whole sum.
//!
//! A line learned from is checked whole first: one run of the font asked for,
//! one glyph for each character with the glyph the fast path would give, no
//! vertical offset, every x equal to the sum, and the width equal to it as an
//! `f32`. Otherwise nothing is learned from it, and the text keeps taking Core
//! Text's path.

use std::hash::Hasher;
use std::rc::Rc;

use organza::font_tables::{FontTables, SimplePlan};
use organza::hash::{FastHasher, FastMap};
use organza::text::{FontId, ShapedGlyph, ShapedRun};

use crate::line_text::OrganzaLineText;
use crate::sys::core_foundation::{CFData, CFDictionary};
use crate::sys::core_text::{CTFont, CTLine};
use crate::sys::geometry::{CGPoint, CGSize};

/// The tables a plan reads, in the order of [`FontTables`].
const TAGS: [[u8; 4]; 8] = [*b"cmap", *b"GSUB", *b"GPOS", *b"GDEF", *b"morx", *b"mort", *b"kern", *b"kerx"];

/// Characters whose glyph a language other than the default changes (`locl`):
/// Bulgarian and Serbian forms of Cyrillic letters. A face that does not give
/// them their own glyphs in a line has no fast path.
const LOCAL_FORMS: [char; 5] = ['б', 'г', 'д', 'п', 'т'];

/// The most glyphs and advances kept for one face at one size. A size that
/// has learned this many starts over.
pub(crate) const MAX_PER_SIZE: usize = 1 << 14;

/// The most glyphs and advances kept for all sizes together, about 2.5 MB. When
/// they would be more, a size not used for a while gives up what it learned, or
/// else nothing more is learned.
pub(crate) const MAX_LEARNED: usize = 1 << 16;

/// The shapes after the first at a size before the size learns. A size asked
/// for only while a text size is animated, or while a page is zoomed, would
/// learn what no later text uses: such a size takes Core Text's path alone.
pub(crate) const LEARN_AFTER: u64 = 256;

/// The shapes after which a size not used since gives up what it learned, if
/// another needs the room.
pub(crate) const STALE: u64 = 4096;

/// The longest text in bytes that the fast path takes. Core Text kerns no pair
/// of a line longer than 10 240 UTF-16 units, so such a line would teach
/// advances that a short text does not have.
pub(crate) const MAX_TEXT: usize = 4096;

/// The character after the last one. Every fast character is below it.
pub(crate) const END: u16 = 0x3FFF;

/// The glyph after the last one, which no font has.
const END_GLYPH: u16 = 0xFFFF;

/// The glyphs read from a run at a time, into memory on the stack.
const CHUNK: usize = 64;

/// What the fast path knows of one face at one size.
#[derive(Default)]
pub(crate) struct Learned {
    /// The glyph Core Text gives each character alone.
    glyphs: FastMap<u16, u16>,
    /// The advance of a glyph in a line, by [`key`].
    advances: FastMap<u64, f64>,
}

impl Learned {
    /// The glyphs and advances known.
    pub fn len(&self) -> usize {
        self.glyphs.len() + self.advances.len()
    }
}

/// The script Core Text gives every character of a text: that of its letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Script {
    /// A text of punctuation, digits, spaces and symbols alone.
    Common,
    Latin,
    Greek,
    Cyrillic,
}

impl Script {
    /// The script of a fast character, `Common` for one that takes the script
    /// of the letters near it. `None` for a Coptic letter and the places of
    /// Greek with no character, whose script is neither.
    pub(crate) fn of(c: char) -> Option<Script> {
        match c as u32 {
            0x41..=0x5A | 0x61..=0x7A | 0xAA | 0xBA | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x24F => Some(Script::Latin),
            0x374 | 0x37E | 0x385 | 0x387 => Some(Script::Common),
            0x378..=0x379 | 0x380..=0x383 | 0x38B | 0x38D | 0x3A2 | 0x3E2..=0x3EF => None,
            0x370..=0x3FF => Some(Script::Greek),
            0x400..=0x4FF => Some(Script::Cyrillic),
            _ => Some(Script::Common),
        }
    }

    /// The script of a text of fast characters, `None` when its letters are of
    /// two scripts.
    pub(crate) fn of_text(text: &str) -> Option<Script> {
        let mut script = Script::Common;
        for c in text.chars() {
            match Script::of(c)? {
                Script::Common => {}
                own if script == Script::Common => script = own,
                own if own != script => return None,
                _ => {}
            }
        }
        Some(script)
    }
}

/// How a text is shaped as a whole: the script of its characters, and whether a
/// glyph of it is not the font's own.
#[derive(Clone, Copy)]
struct Whole {
    script: Script,
    changed: bool,
}

/// The key of an advance: the character, the script of the text, the glyph,
/// the character after it, whether a glyph of the text is not the font's own,
/// and the glyph after it. Every fast character is below U+4000, so the top two
/// bits of each character are free.
fn key(c: u16, whole: Whole, glyph: u16, next: u16, next_glyph: u16) -> u64 {
    u64::from(c)
        | (whole.script as u64) << 14
        | u64::from(glyph) << 16
        | u64::from(next) << 32
        | u64::from(whole.changed) << 46
        | u64::from(next_glyph) << 48
}

/// What the fast path did with a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fast {
    /// The run is written.
    Shaped,
    /// The plan takes the text, but a glyph or an advance is not known yet.
    Unknown,
    /// The plan does not take the text.
    Refused,
}

/// The plans of the faces, and the memory of the text being shaped.
#[derive(Default)]
pub(crate) struct SimpleShaper {
    /// The plan of each face, by its index, once the face shaped a text: `None`
    /// when it has no fast path.
    faces: Vec<Option<Option<Rc<SimplePlan>>>>,
    /// The plans made, by a digest of their tables. The faces of one font file
    /// have the same tables and share one plan.
    files: Vec<(u64, Rc<SimplePlan>)>,
    /// The glyphs and advances known in all sizes.
    pub learned: usize,
    /// The texts shaped so far, which tell how long ago a size was used.
    pub shapes: u64,
    /// Before this many shapes, no size is old enough to give up its room.
    pub full_until: u64,
    /// The shapes at a size before it learns: [`LEARN_AFTER`], or 0 in the tests of the fast path's results.
    pub learn_after: u64,
    /// The glyphs of the text being shaped, one for each character, at most [`MAX_TEXT`]. Only the memory is kept.
    pub(crate) glyphs: Vec<u16>,
    /// The advances of the line being learned from. Only the memory is kept.
    pub(crate) advances: Vec<f64>,
    /// Lines whose advances disagreed with those learned before.
    #[cfg(test)]
    pub(crate) disagreed: usize,
    /// Lines made to learn from.
    #[cfg(test)]
    pub(crate) lines: usize,
}

impl SimpleShaper {
    /// A shaper that has made no plan and learned nothing.
    pub fn new() -> Self {
        SimpleShaper { learn_after: LEARN_AFTER, ..SimpleShaper::default() }
    }

    /// The plan of `face`, whose font is `font` with `attributes` at some size,
    /// made the first time it is asked for. `None` when the face has no fast path.
    pub fn plan(
        &mut self,
        face: FontId,
        font: &CTFont,
        attributes: &CFDictionary,
        text: &OrganzaLineText,
    ) -> Option<Rc<SimplePlan>> {
        let index = face.0 as usize;
        if self.faces.len() <= index {
            self.faces.resize(index + 1, None);
        }
        if let Some(plan) = &self.faces[index] {
            return plan.clone();
        }
        let plan = self.make_plan(font).filter(|plan| local_forms_are_own(plan, font, attributes, text));
        self.faces[index] = Some(plan.clone());
        plan
    }

    /// The number of plans made: one for each font file.
    #[cfg(test)]
    pub fn files(&self) -> usize {
        self.files.len()
    }

    /// The plan of the tables of `font`, shared with every face that has the same tables.
    fn make_plan(&mut self, font: &CTFont) -> Option<Rc<SimplePlan>> {
        let present = font.table_tags();
        let tables: Vec<Option<_>> = TAGS.iter().map(|tag| present.contains(tag).then(|| font.table(*tag))?).collect();
        let mut digest = FastHasher::default();
        for (tag, table) in TAGS.iter().zip(&tables) {
            digest.write(tag);
            digest.write(table.as_deref().map_or(&[][..], CFData::bytes));
        }
        let digest = digest.finish();
        if let Some((_, plan)) = self.files.iter().find(|(d, _)| *d == digest) {
            return Some(plan.clone());
        }
        let bytes: Vec<Option<&[u8]>> = tables.iter().map(|t| t.as_deref().map(CFData::bytes)).collect();
        let plan = SimplePlan::new(&FontTables {
            cmap: bytes[0],
            gsub: bytes[1],
            gpos: bytes[2],
            gdef: bytes[3],
            morx: bytes[4],
            mort: bytes[5],
            kern: bytes[6],
            kerx: bytes[7],
        });
        if plan.refused().is_some() {
            return None;
        }
        let plan = Rc::new(plan);
        self.files.push((digest, plan.clone()));
        Some(plan)
    }

    /// Writes the run of `text` in `face` to `out`, from what `learned` knows,
    /// if the plan takes the text and every glyph and advance is known.
    /// Allocates nothing once `out.glyphs` has room.
    pub fn shape(
        &mut self,
        plan: &SimplePlan,
        learned: &Learned,
        face: FontId,
        text: &str,
        out: &mut ShapedRun,
    ) -> Fast {
        let whole = match self.glyphs_of(plan, learned, text) {
            Ok(whole) => whole,
            Err(fast) => return fast,
        };
        out.glyphs.clear();
        let mut x = 0f64;
        let mut after = text.chars().skip(1).zip(self.glyphs.iter().skip(1));
        for ((byte, c), &glyph) in text.char_indices().zip(&self.glyphs) {
            let (next, next_glyph) = after.next().map_or((END, END_GLYPH), |(c, &g)| (c as u16, g));
            let Some(&advance) = learned.advances.get(&key(c as u16, whole, glyph, next, next_glyph)) else {
                out.glyphs.clear();
                return Fast::Unknown;
            };
            out.glyphs.push(ShapedGlyph { id: glyph, x: x as f32, y: 0., cluster: byte as u32, font: face });
            x += advance;
        }
        out.width = x as f32;
        Fast::Shaped
    }

    /// Writes the glyphs of `text` to `self.glyphs`, and says how the text is
    /// shaped as a whole. An error when the plan does not take the text, or the
    /// text is of two scripts, or when the glyph of a character is not known yet.
    fn glyphs_of(&mut self, plan: &SimplePlan, learned: &Learned, text: &str) -> Result<Whole, Fast> {
        if text.len() > MAX_TEXT || !plan.glyphs(text, &mut self.glyphs) {
            return Err(Fast::Refused);
        }
        let script = Script::of_text(text).ok_or(Fast::Refused)?;
        let mut changed = false;
        for (glyph, c) in self.glyphs.iter_mut().zip(text.chars()) {
            let own = plan.glyph(c).ok_or(Fast::Refused)?;
            if *glyph == own {
                *glyph = *learned.glyphs.get(&(c as u16)).ok_or(Fast::Unknown)?;
            }
            changed |= *glyph != own;
        }
        Ok(Whole { script, changed })
    }

    /// Learns the glyphs and advances of `text`, which the plan takes, from Core
    /// Text: its characters alone, then a line of the whole text. Call it after
    /// the line the text is drawn from, so that this one is the second. Returns
    /// the number of glyphs and advances it added.
    pub fn learn(
        &mut self,
        plan: &SimplePlan,
        learned: &mut Learned,
        font: &CTFont,
        attributes: &CFDictionary,
        line_text: &OrganzaLineText,
        text: &str,
    ) -> usize {
        let before = learned.len();
        for c in text.chars() {
            if learned.glyphs.contains_key(&(c as u16)) {
                continue;
            }
            #[cfg(test)]
            {
                self.lines += 1;
            }
            let Some(glyph) = glyph_alone(font, attributes, line_text, c.encode_utf8(&mut [0; 4])) else {
                return learned.len() - before;
            };
            learned.glyphs.insert(c as u16, glyph);
        }
        let Ok(whole) = self.glyphs_of(plan, learned, text) else {
            return learned.len() - before;
        };
        #[cfg(test)]
        {
            self.lines += 1;
        }
        let line = CTLine::new(line_text.set(text, attributes));
        if !self.read_advances(&line, font) || self.advances.len() != self.glyphs.len() {
            return learned.len() - before;
        }
        let sum = self.advances.iter().sum::<f64>();
        if line.width() as f32 != sum as f32 {
            return learned.len() - before;
        }
        // An advance known already that the line does not have means that Core Text shaped this line otherwise
        // than the one it was learned from, for a reason the plan does not know: the line teaches nothing.
        let keys = || {
            let mut after = text.chars().skip(1).zip(self.glyphs.iter().skip(1));
            text.chars().zip(&self.glyphs).zip(&self.advances).map(move |((c, &glyph), &advance)| {
                let (next, next_glyph) = after.next().map_or((END, END_GLYPH), |(c, &g)| (c as u16, g));
                (key(c as u16, whole, glyph, next, next_glyph), advance)
            })
        };
        if keys().any(|(key, advance)| learned.advances.get(&key).is_some_and(|&known| known != advance)) {
            #[cfg(test)]
            {
                self.disagreed += 1;
            }
            return learned.len() - before;
        }
        learned.advances.extend(keys());
        learned.len() - before
    }

    /// Reads the advances of `line` into `self.advances`, and says whether the
    /// line is as the fast path would make it: runs of `font` alone, with the
    /// glyphs of `self.glyphs`, each made from the character at its place, on
    /// the baseline and at the sum of the advances before it.
    fn read_advances(&mut self, line: &CTLine, font: &CTFont) -> bool {
        self.advances.clear();
        let mut x = 0f64;
        for run in line.runs() {
            if !run.font().is_some_and(|f| std::ptr::eq(f, font)) {
                return false;
            }
            let n = run.len();
            let (mut ids, mut positions, mut indices) = ([0; CHUNK], [CGPoint::default(); CHUNK], [0; CHUNK]);
            let mut advances = [CGSize::default(); CHUNK];
            for first in (0..n).step_by(CHUNK) {
                let count = (n - first).min(CHUNK);
                run.read(first, &mut ids[..count], &mut positions[..count], &mut indices[..count]);
                run.read_advances(first, &mut advances[..count]);
                for k in 0..count {
                    let at = self.advances.len();
                    // Every fast character is one UTF-16 unit, so its index is its place among the characters.
                    let same = self.glyphs.get(at) == Some(&ids[k])
                        && indices[k] == at as isize
                        && positions[k].y == 0.
                        && positions[k].x == x;
                    if !same {
                        return false;
                    }
                    self.advances.push(advances[k].width);
                    x += advances[k].width;
                }
            }
        }
        true
    }
}

/// The glyph Core Text gives `c` alone in `font`, if the line is one glyph of that font.
fn glyph_alone(font: &CTFont, attributes: &CFDictionary, line_text: &OrganzaLineText, c: &str) -> Option<u16> {
    let line = CTLine::new(line_text.set(c, attributes));
    let mut runs = line.runs();
    let run = runs.next()?;
    if runs.next().is_some() || run.len() != 1 || !run.font().is_some_and(|f| std::ptr::eq(f, font)) {
        return None;
    }
    let (mut id, mut position, mut index) = ([0], [CGPoint::default()], [0]);
    run.read(0, &mut id, &mut position, &mut index);
    Some(id[0])
}

/// Whether Core Text gives the letters that `locl` changes in some languages
/// the font's own glyphs, as the plan, which reads no `locl`, assumes.
fn local_forms_are_own(plan: &SimplePlan, font: &CTFont, attributes: &CFDictionary, text: &OrganzaLineText) -> bool {
    LOCAL_FORMS.iter().all(|&c| {
        plan.glyph(c).is_none_or(|own| glyph_alone(font, attributes, text, c.encode_utf8(&mut [0; 4])) == Some(own))
    })
}
