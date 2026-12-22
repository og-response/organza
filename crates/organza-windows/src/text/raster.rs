//! Draws outlines into bytes: how much of each pixel the shape covers, in 256 steps, without hints.
//!
//! The curves become lines no further from them than a fraction of a pixel. Each line adds, to the pixels it passes,
//! the change of the covered area from there to the right end of the row. The sums of a row are then the areas
//! themselves, exact but for the rounding, and no pixel is looked at that no line passes near.

use super::outline::Step;
use crate::sys::dwrite::{Bounds, PointF};

/// How far a line may be from the curve it stands for, in pixels.
const FAR: f32 = 0.01;

/// The most lines that a curve becomes.
const MAX_LINES: f32 = 64.;

/// From the design units of a font, y up, to pixels, y down.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placed {
    /// How many pixels a design unit is.
    pub scale: f32,
    /// How far the origin is to the right of a whole pixel.
    pub shift: f32,
}

impl Placed {
    fn apply(self, p: PointF) -> PointF {
        PointF { x: p.x * self.scale + self.shift, y: -p.y * self.scale }
    }
}

/// The memory that a shape is drawn in.
#[derive(Default)]
pub(super) struct Raster {
    /// The outline to draw, in design units.
    pub steps: Vec<Step>,
    lines: Vec<[PointF; 2]>,
    /// The change of the covered area at each pixel, with one more at the end of each row.
    changes: Vec<f32>,
    /// The coverage of the shape drawn last, row by row.
    pub coverage: Vec<u8>,
}

impl Raster {
    /// Turns the outline into lines, and gives the pixels they are in. `None` when it has none, or a place that is no
    /// number of pixels.
    pub fn measure(&mut self, placed: Placed) -> Option<Bounds> {
        self.lines.clear();
        let mut at = PointF::default();
        for &step in &self.steps {
            let from = at;
            match step {
                Step::Move(p) => at = placed.apply(p),
                Step::Line(p) => {
                    at = placed.apply(p);
                    // Fonts keep anchors as contours of one point, which are not a part of the picture.
                    if from != at {
                        self.lines.push([from, at]);
                    }
                }
                Step::Quad(a, p) => {
                    let a = placed.apply(a);
                    at = placed.apply(p);
                    // The curve is a quarter of this from its chord, and halving a part leaves a quarter of that.
                    let bend = (from.x - 2. * a.x + at.x).hypot(from.y - 2. * a.y + at.y);
                    let end = at;
                    curve(&mut self.lines, bend / 4., from, end, |t| {
                        let u = 1. - t;
                        let mix = |p: f32, a: f32, q: f32| u * u * p + 2. * u * t * a + t * t * q;
                        PointF { x: mix(from.x, a.x, end.x), y: mix(from.y, a.y, end.y) }
                    });
                }
                Step::Cubic(a, b, p) => {
                    let (a, b) = (placed.apply(a), placed.apply(b));
                    at = placed.apply(p);
                    let end = at;
                    let bend = |p: PointF, a: PointF, b: PointF| (p.x - 2. * a.x + b.x).hypot(p.y - 2. * a.y + b.y);
                    curve(&mut self.lines, bend(from, a, b).max(bend(a, b, end)) * 0.75, from, end, |t| {
                        let u = 1. - t;
                        let mix = |p: f32, a: f32, b: f32, q: f32| {
                            u * u * u * p + 3. * u * t * (u * a + t * b) + t * t * t * q
                        };
                        PointF { x: mix(from.x, a.x, b.x, end.x), y: mix(from.y, a.y, b.y, end.y) }
                    });
                }
            }
        }
        let mut edges = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for p in self.lines.iter().flatten() {
            // A place that is no number would get lost here.
            if !(p.x.is_finite() && p.y.is_finite()) {
                return None;
            }
            edges = [edges[0].min(p.x), edges[1].min(p.y), edges[2].max(p.x), edges[3].max(p.y)];
        }
        let [left, top, right, bottom] = edges;
        // The numbers of an outline this far away would not fit the pixels.
        let fits = [left, top, -right, -bottom].iter().all(|&edge| edge > -1e6);
        (left < right && top < bottom && fits).then(|| Bounds {
            left: left.floor() as i32,
            top: top.floor() as i32,
            right: right.ceil() as i32,
            bottom: bottom.ceil() as i32,
        })
    }

    /// Draws the lines that [`Raster::measure`] made into the coverage, which holds the pixels of `bounds`.
    pub fn draw(&mut self, bounds: Bounds) {
        let (width, height) = ((bounds.right - bounds.left) as usize, (bounds.bottom - bounds.top) as usize);
        let stride = width + 1;
        self.changes.clear();
        self.changes.resize(stride * height, 0.);
        let (left, top) = (bounds.left as f32, bounds.top as f32);
        for &[a, b] in &self.lines {
            let inside = |p: PointF| PointF { x: p.x - left, y: p.y - top };
            line(&mut self.changes, (width, height), inside(a), inside(b));
        }
        self.coverage.clear();
        self.coverage.reserve(width * height);
        for row in self.changes.chunks_exact(stride) {
            let mut area = 0f32;
            self.coverage.extend(row[..width].iter().map(|change| {
                area += change;
                // Contours that go the same way and lie on each other cover a pixel once.
                (area.abs().min(1.) * 255. + 0.5) as u8
            }));
        }
    }

    /// Gives back the memory if a large shape took much.
    pub fn trim(&mut self) {
        const KEPT: usize = 1 << 16;
        if self.changes.capacity() > KEPT || self.steps.capacity() > KEPT || self.lines.capacity() > KEPT {
            *self = Raster::default();
        }
    }
}

/// Adds lines for a curve `bend` pixels from its chord, whose points `at` gives.
fn curve(lines: &mut Vec<[PointF; 2]>, bend: f32, from: PointF, end: PointF, at: impl Fn(f32) -> PointF) {
    // A curve with a place that is no number is one line, which `measure` finds.
    let count = (bend / FAR).sqrt().ceil().clamp(1., MAX_LINES) as usize;
    let mut last = from;
    for i in 1..count {
        let next = at(i as f32 / count as f32);
        lines.push([last, next]);
        last = next;
    }
    lines.push([last, end]);
}

/// Adds what the line from `a` to `b` changes, both inside the `width` by `height` pixels of `changes`, whose rows have
/// one more at the end.
fn line(changes: &mut [f32], (width, height): (usize, usize), a: PointF, b: PointF) {
    if a.y == b.y {
        return;
    }
    let (down, a, b) = if a.y < b.y { (1., a, b) } else { (-1., b, a) };
    let slope = (b.x - a.x) / (b.y - a.y);
    let edge = width as f32;
    for row in a.y.max(0.) as usize..(b.y.ceil() as usize).min(height) {
        let (from, to) = (a.y.max(row as f32), b.y.min((row + 1) as f32));
        if to <= from {
            continue;
        }
        // Rounding may put a place a little past the edges of the shape.
        let x = |y: f32| (a.x + (y - a.y) * slope).clamp(0., edge);
        let tall = (to - from) * down;
        let (p, q) = (x(from), x(to));
        let (p, q) = if p < q { (p, q) } else { (q, p) };
        let cells = &mut changes[row * (width + 1)..][..=width];
        let first = (p as usize).min(width - 1);
        let last = (q.ceil() as usize).max(first + 1);
        if last == first + 1 {
            // The line is in one pixel, which is covered to the right of the line's middle.
            let covered = tall * ((first + 1) as f32 - (p + q) / 2.);
            cells[first] += covered;
            cells[first + 1] += tall - covered;
            continue;
        }
        // The sum of what lies left of `to` over all places of the line in this row, for the pixel that ends there.
        let left_of = |to: f32| if to < q { (to - p) * (to - p) / 2. } else { (q - p) * (to - (p + q) / 2.) };
        let each = tall / (q - p);
        let (mut before, mut covered) = (0., 0.);
        for (cell, change) in (first..=last).zip(&mut cells[first..]) {
            let sum = left_of((cell + 1) as f32);
            // Past the line the whole height is covered.
            let now = if cell == last { tall } else { each * (sum - before) };
            *change += now - covered;
            (before, covered) = (sum, now);
        }
    }
}

/// Whether no side of `bounds` is longer than `most`.
pub(super) fn fits(bounds: Bounds, most: usize) -> bool {
    let most = most as i32;
    bounds.right - bounds.left <= most && bounds.bottom - bounds.top <= most
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: Placed = Placed { scale: 1., shift: 0. };

    /// The steps of polygons whose corners are `(x, y)` with y up.
    fn polygons(all: &[&[(f32, f32)]]) -> Vec<Step> {
        let point = |&(x, y): &(f32, f32)| PointF { x, y };
        let one = |corners: &&[(f32, f32)]| {
            let around = corners.iter().skip(1).chain(corners.first()).map(|c| Step::Line(point(c)));
            std::iter::once(Step::Move(point(&corners[0]))).chain(around).collect::<Vec<_>>()
        };
        all.iter().flat_map(one).collect()
    }

    fn drawn(steps: Vec<Step>, placed: Placed) -> (Bounds, Vec<u8>) {
        let mut raster = Raster { steps, ..Raster::default() };
        let bounds = raster.measure(placed).expect("a shape");
        raster.draw(bounds);
        (bounds, raster.coverage)
    }

    fn part(of: f32) -> u8 {
        (of * 255.).round() as u8
    }

    #[test]
    fn a_rectangle_covers_each_pixel_by_the_part_that_is_inside() {
        let (bounds, coverage) = drawn(polygons(&[&[(0.5, 0.25), (3., 0.25), (3., 2.), (0.5, 2.)]]), WHOLE);
        assert_eq!(bounds, Bounds { left: 0, top: -2, right: 3, bottom: 0 });
        assert_eq!(coverage, [part(0.5), 255, 255, part(0.375), part(0.75), part(0.75)]);
    }

    #[test]
    fn the_phase_moves_a_shape_to_the_right_and_the_scale_makes_it_larger() {
        let square: &[(f32, f32)] = &[(0., 0.), (1., 0.), (1., 1.), (0., 1.)];
        let (bounds, coverage) = drawn(polygons(&[square]), Placed { scale: 1., shift: 0.25 });
        assert_eq!((bounds.right, &coverage[..]), (2, &[part(0.75), part(0.25)][..]));
        let (bounds, coverage) = drawn(polygons(&[square]), Placed { scale: 2., shift: 0. });
        assert_eq!((bounds.right, bounds.top, &coverage[..]), (2, -2, &[255; 4][..]));
    }

    #[test]
    fn a_slope_covers_the_area_under_it_in_every_pixel_it_passes() {
        // The line falls from 1 to 0 over 4 pixels.
        let (_, coverage) = drawn(polygons(&[&[(0., 0.), (4., 0.), (0., 1.)]]), WHOLE);
        assert_eq!(coverage, [0.875, 0.625, 0.375, 0.125].map(part));
        // The same shape on its side.
        let (_, coverage) = drawn(polygons(&[&[(0., 0.), (1., 0.), (0., 4.)]]), WHOLE);
        assert_eq!(coverage, [0.125, 0.375, 0.625, 0.875].map(part));
    }

    #[test]
    fn a_contour_the_other_way_round_is_a_hole_and_one_the_same_way_is_covered_once() {
        let outer: &[(f32, f32)] = &[(0., 0.), (3., 0.), (3., 3.), (0., 3.)];
        let (same, other): (&[_], &[_]) =
            (&[(1., 1.), (2., 1.), (2., 2.), (1., 2.)], &[(1., 1.), (1., 2.), (2., 2.), (2., 1.)]);
        assert_eq!(drawn(polygons(&[outer, other]), WHOLE).1, [255, 255, 255, 255, 0, 255, 255, 255, 255]);
        assert_eq!(drawn(polygons(&[outer, same]), WHOLE).1, [255; 9]);
    }

    #[test]
    fn curves_have_the_area_that_geometry_gives() {
        let point = |x, y| PointF { x, y };
        let area = |steps: Vec<Step>| drawn(steps, WHOLE).1.iter().map(|&c| f64::from(c) / 255.).sum::<f64>();
        // Under a parabola from (0, 0) to (30, 0) with its control point at (15, 30): two thirds of 30 by 15.
        let parabola =
            vec![Step::Move(point(0., 0.)), Step::Quad(point(15., 30.), point(30., 0.)), Step::Line(point(0., 0.))];
        assert!((area(parabola) - 300.).abs() < 0.5);
        // A quarter of a circle of radius 40, as cubic curves have it: its area is off by less than one in a thousand.
        let near = 40. * 0.552_284_8;
        let quarter = vec![
            Step::Move(point(0., 0.)),
            Step::Line(point(40., 0.)),
            Step::Cubic(point(40., near), point(near, 40.), point(0., 40.)),
            Step::Line(point(0., 0.)),
        ];
        assert!((area(quarter) - 400. * std::f64::consts::PI).abs() < 1.5);
    }

    #[test]
    fn a_shape_with_no_area_or_no_place_draws_nothing() {
        let mut raster = Raster::default();
        for steps in [
            Vec::new(),
            polygons(&[&[(1., 1.)], &[(5., 8.)]]),
            polygons(&[&[(0., 0.), (5., 0.)]]),
            polygons(&[&[(0., 0.), (f32::NAN, 1.), (1., 0.)]]),
            polygons(&[&[(0., 0.), (f32::INFINITY, 1.), (1., 0.)]]),
            polygons(&[&[(0., 0.), (1e9, 1.), (1., 0.)]]),
        ] {
            raster.steps = steps;
            assert_eq!(raster.measure(WHOLE), None, "{:?}", raster.steps);
        }
    }

    #[test]
    fn a_large_shape_gives_its_memory_back() {
        let mut raster = Raster { steps: polygons(&[&[(0., 0.), (900., 0.), (0., 900.)]]), ..Raster::default() };
        let bounds = raster.measure(WHOLE).unwrap();
        raster.draw(bounds);
        raster.trim();
        assert_eq!((raster.changes.capacity(), raster.coverage.capacity()), (0, 0));
    }
}
