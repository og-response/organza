//! The outlines of glyphs, in the design units of the font with y up, and the reading of those in the tables of a
//! TrueType font that does not vary. A system takes many times longer for a glyph than its tables do.

/// A point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// To the right.
    pub x: f32,
    /// Up in a font, down in a picture.
    pub y: f32,
}

/// The pixels from `left` and `top` up to `right` and `bottom`, y down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    /// The first column.
    pub left: i32,
    /// The first row.
    pub top: i32,
    /// The column after the last.
    pub right: i32,
    /// The row after the last.
    pub bottom: i32,
}

impl Bounds {
    /// How many columns there are.
    pub fn width(self) -> usize {
        (self.right - self.left) as usize
    }

    /// How many rows there are.
    pub fn height(self) -> usize {
        (self.bottom - self.top) as usize
    }
}

/// A step of an outline. Every contour starts with a `Move` and ends where it started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// To a point, without a line.
    Move(Point),
    /// A line to a point.
    Line(Point),
    /// A curve by one point to another.
    Quad(Point, Point),
    /// A curve by two points to a third.
    Cubic(Point, Point, Point),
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

/// The tables of a TrueType font with the outlines of its glyphs.
pub struct Glyf<T> {
    glyf: T,
    loca: T,
    hmtx: T,
    /// Whether the places of the glyphs are written in 32 bits.
    long: bool,
    /// How many glyphs have an advance of their own.
    advances: usize,
}

/// Numbers in the order of the font, the high byte first. `None` past the end.
pub(super) fn u16_at(data: &[u8], at: usize) -> Option<u16> {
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
    fn apply(&self, x: f32, y: f32) -> Point {
        let [a, b, c, d, e, f] = self.0;
        Point { x: a * x + c * y + e, y: b * x + d * y + f }
    }

    /// This after `inner`.
    fn of(&self, inner: Affine) -> Affine {
        let [a, b, c, d, ..] = self.0;
        let [p, q, r, s, t, u] = inner.0;
        let moved = self.apply(t, u);
        Affine([a * p + c * q, b * p + d * q, a * r + c * s, b * r + d * s, moved.x, moved.y])
    }
}

impl<T: AsRef<[u8]>> Glyf<T> {
    /// The outlines in the tables that `table` reads. `None` when they are of another kind. Those of a font that
    /// varies are its own only at the places on its axes that it starts from.
    pub fn read(table: impl Fn([u8; 4]) -> Option<T>) -> Option<Glyf<T>> {
        let long = u16_at(table(*b"head")?.as_ref(), 50)? != 0;
        let advances = usize::from(u16_at(table(*b"hhea")?.as_ref(), 34)?);
        Some(Glyf { glyf: table(*b"glyf")?, loca: table(*b"loca")?, hmtx: table(*b"hmtx")?, long, advances })
    }

    /// The bytes of the outline of `glyph`, none when it is empty.
    pub fn data(&self, glyph: u16) -> Option<&[u8]> {
        let (loca, glyph) = (self.loca.as_ref(), usize::from(glyph));
        let place = |at: usize| {
            if self.long {
                Some(u32::from_be_bytes(*loca.get(4 * at..)?.first_chunk()?) as usize)
            } else {
                Some(2 * usize::from(u16_at(loca, 2 * at)?))
            }
        };
        self.glyf.as_ref().get(place(glyph)?..place(glyph + 1)?)
    }

    /// The space from the origin of `glyph` to its left edge.
    fn bearing(&self, glyph: u16) -> Option<i16> {
        let (hmtx, glyph) = (self.hmtx.as_ref(), usize::from(glyph));
        // The glyphs after the last advance have only this space.
        let at = if glyph < self.advances { 4 * glyph + 2 } else { 4 * self.advances + 2 * (glyph - self.advances) };
        i16_at(hmtx, at)
    }

    /// Adds the outline of `glyph` to `out`, whose left edge is where the metrics of the font say, wherever its points
    /// are. `None` when it cannot be read from the tables, and then it adds nothing.
    pub fn outline(&self, glyph: u16, out: &mut Vec<Step>) -> Option<()> {
        let before = out.len();
        let read = self.whole(glyph, out);
        if read.is_none() {
            out.truncate(before);
        }
        read
    }

    fn whole(&self, glyph: u16, out: &mut Vec<Step>) -> Option<()> {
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
            // A part placed by the numbers of two points is left to the system.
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

/// The flags of the points of a glyph. The font writes one that comes many times in a row only once.
#[derive(Clone)]
struct Flags<'a> {
    rest: &'a [u8],
    flag: u8,
    /// How many times it comes again.
    again: u8,
}

impl Iterator for Flags<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        const REPEAT: u8 = 0x8;
        if self.again > 0 {
            self.again -= 1;
            return Some(self.flag);
        }
        self.flag = *self.rest.split_off_first()?;
        if self.flag & REPEAT != 0 {
            self.again = *self.rest.split_off_first()?;
        }
        Some(self.flag)
    }
}

/// Adds the outline of a glyph of its own `contours`.
fn simple(data: &[u8], contours: usize, place: Affine, out: &mut Vec<Step>) -> Option<()> {
    const ON_CURVE: u8 = 0x1;
    const SHORT_X: u8 = 0x2;
    const SHORT_Y: u8 = 0x4;
    const SAME_X: u8 = 0x10;
    const SAME_Y: u8 = 0x20;
    if contours == 0 {
        return Some(());
    }
    let points = usize::from(u16_at(data, 10 + 2 * (contours - 1))?) + 1;
    let at = 10 + 2 * contours;
    let rest = data.get(at + 2 + usize::from(u16_at(data, at)?)..)?;
    let mut flags = Flags { rest, flag: 0, again: 0 };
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
    let (mut all, mut width) = (flags.clone(), 0);
    for _ in 0..points {
        width += size(all.next()?, SHORT_X, SAME_X);
    }
    let (mut xs, mut ys) = all.rest.split_at_checked(width)?;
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
        if last >= points {
            return None;
        }
        for _ in 0..(last + 1).checked_sub(first)? {
            let flag = flags.next()?;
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
    start: Option<Point>,
    /// The first point, when it is off the curve and the start was not known yet.
    first: Option<Point>,
    /// The point off the curve that the next one ends.
    by: Option<Point>,
}

fn middle(a: Point, b: Point) -> Point {
    Point { x: (a.x + b.x) / 2., y: (a.y + b.y) / 2. }
}

impl Pen {
    fn point(&mut self, p: Point, on: bool, out: &mut Vec<Step>) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contour_with_no_point_on_the_curve_starts_between_two_of_them() {
        let mut pen = Pen::default();
        let mut out = Vec::new();
        let corners = [(0., 0.), (2., 0.), (2., 2.), (0., 2.)].map(|(x, y)| Point { x, y });
        corners.iter().for_each(|&p| pen.point(p, false, &mut out));
        pen.close(&mut out);
        let point = |x, y| Point { x, y };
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
