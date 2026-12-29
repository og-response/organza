//! A face of DirectWrite's, and what is read from it.

use std::cell::OnceCell;
use std::ffi::c_void;
use std::ptr;

use organza::font_tables::SimplePlan;
use organza_shell::text::Font;
use organza_shell::text::faces::{self, Measures, Style};
use organza_shell::text::layers::Picture;
use organza_shell::text::outline::Step;
use organza_shell::text::raster::Raster;
use organza_shell::text::script::Script;

use super::colour::Colours;
use super::outline::Outlines;
use crate::sys::com::Com;
use crate::sys::dwrite::{self, IDWriteFontFace, IDWriteFontFace3, IDWriteFontFace5, tag, value};

/// A face that some text is set in.
pub struct Face {
    pub face: Com<IDWriteFontFace5>,
    /// The measures of the font, in its design units.
    pub units: dwrite::FontMetrics,
    /// The glyph of a space and its advance.
    space: (u16, i32),
    style: Style,
    /// The scripts that the font kerns by its `kern` table alone, which DirectWrite leaves to the one who asks.
    old_kerning: [bool; Script::TAGS.len()],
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
            let italic = face.GetStyle() != value::FONT_STYLE_NORMAL;
            Style { weight: face.GetWeight().clamp(1, 1000) as u16, italic }
        };
        // SAFETY: the call takes nothing.
        let pairs = unsafe { face.HasKerningPairs() } != 0;
        let gpos = pairs.then(|| Table::read(&face, *b"GPOS")).flatten();
        let old_kerning = Script::TAGS.map(|script| pairs && !gpos.as_ref().is_some_and(|t| kerns(t.as_ref(), script)));
        Face {
            units,
            space: (space, advance),
            style,
            old_kerning,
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

    /// Whether text of `script` is kerned by the font's `kern` table alone.
    pub fn has_old_kerning(&self, script: Script) -> bool {
        self.old_kerning[script as usize]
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

    /// The table `name`, if the font has it.
    pub fn table(&self, name: [u8; 4]) -> Option<Table> {
        Table::read(&self.face, name)
    }
}

impl PartialEq for Face {
    fn eq(&self, other: &Face) -> bool {
        // SAFETY: both faces are alive.
        self.face.as_ptr() == other.face.as_ptr() || unsafe { self.face.Equals(other.as_ptr()) } != 0
    }
}

impl Font for Face {
    fn measures(&self) -> Measures {
        Measures {
            units_per_em: self.units.units_per_em,
            ascent: self.units.ascent.into(),
            descent: self.units.descent.into(),
            space: self.space,
        }
    }

    fn style(&self) -> Style {
        self.style
    }

    fn glyphs(&self, codes: &[u32], to: &mut Vec<u16>) {
        let first = to.len();
        to.resize(first + codes.len(), 0);
        // SAFETY: the lists are as long as the call is told.
        let answer =
            unsafe { self.base().GetGlyphIndices(codes.as_ptr(), codes.len() as u32, to[first..].as_mut_ptr()) };
        if answer.ok("GetGlyphIndices").is_err() {
            to[first..].fill(0);
        }
    }

    fn plan(&self) -> Option<SimplePlan> {
        Some(faces::plan(|name| self.table(name)))
    }

    fn outline(&self, glyph: u16, to: &mut Vec<Step>) {
        self.outlines().read(self, glyph, to);
    }

    fn is_coloured(&self, glyph: u16) -> bool {
        self.colours().is_some_and(|colours| colours.has(self, glyph))
    }

    fn picture(&self, glyph: u16, size: f32, most: usize, raster: &mut Raster) -> Option<Picture> {
        self.colours()?.draw(self, glyph, size, most, raster)
    }

    fn release(&mut self) {
        (self.outlines, self.colours) = Default::default();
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
pub struct Table {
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
}

impl AsRef<[u8]> for Table {
    fn as_ref(&self) -> &[u8] {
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
