//! The glyphs with colours of their own: outlines in layers, each of one colour, and pictures.
//!
//! The layers are read from the font's `COLR` and `CPAL` tables, in the version whose layers are flat. A picture is a
//! PNG that DirectWrite finds in the font, whatever table it is in, and the system's imaging decodes and scales it.

use std::cell::OnceCell;
use std::ptr;

use super::faces::{Face, Table};
use super::outline::Outlines;
use super::raster::{Placed, Raster, fits};
use crate::sys::com::{Com, Failed};
use crate::sys::dwrite::{Bounds, GlyphImage, value};
use crate::sys::wic::{self, IWICBitmapSource, IWICImagingFactory, IWICStream};

/// The place in the palette that stands for the colour of the text. An emoji is drawn once for every colour of text,
/// so such a layer is black.
const OF_THE_TEXT: u16 = 0xFFFF;

/// The pixels of a glyph, four bytes each: RGBA, premultiplied.
pub(super) struct Picture {
    pub bounds: Bounds,
    pub pixels: Vec<u8>,
}

/// The colours of a font.
pub(super) struct Colours {
    layers: Option<Layers>,
    /// Whether some glyphs are pictures, and what decodes them.
    pictures: bool,
    decoder: OnceCell<Option<Com<IWICImagingFactory>>>,
}

impl Colours {
    pub fn of(face: &Face) -> Colours {
        // SAFETY: the call takes nothing.
        let kinds = unsafe { face.face.GetGlyphImageFormats() };
        let pictures = kinds & value::GLYPH_IMAGE_FORMATS_PNG != 0;
        Colours { layers: Layers::of(face), pictures, decoder: OnceCell::new() }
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
    pub fn draw(
        &self,
        face: &Face,
        outlines: &Outlines,
        glyph: u16,
        size: f32,
        most: usize,
        raster: &mut Raster,
    ) -> Option<Picture> {
        let layers = self.layers.as_ref().and_then(|layers| Some((layers, layers.find(glyph)?)));
        match layers {
            Some((layers, range)) => layers.draw(face, outlines, range, size, most, raster),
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
        let stream: Com<IWICStream> = Com::made("CreateStream", |out| factory.CreateStream(out))?;
        stream.InitializeFromMemory(bytes.as_ptr(), bytes.len() as u32).ok("InitializeFromMemory")?;
        let decoder = Com::made("CreateDecoderFromStream", |out| {
            factory.CreateDecoderFromStream(stream.as_ptr().cast(), ptr::null(), wic::DECODE_ON_DEMAND, out)
        })?;
        let frame = Com::made("GetFrame", |out| decoder.GetFrame(0, out))?;
        let converter = Com::made("CreateFormatConverter", |out| factory.CreateFormatConverter(out))?;
        let source: *mut IWICBitmapSource = frame.as_ptr().cast();
        let format = &wic::FORMAT_BGRA_PREMULTIPLIED;
        converter
            .Initialize(source, format, wic::DITHER_NONE, ptr::null_mut(), 0., wic::PALETTE_CUSTOM)
            .ok("IWICFormatConverter::Initialize")?;
        let scaler = Com::made("CreateBitmapScaler", |out| factory.CreateBitmapScaler(out))?;
        scaler
            .Initialize(converter.as_ptr().cast(), width, height, wic::INTERPOLATION_FANT)
            .ok("IWICBitmapScaler::Initialize")?;
        scaler.CopyPixels(ptr::null(), 4 * width, pixels.len() as u32, pixels.as_mut_ptr()).ok("CopyPixels")?;
    }
    pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    Ok(pixels)
}

/// The tables of layers and of colours.
struct Layers {
    colr: Table,
    cpal: Table,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*data.get(at..)?.first_chunk()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?) as usize)
}

impl Layers {
    fn of(face: &Face) -> Option<Layers> {
        Some(Layers { colr: Table::read(&face.face, *b"COLR")?, cpal: Table::read(&face.face, *b"CPAL")? })
    }

    /// The first layer of `glyph` and how many it has.
    fn find(&self, glyph: u16) -> Option<(usize, usize)> {
        let colr = self.colr.bytes();
        let (count, first) = (usize::from(u16_at(colr, 2)?), u32_at(colr, 4)?);
        let records = colr.get(first..)?.get(..6 * count)?.as_chunks::<6>().0;
        // They are in the order of their glyphs.
        let at = records.binary_search_by_key(&glyph, |record| u16::from_be_bytes([record[0], record[1]])).ok()?;
        let layers = usize::from(u16_at(&records[at], 4)?);
        (layers > 0).then_some((usize::from(u16_at(&records[at], 2)?), layers))
    }

    /// The glyph of the layer `at`, and its colour as red, green, blue and alpha.
    fn layer(&self, at: usize) -> Option<(u16, [u8; 4])> {
        let colr = self.colr.bytes();
        let record = u32_at(colr, 8)? + 4 * at;
        let (glyph, entry) = (u16_at(colr, record)?, u16_at(colr, record + 2)?);
        if entry == OF_THE_TEXT {
            return Some((glyph, [0, 0, 0, 255]));
        }
        // The first palette starts at the first of its colours, which are written with blue first.
        let cpal = self.cpal.bytes();
        let place = usize::from(u16_at(cpal, 12)?) + usize::from(entry);
        let &[b, g, r, a] = cpal.get(u32_at(cpal, 8)? + 4 * place..)?.first_chunk::<4>()?;
        Some((glyph, [r, g, b, a]))
    }

    fn draw(
        &self,
        face: &Face,
        outlines: &Outlines,
        (first, count): (usize, usize),
        size: f32,
        most: usize,
        raster: &mut Raster,
    ) -> Option<Picture> {
        let placed = Placed { scale: face.scale(size), shift: 0. };
        let mut drawn: Vec<(Bounds, [u8; 4], Vec<u8>)> = Vec::with_capacity(count);
        for at in first..first + count {
            let (glyph, colour) = self.layer(at)?;
            raster.steps.clear();
            outlines.read(face, glyph, &mut raster.steps);
            let Some(bounds) = raster.measure(placed) else { continue };
            if !fits(bounds, most) {
                return None;
            }
            raster.draw(bounds);
            drawn.push((bounds, colour, raster.coverage.clone()));
        }
        let all = drawn.iter().map(|layer| layer.0).reduce(|a, b| Bounds {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })?;
        if !fits(all, most) {
            return None;
        }
        let (width, height) = ((all.right - all.left) as usize, (all.bottom - all.top) as usize);
        let mut pixels = vec![0; width * height * 4];
        for (bounds, colour, coverage) in drawn {
            let wide = (bounds.right - bounds.left) as usize;
            for (y, row) in coverage.chunks_exact(wide).enumerate() {
                let start = ((bounds.top - all.top) as usize + y) * width + (bounds.left - all.left) as usize;
                let under = &mut pixels[4 * start..][..4 * wide];
                row.iter().zip(under.as_chunks_mut::<4>().0).for_each(|(&cover, pixel)| over(pixel, colour, cover));
            }
        }
        Some(Picture { bounds: all, pixels })
    }
}

/// `a` of 255 parts of `b`.
fn part(a: u8, b: u8) -> u8 {
    ((u32::from(a) * u32::from(b) + 127) / 255) as u8
}

/// Puts `colour` over the premultiplied `pixel`, as much of it as is covered.
fn over(pixel: &mut [u8; 4], colour: [u8; 4], cover: u8) {
    let alpha = part(colour[3], cover);
    let [r, g, b, _] = colour;
    for (under, top) in pixel.iter_mut().zip([r, g, b, 255]) {
        // The two parts are of numbers that add up to 255, so the sum is no more.
        *under = part(top, alpha).saturating_add(part(*under, 255 - alpha));
    }
}
