//! The faces in use, each under the number that a run of text names it by.

use organza::text::{FontId, FontMetrics};

use crate::sys::com::Com;
use crate::sys::dwrite::{self, IDWriteFontFace, IDWriteFontFace5};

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

/// The number that stands for no font at all.
pub(super) const NO_FONT: FontId = FontId(u32::MAX);

/// A face that some text is set in.
pub(super) struct Face {
    pub face: Com<IDWriteFontFace5>,
    /// The measures of the font, in its design units.
    pub units: dwrite::FontMetrics,
}

impl Face {
    pub fn new(face: Com<IDWriteFontFace5>) -> Face {
        let mut units = dwrite::FontMetrics::default();
        let base: &IDWriteFontFace = &face;
        // SAFETY: the call writes one struct.
        unsafe { base.GetMetrics(&mut units) };
        Face { units, face }
    }

    /// How many logical pixels a design unit is at `size`: the factor that DirectWrite multiplies advances by.
    pub fn scale(&self, size: f32) -> f32 {
        size / f32::from(self.units.units_per_em)
    }

    /// The ascent and descent at `size`.
    pub fn metrics(&self, size: f32) -> FontMetrics {
        let scale = self.scale(size);
        FontMetrics { ascent: f32::from(self.units.ascent) * scale, descent: f32::from(self.units.descent) * scale }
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
}
