//! The glyphs whose colours are outlines in layers, each of one colour. They are read from a font's `COLR` and `CPAL`
//! tables, in the version whose layers are flat.

use super::outline::{Bounds, Step, u16_at};
use super::raster::{Placed, Raster, fits};

/// The place in the palette that stands for the colour of the text. An emoji is drawn once for every colour of text,
/// so such a layer is black.
const OF_THE_TEXT: u16 = 0xFFFF;

/// The pixels of a glyph with colours of its own, four bytes each: RGBA, premultiplied.
pub struct Picture {
    /// Where they are from the origin of the glyph.
    pub bounds: Bounds,
    /// Row by row from the top.
    pub pixels: Vec<u8>,
}

/// The tables of layers and of colours.
pub struct Layers<T> {
    colr: T,
    cpal: T,
}

/// The layers of a glyph: the first one and how many there are.
#[derive(Clone, Copy, Debug)]
pub struct Stack {
    first: usize,
    count: usize,
}

fn u32_at(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?) as usize)
}

impl<T: AsRef<[u8]>> Layers<T> {
    /// The layers in the tables that `table` reads, if the font has them.
    pub fn read(table: impl Fn([u8; 4]) -> Option<T>) -> Option<Layers<T>> {
        Some(Layers { colr: table(*b"COLR")?, cpal: table(*b"CPAL")? })
    }

    /// The layers of `glyph`, if it has any.
    pub fn find(&self, glyph: u16) -> Option<Stack> {
        let colr = self.colr.as_ref();
        let (count, first) = (usize::from(u16_at(colr, 2)?), u32_at(colr, 4)?);
        let records = colr.get(first..)?.get(..6 * count)?.as_chunks::<6>().0;
        // They are in the order of their glyphs.
        let at = records.binary_search_by_key(&glyph, |record| u16::from_be_bytes([record[0], record[1]])).ok()?;
        let layers = usize::from(u16_at(&records[at], 4)?);
        (layers > 0).then_some(Stack { first: usize::from(u16_at(&records[at], 2)?), count: layers })
    }

    /// The glyph of the layer `at`, and its colour as red, green, blue and alpha.
    fn layer(&self, at: usize) -> Option<(u16, [u8; 4])> {
        let colr = self.colr.as_ref();
        let record = u32_at(colr, 8)? + 4 * at;
        let (glyph, entry) = (u16_at(colr, record)?, u16_at(colr, record + 2)?);
        if entry == OF_THE_TEXT {
            return Some((glyph, [0, 0, 0, 255]));
        }
        // The first palette starts at the first of its colours, which are written with blue first.
        let cpal = self.cpal.as_ref();
        let place = usize::from(u16_at(cpal, 12)?) + usize::from(entry);
        let &[b, g, r, a] = cpal.get(u32_at(cpal, 8)? + 4 * place..)?.first_chunk::<4>()?;
        Some((glyph, [r, g, b, a]))
    }

    /// The pixels of the layers `stack`, no side longer than `most`, over each other. `outline` adds the outline of a
    /// glyph to a list. `None` when they have none.
    pub fn draw(
        &self,
        Stack { first, count }: Stack,
        outline: impl Fn(u16, &mut Vec<Step>),
        scale: f32,
        most: usize,
        raster: &mut Raster,
    ) -> Option<Picture> {
        let placed = Placed { scale, shift: 0. };
        let mut drawn: Vec<(Bounds, [u8; 4], Vec<u8>)> = Vec::with_capacity(count);
        for at in first..first + count {
            let (glyph, colour) = self.layer(at)?;
            raster.steps.clear();
            outline(glyph, &mut raster.steps);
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
        let (width, height) = (all.width(), all.height());
        let mut pixels = vec![0; width * height * 4];
        for (bounds, colour, coverage) in drawn {
            let wide = bounds.width();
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
