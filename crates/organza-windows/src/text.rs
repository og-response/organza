//! Shapes text and draws its glyphs into the atlases, with the system's fonts and those the app ships.
//!
//! The fonts, their tables and the shaping of every script are DirectWrite's. Organza does by itself what is asked
//! for most, and gives the same:
//!
//! - `fonts` finds the face for a family, a weight and a style, and the one that has a character which the face of a
//!   text lacks.
//! - `faces` holds the faces in use, and what is read from each.
//! - `shape` splits a text into runs, has DirectWrite shape them, and puts their glyphs in the order they are seen in.
//! - `words` keeps the glyphs of the words that `shape` has shaped.
//! - `simple` shapes text of Latin, Greek and Cyrillic letters, digits and signs without a call to the system or an
//!   allocation, from advances it learned from DirectWrite's answers.
//! - `outline` reads the outline of a glyph, and `raster` draws it: grey, without hints, at a quarter of a pixel.
//! - `colour` draws emoji: layers of outlines, or pictures.
//!
//! What a text needs is made when the first one needs it, and [`TextBackend::release`] gives back all of it that can
//! be made again: the atlases, what was learned, what was read from the fonts and the memory that shaping keeps.

mod colour;
mod faces;
mod fonts;
mod outline;
mod raster;
mod script;
mod shape;
mod simple;
mod words;

use std::borrow::Cow;

use organza::Room;
use organza::hash::FastMap;
use organza::text::{AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedRun, TextBackend};

use crate::atlas::SharedAtlas;
use crate::renderer::Renderer;
use crate::sys::dwrite::Bounds;
use faces::{Faces, Features, NO_FONT};
use fonts::Fonts;
use raster::{Placed, Raster, fits};
use shape::Shaper;
use simple::{Fast, Simple};

/// The longest side of a glyph that an atlas of masks and one of emoji can hold, in pixels.
const MOST_MASK: usize = 4095;
const MOST_COLOUR: usize = 2047;

/// The text system: fonts, shaping and glyphs. Build it with [`Text::new`] for the system's fonts,
/// [`Text::with_app_fonts`] to add those the app ships, or [`Text::with_fonts`] for those alone.
pub struct Text {
    fonts: Fonts,
    faces: Faces,
    by_spec: FastMap<FontSpec, FontId>,
    shaper: Shaper,
    simple: Simple,
    raster: Raster,
    /// The glyphs drawn, `None` for one without pixels.
    glyphs: FastMap<GlyphKey, Option<AtlasGlyph>>,
    /// The atlases of letters and icons, and of emoji.
    mask: SharedAtlas,
    colour: SharedAtlas,
    /// Whether a glyph or a mask found no room since that was last asked.
    out_of_room: bool,
}

/// The atlas has no room for a glyph now. It is not remembered, so that a later frame tries again.
struct NoRoom;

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
        Text {
            shaper: Shaper::new(&fonts.factory),
            fonts,
            faces: Faces::default(),
            by_spec: FastMap::default(),
            simple: Simple::default(),
            raster: Raster::default(),
            glyphs: FastMap::default(),
            mask,
            colour,
            out_of_room: false,
        }
    }

    /// Draws `key` into an atlas. `Ok(None)` when it has no pixels or never fits.
    fn draw(&mut self, key: GlyphKey) -> Result<Option<AtlasGlyph>, NoRoom> {
        let Some(face) = self.faces.get(key.font) else { return Ok(None) };
        let size = f32::from_bits(key.size_bits) * f32::from_bits(key.scale_bits);
        if !(size.is_finite() && size > 0.) {
            return Ok(None);
        }
        if let Some(colours) = face.colours().filter(|colours| colours.has(face, key.glyph)) {
            let picture = colours.draw(face, face.outlines(), key.glyph, size, MOST_COLOUR, &mut self.raster);
            self.raster.trim();
            return picture.map_or(Ok(None), |picture| place(&self.colour, picture.bounds, &picture.pixels, true));
        }
        let shift = f32::from(key.subpixel) / SUBPIXEL_VARIANTS;
        self.raster.steps.clear();
        face.outlines().read(face, key.glyph, &mut self.raster.steps);
        let bounds = self.raster.measure(Placed { scale: face.scale(size), shift });
        let Some(bounds) = bounds.filter(|&bounds| fits(bounds, MOST_MASK)) else { return Ok(None) };
        self.raster.draw(bounds);
        let placed = place(&self.mask, bounds, &self.raster.coverage, false);
        self.raster.trim();
        placed
    }

    /// Forgets the glyphs in the atlas that started over. The glyphs without pixels have no place to lose.
    fn forget(&mut self, colour: bool) {
        self.glyphs.retain(|_, glyph| glyph.is_none_or(|glyph| glyph.colored != colour));
    }
}

/// Puts the `pixels` of a glyph into `atlas`, which can hold one of its size. `bounds` is where they are from the
/// origin of the glyph, y down.
fn place(atlas: &SharedAtlas, bounds: Bounds, pixels: &[u8], colored: bool) -> Result<Option<AtlasGlyph>, NoRoom> {
    let (Ok(left), Ok(top)) = (i16::try_from(bounds.left), i16::try_from(-bounds.top)) else { return Ok(None) };
    let (width, height) = ((bounds.right - bounds.left) as usize, (bounds.bottom - bounds.top) as usize);
    let mut atlas = atlas.borrow_mut();
    match atlas.allocate(width, height) {
        Room::At(x, y) => {
            atlas.write(x, y, width, height, pixels);
            Ok(Some(AtlasGlyph { atlas: [x as u16, y as u16, width as u16, height as u16], left, top, colored }))
        }
        // It is not too large for one, so an atlas that never has room for it has no memory on the GPU now.
        Room::Never | Room::Full => Err(NoRoom),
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

    /// Writes the glyphs into `out.glyphs`, which keeps its memory.
    fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) {
        out.glyphs.clear();
        out.width = 0.;
        out.metrics = FontMetrics::default();
        let Some(face) = self.faces.get(font).filter(|_| usable(size)) else { return };
        out.metrics = face.metrics(size);
        let fast = self.simple.shape(font, face.scale(size), text, || face.plan(), out);
        if fast == Fast::Shaped {
            return;
        }
        self.shaper.shape(&self.fonts, &mut self.faces, font, size, text, fast == Fast::Refused, out);
        if fast == Fast::Unknown
            && let Some(plan) = self.faces.get(font).and_then(|face| face.plan())
        {
            self.simple.learn(font, text, plan, &self.shaper);
        }
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        if let Some(&glyph) = self.glyphs.get(&key) {
            return glyph;
        }
        // A glyph with colours of its own is drawn on whole pixels, once for all its phases.
        let whole = GlyphKey { subpixel: 0, ..key };
        let coloured = |face: &faces::Face| face.colours().is_some_and(|colours| colours.has(face, key.glyph));
        let shared = key.subpixel != 0 && self.faces.get(key.font).is_some_and(coloured);
        let glyph = if shared {
            self.glyph(whole)
        } else {
            match self.draw(key) {
                Ok(glyph) => glyph,
                Err(NoRoom) => {
                    self.out_of_room = true;
                    return None;
                }
            }
        };
        if glyph.is_some() || !shared || self.glyphs.contains_key(&whole) {
            self.glyphs.insert(key, glyph);
        }
        glyph
    }

    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        let holds = |side| (1..=MOST_MASK).contains(&side);
        if !holds(width) || !holds(height) || width * height != coverage.len() {
            return None;
        }
        let mut atlas = self.mask.borrow_mut();
        match atlas.allocate(width, height) {
            Room::At(x, y) => {
                atlas.write(x, y, width, height, coverage);
                Some([x as u16, y as u16, width as u16, height as u16])
            }
            Room::Never | Room::Full => {
                self.out_of_room = true;
                None
            }
        }
    }

    /// Also whether an atlas lost its pixels, with the device they were on: all of them are to be drawn again.
    fn out_of_room(&mut self) -> bool {
        // Both are asked: each says so once.
        let lost = self.mask.borrow_mut().take_lost() | self.colour.borrow_mut().take_lost();
        std::mem::take(&mut self.out_of_room) | lost
    }

    /// Empties each atlas that ran out of room, and forgets the glyphs it held. The other one keeps its glyphs.
    fn start_over(&mut self) {
        if self.mask.borrow_mut().start_over_if_full() {
            self.forget(false);
        }
        if self.colour.borrow_mut().start_over_if_full() {
            self.forget(true);
        }
    }

    fn release(&mut self) {
        self.mask.borrow_mut().release();
        self.colour.borrow_mut().release();
        self.glyphs = FastMap::default();
        self.simple.release();
        self.raster = Raster::default();
        self.shaper.release();
        self.faces.release();
    }
}

#[cfg(test)]
mod tests;
