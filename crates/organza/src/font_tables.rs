//! Organza's own reading of a font's layout tables, for a fast path of simple text.
//!
//! A backend that shapes with the system, such as Core Text, may shape a
//! string itself when the system would give each character the font's own glyph
//! for it, change no glyph but by rules it can follow, and move no glyph but by
//! the advance of a pair. The [`SimplePlan`] of a font file says when that holds.
//! It is made once from the bytes of the font's tables, which the backend hands
//! over, and then answers for each string without allocating.
//!
//! - The fast characters are Latin, Greek, Cyrillic, common punctuation, currency
//!   signs and a few symbols ([`is_fast_char`]), and only those the font has.
//! - A character whose glyph a lookup may replace by several or by one of a choice,
//!   or move other than by kerning its pair, whatever is near it, is not fast.
//! - What a lookup does only to some characters next to each other is kept as a
//!   sequence, when the plan cannot follow it: a string that holds one is not
//!   fast, such as two em dashes in SF, which form a ligature.
//! - A substitution of one glyph by the glyph before it and the one after it, such
//!   as SF's colon between digits, is kept as a [`Ctx1`], which the plan applies.
//!
//! What the plan does not understand makes it take less, never take wrongly. A
//! table it cannot read, or one that takes too long to read, gives no fast
//! characters at all ([`SimplePlan::refused`]). The reading checks every offset
//! and counts its work, so bytes made to break it only make it refuse.
//!
//! The plan reads the lookups of the default language systems of Latin, Cyrillic,
//! Greek and the default script, with the features that Core Text applies when
//! asked for none. It does not read `locl` of other languages, and so suits
//! text without a language. Glyph advances, kerning included, are for the backend
//! to learn from the system: the plan says only which glyphs a string is. A
//! feature the backend asks for, such as `tnum` for tabular figures, is not in
//! the plan either: the glyphs it gives are the backend's to learn, and the
//! plan's are those the default features give.

mod aat;
mod analysis;
mod cmap;
mod context;
mod layout;
mod read;

#[cfg(test)]
mod tests;

pub use read::Refused;

use analysis::State;
use read::{GlyphSet, Glyphs, Read, WORK, Work, within};

use crate::order::sort_by_key;

/// The bytes of the tables of one font, as the backend reads them from the font
/// file. A table the font lacks is `None`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FontTables<'a> {
    /// Characters to glyphs. Without it no character is fast.
    pub cmap: Option<&'a [u8]>,
    /// OpenType substitutions.
    pub gsub: Option<&'a [u8]>,
    /// OpenType positioning.
    pub gpos: Option<&'a [u8]>,
    /// OpenType glyph classes, which say which glyphs a lookup skips.
    pub gdef: Option<&'a [u8]>,
    /// Apple's substitutions. With it, the system may shape with it in place of
    /// GSUB, so the plan follows no rule of GSUB.
    pub morx: Option<&'a [u8]>,
    /// The older form of morx, which the plan does not read: a font with it gets
    /// no fast characters.
    pub mort: Option<&'a [u8]>,
    /// Kerning of pairs, in its OpenType or Apple form.
    pub kern: Option<&'a [u8]>,
    /// Apple's extended kerning.
    pub kerx: Option<&'a [u8]>,
}

/// The characters a string of the fast path may hold, as ranges. U+00AD, the
/// soft hyphen, is left out: the system drops it or draws no glyph.
const FAST: [(u32, u32); 11] = [
    (0x20, 0x7E),
    (0xA0, 0x24F),
    // Greek and Coptic, then Cyrillic up to the combining marks at U+0483.
    (0x370, 0x482),
    (0x48A, 0x4FF),
    (0x2010, 0x2027),
    (0x2030, 0x205E),
    (0x20A0, 0x20C0),
    (0x2116, 0x2116),
    (0x2122, 0x2122),
    (0x2190, 0x2193),
    (0x2212, 0x2212),
];

/// The number of places for fast characters, the soft hyphen's among them.
const SLOTS: usize = {
    let mut count = 0;
    let mut i = 0;
    while i < FAST.len() {
        count += (FAST[i].1 - FAST[i].0 + 1) as usize;
        i += 1;
    }
    count
};

/// The place of `c` among the fast characters.
fn slot(c: char) -> Option<usize> {
    let c = c as u32;
    let mut base = 0;
    for (first, last) in FAST {
        if c < first {
            return None;
        }
        if c <= last {
            return (c != 0xAD).then_some(base + (c - first) as usize);
        }
        base += (last - first + 1) as usize;
    }
    None
}

/// Every fast character, in order, with its place.
fn fast_chars() -> impl Iterator<Item = (usize, char)> {
    FAST.iter().flat_map(|&(first, last)| first..=last).filter_map(char::from_u32).filter_map(|c| Some((slot(c)?, c)))
}

/// Whether `c` is one of the characters the fast path may take in any font:
/// U+0020–007E, U+00A0–024F but the soft hyphen, U+0370–0482, U+048A–04FF,
/// U+2010–2027, U+2030–205E, U+20A0–20C0, U+2116, U+2122, U+2190–2193 and U+2212.
pub fn is_fast_char(c: char) -> bool {
    slot(c).is_some()
}

/// What a font allows the fast path, read from its tables once.
#[derive(Clone, Debug)]
pub struct SimplePlan {
    /// The font's glyph for each fast character, 0 when it has none.
    cmap: Box<[u16]>,
    /// As `cmap`, with 0 for the characters that are not safe.
    glyphs: Box<[u16]>,
    ligatures: Vec<Ligature>,
    /// (first glyph, ligature): each glyph that a sequence starts at. Sorted.
    starts: Vec<(u16, u32)>,
    steps: Vec<Ctx1>,
    refused: Option<Refused>,
}

/// A sequence of glyphs that the font changes in a way the plan does not follow:
/// most often it joins them into a ligature. Each part is the glyphs of fast
/// characters that may become a glyph of that part by the time the lookup runs, so
/// a string matches when each character's own glyph is in its part.
#[derive(Clone, Debug)]
pub struct Ligature {
    parts: Box<[Box<[u16]>]>,
}

impl Ligature {
    /// The parts, in order: sorted glyph ids.
    pub fn parts(&self) -> impl Iterator<Item = &[u16]> {
        self.parts.iter().map(|p| &p[..])
    }

    /// Whether the glyphs from the start of `glyphs` are this sequence.
    fn starts(&self, mut glyphs: impl Iterator<Item = u16>) -> bool {
        self.parts.iter().all(|part| glyphs.next().is_some_and(|g| part.binary_search(&g).is_ok()))
    }
}

/// A lookup whose substitutions each change one glyph by the glyph before it
/// and the glyph after it. Its rules are tried in order, and the first whose
/// glyphs match decides, even when it leaves the glyph as it is.
#[derive(Clone, Debug)]
pub struct Ctx1 {
    lookup: u16,
    rules: Box<[Rule]>,
    /// Every glyph some rule starts at.
    inputs: GlyphSet,
}

#[derive(Clone, Debug)]
struct Rule {
    /// (glyph, what it becomes), sorted by glyph.
    pairs: Box<[(u16, u16)]>,
    /// The glyph before, if the rule looks at it. No glyph before never matches.
    prev: Option<GlyphSet>,
    /// The glyph after, likewise.
    next: Option<GlyphSet>,
}

impl Ctx1 {
    fn new(lookup: u16, rules: Vec<Rule>) -> Ctx1 {
        let inputs = GlyphSet::new(rules.iter().flat_map(|r| r.pairs.iter().map(|p| (p.0, p.0))).collect(), false);
        Ctx1 { lookup, rules: rules.into_boxed_slice(), inputs }
    }

    /// The index of the lookup in GSUB.
    pub fn lookup(&self) -> u16 {
        self.lookup
    }

    /// Whether some rule starts at `glyph`.
    pub fn covers(&self, glyph: u16) -> bool {
        self.inputs.contains(glyph)
    }

    /// What `glyph` becomes between `prev` and `next`, or `None` when no rule
    /// matches. `None` stands for the edge of the text.
    pub fn substitute(&self, prev: Option<u16>, glyph: u16, next: Option<u16>) -> Option<u16> {
        if !self.inputs.contains(glyph) {
            return None;
        }
        let near = |set: &Option<GlyphSet>, glyph: Option<u16>| match set {
            None => true,
            Some(set) => glyph.is_some_and(|g| set.contains(g)),
        };
        self.rules.iter().find_map(|rule| {
            let at = rule.pairs.binary_search_by_key(&glyph, |p| p.0).ok()?;
            (near(&rule.prev, prev) && near(&rule.next, next)).then_some(rule.pairs[at].1)
        })
    }

    /// Applies the lookup to `glyphs` from the first to the last, as a shaper
    /// does: the glyph before is the one this lookup may have changed already,
    /// the glyph after is not yet.
    pub fn apply(&self, glyphs: &mut [u16]) {
        for i in 0..glyphs.len() {
            let prev = i.checked_sub(1).map(|p| glyphs[p]);
            if let Some(to) = self.substitute(prev, glyphs[i], glyphs.get(i + 1).copied()) {
                glyphs[i] = to;
            }
        }
    }
}

impl SimplePlan {
    /// Reads `tables`. A table that cannot be read gives a plan that takes no
    /// string, with the reason in [`SimplePlan::refused`].
    pub fn new(tables: &FontTables) -> SimplePlan {
        let mut plan = SimplePlan {
            cmap: vec![0; SLOTS].into_boxed_slice(),
            glyphs: vec![0; SLOTS].into_boxed_slice(),
            ligatures: Vec::new(),
            starts: Vec::new(),
            steps: Vec::new(),
            refused: None,
        };
        if let Err(refused) = plan.read(tables) {
            plan.glyphs.fill(0);
            plan.ligatures.clear();
            plan.starts.clear();
            plan.steps.clear();
            plan.refused = Some(refused);
        }
        plan
    }

    fn read(&mut self, tables: &FontTables) -> Read<()> {
        let work = Work::new(WORK);
        if tables.mort.is_some() {
            return Err(Refused { table: "mort", reason: "a table the plan does not read" });
        }
        let cmap = within("cmap", tables.cmap.ok_or(read::fail("no table")).and_then(|t| cmap::Cmap::read(t, &work)))?;
        let mut glyphs = Glyphs::default();
        for (slot, c) in fast_chars() {
            let glyph = within("cmap", cmap.glyph(c, &work))?;
            self.cmap[slot] = glyph;
            if glyph != 0 {
                glyphs.insert(glyph);
            }
        }
        let gdef = within("GDEF", layout::Gdef::read(tables.gdef, &work))?;
        let mut state = State::new(work, gdef, glyphs);
        // A mark of the font may sit on the glyph before it, which the plan does not do.
        for glyph in state.cmap.clone().iter() {
            if state.gdef.class(glyph) == layout::MARK {
                within("GDEF", state.refuse(glyph))?;
            }
        }
        if let Some(gsub) = tables.gsub {
            within("GSUB", analysis::gsub(gsub, &mut state, tables.morx.is_none()))?;
        }
        if let Some(morx) = tables.morx {
            within("morx", aat::morx(morx, &mut state))?;
        }
        if let Some(gpos) = tables.gpos {
            within("GPOS", analysis::gpos(gpos, &mut state))?;
        }
        if let Some(kern) = tables.kern {
            within("kern", aat::kern(kern, &state.work))?;
        }
        if let Some(kerx) = tables.kerx {
            within("kerx", aat::kerx(kerx, &state.work))?;
        }
        for (glyph, &cmap) in self.glyphs.iter_mut().zip(&self.cmap) {
            *glyph = if cmap == 0 || state.bad.contains(cmap) { 0 } else { cmap };
        }
        for (index, ligature) in state.ligatures.iter().enumerate() {
            let first = ligature.parts.first().map_or(&[][..], |p| &p[..]);
            self.starts.extend(first.iter().map(|&g| (g, index as u32)));
        }
        sort_by_key(&mut self.starts, |&(glyph, index)| (glyph as u64) << 32 | index as u64);
        self.ligatures = state.ligatures;
        self.steps = state.steps;
        Ok(())
    }

    /// Why the plan takes no string, if a table could not be read.
    pub fn refused(&self) -> Option<Refused> {
        self.refused
    }

    /// The font's glyph for `c` if `c` is a fast character the font has and that
    /// is safe, before any [`Ctx1`] changes it.
    pub fn glyph(&self, c: char) -> Option<u16> {
        slot(c).map(|s| self.glyphs[s]).filter(|&g| g != 0)
    }

    /// The fast characters that the font has but that are not safe, in order.
    pub fn unsafe_chars(&self) -> impl Iterator<Item = char> + '_ {
        fast_chars().filter(|&(s, _)| self.cmap[s] != 0 && self.glyphs[s] == 0).map(|(_, c)| c)
    }

    /// The fast characters that are safe in this font, in order.
    pub fn safe_chars(&self) -> impl Iterator<Item = char> + '_ {
        fast_chars().filter(|&(s, _)| self.glyphs[s] != 0).map(|(_, c)| c)
    }

    /// The ligatures that a string of safe characters may form, and the other
    /// sequences that the plan does not take.
    pub fn ligatures(&self) -> &[Ligature] {
        &self.ligatures
    }

    /// The substitutions the plan makes, in the order of their lookups.
    pub fn contexts(&self) -> &[Ctx1] {
        &self.steps
    }

    /// Applies every [`Ctx1`] to `glyphs`, in the order of their lookups.
    pub fn apply(&self, glyphs: &mut [u16]) {
        for step in &self.steps {
            step.apply(glyphs);
        }
    }

    /// Whether the fast path may shape `text`: each character is safe, and no
    /// [`Ligature`] is in it. Allocates nothing.
    pub fn check(&self, text: &str) -> bool {
        let own = |c: char| self.glyph(c).unwrap_or(0);
        text.char_indices().all(|(at, c)| {
            let glyph = own(c);
            glyph != 0 && !self.joins(glyph, text[at..].chars().map(own))
        })
    }

    /// Writes the glyphs of `text` to `out`, one for each character, after every
    /// [`Ctx1`], and says whether the fast path may shape it. When it may not,
    /// `out` holds no meaning. Allocates nothing once `out` has room.
    pub fn glyphs(&self, text: &str, out: &mut Vec<u16>) -> bool {
        out.clear();
        for c in text.chars() {
            match self.glyph(c) {
                Some(glyph) => out.push(glyph),
                None => return false,
            }
        }
        if (0..out.len()).any(|i| self.joins(out[i], out[i..].iter().copied())) {
            return false;
        }
        self.apply(out);
        true
    }

    /// Whether a ligature starts at `first`, the first of `glyphs`.
    fn joins(&self, first: u16, glyphs: impl Iterator<Item = u16> + Clone) -> bool {
        let at = self.starts.partition_point(|s| s.0 < first);
        self.starts[at..]
            .iter()
            .take_while(|s| s.0 == first)
            .any(|&(_, index)| self.ligatures[index as usize].starts(glyphs.clone()))
    }
}
