//! Finds the fonts of a text, the system's and those the app ships.
//!
//! The fonts and their tables are DirectWrite's.
//!
//! - `fonts` finds the face for a family, a weight and a style.
//! - `faces` holds the faces in use.
//!
//! What a text needs is made when the first one needs it, and [`TextBackend::release`] gives back the atlases.

mod faces;
mod fonts;

use std::borrow::Cow;

use organza::Room;
use organza::hash::FastMap;
use organza::text::{AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, ShapedRun, TextBackend};

use crate::atlas::SharedAtlas;
use crate::renderer::Renderer;
use faces::{Faces, Features, NO_FONT};
use fonts::Fonts;

/// The text system: fonts, shaping and glyphs. Build it with [`Text::new`] for the system's fonts,
/// [`Text::with_app_fonts`] to add those the app ships, or [`Text::with_fonts`] for those alone.
pub struct Text {
    fonts: Fonts,
    faces: Faces,
    by_spec: FastMap<FontSpec, FontId>,
    /// The atlases of letters and icons, and of emoji.
    mask: SharedAtlas,
    colour: SharedAtlas,
    /// Whether a mask found no room since that was last asked.
    out_of_room: bool,
}

impl Text {
    /// Text with the system's fonts, drawn into the atlases of `renderer`.
    pub fn new(renderer: &Renderer) -> Text {
        Text::with_app_fonts(renderer, Vec::new())
    }

    /// Text with the fonts in `fonts` over the system's, each the bytes of a font file: a family is looked for among
    /// them first, and hides an installed one of the same name. The system's fonts draw what they lack. Bytes that
    /// are not a font are skipped.
    pub fn with_app_fonts(renderer: &Renderer, fonts: Vec<Cow<'static, [u8]>>) -> Text {
        Text::with(renderer, Fonts::new(fonts, true))
    }

    /// Text with only the fonts in `fonts`, each the bytes of a font file, and none of the system's. Bytes that are
    /// not a font are skipped, so with none every run is empty.
    pub fn with_fonts(renderer: &Renderer, fonts: Vec<Vec<u8>>) -> Text {
        Text::with(renderer, Fonts::new(fonts.into_iter().map(Cow::Owned).collect(), false))
    }

    fn with(renderer: &Renderer, fonts: Fonts) -> Text {
        let (mask, colour) = renderer.atlases();
        Text { fonts, faces: Faces::default(), by_spec: FastMap::default(), mask, colour, out_of_room: false }
    }
}

/// A size that text can be set in: finite and above zero.
fn usable(size: f32) -> bool {
    size.is_finite() && size > 0.
}

impl TextBackend for Text {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        if let Some(&font) = self.by_spec.get(spec) {
            return font;
        }
        let features = Features { tabular: spec.tabular, apart: !spec.ligatures };
        let face = self.fonts.face(spec.family.as_deref(), spec.weight, spec.italic);
        let font = face.map_or(NO_FONT, |face| self.faces.number(face, features));
        self.by_spec.insert(spec.clone(), font);
        font
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        let mut run = ShapedRun::default();
        self.shape_into(font, size, text, &mut run);
        run
    }

    /// Writes the measures of the font.
    fn shape_into(&mut self, font: FontId, size: f32, _: &str, out: &mut ShapedRun) {
        out.glyphs.clear();
        out.width = 0.;
        out.metrics = FontMetrics::default();
        let Some(face) = self.faces.get(font).filter(|_| usable(size)) else { return };
        out.metrics = face.metrics(size);
    }

    fn glyph(&mut self, _: GlyphKey) -> Option<AtlasGlyph> {
        None
    }

    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        if width == 0 || height == 0 || width.checked_mul(height) != Some(coverage.len()) {
            return None;
        }
        let mut atlas = self.mask.borrow_mut();
        match atlas.allocate(width, height) {
            Room::At(x, y) => {
                atlas.write(x, y, width, height, coverage);
                Some([x as u16, y as u16, width as u16, height as u16])
            }
            Room::Full => {
                self.out_of_room = true;
                None
            }
            Room::Never => None,
        }
    }

    fn out_of_room(&mut self) -> bool {
        std::mem::take(&mut self.out_of_room)
    }

    /// Empties each atlas that ran out of room.
    fn start_over(&mut self) {
        self.mask.borrow_mut().start_over_if_full();
        self.colour.borrow_mut().start_over_if_full();
    }

    fn release(&mut self) {
        self.mask.borrow_mut().release();
        self.colour.borrow_mut().release();
    }
}

#[cfg(test)]
mod tests;
