//! A font at a place on each of its axes, and what is read from it.
//!
//! HarfBuzz has its glyphs and measures. The outlines of a TrueType font that is at its own place are read from its
//! tables, and FreeType has all others, and the pictures of emoji.

use std::cell::OnceCell;
use std::rc::Rc;

use organza::font_tables::SimplePlan;
use organza_shell::text::Font as SystemFont;
use organza_shell::text::faces::{self, Measures, Style};
use organza_shell::text::layers::{Layers, Picture};
use organza_shell::text::outline::{Bounds, Glyf, Step};
use organza_shell::text::raster::Raster;

use super::file::File;
use super::scale::scaled;
use crate::sys::freetype;
use crate::sys::harfbuzz::{self, Blob, Variation};

/// The memory of FreeType, made when the first glyph needs it.
pub type Outliner = Rc<OnceCell<Option<Rc<freetype::Shared>>>>;

/// The colours of a font.
struct Colours {
    layers: Option<Layers<Blob>>,
    /// Whether some glyphs are pictures.
    pictures: bool,
}

/// A font that some text is set in.
pub struct Font {
    pub file: Rc<File>,
    /// Where it is on its axes, empty when it is where the file has it.
    places: Rc<[Variation]>,
    pub font: Rc<harfbuzz::Font>,
    style: Style,
    outliner: Outliner,
    /// The outlines that are read from the tables, `None` when they are not.
    tables: OnceCell<Option<Glyf<Blob>>>,
    /// The font as FreeType has it.
    other: OnceCell<Option<freetype::Face>>,
    colours: OnceCell<Colours>,
}

impl PartialEq for Font {
    fn eq(&self, other: &Font) -> bool {
        Rc::ptr_eq(&self.file, &other.file) && self.places == other.places
    }
}

/// The same font, of which nothing was read yet.
impl Clone for Font {
    fn clone(&self) -> Font {
        Font {
            file: self.file.clone(),
            places: self.places.clone(),
            font: self.font.clone(),
            style: self.style,
            outliner: self.outliner.clone(),
            tables: OnceCell::new(),
            other: OnceCell::new(),
            colours: OnceCell::new(),
        }
    }
}

impl Font {
    /// The font of `file` that is nearest to `style`.
    pub fn new(file: Rc<File>, style: Style, outliner: &Outliner) -> Font {
        let places = file.places(style);
        Font {
            font: Rc::new(harfbuzz::Font::new(&file.face, &places)),
            style: file.style_for(style),
            places: places.into(),
            outliner: outliner.clone(),
            tables: OnceCell::new(),
            other: OnceCell::new(),
            colours: OnceCell::new(),
            file,
        }
    }

    /// The outlines in the tables.
    pub fn tables(&self) -> Option<&Glyf<Blob>> {
        let read = || Glyf::read(|name| self.file.face.table(name));
        self.tables.get_or_init(|| self.places.is_empty().then(read).flatten()).as_ref()
    }

    /// The font as FreeType has it.
    pub fn other(&self) -> Option<&freetype::Face> {
        let open = || {
            let shared = self.outliner.get_or_init(freetype::Shared::new).as_ref()?;
            let places: Vec<f32> = self.places.iter().map(|place| place.value).collect();
            freetype::Face::new(shared, &self.file.bytes, self.file.index, &places)
        };
        self.other.get_or_init(open).as_ref()
    }

    fn colours(&self) -> &Colours {
        self.colours.get_or_init(|| {
            let has = |name| self.file.face.table(name).is_some();
            Colours {
                layers: Layers::read(|name| self.file.face.table(name)),
                pictures: has(*b"CBDT") || has(*b"sbix"),
            }
        })
    }

    /// The picture of `glyph` that the font has for a size near `size`, scaled to it.
    fn bitmap(&self, glyph: u16, size: f32, most: usize) -> Option<Picture> {
        let picture = self.other()?.picture(glyph, size)?;
        let scale = size / picture.pixels_per_em;
        let [width, height] = picture.size.map(|side| ((side as f32 * scale).round() as usize).max(1));
        if width > most || height > most {
            return None;
        }
        let [left, up] = picture.origin.map(|place| (place as f32 * scale).round() as i32);
        let bounds = Bounds { left, top: -up, right: left + width as i32, bottom: height as i32 - up };
        Some(Picture { bounds, pixels: scaled(&picture.pixels, picture.size, [width, height]) })
    }
}

impl SystemFont for Font {
    fn measures(&self) -> Measures {
        let (ascent, descent) = self.font.extents();
        let space = self.font.glyph(' '.into()).unwrap_or(0);
        Measures {
            units_per_em: self.file.face.units_per_em() as u16,
            ascent: ascent as f32,
            descent: descent as f32,
            space: (space, self.font.advance(space)),
        }
    }

    fn style(&self) -> Style {
        self.style
    }

    fn glyphs(&self, codes: &[u32], to: &mut Vec<u16>) {
        to.extend(codes.iter().map(|&code| self.font.glyph(code).unwrap_or(0)));
    }

    fn plan(&self) -> Option<SimplePlan> {
        Some(faces::plan(|name| self.file.face.table(name)))
    }

    fn outline(&self, glyph: u16, to: &mut Vec<Step>) {
        if self.tables().and_then(|tables| tables.outline(glyph, to)).is_none()
            && let Some(other) = self.other()
        {
            other.outline(glyph, to);
        }
    }

    fn is_coloured(&self, glyph: u16) -> bool {
        let Colours { layers, pictures } = self.colours();
        layers.as_ref().is_some_and(|layers| layers.find(glyph).is_some())
            || *pictures && self.other().is_some_and(|other| other.has_picture(glyph))
    }

    fn picture(&self, glyph: u16, size: f32, most: usize, raster: &mut Raster) -> Option<Picture> {
        let layers = self.colours().layers.as_ref().and_then(|layers| Some((layers, layers.find(glyph)?)));
        match layers {
            Some((layers, stack)) => {
                let scale = size / self.file.face.units_per_em() as f32;
                layers.draw(stack, |glyph, steps| self.outline(glyph, steps), scale, most, raster)
            }
            None => self.bitmap(glyph, size, most),
        }
    }

    fn release(&mut self) {
        (self.tables, self.other, self.colours) = Default::default();
    }
}
