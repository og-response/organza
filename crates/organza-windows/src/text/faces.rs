//! The faces in use, each under the number that a run of text names it by.

use std::cell::OnceCell;
use std::ffi::c_void;
use std::ptr;

use organza::font_tables::{FontTables, SimplePlan};
use organza::text::{FontId, FontMetrics};

use super::colour::Colours;
use super::outline::Outlines;
use super::script::Script;
use crate::sys::com::Com;
use crate::sys::dwrite::{self, IDWriteFontFace, IDWriteFontFace3, IDWriteFontFace5, tag, value};

/// The features of OpenType that text is set with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) struct Features {
    /// Every digit has the same advance.
    pub tabular: bool,
    /// The common ligatures are off.
    pub apart: bool,
}

impl Features {
    /// The place of these features among all.
    pub fn index(self) -> usize {
        usize::from(self.tabular) | usize::from(self.apart) << 1
    }
}

/// The number of the face at `index` with `features`.
pub(super) fn font_id(index: usize, features: Features) -> FontId {
    FontId((index << 2 | features.index()) as u32)
}

/// The features that `font` is set with.
pub(super) fn features_of(font: FontId) -> Features {
    Features { tabular: font.0 & 1 != 0, apart: font.0 & 2 != 0 }
}

/// The number that stands for no font at all.
pub(super) const NO_FONT: FontId = FontId(u32::MAX);

/// A face that some text is set in.
pub(super) struct Face {
    pub face: Com<IDWriteFontFace5>,
    /// The measures of the font, in its design units.
    pub units: dwrite::FontMetrics,
    /// The glyph of a space and its advance in design units.
    pub space: (u16, i32),
    /// The weight of the face, and whether it is slanted: what a font that fills in for it is asked for.
    pub style: (u16, bool),
    /// The scripts that the font kerns by its `kern` table alone, which DirectWrite leaves to the one who asks.
    old_kerning: [bool; Script::TAGS.len()],
    /// What the font lets the fast path do, once a text asked. `None` when it has no fast path.
    plan: OnceCell<Option<SimplePlan>>,
    outlines: OnceCell<Outlines>,
    /// `None` when no glyph has colours of its own.
    colours: OnceCell<Option<Colours>>,
}

impl Face {
    pub fn new(face: Com<IDWriteFontFace5>) -> Face {
        let base: &IDWriteFontFace = &face;
        let mut units = dwrite::FontMetrics::default();
        let (mut space, mut advance) = (0, 0);
        // SAFETY: the calls write one struct, one glyph and one advance, and take one character and that glyph.
        let style = unsafe {
            base.GetMetrics(&mut units);
            // When a call fails, the glyph is the one for no character and its advance 0.
            let _ = base.GetGlyphIndices(&u32::from(' '), 1, &mut space);
            let _ = face.GetDesignGlyphAdvances(1, &space, &mut advance, 0);
            let face: &IDWriteFontFace3 = &face;
            (face.GetWeight().clamp(1, 1000) as u16, face.GetStyle() != value::FONT_STYLE_NORMAL)
        };
        // SAFETY: the call takes nothing.
        let pairs = unsafe { face.HasKerningPairs() } != 0;
        let gpos = pairs.then(|| Table::read(&face, *b"GPOS")).flatten();
        let old_kerning = Script::TAGS.map(|script| pairs && !gpos.as_ref().is_some_and(|t| kerns(t.bytes(), script)));
        Face {
            units,
            space: (space, advance),
            style,
            old_kerning,
            plan: OnceCell::new(),
            outlines: OnceCell::new(),
            colours: OnceCell::new(),
            face,
        }
    }

    /// The face as the oldest interface, which most calls take.
    pub fn base(&self) -> &IDWriteFontFace {
        &self.face
    }

    /// The pointer that the calls of DirectWrite take.
    pub fn as_ptr(&self) -> *mut IDWriteFontFace {
        self.face.as_ptr().cast()
    }

    /// How many logical pixels a design unit is at `size`: the factor that DirectWrite multiplies advances by.
    pub fn scale(&self, size: f32) -> f32 {
        size / f32::from(self.units.units_per_em)
    }

    /// Whether text of `script` is kerned by the font's `kern` table alone.
    pub fn has_old_kerning(&self, script: Script) -> bool {
        self.old_kerning[script as usize]
    }

    /// The ascent and descent at `size`.
    pub fn metrics(&self, size: f32) -> FontMetrics {
        let scale = self.scale(size);
        FontMetrics { ascent: f32::from(self.units.ascent) * scale, descent: f32::from(self.units.descent) * scale }
    }

    /// The plan of the fast path, made the first time a text asks for it.
    pub fn plan(&self) -> Option<&SimplePlan> {
        let make = || {
            let [cmap, gsub, gpos, gdef, kern] =
                [b"cmap", b"GSUB", b"GPOS", b"GDEF", b"kern"].map(|name| Table::read(&self.face, *name));
            fn bytes(table: &Option<Table>) -> Option<&[u8]> {
                table.as_ref().map(Table::bytes)
            }
            let tables = FontTables {
                cmap: bytes(&cmap),
                gsub: bytes(&gsub),
                gpos: bytes(&gpos),
                gdef: bytes(&gdef),
                kern: bytes(&kern),
                ..FontTables::default()
            };
            Some(SimplePlan::new(&tables)).filter(|plan| plan.refused().is_none())
        };
        self.plan.get_or_init(make).as_ref()
    }

    /// Where the outlines of the glyphs are read from.
    pub fn outlines(&self) -> &Outlines {
        self.outlines.get_or_init(|| Outlines::of(self))
    }

    /// The colours of the glyphs that have some of their own.
    pub fn colours(&self) -> Option<&Colours> {
        // SAFETY: the call takes nothing.
        let coloured = || unsafe { self.face.IsColorFont() } != 0;
        self.colours.get_or_init(|| coloured().then(|| Colours::of(self))).as_ref()
    }

    /// Forgets what can be read from the font again.
    pub fn release(&mut self) {
        (self.plan, self.outlines, self.colours) = Default::default();
    }
}

/// Whether a GPOS table kerns the pairs of `script`: whether the features of the script, or of the one that stands for
/// those that the table does not name, have the one for that. A table cut short has not.
fn kerns(gpos: &[u8], script: [u8; 4]) -> bool {
    let u16_at = |at: usize| Some(usize::from(u16::from_be_bytes(*gpos.get(at..)?.first_chunk()?)));
    let find = |tag: [u8; 4]| {
        let list = u16_at(4)?;
        let mut records = gpos.get(list + 2..)?.as_chunks::<6>().0.iter().take(u16_at(list)?);
        let record = records.find(|record| record[..4] == tag)?;
        Some(list + usize::from(u16::from_be_bytes([record[4], record[5]])))
    };
    let kerns = || {
        let script = [script, *b"DFLT", *b"latn"].into_iter().find_map(find)?;
        // The features for no language in particular.
        let system = script + u16_at(script).filter(|&offset| offset != 0)?;
        let features = u16_at(6)?;
        let is_kern = |index| gpos.get(features + 2 + 6 * index..).is_some_and(|record| record.starts_with(b"kern"));
        Some((0..u16_at(system + 4)?).any(|i| u16_at(system + 6 + 2 * i).is_some_and(is_kern)))
    };
    kerns().unwrap_or(false)
}

/// The bytes of a table of a font, which the system holds for as long as this lives.
pub(super) struct Table {
    face: Com<IDWriteFontFace5>,
    data: *const u8,
    size: usize,
    context: *mut c_void,
}

impl Table {
    /// The table `name` of `face`, if the font has it.
    pub fn read(face: &Com<IDWriteFontFace5>, name: [u8; 4]) -> Option<Table> {
        let (mut data, mut size, mut context, mut exists) = (ptr::null(), 0, ptr::null_mut(), 0);
        // SAFETY: the call writes where the table is, how long it is, and what to give it back with.
        let answer = unsafe { face.TryGetFontTable(tag(name), &mut data, &mut size, &mut context, &mut exists) };
        answer.ok("TryGetFontTable").ok()?;
        let table = Table { face: face.clone(), data: data.cast(), size: size as usize, context };
        (exists != 0 && !table.data.is_null()).then_some(table)
    }

    /// The bytes.
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: the system said where the table is and how long, and holds it until its context is given back.
        unsafe { std::slice::from_raw_parts(self.data, self.size) }
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        if !self.context.is_null() {
            // SAFETY: the context came with this table and is given back once.
            unsafe { self.face.ReleaseFontTable(self.context) };
        }
    }
}

/// The faces, and their numbers.
#[derive(Default)]
pub(super) struct Faces {
    list: Vec<Face>,
}

impl Faces {
    /// The face that `font` names. `None` for [`NO_FONT`].
    pub fn get(&self, font: FontId) -> Option<&Face> {
        self.list.get(font.0 as usize >> 2)
    }

    /// The number of `face` with `features`. A face of the same font at the same places of its axes has the same one.
    pub fn number(&mut self, face: Com<IDWriteFontFace5>, features: Features) -> FontId {
        let same = |known: &Face| {
            // SAFETY: both faces are alive.
            known.face.as_ptr() == face.as_ptr() || unsafe { known.face.Equals(face.as_ptr().cast()) } != 0
        };
        let index = self.list.iter().position(same).unwrap_or_else(|| {
            self.list.push(Face::new(face.clone()));
            self.list.len() - 1
        });
        font_id(index, features)
    }

    /// How many faces are open.
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.list.len()
    }

    /// Forgets what each face can read again.
    pub fn release(&mut self) {
        self.list.iter_mut().for_each(Face::release);
    }
}
