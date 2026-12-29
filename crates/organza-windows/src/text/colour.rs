//! The glyphs with colours of their own: outlines in layers, each of one colour, and pictures.
//!
//! The layers are read from the font's `COLR` and `CPAL` tables. A picture is a PNG that DirectWrite finds in the font,
//! whatever table it is in, and the system's imaging decodes and scales it.

use std::cell::OnceCell;
use std::ptr;

use organza_shell::text::layers::{Layers, Picture};
use organza_shell::text::outline::Bounds;
use organza_shell::text::raster::Raster;

use super::face::{Face, Table};
use crate::sys::com::{Com, Failed};
use crate::sys::dwrite::{GlyphImage, value};
use crate::sys::wic::{self, IWICImagingFactory};

/// The colours of a font.
pub(super) struct Colours {
    layers: Option<Layers<Table>>,
    /// Whether some glyphs are pictures, and what decodes them.
    pictures: bool,
    decoder: OnceCell<Option<Com<IWICImagingFactory>>>,
}

impl Colours {
    pub fn of(face: &Face) -> Colours {
        // SAFETY: the call takes nothing.
        let kinds = unsafe { face.face.GetGlyphImageFormats() };
        let pictures = kinds & value::GLYPH_IMAGE_FORMATS_PNG != 0;
        Colours { layers: Layers::read(|name| face.table(name)), pictures, decoder: OnceCell::new() }
    }

    /// Whether `glyph` has colours of its own.
    pub fn has(&self, face: &Face, glyph: u16) -> bool {
        self.layers.as_ref().is_some_and(|layers| layers.find(glyph).is_some()) || self.has_picture(face, glyph)
    }

    fn has_picture(&self, face: &Face, glyph: u16) -> bool {
        let mut kinds = 0;
        // SAFETY: the call takes any glyph and any sizes, and writes one number.
        let ask = || unsafe { face.face.GetGlyphImageFormatsOfGlyph(glyph, 0, u32::MAX, &mut kinds) };
        self.pictures && { ask }().ok("GetGlyphImageFormats").is_ok() && kinds & value::GLYPH_IMAGE_FORMATS_PNG != 0
    }

    /// The pixels of `glyph` at `size` pixels to an em, no side longer than `most`. `None` when it has none.
    pub fn draw(&self, face: &Face, glyph: u16, size: f32, most: usize, raster: &mut Raster) -> Option<Picture> {
        let layers = self.layers.as_ref().and_then(|layers| Some((layers, layers.find(glyph)?)));
        match layers {
            Some((layers, stack)) => {
                let scale = size / f32::from(face.units.units_per_em);
                layers.draw(stack, |glyph, steps| face.outlines().read(face, glyph, steps), scale, most, raster)
            }
            None => self.picture(face, glyph, size, most),
        }
    }

    /// The picture of `glyph` that the font has for the size nearest to `size`, scaled to it.
    fn picture(&self, face: &Face, glyph: u16, size: f32, most: usize) -> Option<Picture> {
        let decoder = self.decoder.get_or_init(|| wic::factory().ok()).as_ref()?;
        let mut image = GlyphImage::default();
        let mut context = ptr::null_mut();
        let png = value::GLYPH_IMAGE_FORMATS_PNG;
        // SAFETY: the call writes where the picture is, and what to give it back with.
        let found = unsafe { face.face.GetGlyphImageData(glyph, size.round() as u32, png, &mut image, &mut context) };
        found.ok("GetGlyphImageData").ok()?;
        let scale = size / image.pixels_per_em as f32;
        let [width, height] = image.pixels.map(|side| ((side as f32 * scale).round() as usize).max(1));
        let fits = !image.data.is_null() && width <= most && height <= most;
        let pixels = if fits {
            // SAFETY: the system says where the bytes are and how many, and holds them until the context is given back.
            let bytes = unsafe { std::slice::from_raw_parts(image.data.cast::<u8>(), image.size as usize) };
            decode(decoder, bytes, width as u32, height as u32).ok()
        } else {
            None
        };
        // SAFETY: the context came with this picture and is given back once.
        unsafe { face.face.ReleaseGlyphImageData(context) };
        let [left, top] = image.origin.map(|place| (-place as f32 * scale).round() as i32);
        let bounds = Bounds { left, top, right: left + width as i32, bottom: top + height as i32 };
        Some(Picture { bounds, pixels: pixels? })
    }
}

/// The pixels of the PNG `bytes` at `width` by `height`.
fn decode(factory: &IWICImagingFactory, bytes: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Failed> {
    let mut pixels = vec![0; width as usize * height as usize * 4];
    // SAFETY: each call writes an owned object, and takes objects that are alive. The bytes live through all of them,
    // and the pixels are as many as the last one is told.
    unsafe {
        let stream = Com::made("CreateStream", |out| factory.CreateStream(out))?;
        stream.InitializeFromMemory(bytes.as_ptr(), bytes.len() as u32).ok("InitializeFromMemory")?;
        let decoder = Com::made("CreateDecoderFromStream", |out| {
            factory.CreateDecoderFromStream(&**stream, ptr::null(), wic::DECODE_ON_DEMAND, out)
        })?;
        let frame = Com::made("GetFrame", |out| decoder.GetFrame(0, out))?;
        let converter = Com::made("CreateFormatConverter", |out| factory.CreateFormatConverter(out))?;
        converter
            .Initialize(&**frame, &wic::PIXELS_PBGRA, wic::DITHER_NONE, ptr::null(), 0., wic::PALETTE_CUSTOM)
            .ok("IWICFormatConverter::Initialize")?;
        let scaler = Com::made("CreateBitmapScaler", |out| factory.CreateBitmapScaler(out))?;
        scaler.Initialize(&**converter, width, height, wic::SCALE_FANT).ok("IWICBitmapScaler::Initialize")?;
        scaler.CopyPixels(ptr::null(), 4 * width, pixels.len() as u32, pixels.as_mut_ptr()).ok("CopyPixels")?;
    }
    // A scaled picture has the blue first, whatever the order of its source.
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    Ok(pixels)
}
