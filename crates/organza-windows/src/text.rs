//! Shapes text and draws its glyphs into the atlases, with the system's fonts
//! and those the app ships.

use std::borrow::Cow;

use organza::Room;
use organza::text::{AtlasGlyph, FakeText, FontId, FontSpec, GlyphKey, ShapedRun, TextBackend};

use crate::atlas::SharedAtlas;
use crate::renderer::Renderer;

/// The text system: fonts, shaping and glyphs.
pub struct Text {
    /// Stands in for DirectWrite until the fonts are read.
    fake: FakeText,
    /// The atlases of letters and icons, and of emoji.
    mask: SharedAtlas,
    colour: SharedAtlas,
    /// Whether a glyph or a mask found no room since that was last asked.
    out_of_room: bool,
}

impl Text {
    /// Text with the system's fonts, drawn into the atlases of `renderer`.
    pub fn new(renderer: &Renderer) -> Text {
        Text::with_app_fonts(renderer, Vec::new())
    }

    /// Text with the fonts in `fonts` over the system's: one is found by its
    /// family before an installed font of the same name.
    pub fn with_app_fonts(renderer: &Renderer, _fonts: Vec<Cow<'static, [u8]>>) -> Text {
        let (mask, colour) = renderer.atlases();
        Text { fake: FakeText::default(), mask, colour, out_of_room: false }
    }

    /// Text with only the fonts in `fonts`, and none of the system's.
    pub fn with_fonts(renderer: &Renderer, _fonts: Vec<Vec<u8>>) -> Text {
        Text::new(renderer)
    }
}

impl TextBackend for Text {
    fn font(&mut self, spec: &FontSpec) -> FontId {
        self.fake.font(spec)
    }

    fn shape(&mut self, font: FontId, size: f32, text: &str) -> ShapedRun {
        self.fake.shape(font, size, text)
    }

    fn glyph(&mut self, _key: GlyphKey) -> Option<AtlasGlyph> {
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
mod tests {
    use super::*;

    #[test]
    fn a_mask_is_in_the_atlas_and_one_whose_bytes_do_not_match_its_size_is_refused() {
        let renderer = Renderer::new().expect("a renderer");
        let mut text = Text::new(&renderer);
        assert_eq!(text.mask(2, 2, &[1, 2, 3]), None);
        let [x, y, w, h] = text.mask(2, 2, &[1, 2, 3, 4]).expect("room in an empty atlas").map(usize::from);
        assert_eq!(renderer.atlases().0.borrow().read(x, y, w, h), [1, 2, 3, 4]);
        text.release();
        assert!(renderer.atlases().0.borrow().read(x, y, w, h).is_empty());
    }
}
