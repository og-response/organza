//! Text on Linux. The fonts are found by fontconfig, and any text is shaped by HarfBuzz, both the system's own. All
//! else is that of [`organza_shell::text`], or done here:
//!
//! - `fonts` finds the font for a family, a weight and a style, and the one that has a character which the font of a
//!   text lacks.
//! - `file` is a font that is open, and `font` is one of them at a place on its axes, with its outlines and its emoji.
//!   FreeType has the outlines that are not in the tables of a TrueType font. `scale` makes the picture of an emoji
//!   the size of its text.
//! - `shape` has the scripts, the directions and the glyphs of a text.

mod file;
mod font;
mod fonts;
mod scale;
mod shape;

use std::borrow::Cow;
#[cfg(any(target_os = "linux", test))]
use std::{cell::RefCell, rc::Rc};

use organza::Room;
use organza::text::{AtlasGlyph, FontId, FontSpec, GlyphKey, ShapedRun, TextBackend};

use crate::atlas::Atlas;
use crate::renderer::Renderer;
use fonts::Fonts;
use shape::Libraries;

/// The text system: fonts, shaping and glyphs. Build it with [`Text::new`] for the system's fonts,
/// [`Text::with_app_fonts`] to add those the app ships, or [`Text::with_fonts`] for those alone. Each of them panics
/// on a system without HarfBuzz or fontconfig.
pub struct Text(organza_shell::text::Text<Libraries, Atlas>);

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
        Text(organza_shell::text::Text::new(Libraries::new(fonts), renderer.atlases()))
    }
}

/// Text for pixels that no renderer draws, in atlases of another kind.
#[cfg(any(target_os = "linux", test))]
pub struct Glyphs<A: organza_shell::text::Atlas>(organza_shell::text::Text<Libraries, A>);

#[cfg(any(target_os = "linux", test))]
impl<A: organza_shell::text::Atlas> Glyphs<A> {
    /// Text with the fonts of the system. The first atlas is for letters, the second for emoji.
    pub fn of_the_system(atlases: (Rc<RefCell<A>>, Rc<RefCell<A>>)) -> Glyphs<A> {
        Glyphs(organza_shell::text::Text::new(Libraries::new(Fonts::new(Vec::new(), true)), atlases))
    }

    pub fn font(&mut self, spec: &FontSpec) -> FontId {
        self.0.font(spec)
    }

    pub fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        self.0.shape(font, size, text)
    }

    pub fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        self.0.glyph(key)
    }
}

impl TextBackend for Text {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        self.0.font(spec)
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        self.0.shape(font, size, text)
    }

    fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) {
        self.0.shape_into(font, size, text, out);
    }

    fn glyph(&mut self, key: GlyphKey) -> Option<AtlasGlyph> {
        self.0.glyph(key)
    }

    fn mask(&mut self, width: usize, height: usize, coverage: &[u8]) -> Option<[u16; 4]> {
        self.0.mask(width, height, coverage)
    }

    fn out_of_room(&mut self) -> bool {
        self.0.out_of_room()
    }

    fn start_over(&mut self) {
        self.0.start_over();
    }

    fn release(&mut self) {
        self.0.release();
    }
}

impl organza_shell::text::Atlas for Atlas {
    fn allocate(&mut self, width: usize, height: usize) -> Room {
        Atlas::allocate(self, width, height)
    }

    fn write(&mut self, x: usize, y: usize, width: usize, height: usize, pixels: &[u8]) {
        Atlas::write(self, x, y, width, height, pixels);
    }

    fn release(&mut self) {
        Atlas::release(self);
    }

    fn start_over_if_full(&mut self) -> bool {
        Atlas::start_over_if_full(self)
    }

    fn take_lost(&mut self) -> bool {
        Atlas::take_lost(self)
    }
}

#[cfg(test)]
mod tests;
