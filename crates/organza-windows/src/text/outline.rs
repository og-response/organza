//! The outlines of glyphs, in the design units of the font with y up.
//!
//! The outline of a TrueType font that does not vary is read from its own tables: DirectWrite takes some 70 us for the
//! first look at a glyph, and the tables take less than one. It draws the outlines of the other fonts into an object
//! of Organza's.

use std::cell::{OnceCell, RefCell};
use std::ptr;

use super::faces::{Face, Table};
use crate::sys::com::{Com, HResult, Object};
use crate::sys::dwrite::{IDWriteGeometrySink, IDWriteGeometrySinkVtable, PointF};

/// A step of an outline. Every contour starts with a `Move` and ends where it started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    Move(PointF),
    Line(PointF),
    /// A curve by one point to another.
    Quad(PointF, PointF),
    /// A curve by two points to a third.
    Cubic(PointF, PointF, PointF),
}

impl Step {
    /// Moves the step to the right.
    fn move_by(&mut self, far: f32) {
        match self {
            Step::Move(p) | Step::Line(p) => p.x += far,
            Step::Quad(a, p) => (a.x, p.x) = (a.x + far, p.x + far),
            Step::Cubic(a, b, p) => (a.x, b.x, p.x) = (a.x + far, b.x + far, p.x + far),
        }
    }
}

/// The most glyphs that the parts of one glyph may be made of, and how deep. A font that asks for more is broken.
const MAX_PARTS: usize = 256;
const MAX_DEPTH: usize = 8;

/// Where the outlines of a face are read from.
pub(super) struct Outlines {
    tables: Option<Glyf>,
    /// The object that DirectWrite draws the other ones into.
    sink: OnceCell<Com<IDWriteGeometrySink>>,
}

impl Outlines {
    pub fn of(face: &Face) -> Outlines {
        Outlines { tables: Glyf::of(face), sink: OnceCell::new() }
    }

    /// Adds the outline of `glyph` to `out`. A glyph that cannot be read has none.
    pub fn read(&self, face: &Face, glyph: u16, out: &mut Vec<Step>) {
        let before = out.len();
        if self.tables.as_ref().and_then(|tables| tables.read(glyph, out)).is_none() {
            out.truncate(before);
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
        let up = |p: PointF| PointF { x: p.x, y: -p.y };
        out.extend(steps.into_iter().map(|step| match step {
            Step::Move(p) => Step::Move(up(p)),
            Step::Line(p) => Step::Line(up(p)),
            Step::Quad(a, p) => Step::Quad(up(a), up(p)),
            Step::Cubic(a, b, p) => Step::Cubic(up(a), up(b), up(p)),
        }));
    }
}

/// The tables of a TrueType font with the outlines of its glyphs.
pub(super) struct Glyf {
    glyf: Table,
    loca: Table,
    hmtx: Table,
    /// Whether the places of the glyphs are written in 32 bits.
    long: bool,
    /// How many glyphs have an advance of their own.
    advances: usize,
}

/// Numbers in the order of the font, the high byte first. `None` past the end.
fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*data.get(at..)?.first_chunk()?))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    Some(u16_at(data, at)? as i16)
}

/// A number of 2 bits before the point and 14 after.
fn f2dot14_at(data: &[u8], at: usize) -> Option<f32> {
    Some(f32::from(i16_at(data, at)?) / 16384.)
}

/// How the parts of a glyph are placed: `x = a x + c y + e`, `y = b x + d y + f`.
#[derive(Clone, Copy)]
struct Affine([f32; 6]);

impl Affine {
    fn apply(&self, x: f32, y: f32) -> PointF {
        let [a, b, c, d, e, f] = self.0;
        PointF { x: a * x + c * y + e, y: b * x + d * y + f }
    }

    /// This after `inner`.
    fn of(&self, inner: Affine) -> Affine {
        let [a, b, c, d, ..] = self.0;
        let [p, q, r, s, t, u] = inner.0;
        let moved = self.apply(t, u);
        Affine([a * p + c * q, b * p + d * q, a * r + c * s, b * r + d * s, moved.x, moved.y])
    }
}

impl Glyf {
    /// `None` when the outlines are of another kind, or vary with the axes of the font.
    fn of(face: &Face) -> Option<Glyf> {
        // SAFETY: the call takes nothing.
        if unsafe { face.face.HasVariations() } != 0 {
            return None;
        }
        let table = |name: &[u8; 4]| Table::read(&face.face, *name);
        let long = u16_at(table(b"head")?.bytes(), 50)? != 0;
        let advances = usize::from(u16_at(table(b"hhea")?.bytes(), 34)?);
        Some(Glyf { glyf: table(b"glyf")?, loca: table(b"loca")?, hmtx: table(b"hmtx")?, long, advances })
    }

    /// The bytes of the outline of `glyph`, none when it is empty.
    fn data(&self, glyph: u16) -> Option<&[u8]> {
        let (loca, glyph) = (self.loca.bytes(), usize::from(glyph));
        let place = |at: usize| {
            if self.long {
                Some(u32::from_be_bytes(*loca.get(4 * at..)?.first_chunk()?) as usize)
            } else {
                Some(2 * usize::from(u16_at(loca, 2 * at)?))
            }
        };
        self.glyf.bytes().get(place(glyph)?..place(glyph + 1)?)
    }

    /// The space from the origin of `glyph` to its left edge.
    fn bearing(&self, glyph: u16) -> Option<i16> {
        let (hmtx, glyph) = (self.hmtx.bytes(), usize::from(glyph));
        // The glyphs after the last advance have only this space.
        let at = if glyph < self.advances { 4 * glyph + 2 } else { 4 * self.advances + 2 * (glyph - self.advances) };
        i16_at(hmtx, at)
    }

    /// Adds the outline of `glyph`, whose left edge is where the metrics of the font say, wherever its points are.
    fn read(&self, glyph: u16, out: &mut Vec<Step>) -> Option<()> {
        let before = out.len();
        let place = Affine([1., 0., 0., 1., 0., 0.]);
        let shift = self.part(glyph, place, &mut MAX_PARTS.clone(), MAX_DEPTH, out)?;
        if shift != 0. {
            out[before..].iter_mut().for_each(|step| step.move_by(shift));
        }
        Some(())
    }

    /// Adds the outline of `glyph`, placed by `place`. Returns how far its metrics move it to the right.
    fn part(&self, glyph: u16, place: Affine, left: &mut usize, depth: usize, out: &mut Vec<Step>) -> Option<f32> {
        *left = left.checked_sub(1)?;
        let data = self.data(glyph)?;
        if data.is_empty() {
            return Some(0.);
        }
        let edge = i16_at(data, 2)?;
        let shift = f32::from(self.bearing(glyph).unwrap_or(edge)) - f32::from(edge);
        match usize::try_from(i16_at(data, 0)?) {
            Ok(contours) => simple(data, contours, place, out).map(|()| shift),
            Err(_) => Some(self.parts(data, place, left, depth.checked_sub(1)?, out)?.unwrap_or(shift)),
        }
    }

    /// Adds the outlines of the glyphs that a glyph is made of. Returns the move of the part whose metrics are those of
    /// the whole, if there is one.
    fn parts(
        &self,
        data: &[u8],
        place: Affine,
        left: &mut usize,
        depth: usize,
        out: &mut Vec<Step>,
    ) -> Option<Option<f32>> {
        const WORDS: u16 = 0x1;
        const OFFSETS: u16 = 0x2;
        const SCALE: u16 = 0x8;
        const MORE: u16 = 0x20;
        const TWO_SCALES: u16 = 0x40;
        const MATRIX: u16 = 0x80;
        const METRICS: u16 = 0x200;
        const SCALED_OFFSET: u16 = 0x800;
        let (mut at, mut shift) = (10, None);
        loop {
            let (flags, glyph) = (u16_at(data, at)?, u16_at(data, at + 2)?);
            at += 4;
            // A part placed by the numbers of two points is left to DirectWrite.
            if flags & OFFSETS == 0 {
                return None;
            }
            let (e, f) = if flags & WORDS != 0 {
                (f32::from(i16_at(data, at)?), f32::from(i16_at(data, at + 2)?))
            } else {
                (f32::from(*data.get(at)? as i8), f32::from(*data.get(at + 1)? as i8))
            };
            at += if flags & WORDS != 0 { 4 } else { 2 };
            let mut m = [1., 0., 0., 1., e, f];
            if flags & SCALE != 0 {
                m[0] = f2dot14_at(data, at)?;
                m[3] = m[0];
                at += 2;
            } else if flags & TWO_SCALES != 0 {
                (m[0], m[3]) = (f2dot14_at(data, at)?, f2dot14_at(data, at + 2)?);
                at += 4;
            } else if flags & MATRIX != 0 {
                for (i, cell) in m[..4].iter_mut().enumerate() {
                    *cell = f2dot14_at(data, at + 2 * i)?;
                }
                at += 8;
            }
            if flags & SCALED_OFFSET != 0 {
                (m[4], m[5]) = (e * m[0].hypot(m[1]), f * m[2].hypot(m[3]));
            }
            let part = self.part(glyph, place.of(Affine(m)), left, depth, out)?;
            if flags & METRICS != 0 {
                shift = Some(part);
            }
            if flags & MORE == 0 {
                return Some(shift);
            }
        }
    }
}

/// Adds the outline of a glyph of its own `contours`.
fn simple(data: &[u8], contours: usize, place: Affine, out: &mut Vec<Step>) -> Option<()> {
    const ON_CURVE: u8 = 0x1;
    const SHORT_X: u8 = 0x2;
    const SHORT_Y: u8 = 0x4;
    const REPEAT: u8 = 0x8;
    const SAME_X: u8 = 0x10;
    const SAME_Y: u8 = 0x20;
    if contours == 0 {
        return Some(());
    }
    let points = usize::from(u16_at(data, 10 + 2 * (contours - 1))?) + 1;
    let at = 10 + 2 * contours;
    let mut rest = data.get(at + 2 + usize::from(u16_at(data, at)?)..)?;
    let mut flags = Vec::with_capacity(points);
    while flags.len() < points {
        let (&flag, after) = rest.split_first()?;
        rest = after;
        let mut times = 1;
        if flag & REPEAT != 0 {
            times += usize::from(*rest.split_off_first()?);
        }
        flags.extend(std::iter::repeat_n(flag, times.min(points - flags.len())));
    }
    // The bytes that the numbers of x take, after which those of y start.
    let size = |flag: u8, short: u8, same: u8| {
        if flag & short != 0 {
            1
        } else if flag & same != 0 {
            0
        } else {
            2
        }
    };
    let width = flags.iter().map(|&flag| size(flag, SHORT_X, SAME_X)).sum::<usize>();
    let (mut xs, mut ys) = (rest.get(..width)?, rest.get(width..)?);
    let step = |list: &mut &[u8], flag: u8, short: u8, same: u8| -> Option<i32> {
        if flag & short != 0 {
            let far = i32::from(*list.split_off_first()?);
            Some(if flag & same != 0 { far } else { -far })
        } else if flag & same != 0 {
            Some(0)
        } else {
            let (far, after) = list.split_first_chunk::<2>()?;
            *list = after;
            Some(i32::from(i16::from_be_bytes(*far)))
        }
    };
    let (mut x, mut y, mut first) = (0, 0, 0);
    for contour in 0..contours {
        let last = usize::from(u16_at(data, 10 + 2 * contour)?);
        let mut pen = Pen::default();
        for &flag in flags.get(first..=last)? {
            x += step(&mut xs, flag, SHORT_X, SAME_X)?;
            y += step(&mut ys, flag, SHORT_Y, SAME_Y)?;
            pen.point(place.apply(x as f32, y as f32), flag & ON_CURVE != 0, out);
        }
        pen.close(out);
        first = last + 1;
    }
    Some(())
}

/// Draws the points of one contour. Between two points off the curve there is one on it, in the middle.
#[derive(Default)]
struct Pen {
    start: Option<PointF>,
    /// The first point, when it is off the curve and the start was not known yet.
    first: Option<PointF>,
    /// The point off the curve that the next one ends.
    by: Option<PointF>,
}

fn middle(a: PointF, b: PointF) -> PointF {
    PointF { x: (a.x + b.x) / 2., y: (a.y + b.y) / 2. }
}

impl Pen {
    fn point(&mut self, p: PointF, on: bool, out: &mut Vec<Step>) {
        if self.start.is_none() {
            let start = match (self.first, on) {
                (_, true) => p,
                (None, false) => {
                    self.first = Some(p);
                    return;
                }
                (Some(first), false) => middle(first, p),
            };
            self.start = Some(start);
            out.push(Step::Move(start));
            self.by = (!on).then_some(p);
            return;
        }
        match (self.by, on) {
            (Some(by), true) => out.push(Step::Quad(by, p)),
            (Some(by), false) => out.push(Step::Quad(by, middle(by, p))),
            (None, true) => out.push(Step::Line(p)),
            (None, false) => {}
        }
        self.by = (!on).then_some(p);
    }

    fn close(mut self, out: &mut Vec<Step>) {
        // The first point is the last one too, when it is off the curve.
        if let Some(first) = self.first {
            self.point(first, false, out);
        }
        match (self.start, self.by) {
            (Some(start), Some(by)) => out.push(Step::Quad(by, start)),
            (Some(start), None) => out.push(Step::Line(start)),
            _ => {}
        }
    }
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
    unsafe { Sink::of(this) }.borrow_mut().push(Step::Move(start));
}

unsafe extern "system" fn lines(this: *const IDWriteGeometrySink, points: *const PointF, count: u32) {
    // SAFETY: as in `begin`, and the system gives that many points.
    let (steps, points) = unsafe { (Sink::of(this), std::slice::from_raw_parts(points, count as usize)) };
    steps.borrow_mut().extend(points.iter().map(|&p| Step::Line(p)));
}

unsafe extern "system" fn curves(this: *const IDWriteGeometrySink, points: *const [PointF; 3], count: u32) {
    // SAFETY: as in `lines`.
    let (steps, points) = unsafe { (Sink::of(this), std::slice::from_raw_parts(points, count as usize)) };
    steps.borrow_mut().extend(points.iter().map(|&[a, b, p]| Step::Cubic(a, b, p)));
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
    use organza::text::FontId;

    use super::super::faces::{Faces, Features};
    use super::super::fonts::Fonts;
    use super::super::raster::{Placed, Raster};
    use super::super::tests::sfnt;
    use super::*;

    /// The tables of a font without the programs that move the points of its outlines, so that DirectWrite draws
    /// what the file has. The places of the glyphs become 32 bits.
    fn without_hints(face: &Face, tables: &Glyf, glyphs: u16) -> Option<Vec<u8>> {
        let (mut glyf, mut loca) = (Vec::new(), vec![0u32]);
        for glyph in 0..glyphs {
            let data = tables.data(glyph)?;
            let contours = i16_at(data, 0).unwrap_or(0);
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
            copied.iter().filter_map(|&&name| Some((name, Table::read(&face.face, name)?.bytes().to_vec()))).collect();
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
        let mut faces = Faces::default();
        let mut raster = Raster::default();
        let (mut compared, mut left) = (0, 0);
        for face in fonts.every_face().into_iter().skip(quarter).step_by(4) {
            let FontId(number) = faces.number(face, Features::default());
            let face = faces.get(FontId(number)).unwrap();
            let outlines = face.outlines();
            let Some(tables) = &outlines.tables else { continue };
            // SAFETY: the call takes nothing.
            let count = unsafe { face.base().GetGlyphCount() };
            let Some(file) = without_hints(face, tables, count) else { continue };
            let plain = Fonts::new(vec![file.into()], false).face(None, 400, false).expect("a font without hints");
            let plain = &Face::new(plain);
            for glyph in (0..count).step_by(usize::from(count).div_ceil(GLYPHS).max(1)) {
                let mut own = Vec::new();
                if tables.read(glyph, &mut own).is_none() {
                    left += 1;
                    continue;
                }
                let mut pictures = [own, Vec::new()];
                outlines.ask(plain, glyph, &mut pictures[1]);
                let [own, theirs] = pictures.map(|steps| {
                    raster.steps = steps;
                    let bounds = raster.measure(Placed { scale: face.scale(40.), shift: 0.25 });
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

    #[test]
    fn a_contour_with_no_point_on_the_curve_starts_between_two_of_them() {
        let mut pen = Pen::default();
        let mut out = Vec::new();
        let corners = [(0., 0.), (2., 0.), (2., 2.), (0., 2.)].map(|(x, y)| PointF { x, y });
        corners.iter().for_each(|&p| pen.point(p, false, &mut out));
        pen.close(&mut out);
        let point = |x, y| PointF { x, y };
        assert_eq!(
            out,
            [
                Step::Move(point(1., 0.)),
                Step::Quad(point(2., 0.), point(2., 1.)),
                Step::Quad(point(2., 2.), point(1., 2.)),
                Step::Quad(point(0., 2.), point(0., 1.)),
                Step::Quad(point(0., 0.), point(1., 0.)),
            ]
        );
    }
}
