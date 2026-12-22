//! Organza's own shaping of simple text, which gives what DirectWrite gives without calling it, and allocates nothing.
//!
//! The [`SimplePlan`] of a font's tables says which strings DirectWrite shapes with no more than the font's own
//! glyphs, the substitutions that the plan follows and the advances of pairs. The advances are learned from the
//! texts that DirectWrite has shaped, at no cost but a look at its answer:
//!
//! - An advance is known by the script, the character and the one after it, in the design units of the font. It is the
//!   same at every size, so a face learns a pair once.
//! - DirectWrite gives punctuation, digits and spaces the script of the letter before them, and those at the start
//!   the script of the first letter. It shapes the letters of each script by themselves: the glyph before a letter of
//!   another script has the advance of a last glyph, and no substitution looks past it.
//! - An answer teaches only when it is what the fast path would give: a run for each stretch of one script, one
//!   glyph for each character with the glyph of the plan, no offsets, and advances of whole units. A face with
//!   tabular figures has other digits than the plan, always the same ones. If an answer disagrees with what is known,
//!   the font does something the plan does not see, and the face has no fast path any more.
//!
//! Most texts have no character that a substitution or a ligature could start at. A pair without one is marked as
//! plain, and a text of plain pairs is shaped by looking up each of them, without asking the plan.

use organza::font_tables::SimplePlan;
use organza::hash::FastMap;
use organza::text::{FontId, ShapedGlyph, ShapedRun};

use super::faces::{Features, features_of};
use super::script::Script;
use super::shape::Shaper;
use crate::sys::dwrite::GlyphOffset;

/// The most advances kept for one face. A face that has learned more starts over.
pub(super) const MAX_PAIRS: usize = 1 << 13;

/// The longest text in bytes that the fast path takes. A run of DirectWrite's path is not cut before that.
pub(super) const MAX_TEXT: usize = super::shape::MAX_RUN;

/// The character after the last one of a script. Every fast character is below it.
const END: u32 = 0x3FFF;

/// The glyph after the last one of a script, which no font has.
const END_GLYPH: u16 = 0xFFFF;

/// The characters of a text with their scripts.
struct Scripts<'a> {
    text: std::str::CharIndices<'a>,
    script: Script,
}

/// A character of a text that the fast path cannot take.
struct Foreign;

impl<'a> Scripts<'a> {
    fn of(text: &'a str) -> Result<Scripts<'a>, Foreign> {
        // The characters before the first letter are of its script.
        let first = text.chars().map(Script::of).find(|&script| script != Some(Script::Common));
        let script = first.unwrap_or(Some(Script::Common)).ok_or(Foreign)?;
        Ok(Scripts { text: text.char_indices(), script })
    }

    /// The next character: its byte, itself and its script.
    fn next(&mut self) -> Result<Option<(u32, char, Script)>, Foreign> {
        let Some((byte, c)) = self.text.next() else { return Ok(None) };
        match Script::of(c).filter(|_| u32::from(c) < END).ok_or(Foreign)? {
            Script::Common => {}
            own => self.script = own,
        }
        Ok(Some((byte as u32, c, self.script)))
    }

    /// Calls `each` with every character, its byte and its script, and the character after it if that is of the same
    /// script, for as long as it says so.
    fn pairs(&mut self, mut each: impl FnMut(u32, char, Script, Option<char>) -> bool) -> Result<bool, Foreign> {
        let mut this = self.next()?;
        while let Some((byte, c, script)) = this {
            let next = self.next()?;
            if !each(byte, c, script, next.filter(|n| n.2 == script).map(|n| n.1)) {
                return Ok(false);
            }
            this = next;
        }
        Ok(true)
    }
}

/// A glyph and its advance, in 32 bits: the glyph, 15 bits of design units, and whether the pair is plain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Known(u32);

impl Known {
    /// `None` when the advance is not whole or takes more bits.
    fn new(glyph: u16, advance: f32, plain: bool) -> Option<Known> {
        let units = advance as i32;
        let fits = units as f32 == advance && (-(1 << 14)..1 << 14).contains(&units);
        fits.then_some(Known(u32::from(glyph) << 16 | (units as u32 & 0x7FFF) << 1 | u32::from(plain)))
    }

    fn glyph(self) -> u16 {
        (self.0 >> 16) as u16
    }

    fn advance(self) -> f32 {
        // The bits of the units go to the top, and come back with their sign.
        f32::from((self.0 as u16 as i16) >> 1)
    }

    fn plain(self) -> bool {
        self.0 & 1 != 0
    }
}

/// The key of a character and the one after it. Every fast character has 14 bits.
fn pair_key(script: Script, c: char, next: Option<char>) -> u32 {
    u32::from(c) | next.map_or(END, u32::from) << 14 | (script as u32) << 28
}

/// The key of a glyph and the one after it, one of which is not the font's own for its character.
fn glyph_key(script: Script, glyph: u16, next: Option<u16>) -> u64 {
    u64::from(glyph) | u64::from(next.unwrap_or(END_GLYPH)) << 16 | (script as u64) << 32
}

/// What the fast path knows of one face.
#[derive(Default)]
struct Learned {
    /// The advances of glyphs that are the font's own for their characters, before one that is too.
    pairs: FastMap<u32, Known>,
    /// The other advances.
    changed: FastMap<u64, Known>,
    /// The glyphs that a face with features of its own has in place of those of the plan.
    forms: FastMap<u16, u16>,
    /// Whether an answer disagreed with what was known.
    off: bool,
}

/// What the fast path did with a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fast {
    /// The run is written.
    Shaped,
    /// The plan takes the text, but an advance is not known yet.
    Unknown,
    /// The plan does not take the text.
    Refused,
}

/// What the faces have learned, and the memory of the text being shaped.
#[derive(Default)]
pub(super) struct Simple {
    /// By the number of the font.
    faces: Vec<Learned>,
    /// The glyphs of the plan for the text looked at last, one for each character, and those of a part of it.
    glyphs: Vec<u16>,
    part: Vec<u16>,
    /// What the last answer taught.
    lessons: Vec<Lesson>,
}

/// The advance of one glyph of an answer.
struct Lesson {
    script: Script,
    /// The character and its glyph in the plan.
    this: (char, u16),
    /// Those after it.
    next: Option<(char, u16)>,
    known: Known,
}

impl Simple {
    /// Writes the run of `text` to `out`, whose glyphs are empty, if every advance in it is known. A design unit is
    /// `scale` logical pixels. `plan` gives the plan of the face, and is called only for a text of pairs that are
    /// not plain or not known.
    pub fn shape<'a>(
        &mut self,
        font: FontId,
        scale: f32,
        text: &str,
        plan: impl FnOnce() -> Option<&'a SimplePlan>,
        out: &mut ShapedRun,
    ) -> Fast {
        if text.len() > MAX_TEXT {
            return Fast::Refused;
        }
        let index = font.0 as usize;
        if let Some(learned) = self.faces.get(index) {
            if learned.off {
                return Fast::Refused;
            }
            let known = |c, script, next| learned.pairs.get(&pair_key(script, c, next)).copied().filter(|k| k.plain());
            match write(font, scale, text, known, out) {
                Ok(true) => return Fast::Shaped,
                Ok(false) => {}
                Err(Foreign) => return Fast::Refused,
            }
        }
        let Some(plan) = plan() else { return Fast::Refused };
        if !self.substitute(plan, text) {
            return Fast::Refused;
        }
        let Some(learned) = self.faces.get(index) else { return Fast::Unknown };
        let mut glyphs = self.glyphs.iter().copied();
        let mut glyph = glyphs.next();
        let known = |c, script, next: Option<char>| {
            let this = std::mem::replace(&mut glyph, glyphs.next())?;
            learned.known(plan, script, (c, this), next.zip(glyph))
        };
        match write(font, scale, text, known, out) {
            Ok(true) => Fast::Shaped,
            Ok(false) => Fast::Unknown,
            Err(Foreign) => Fast::Refused,
        }
    }

    /// Writes the glyphs that `plan` has for `text` to the list. DirectWrite substitutes the glyphs of each script by
    /// themselves. `false` when the fast path cannot take the text.
    fn substitute(&mut self, plan: &SimplePlan, text: &str) -> bool {
        self.glyphs.clear();
        let mut start = 0;
        let fits = Scripts::of(text).and_then(|mut scripts| {
            scripts.pairs(|byte, c, _, next| {
                if next.is_some() {
                    return true;
                }
                let end = byte as usize + c.len_utf8();
                let fits = plan.glyphs(&text[start..end], &mut self.part);
                self.glyphs.extend_from_slice(&self.part);
                start = end;
                fits
            })
        });
        matches!(fits, Ok(true))
    }

    /// Learns the advances of `text`, which [`Simple::shape`] just called unknown, from what DirectWrite gave for it.
    pub fn learn(&mut self, font: FontId, text: &str, plan: &SimplePlan, shaper: &Shaper) {
        let index = font.0 as usize;
        if self.faces.len() <= index {
            self.faces.resize_with(index + 1, Learned::default);
        }
        let learned = &mut self.faces[index];
        if learned.pairs.len() + learned.changed.len() + text.len() > MAX_PAIRS {
            *learned = Learned::default();
        }
        match learned.learn(font, text, plan, &self.glyphs, shaper, &mut self.lessons) {
            Ok(()) | Err(Stranger::Other) => {}
            Err(Stranger::Disagrees) => *learned = Learned { off: true, ..Learned::default() },
        }
    }

    /// Forgets everything.
    pub fn release(&mut self) {
        *self = Simple::default();
    }

    /// How many advances of `font` are known.
    #[cfg(test)]
    pub fn known(&self, font: FontId) -> usize {
        self.faces.get(font.0 as usize).map_or(0, |learned| learned.pairs.len() + learned.changed.len())
    }

    /// How many faces disagreed with what they had learned.
    #[cfg(test)]
    pub fn disagreed(&self) -> usize {
        self.faces.iter().filter(|learned| learned.off).count()
    }
}

/// Writes the run of `text`, whose glyphs and advances `known` gives. `Ok(false)` when it lacks one, and then `out`
/// is empty again.
fn write(
    font: FontId,
    scale: f32,
    text: &str,
    mut known: impl FnMut(char, Script, Option<char>) -> Option<Known>,
    out: &mut ShapedRun,
) -> Result<bool, Foreign> {
    let mut pen = 0f64;
    let done = Scripts::of(text)?.pairs(|byte, c, script, next| {
        let Some(known) = known(c, script, next) else { return false };
        out.glyphs.push(ShapedGlyph { id: known.glyph(), x: pen as f32, y: 0., cluster: byte, font });
        pen += f64::from(known.advance() * scale);
        true
    });
    if matches!(done, Ok(true)) {
        out.width = pen as f32;
    } else {
        out.glyphs.clear();
    }
    done
}

/// Why an answer teaches nothing.
enum Stranger {
    /// It is not of the kind that the fast path gives.
    Other,
    /// It contradicts an earlier one.
    Disagrees,
}

impl Learned {
    /// The advance of a character with its glyph in the plan, before another.
    fn known(&self, plan: &SimplePlan, script: Script, this: (char, u16), next: Option<(char, u16)>) -> Option<Known> {
        if own(plan, this) && next.is_none_or(|next| own(plan, next)) {
            self.pairs.get(&pair_key(script, this.0, next.map(|n| n.0))).copied()
        } else {
            self.changed.get(&glyph_key(script, this.1, next.map(|n| n.1))).copied()
        }
    }

    /// Learns from the answer that `shaper` holds for `text`, whose glyphs in the plan are `glyphs`.
    fn learn(
        &mut self,
        font: FontId,
        text: &str,
        plan: &SimplePlan,
        glyphs: &[u16],
        shaper: &Shaper,
        lessons: &mut Vec<Lesson>,
    ) -> Result<(), Stranger> {
        if !shaper.runs.iter().all(|run| run.font == font && !run.hidden()) {
            return Err(Stranger::Other);
        }
        // Every fast character is one unit of UTF-16, so a glyph for each character is one for each unit too.
        if shaper.glyphs.len() != glyphs.len() || shaper.runs.iter().any(|run| run.units != run.glyphs) {
            return Err(Stranger::Disagrees);
        }
        lessons.clear();
        let mut runs = shaper.runs.iter().map(|run| run.units.end).peekable();
        let alike = Scripts::of(text).and_then(|mut scripts| {
            scripts.pairs(|_, c, script, next| {
                let at = lessons.len();
                // A stretch of one script is a run.
                if runs.next_if_eq(&(at + 1)).is_some() != next.is_none() {
                    return false;
                }
                let next = next.map(|next| (next, glyphs[at + 1]));
                let plain = !is_changed(plan, glyphs[at]) && next.is_none_or(|n| !may_join(plan, glyphs[at], n.1));
                let known = Known::new(shaper.glyphs[at].id, shaper.glyphs[at].advance, plain);
                lessons.extend(known.map(|known| Lesson { script, this: (c, glyphs[at]), next, known }));
                known.is_some()
            })
        });
        if !matches!(alike, Ok(true)) {
            return Err(Stranger::Other);
        }
        let default = features_of(font) == Features::default();
        for (&Lesson { script, this, next, known }, answer) in lessons.iter().zip(&shaper.glyphs) {
            let form = if default { Some(this.1) } else { self.forms.get(&this.1).copied() };
            let agrees = answer.offset == GlyphOffset::default()
                && form.is_none_or(|form| form == known.glyph())
                && self.known(plan, script, this, next).is_none_or(|before| before == known);
            if !agrees {
                return Err(Stranger::Disagrees);
            }
            if !default {
                self.forms.insert(this.1, known.glyph());
            }
            if own(plan, this) && next.is_none_or(|next| own(plan, next)) {
                self.pairs.insert(pair_key(script, this.0, next.map(|n| n.0)), known);
            } else {
                self.changed.insert(glyph_key(script, this.1, next.map(|n| n.1)), known);
            }
        }
        Ok(())
    }
}

/// Whether the glyph of a character in the plan is the font's own for it.
fn own(plan: &SimplePlan, (c, glyph): (char, u16)) -> bool {
    plan.glyph(c) == Some(glyph)
}

/// Whether some substitution of the plan may change `glyph`.
fn is_changed(plan: &SimplePlan, glyph: u16) -> bool {
    plan.contexts().iter().any(|context| context.covers(glyph))
}

/// Whether a sequence that the plan does not take may start with `glyph` and `next`.
fn may_join(plan: &SimplePlan, glyph: u16, next: u16) -> bool {
    plan.ligatures().iter().any(|ligature| {
        let mut parts = ligature.parts();
        let mut has = |glyph: u16| parts.next().is_some_and(|part| part.binary_search(&glyph).is_ok());
        has(glyph) && has(next)
    })
}
