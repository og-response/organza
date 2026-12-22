//! The faces in use, each under the number that a run of text names it by.

use std::cell::OnceCell;

use organza::font_tables::{FontTables, SimplePlan};
use organza::text::{FontId, FontMetrics};

use super::Font;

/// The features of OpenType that text is set with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Features {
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
fn font_id(index: usize, features: Features) -> FontId {
    FontId((index << 2 | features.index()) as u32)
}

/// The face of `font`, set with the features of `like`, which it fills in for.
pub(super) fn set_like(font: FontId, like: FontId) -> FontId {
    if like == NO_FONT { font } else { FontId(font.0 & !3 | like.0 & 3) }
}

/// The features that `font` is set with.
pub fn features_of(font: FontId) -> Features {
    Features { tabular: font.0 & 1 != 0, apart: font.0 & 2 != 0 }
}

/// The number that stands for no font at all.
pub const NO_FONT: FontId = FontId(u32::MAX);

/// The weight of a face, and whether it is slanted: what a font that fills in for it is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// From 1 to 1000. 400 is a regular face, and 700 a bold one.
    pub weight: u16,
    /// Whether it is slanted.
    pub italic: bool,
}

/// The measures of a font, in its design units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measures {
    /// The units that the size of the font stands for.
    pub units_per_em: u16,
    /// How far the font reaches above the baseline.
    pub ascent: f32,
    /// How far it reaches below.
    pub descent: f32,
    /// The glyph of a space and its advance.
    pub space: (u16, i32),
}

/// A face that some text is set in.
pub struct Face<F> {
    /// The face as the system has it.
    pub font: F,
    /// Its measures.
    pub measures: Measures,
    /// Its weight and slant.
    pub style: Style,
    /// What the font lets the fast path do, once a text asked. `None` when it has no fast path.
    plan: OnceCell<Option<SimplePlan>>,
}

impl<F: Font> Face<F> {
    fn new(font: F) -> Face<F> {
        Face { measures: font.measures(), style: font.style(), plan: OnceCell::new(), font }
    }

    /// How many logical pixels a design unit is at `size`.
    pub fn scale(&self, size: f32) -> f32 {
        size / f32::from(self.measures.units_per_em)
    }

    /// The ascent and descent at `size`.
    pub fn metrics(&self, size: f32) -> FontMetrics {
        let scale = self.scale(size);
        FontMetrics { ascent: self.measures.ascent * scale, descent: self.measures.descent * scale }
    }

    /// The plan of the fast path, made the first time a text asks for it.
    pub fn plan(&self) -> Option<&SimplePlan> {
        self.plan.get_or_init(|| self.font.plan().filter(|plan| plan.refused().is_none())).as_ref()
    }

    /// Forgets what can be read from the font again.
    fn release(&mut self) {
        self.plan = OnceCell::new();
        self.font.release();
    }
}

/// The plan of a font whose tables `table` reads.
pub fn plan<T: AsRef<[u8]>>(table: impl Fn([u8; 4]) -> Option<T>) -> SimplePlan {
    let [cmap, gsub, gpos, gdef, kern] = [*b"cmap", *b"GSUB", *b"GPOS", *b"GDEF", *b"kern"].map(table);
    fn bytes<T: AsRef<[u8]>>(table: &Option<T>) -> Option<&[u8]> {
        table.as_ref().map(T::as_ref)
    }
    SimplePlan::new(&FontTables {
        cmap: bytes(&cmap),
        gsub: bytes(&gsub),
        gpos: bytes(&gpos),
        gdef: bytes(&gdef),
        kern: bytes(&kern),
        ..FontTables::default()
    })
}

/// The faces, and their numbers.
pub struct Faces<F> {
    list: Vec<Face<F>>,
}

impl<F> Default for Faces<F> {
    fn default() -> Faces<F> {
        Faces { list: Vec::new() }
    }
}

impl<F: Font> Faces<F> {
    /// The face that `font` names. `None` for [`NO_FONT`].
    pub fn get(&self, font: FontId) -> Option<&Face<F>> {
        self.list.get(font.0 as usize >> 2)
    }

    /// The number of `font` with `features`. The same font at the same places of its axes has the same one.
    pub fn number(&mut self, font: F, features: Features) -> FontId {
        let index = self.list.iter().position(|known| known.font == font).unwrap_or_else(|| {
            self.list.push(Face::new(font));
            self.list.len() - 1
        });
        font_id(index, features)
    }

    /// How many faces are open.
    pub fn count(&self) -> usize {
        self.list.len()
    }

    /// Forgets what each face can read again.
    pub fn release(&mut self) {
        self.list.iter_mut().for_each(Face::release);
    }
}
