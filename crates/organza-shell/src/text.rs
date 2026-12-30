//! The setting of text that is the same on every system: what is shaped, in which fonts and what is kept of it, and
//! the drawing of its glyphs into the atlases.
//!
//! A [`System`] has the fonts, reads their tables and shapes every script. Organza does by itself what is asked for
//! most, and gives the same:
//!
//! - [`faces`] holds the faces in use, and what is read from each.
//! - [`shape`] splits a text into runs, has the system shape them, and puts their glyphs in the order they are seen in.
//! - `words` keeps the glyphs of the words that `shape` has shaped.
//! - [`simple`] shapes text of Latin, Greek and Cyrillic letters, digits and signs without a call to the system or an
//!   allocation, from advances it learned from the system's answers.
//! - [`outline`] reads the outline of a glyph, and [`raster`] draws it: grey, without hints, at a quarter of a pixel.
//! - [`layers`] draws the emoji that are outlines in layers.
//! - [`directions`] has the direction of each character, for a system that does not say it.
//! - [`drawn`] is a whole [`System`] for one that draws a text and names no glyphs. [`font_file`] reads what such a one
//!   has to be told of the fonts that an app ships.
//!
//! What a text needs is made when the first one needs it, and [`TextBackend::release`] gives back all of it that can
//! be made again: the atlases, what was learned, what was read from the fonts and the memory that shaping keeps.

pub mod directions;
pub mod drawn;
pub mod faces;
pub mod font_file;
pub mod layers;
pub mod outline;
pub mod raster;
pub mod script;
pub mod shape;
pub mod simple;
pub mod testing;
mod words;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use organza::Room;
use organza::font_tables::SimplePlan;
use organza::hash::FastMap;
use organza::text::{AtlasGlyph, FontId, FontMetrics, FontSpec, GlyphKey, SUBPIXEL_VARIANTS, ShapedRun, TextBackend};

use faces::{Faces, Features, Measures, NO_FONT, Style};
use layers::Picture;
use outline::{Bounds, Step};
use raster::{Placed, Raster, fits};
use shape::{Analysis, Glyph, Paragraph, Run, Shaper};
use simple::{Fast, Simple};
pub use words::MAX_WORDS;

/// The longest side of a glyph that an atlas of masks can hold, in pixels.
pub const MOST_MASK: usize = 4095;
/// The longest side of one that an atlas of emoji can hold.
pub const MOST_COLOUR: usize = 2047;

/// What a system does for text: it has the fonts, and shapes the runs that Organza does not shape by itself.
pub trait System {
    /// A font of the system, at a place on each of its axes.
    type Font: Font;

    /// Whether its fonts differ by the size they are set in, as those that [`drawn`] asks for do.
    const BY_SIZE: bool = false;

    /// The font for a family, a weight and a style: of the family `name` if there is one, or else of the system's own
    /// text, or else of any family. `None` when there is no font at all.
    fn font(&mut self, name: Option<&str>, style: Style) -> Option<Self::Font>;

    /// The font that `font` is at `size` logical pixels. It is asked for when [`System::BY_SIZE`] says so. `None`: it
    /// is the same.
    fn at_size(&mut self, _font: &Self::Font, _size: f32) -> Option<Self::Font> {
        None
    }

    /// Writes the stretches of one script in `text` to `to`, and if it is mixed, those of one direction.
    fn analyse(&mut self, text: Paragraph<'_>, to: &mut Analysis);

    /// The font that the system draws the characters of `text` from the start of `units` with, up to the end of them,
    /// and how many units it has the characters of. Those before `first` are seen as one. With `emoji` they are looked
    /// for among the emoji first. `None` for the font when no font of the system has them.
    fn fallback(
        &mut self,
        text: Paragraph<'_>,
        units: Range<usize>,
        first: usize,
        style: Style,
        emoji: bool,
    ) -> (usize, Option<Self::Font>);

    /// The first font of the app with every character of `codes`.
    fn app_font_with(&mut self, codes: &[u32], style: Style) -> Option<Self::Font>;

    /// Adds the glyphs of `run` in `font` to `to`, in the order of the text. `units` are its characters. `false` when
    /// the system cannot shape it.
    fn shape(&mut self, units: &[u16], run: &Run, font: &Self::Font, to: &mut Vec<Glyph>) -> bool;

    /// Gives back the memory that shaping keeps.
    fn release(&mut self);
}

/// A font of a [`System`]. Two are equal when they are the same font at the same places of its axes.
pub trait Font: PartialEq {
    /// Whether the system draws the letters itself: [`Font::coverage`] is asked for them, and [`Font::outline`] is not.
    const DRAWS: bool = false;

    /// Its measures.
    fn measures(&self) -> Measures;

    /// Its weight and slant.
    fn style(&self) -> Style;

    /// Adds the glyph of each character of `codes` to `to`: 0 for one that the font lacks.
    fn glyphs(&self, codes: &[u32], to: &mut Vec<u16>);

    /// What the font lets the fast path do. See [`faces::plan`].
    fn plan(&self) -> Option<SimplePlan>;

    /// Adds the outline of `glyph` to `to`, in the design units of the font with y up. A glyph that cannot be read has
    /// none.
    fn outline(&self, glyph: u16, to: &mut Vec<Step>);

    /// Whether `glyph` has colours of its own.
    fn is_coloured(&self, glyph: u16) -> bool;

    /// Draws `glyph`, which has no colours, at `size` pixels to an em and `shift` of a pixel to the right, and writes how
    /// much of each pixel it covers to `raster.coverage`. `None` when it has no pixels.
    fn coverage(&self, _glyph: u16, _size: f32, _shift: f32, _raster: &mut Raster) -> Option<Bounds> {
        None
    }

    /// The pixels of `glyph`, which has colours, at `size` pixels to an em, no side longer than `most`.
    fn picture(&self, glyph: u16, size: f32, most: usize, raster: &mut Raster) -> Option<Picture>;

    /// Forgets what can be read from the font again.
    fn release(&mut self);
}

/// The space for glyphs that a renderer reads. It is shared with the text system, which writes it.
pub trait Atlas {
    /// Finds room for a rectangle.
    fn allocate(&mut self, width: usize, height: usize) -> Room;
    /// Writes the pixels of a rectangle that was just allocated at (`x`, `y`), packed row by row.
    fn write(&mut self, x: usize, y: usize, width: usize, height: usize, pixels: &[u8]);
    /// Gives the pixels back and starts over, empty.
    fn release(&mut self);
    /// Starts over, empty, when an allocation found no room or the pixels were lost. Returns whether it did.
    fn start_over_if_full(&mut self) -> bool;
    /// Whether the pixels were lost with their device since this was last asked.
    fn take_lost(&mut self) -> bool;
}

/// The text system: fonts, shaping and glyphs.
pub struct Text<S: System, A> {
    /// The system's part.
    pub system: S,
    /// The faces in use.
    pub faces: Faces<S::Font>,
    /// The way of any text.
    pub shaper: Shaper,
    /// The fast path.
    pub simple: Simple,
    by_spec: FastMap<FontSpec, FontId>,
    /// The font of each size, of a system whose fonts differ by it.
    sizes: FastMap<(FontId, u32), FontId>,
    raster: Raster,
    /// The glyphs drawn, `None` for one without pixels.
    glyphs: FastMap<GlyphKey, Option<AtlasGlyph>>,
    /// The atlases of letters and icons, and of emoji.
    mask: Rc<RefCell<A>>,
    colour: Rc<RefCell<A>>,
    /// Whether a glyph or a mask found no room since that was last asked.
    out_of_room: bool,
}

/// How many glyphs there is memory for from the first one on, some 18 KB: those of a page in one script, with a few
/// fonts and sizes and the phases of each letter. A letter that is drawn late on such a page takes no block.
const USUAL_GLYPHS: usize = 448;

/// The atlas has no room for a glyph now. It is not remembered, so that a later frame tries again.
struct NoRoom;

impl<S: System, A: Atlas> Text<S, A> {
    /// Text with the fonts of `system`, drawn into the atlas of letters and that of emoji.
    pub fn new(system: S, (mask, colour): (Rc<RefCell<A>>, Rc<RefCell<A>>)) -> Text<S, A> {
        Text {
            system,
            faces: Faces::default(),
            shaper: Shaper::default(),
            simple: Simple::default(),
            by_spec: FastMap::default(),
            sizes: FastMap::default(),
            raster: Raster::default(),
            glyphs: FastMap::default(),
            mask,
            colour,
            out_of_room: false,
        }
    }

    /// The font that `font` is at `size`.
    fn sized(&mut self, font: FontId, size: f32) -> FontId {
        let key = (font, size.to_bits());
        if let Some(&sized) = self.sizes.get(&key) {
            return sized;
        }
        let found = self.faces.get(font).and_then(|face| self.system.at_size(&face.font, size));
        let sized = found.map_or(font, |found| self.faces.number(found, faces::features_of(font)));
        self.sizes.insert(key, sized);
        sized
    }

    /// How many glyphs are drawn or known to have no pixels, and for how many there is memory.
    pub fn drawn(&self) -> (usize, usize) {
        (self.glyphs.len(), self.glyphs.capacity())
    }

    /// Draws `key` into an atlas. `Ok(None)` when it has no pixels or never fits.
    fn draw(&mut self, key: GlyphKey) -> Result<Option<AtlasGlyph>, NoRoom> {
        let Some(face) = self.faces.get(key.font) else { return Ok(None) };
        let size = f32::from_bits(key.size_bits) * f32::from_bits(key.scale_bits);
        if !usable(size) {
            return Ok(None);
        }
        if face.font.is_coloured(key.glyph) {
            let picture = face.font.picture(key.glyph, size, MOST_COLOUR, &mut self.raster);
            self.raster.trim();
            return picture.map_or(Ok(None), |picture| place(&self.colour, picture.bounds, &picture.pixels, true));
        }
        let shift = f32::from(key.subpixel) / SUBPIXEL_VARIANTS;
        self.raster.steps.clear();
        let bounds = if S::Font::DRAWS {
            face.font.coverage(key.glyph, size, shift, &mut self.raster)
        } else {
            face.font.outline(key.glyph, &mut self.raster.steps);
            self.raster.measure(Placed { scale: face.scale(size), shift })
        };
        let Some(bounds) = bounds.filter(|&bounds| fits(bounds, MOST_MASK)) else { return Ok(None) };
        if !S::Font::DRAWS {
            self.raster.draw(bounds);
        }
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
fn place<A: Atlas>(
    atlas: &RefCell<A>,
    bounds: Bounds,
    pixels: &[u8],
    colored: bool,
) -> Result<Option<AtlasGlyph>, NoRoom> {
    let (Ok(left), Ok(top)) = (i16::try_from(bounds.left), i16::try_from(-bounds.top)) else { return Ok(None) };
    let (width, height) = (bounds.width(), bounds.height());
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

impl<S: System, A: Atlas> TextBackend for Text<S, A> {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        if let Some(&font) = self.by_spec.get(spec) {
            return font;
        }
        let features = Features { tabular: spec.tabular, apart: !spec.ligatures };
        let style = Style { weight: spec.weight, italic: spec.italic };
        let font = self.system.font(spec.family.as_deref(), style);
        let font = font.map_or(NO_FONT, |font| self.faces.number(font, features));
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
        let font = if S::BY_SIZE && usable(size) { self.sized(font, size) } else { font };
        let Some(face) = self.faces.get(font).filter(|_| usable(size)) else { return };
        out.metrics = face.metrics(size);
        let fast = self.simple.shape(font, face.scale(size), text, || face.plan(), out);
        if fast == Fast::Shaped {
            return;
        }
        self.shaper.shape(&mut self.system, &mut self.faces, font, size, text, fast == Fast::Refused, out);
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
        let coloured = |face: &faces::Face<S::Font>| face.font.is_coloured(key.glyph);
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
        if self.glyphs.capacity() == 0 {
            self.glyphs.reserve(USUAL_GLYPHS);
        }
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
        self.system.release();
        self.faces.release();
    }
}

#[cfg(test)]
mod tests;
