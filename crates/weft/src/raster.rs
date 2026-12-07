//! Anti-aliased coverage by signed area. Each edge adds its area to the
//! cells of the rows it crosses, and the running sum along a row is the
//! winding at each pixel. One pass per edge, with no sorting and no
//! allocation per edge.

use crate::geom::Point;
use std::f32::consts::PI;

use crate::path::{Edge, Map, Path};

/// How a fill decides which parts of a path are inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    #[default]
    /// Filled where the winding number is not zero.
    NonZero,
    /// Filled where the winding number is odd.
    EvenOdd,
}

impl FillRule {
    /// The coverage of a winding sum. Nonzero clamps it to 1. Even-odd folds
    /// it, so that every whole winding is outside.
    fn coverage(self, winding: f32) -> f32 {
        match self {
            FillRule::NonZero => winding.abs().min(1.),
            FillRule::EvenOdd => {
                let folded = winding.abs() % 2.;
                if folded > 1. { 2. - folded } else { folded }
            }
        }
    }
}

/// The coverage of a bitmap, 0 to 1 per pixel, row by row from the top.
/// Shapes drawn into it combine as if one were painted over the other.
pub(crate) struct Raster {
    pub width: usize,
    pub height: usize,
    /// Cells per row: one per pixel, then two spare ones that take the
    /// area of edges on the right border. Zero between shapes.
    stride: usize,
    cells: Vec<f32>,
    pub values: Vec<f32>,
    /// The rows the edges of the shape being added cross: `top..bottom`.
    top: usize,
    bottom: usize,
    /// The cells the edges of that shape write, as columns `left..right`.
    left: usize,
    right: usize,
    /// Scratch for a stroke: the points of the subpath, and the same reversed.
    points: Vec<Point>,
    back: Vec<Point>,
}

/// How far a round join or cap may stray from its arc, in device pixels.
const ARC_TOLERANCE: f32 = 0.02;

impl Raster {
    pub fn new(width: usize, height: usize) -> Raster {
        let mut raster = Raster {
            width: 0,
            height: 0,
            stride: 2,
            cells: Vec::new(),
            values: Vec::new(),
            top: 0,
            bottom: 0,
            left: 0,
            right: 0,
            points: Vec::new(),
            back: Vec::new(),
        };
        raster.reset(width, height);
        raster
    }

    /// Makes the raster `width` by `height` with no coverage, reusing its
    /// buffers. The cells are zero between shapes, so only the values need it.
    pub fn reset(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        self.stride = width + 2;
        self.cells.clear();
        self.cells.resize(self.stride * height, 0.);
        self.values.clear();
        self.values.resize(width * height, 0.);
        (self.top, self.bottom) = (height, 0);
        (self.left, self.right) = (width, 0);
    }

    /// Adds the fill of `path` to the coverage.
    pub fn fill(&mut self, path: &Path, map: Map, rule: FillRule) {
        path.flatten(map, true, |e| {
            if let Edge::Line(a, b) = e {
                self.edge(a, b);
            }
        });
        self.combine(rule);
    }

    /// Adds the stroke of `path` to the coverage: `width` path units wide,
    /// with round caps and joins. Each subpath is one outline, filled with the
    /// nonzero rule, so the boundary pixels come from the true outline and
    /// the overlaps inside the body count once. Subpaths are drawn one over
    /// another.
    pub fn stroke(&mut self, path: &Path, map: Map, width: f32) {
        let radius = width * map.scale / 2.;
        if radius <= 0. {
            return;
        }
        let mut points = std::mem::take(&mut self.points);
        path.flatten(map, false, |e| match e {
            Edge::Start => points.clear(),
            Edge::Line(a, b) => {
                push_distinct(&mut points, a);
                push_distinct(&mut points, b);
            }
            Edge::End { closed } => {
                if closed && points.len() > 1 && points.first() == points.last() {
                    points.pop();
                }
                self.outline(&points, closed, radius);
                // Each subpath is drawn over what is there, so where two of them
                // meet inside a pixel their coverages combine as a + b - a * b.
                self.combine(FillRule::NonZero);
            }
        });
        self.points = points;
    }

    /// The coverage as bytes, row by row from the top.
    pub fn mask(&self) -> Vec<u8> {
        self.values.iter().map(|v| (v * 255.).round() as u8).collect()
    }

    /// One edge in device pixels, cut to the bitmap's columns. The part left
    /// of the bitmap counts as a vertical edge on its left border. The part
    /// right of it is dropped, as it covers no pixel.
    fn edge(&mut self, a: Point, b: Point) {
        let w = self.width as f32;
        let mut cuts = [0., 1., 0., 0.];
        let mut n = 2;
        if a.x != b.x {
            for border in [0., w] {
                let t = (border - a.x) / (b.x - a.x);
                if t > 0. && t < 1. {
                    cuts[n] = t;
                    n += 1;
                }
            }
        }
        let cuts = &mut cuts[..n];
        cuts.sort_by(|s, t| s.total_cmp(t));
        for pair in cuts.windows(2) {
            let p = a + (b - a) * pair[0];
            let q = a + (b - a) * pair[1];
            let mid = (p.x + q.x) * 0.5;
            if mid < 0. {
                self.line(Point { x: 0., y: p.y }, Point { x: 0., y: q.y });
            } else if mid < w {
                self.line(p, q);
            } else {
                // The dropped part still winds the rest of its rows.
                self.right = self.width;
            }
        }
    }

    /// An edge inside the columns, cut to the rows.
    fn line(&mut self, a: Point, b: Point) {
        if a.y == b.y {
            return;
        }
        let (dir, top, bottom) = if a.y < b.y { (1., a, b) } else { (-1., b, a) };
        let h = self.height as f32;
        let (y0, y1) = (top.y.max(0.), bottom.y.min(h));
        if y0 >= y1 {
            return;
        }
        let dxdy = (bottom.x - top.x) / (bottom.y - top.y);
        let mut x = top.x + (y0 - top.y) * dxdy;
        let (first, last) = (y0.floor() as usize, y1.ceil() as usize);
        self.top = self.top.min(first);
        self.bottom = self.bottom.max(last);
        self.left = self.left.min(a.x.min(b.x).max(0.) as usize);
        self.right = self.right.max((a.x.max(b.x).min(self.width as f32) as usize + 2).min(self.width));
        for row in first..last {
            let dy = ((row + 1) as f32).min(y1) - (row as f32).max(y0);
            let x_next = x + dxdy * dy;
            self.span(row, x, x_next, dir * dy);
            x = x_next;
        }
    }

    /// The area one edge adds to one row, as it moves from `xa` to `xb`
    /// while crossing `d` rows.
    fn span(&mut self, row: usize, xa: f32, xb: f32, d: f32) {
        let w = self.width as f32;
        let base = row * self.stride;
        let (xa, xb) = (xa.clamp(0., w), xb.clamp(0., w));
        let (x0, x1) = if xa < xb { (xa, xb) } else { (xb, xa) };
        let x0_floor = x0.floor();
        let x0i = x0_floor as usize;
        let x1_ceil = x1.ceil();
        let x1i = x1_ceil as usize;
        if x1i <= x0i + 1 {
            let xmf = 0.5 * (xa + xb) - x0_floor;
            self.cells[base + x0i] += d - d * xmf;
            self.cells[base + x0i + 1] += d * xmf;
            return;
        }
        let s = (x1 - x0).recip();
        let x0f = x0 - x0_floor;
        let a0 = 0.5 * s * (1. - x0f) * (1. - x0f);
        let x1f = x1 - x1_ceil + 1.;
        let am = 0.5 * s * x1f * x1f;
        self.cells[base + x0i] += d * a0;
        if x1i == x0i + 2 {
            self.cells[base + x0i + 1] += d * (1. - a0 - am);
        } else {
            let a1 = s * (1.5 - x0f);
            self.cells[base + x0i + 1] += d * (a1 - a0);
            for xi in x0i + 2..x1i - 1 {
                self.cells[base + xi] += d * s;
            }
            let a2 = a1 + (x1i - x0i - 3) as f32 * s;
            self.cells[base + x1i - 1] += d * (1. - a2 - am);
        }
        self.cells[base + x1i] += d * am;
    }

    /// Folds the winding of the edges added since the last fill into the
    /// values, drawing this shape over what is there. Between two edges the
    /// winding is constant, so each run gets one coverage and one blend loop.
    /// A run with no winding adds nothing and is skipped. The cells are
    /// zeroed as they are read.
    fn combine(&mut self, rule: FillRule) {
        let (left, right) = (self.left, self.right.max(self.left));
        for row in self.top..self.bottom {
            let cells = &mut self.cells[row * self.stride..(row + 1) * self.stride];
            let values = &mut self.values[row * self.width..(row + 1) * self.width];
            let (mut start, mut winding) = (left, 0.);
            while start < right {
                let edge = cells[start..right].iter().position(|&c| c != 0.).map_or(right, |p| start + p);
                let cov = rule.coverage(winding);
                if cov > 0. {
                    for v in &mut values[start..edge] {
                        *v += cov - *v * cov;
                    }
                }
                if edge == right {
                    break;
                }
                winding += cells[edge];
                cells[edge] = 0.;
                start = edge;
            }
            cells[left..].fill(0.);
        }
        (self.top, self.bottom) = (self.height, 0);
        (self.left, self.right) = (self.width, 0);
    }

    /// The outline of one subpath. An open subpath is its left side, an end
    /// cap, its right side walked back, and a start cap. A closed subpath is
    /// two closed contours, one per side, which wind opposite ways.
    fn outline(&mut self, points: &[Point], closed: bool, radius: f32) {
        if points.len() < 2 {
            return;
        }
        let mut back = std::mem::take(&mut self.back);
        back.clear();
        back.extend(points.iter().rev());
        if closed {
            self.side(points, true, radius);
            self.side(&back, true, radius);
        } else {
            let n = points.len();
            self.side(points, false, radius);
            self.arc(points[n - 1], normal(dir(points[n - 2], points[n - 1])), -PI, radius);
            self.side(&back, false, radius);
            self.arc(points[0], normal(dir(points[0], points[1])) * -1., -PI, radius);
        }
        self.back = back;
    }

    /// One side of a polyline: each segment's offset line, joined at every
    /// vertex. The outer side of a turn gets the round arc, the inner side a
    /// straight line between the two offset points.
    fn side(&mut self, points: &[Point], closed: bool, radius: f32) {
        let m = points.len();
        let at = |i: usize| points[i % m];
        let segments = if closed { m } else { m - 1 };
        for j in 0..segments {
            let d = dir(at(j), at(j + 1));
            let offset = normal(d) * radius;
            self.edge(at(j) + offset, at(j + 1) + offset);
            if closed || j + 1 < segments {
                self.join(at(j + 1), d, dir(at(j + 1), at(j + 2)), radius);
            }
        }
    }

    /// The join at `v` between a segment in direction `d` and one in `next`.
    fn join(&mut self, v: Point, d: Point, next: Point, radius: f32) {
        let (n1, n2) = (normal(d), normal(next));
        if cross(d, next) < 0. {
            self.arc(v, n1, cross(n1, n2).atan2(dot(n1, n2)), radius);
        } else {
            self.edge(v + n1 * radius, v + n2 * radius);
        }
    }

    /// The arc of `radius` about `centre`, from direction `start` (a unit
    /// vector) turning by `sweep` radians.
    fn arc(&mut self, centre: Point, start: Point, sweep: f32, radius: f32) {
        let steps = ((sweep.abs() / arc_step(radius)).ceil() as usize).clamp(1, 256);
        let mut prev = centre + start * radius;
        for k in 1..=steps {
            let next = centre + rotate(start, sweep * k as f32 / steps as f32) * radius;
            self.edge(prev, next);
            prev = next;
        }
    }
}

/// The angle between the polygon sides of an arc of `radius` that stay
/// within the tolerance.
fn arc_step(radius: f32) -> f32 {
    if radius <= ARC_TOLERANCE {
        return std::f32::consts::FRAC_PI_4;
    }
    2. * (1. - ARC_TOLERANCE / radius).acos()
}

fn push_distinct(points: &mut Vec<Point>, p: Point) {
    if points.last() != Some(&p) {
        points.push(p);
    }
}

/// The unit vector of `d`, `None` for a zero vector.
fn unit(d: Point) -> Option<Point> {
    let len = d.len();
    (len > 0.).then(|| d * (1. / len))
}

/// The direction from `a` to `b`. Stroke points are distinct, so it is set.
fn dir(a: Point, b: Point) -> Point {
    unit(b - a).unwrap_or(Point { x: 1., y: 0. })
}

/// `d` turned a quarter turn: the side of a segment going in `d`.
fn normal(d: Point) -> Point {
    Point { x: -d.y, y: d.x }
}

fn rotate(v: Point, angle: f32) -> Point {
    let (sin, cos) = angle.sin_cos();
    Point { x: v.x * cos - v.y * sin, y: v.x * sin + v.y * cos }
}

fn cross(a: Point, b: Point) -> f32 {
    a.x * b.y - a.y * b.x
}

fn dot(a: Point, b: Point) -> f32 {
    a.x * b.x + a.y * b.y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::point;

    fn raster(w: usize, h: usize) -> Raster {
        Raster::new(w, h)
    }

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Path {
        Path::rect(x0, y0, x1 - x0, y1 - y0, 0., 0.)
    }

    fn at(r: &Raster, x: usize, y: usize) -> f32 {
        r.values[y * r.width + x]
    }

    fn total(r: &Raster) -> f32 {
        r.values.iter().sum()
    }

    fn filled(path: &Path, w: usize, h: usize, rule: FillRule) -> Raster {
        let mut r = raster(w, h);
        r.fill(path, Map::identity(), rule);
        r
    }

    #[test]
    fn a_pixel_cut_in_half_by_an_edge_gets_half_coverage() {
        let r = filled(&rect(0.5, 0., 2., 1.), 4, 4, FillRule::NonZero);
        assert!((at(&r, 0, 0) - 0.5).abs() < 0.01, "{}", at(&r, 0, 0));
        assert!((at(&r, 1, 0) - 1.).abs() < 0.01);
        assert!(at(&r, 2, 0).abs() < 0.01);
        assert!(at(&r, 0, 1).abs() < 0.01);
    }

    #[test]
    fn a_square_on_the_pixel_grid_covers_whole_pixels() {
        let r = filled(&rect(1., 1., 3., 3.), 4, 4, FillRule::NonZero);
        assert!((total(&r) - 4.).abs() < 1e-3);
        assert_eq!(at(&r, 1, 1), 1.);
        assert_eq!(at(&r, 0, 0), 0.);
    }

    #[test]
    fn a_triangle_covers_its_area() {
        let tri = Path::parse("M0 0 L4 0 L0 4 Z").unwrap();
        let r = filled(&tri, 4, 4, FillRule::NonZero);
        assert!((total(&r) - 8.).abs() < 0.01, "{}", total(&r));
        assert!((at(&r, 3, 0) - 0.5).abs() < 0.01, "diagonal pixel {}", at(&r, 3, 0));
        assert_eq!(at(&r, 3, 3), 0.);
    }

    #[test]
    fn evenodd_makes_a_hole_and_nonzero_does_not_when_both_rings_wind_one_way() {
        let ring = Path::parse("M0 0 L4 0 L4 4 L0 4 Z M1 1 L3 1 L3 3 L1 3 Z").unwrap();
        assert_eq!(at(&filled(&ring, 4, 4, FillRule::NonZero), 1, 1), 1.);
        assert_eq!(at(&filled(&ring, 4, 4, FillRule::EvenOdd), 1, 1), 0.);
        assert_eq!(at(&filled(&ring, 4, 4, FillRule::EvenOdd), 0, 0), 1.);
    }

    #[test]
    fn an_opposite_wound_hole_is_a_hole_under_nonzero() {
        let ring = Path::parse("M0 0 L4 0 L4 4 L0 4 Z M1 1 L1 3 L3 3 L3 1 Z").unwrap();
        assert_eq!(at(&filled(&ring, 4, 4, FillRule::NonZero), 1, 1), 0.);
        assert_eq!(at(&filled(&ring, 4, 4, FillRule::NonZero), 0, 0), 1.);
    }

    #[test]
    fn shapes_are_clipped_on_every_side_of_the_bitmap() {
        assert!((total(&filled(&rect(-2., -2., 6., 6.), 4, 4, FillRule::NonZero)) - 16.).abs() < 1e-3);
        assert!((total(&filled(&rect(-2., 0., 2., 4.), 4, 4, FillRule::NonZero)) - 8.).abs() < 1e-3);
        assert!((total(&filled(&rect(2., -1., 8., 2.), 4, 4, FillRule::NonZero)) - 4.).abs() < 1e-3);
        assert!((total(&filled(&rect(0., 3., 4., 9.), 4, 4, FillRule::NonZero)) - 4.).abs() < 1e-3);
    }

    #[test]
    fn a_diagonal_cut_by_the_left_border_keeps_the_area_inside() {
        let tri = Path::parse("M-2 0 L2 0 L-2 4 Z").unwrap();
        let r = filled(&tri, 4, 4, FillRule::NonZero);
        assert!((total(&r) - 2.).abs() < 0.02, "{}", total(&r));
    }

    #[test]
    fn an_open_stroke_has_round_caps() {
        let line = Path::parse("M1 2 L3 2").unwrap();
        let mut r = raster(8, 4);
        r.stroke(&line, Map::identity(), 2.);
        let expected = 4. + std::f32::consts::PI;
        assert!((total(&r) - expected).abs() < 0.15, "{} vs {expected}", total(&r));
        assert!(at(&r, 1, 1) > 0.99, "the body is solid");
        assert!((0.6..0.9).contains(&at(&r, 0, 1)), "a quarter disc at the cap: {}", at(&r, 0, 1));
        assert!(at(&r, 0, 0) < 0.01, "the cap stays inside its circle");
    }

    #[test]
    fn overlapping_shapes_combine_as_one_drawn_over_the_other() {
        let mut r = raster(2, 2);
        r.fill(&rect(0.5, 0., 1., 1.), Map::identity(), FillRule::NonZero);
        r.fill(&rect(0.5, 0., 1., 1.), Map::identity(), FillRule::NonZero);
        assert!((at(&r, 0, 0) - 0.75).abs() < 0.01, "{}", at(&r, 0, 0));
    }

    #[test]
    fn the_mask_rounds_coverage_to_bytes_row_by_row_from_the_top() {
        let r = filled(&rect(0.5, 0., 2., 1.), 4, 2, FillRule::NonZero);
        let mask = r.mask();
        assert_eq!(mask.len(), 8);
        assert_eq!(mask[0], 128);
        assert_eq!(mask[1], 255);
        assert_eq!(mask[4], 0);
    }

    #[test]
    fn the_map_scales_and_moves_the_shape() {
        let mut r = raster(4, 4);
        r.fill(&rect(0., 0., 1., 1.), Map { scale: 2., offset: point(2., 0.) }, FillRule::NonZero);
        assert_eq!(at(&r, 2, 0), 1.);
        assert_eq!(at(&r, 3, 1), 1.);
        assert_eq!(total(&r), 4.);
    }

    #[test]
    fn a_straight_stroke_is_half_covered_in_the_two_rows_it_straddles() {
        let line = Path::parse("M1 1.5 L7 1.5").unwrap();
        let mut r = raster(8, 4);
        r.stroke(&line, Map::identity(), 2.);
        for x in 2..6 {
            assert!((at(&r, x, 0) - 0.5).abs() < 0.01, "top row {}", at(&r, x, 0));
            assert!((at(&r, x, 1) - 1.).abs() < 0.01, "body {}", at(&r, x, 1));
            assert!((at(&r, x, 2) - 0.5).abs() < 0.01, "bottom row {}", at(&r, x, 2));
            assert!(at(&r, x, 3) < 0.01);
        }
    }

    #[test]
    fn a_closed_square_stroke_has_rounded_outer_corners_and_a_solid_body() {
        let square = Path::parse("M2 2 L6 2 L6 6 L2 6 Z").unwrap();
        let mut r = raster(8, 8);
        r.stroke(&square, Map::identity(), 2.);
        let quarter_disc = std::f32::consts::FRAC_PI_4;
        assert!((at(&r, 1, 1) - quarter_disc).abs() < 0.03, "outer corner {}", at(&r, 1, 1));
        assert!((at(&r, 2, 2) - 1.).abs() < 0.01, "inner corner {}", at(&r, 2, 2));
        assert!(at(&r, 4, 4) < 0.01, "the hole stays empty");
    }

    /// The coverage of a ring of radii 28 and 36 device pixels about (40, 40),
    /// found by sampling each pixel on an 8 by 8 grid. Its error is well
    /// under 0.1 per pixel.
    fn ring_oracle(x: usize, y: usize) -> f32 {
        let mut inside = 0;
        for j in 0..8 {
            for i in 0..8 {
                let px = x as f32 + (i as f32 + 0.5) / 8.;
                let py = y as f32 + (j as f32 + 0.5) / 8.;
                let d = (px - 40.).hypot(py - 40.);
                inside += usize::from((28. ..=36.).contains(&d));
            }
        }
        inside as f32 / 64.
    }

    /// A ring of radius 8 and width 2 units, drawn at 4 device pixels per
    /// unit, the scale of a 96 px icon. At 1 pixel per unit the old outline
    /// was within 0.1 of the oracle, so the test would not show the error.
    #[test]
    fn a_ring_covers_its_analytic_area_and_matches_sampling_per_pixel() {
        let ring = Path::parse("M2 10A8 8 0 1 0 18 10A8 8 0 1 0 2 10Z").unwrap();
        let mut r = raster(80, 80);
        r.stroke(&ring, Map { scale: 4., offset: Point { x: 0., y: 0. } }, 2.);
        let area = (36f32 * 36. - 28. * 28.) * std::f32::consts::PI;
        assert!((total(&r) - area).abs() < area * 0.01, "{} vs {area}", total(&r));
        for y in 0..80 {
            for x in 0..80 {
                let mine = at(&r, x, y);
                assert!(mine <= 1. + 1e-6, "pixel {x},{y} is {mine}");
                assert!((mine - ring_oracle(x, y)).abs() < 0.1, "pixel {x},{y}: {mine} vs {}", ring_oracle(x, y));
            }
        }
    }
}
