//! The outlines of glyphs, in the design units of the font with y up.
//!
//! The outline of a TrueType font that does not vary is read from its own tables: DirectWrite takes some 70 us for the
//! first look at a glyph, and the tables take less than one. It draws the outlines of the other fonts into an object
//! of Organza's.

use std::cell::{OnceCell, RefCell};
use std::ptr;

use organza_shell::text::outline::{Glyf, Point, Step};

use super::face::{Face, Table};
use crate::sys::com::{Com, HResult, Object};
use crate::sys::dwrite::{IDWriteGeometrySink, IDWriteGeometrySinkVtable, PointF};

/// Where the outlines of a face are read from.
pub(super) struct Outlines {
    tables: Option<Glyf<Table>>,
    /// The object that DirectWrite draws the other ones into.
    sink: OnceCell<Com<IDWriteGeometrySink>>,
}

impl Outlines {
    pub fn of(face: &Face) -> Outlines {
        // SAFETY: the call takes nothing.
        let varies = unsafe { face.face.HasVariations() } != 0;
        let tables = if varies { None } else { Glyf::read(|name| face.table(name)) };
        Outlines { tables, sink: OnceCell::new() }
    }

    /// Adds the outline of `glyph` to `out`. A glyph that cannot be read has none.
    pub fn read(&self, face: &Face, glyph: u16, out: &mut Vec<Step>) {
        if self.tables.as_ref().and_then(|tables| tables.outline(glyph, out)).is_none() {
            self.ask(face, glyph, out);
        }
    }

    /// Adds the outline of `glyph` as DirectWrite draws it.
    fn ask(&self, face: &Face, glyph: u16, out: &mut Vec<Step>) {
        // SAFETY: the table is that of this type.
        let sink = self.sink.get_or_init(|| unsafe { Object::make(&SINK, Sink::default()) });
        let em = f32::from(face.units.units_per_em);
        // SAFETY: the call reads one glyph and one advance, and draws into the object, which is of this type and alive.
        let (drawn, steps) = unsafe {
            let drawn = face.base().GetGlyphRunOutline(em, &glyph, &0., ptr::null(), 1, 0, 0, sink.as_ptr());
            (drawn, Sink::of(sink.as_ptr()).take())
        };
        if drawn.ok("GetGlyphRunOutline").is_err() {
            return;
        }
        // Its y goes down.
        let up = |p: Point| Point { x: p.x, y: -p.y };
        out.extend(steps.into_iter().map(|step| match step {
            Step::Move(p) => Step::Move(up(p)),
            Step::Line(p) => Step::Line(up(p)),
            Step::Quad(a, p) => Step::Quad(up(a), up(p)),
            Step::Cubic(a, b, p) => Step::Cubic(up(a), up(b), up(p)),
        }));
    }
}

/// A point of DirectWrite's.
fn point(p: PointF) -> Point {
    Point { x: p.x, y: p.y }
}

/// The steps that DirectWrite draws, with y down.
#[derive(Default)]
struct Sink(RefCell<Vec<Step>>);

impl Sink {
    /// # Safety
    ///
    /// `this` came from [`Object::make`] with this state, and is alive for `'a`.
    unsafe fn of<'a>(this: *const IDWriteGeometrySink) -> &'a RefCell<Vec<Step>> {
        // SAFETY: the caller says so.
        unsafe { &Object::<IDWriteGeometrySink, Sink>::state(this).0 }
    }
}

static SINK: IDWriteGeometrySinkVtable = IDWriteGeometrySinkVtable {
    base: Object::<IDWriteGeometrySink, Sink>::UNKNOWN,
    SetFillMode: ignore,
    SetSegmentFlags: ignore,
    BeginFigure: begin,
    AddLines: lines,
    AddBeziers: curves,
    EndFigure: end,
    Close: close,
};

unsafe extern "system" fn ignore(_: *const IDWriteGeometrySink, _: i32) {}

unsafe extern "system" fn begin(this: *const IDWriteGeometrySink, start: PointF, _: i32) {
    // SAFETY: the table with this method is only in objects of that type.
    unsafe { Sink::of(this) }.borrow_mut().push(Step::Move(point(start)));
}

unsafe extern "system" fn lines(this: *const IDWriteGeometrySink, points: *const PointF, count: u32) {
    // SAFETY: as in `begin`, and the system gives that many points.
    let (steps, points) = unsafe { (Sink::of(this), std::slice::from_raw_parts(points, count as usize)) };
    steps.borrow_mut().extend(points.iter().map(|&p| Step::Line(point(p))));
}

unsafe extern "system" fn curves(this: *const IDWriteGeometrySink, points: *const [PointF; 3], count: u32) {
    // SAFETY: as in `lines`.
    let (steps, points) = unsafe { (Sink::of(this), std::slice::from_raw_parts(points, count as usize)) };
    steps.borrow_mut().extend(points.iter().map(|&[a, b, p]| Step::Cubic(point(a), point(b), point(p))));
}

unsafe extern "system" fn end(this: *const IDWriteGeometrySink, _: i32) {
    // SAFETY: as in `begin`.
    let mut steps = unsafe { Sink::of(this) }.borrow_mut();
    let start = steps.iter().rev().find_map(|step| if let Step::Move(p) = step { Some(*p) } else { None });
    steps.extend(start.map(Step::Line));
}

unsafe extern "system" fn close(_: *const IDWriteGeometrySink) -> HResult {
    HResult::OK
}

#[cfg(test)]
mod tests {
    use organza_shell::text::Font;
    use organza_shell::text::faces::Style;
    use organza_shell::text::raster::{Placed, Raster};

    use super::super::fonts::Fonts;
    use super::super::tests::sfnt;
    use super::*;

    fn u16_at(data: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_be_bytes(*data.get(at..)?.first_chunk()?))
    }

    /// The tables of a font without the programs that move the points of its outlines, so that DirectWrite draws
    /// what the file has. The places of the glyphs become 32 bits.
    fn without_hints(face: &Face, tables: &Glyf<Table>, glyphs: u16) -> Option<Vec<u8>> {
        let (mut glyf, mut loca) = (Vec::new(), vec![0u32]);
        for glyph in 0..glyphs {
            let data = tables.data(glyph)?;
            let contours = u16_at(data, 0).unwrap_or(0) as i16;
            if contours > 0 {
                let at = 10 + 2 * contours as usize;
                glyf.extend(&data[..at]);
                glyf.extend([0, 0]);
                glyf.extend(data.get(at + 2 + usize::from(u16_at(data, at)?)..)?);
            } else {
                glyf.extend(data);
                // The flag of each part that says there is a program after the last one.
                let (start, mut at) = (glyf.len() - data.len(), 10);
                while !data.is_empty() && contours < 0 {
                    let flags = u16_at(data, at)?;
                    glyf[start + at] &= !1;
                    let sizes = [(0x1, 4, 2), (0x8, 2, 0), (0x40, 4, 0), (0x80, 8, 0)];
                    at +=
                        4 + sizes.iter().map(|&(bit, yes, no)| if flags & bit != 0 { yes } else { no }).sum::<usize>();
                    if flags & 0x20 == 0 {
                        break;
                    }
                }
            }
            glyf.resize(glyf.len().next_multiple_of(4), 0);
            loca.push(glyf.len() as u32);
        }
        let copied = [b"OS/2", b"cmap", b"head", b"hhea", b"hmtx", b"maxp", b"name", b"post"];
        let mut all: Vec<([u8; 4], Vec<u8>)> =
            copied.iter().filter_map(|&&name| Some((name, face.table(name)?.as_ref().to_vec()))).collect();
        let head = &mut all.iter_mut().find(|table| table.0 == *b"head")?.1;
        head[51] = 1;
        all.push((*b"glyf", glyf));
        all.push((*b"loca", loca.into_iter().flat_map(u32::to_be_bytes).collect()));
        Some(sfnt(all))
    }

    /// Compares the outlines read from the tables with those that DirectWrite draws, in every fourth installed face
    /// from the one at `quarter` on, by the pixels they cover. DirectWrite runs the hints of a font at any size, so it
    /// is given the font without them.
    fn the_tables_have_the_outlines_that_directwrite_draws(quarter: usize) {
        const GLYPHS: usize = 90;
        let fonts = Fonts::new(Vec::new(), true);
        let mut raster = Raster::default();
        let (mut compared, mut left) = (0, 0);
        for (number, face) in fonts.every_face().iter().enumerate().skip(quarter).step_by(4) {
            let outlines = face.outlines();
            let Some(tables) = &outlines.tables else { continue };
            // SAFETY: the call takes nothing.
            let count = unsafe { face.base().GetGlyphCount() };
            let Some(file) = without_hints(face, tables, count) else { continue };
            let style = Style { weight: 400, italic: false };
            let plain = &Fonts::new(vec![file.into()], false).face(None, style).expect("a font without hints");
            for glyph in (0..count).step_by(usize::from(count).div_ceil(GLYPHS).max(1)) {
                let mut own = Vec::new();
                if tables.outline(glyph, &mut own).is_none() {
                    left += 1;
                    continue;
                }
                let mut pictures = [own, Vec::new()];
                outlines.ask(plain, glyph, &mut pictures[1]);
                let [own, theirs] = pictures.map(|steps| {
                    raster.steps = steps;
                    let bounds =
                        raster.measure(Placed { scale: 40. / f32::from(face.measures().units_per_em), shift: 0.25 });
                    bounds.map(|bounds| {
                        raster.draw(bounds);
                        (bounds, raster.coverage.clone())
                    })
                });
                let (Some(own), Some(theirs)) = (&own, &theirs) else {
                    assert_eq!(own, theirs, "glyph {glyph} of {number}");
                    continue;
                };
                assert_eq!(own.0, theirs.0, "glyph {glyph} of {number}");
                let most = own.1.iter().zip(&theirs.1).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(most <= Some(2), "glyph {glyph} of {number} differs by {most:?} of 255");
                compared += 1;
            }
        }
        println!("{compared} glyphs alike, {left} left to DirectWrite");
        assert!(compared > 1000 && left * 100 < compared, "{compared} compared, {left} not read");
    }

    #[test]
    fn the_tables_have_the_outlines_that_directwrite_draws_in_the_first_quarter_of_the_fonts() {
        the_tables_have_the_outlines_that_directwrite_draws(0);
    }

    #[test]
    fn the_tables_have_the_outlines_that_directwrite_draws_in_the_second_quarter_of_the_fonts() {
        the_tables_have_the_outlines_that_directwrite_draws(1);
    }

    #[test]
    fn the_tables_have_the_outlines_that_directwrite_draws_in_the_third_quarter_of_the_fonts() {
        the_tables_have_the_outlines_that_directwrite_draws(2);
    }

    #[test]
    fn the_tables_have_the_outlines_that_directwrite_draws_in_the_last_quarter_of_the_fonts() {
        the_tables_have_the_outlines_that_directwrite_draws(3);
    }
}
