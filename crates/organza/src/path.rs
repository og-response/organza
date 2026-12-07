//! Path data: SVG path commands and shape outlines, as absolute segments.
//! Curves are flattened into straight edges in device pixels.

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::geom::Point;

/// How far a flattened curve may stray from the true curve, in device pixels.
pub(crate) const TOLERANCE: f32 = 0.05;

/// Control-point distance for a quarter circle drawn with one cubic.
const KAPPA: f32 = 0.552_284_8;

/// One step of a path, in absolute coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    /// Starts a subpath at the point.
    Move(Point),
    /// A straight edge to the point.
    Line(Point),
    /// A cubic curve to the last point, with the first two as its control points.
    Cubic(Point, Point, Point),
    /// Closes the subpath with a straight edge back to its start.
    Close,
}

/// A path: subpaths made of segments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    /// The segments, in order, in path units.
    pub segments: Vec<Segment>,
}

/// Maps path units to device pixels: `p * scale + offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Map {
    pub scale: f32,
    pub offset: Point,
}

impl Map {
    #[cfg(test)]
    pub(crate) fn identity() -> Map {
        Map { scale: 1., offset: Point::default() }
    }

    fn apply(self, p: Point) -> Point {
        p * self.scale + self.offset
    }
}

/// What a flattened path hands the rasterizer, in device pixels: a straight
/// edge, the start of a subpath, and its end, closed or not.
pub(crate) enum Edge {
    Start,
    Line(Point, Point),
    End { closed: bool },
}

impl Path {
    /// Reads SVG path data. `None` when it does not parse.
    pub fn parse(d: &str) -> Option<Path> {
        let mut sc = Scanner::new(d);
        let mut builder = Builder::default();
        let mut cmd: Option<u8> = None;
        loop {
            sc.skip_separators();
            let Some(c) = sc.peek() else { break };
            if c.is_ascii_alphabetic() {
                sc.bump();
                cmd = Some(c);
            } else if c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+') {
                cmd = Some(repeated(cmd?)?);
            } else {
                return None;
            }
            builder.command(cmd?, &mut sc)?;
        }
        Some(builder.path)
    }

    /// An ellipse centred on (`cx`, `cy`).
    pub(crate) fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        let p = |x: f32, y: f32| Point { x, y };
        Path {
            segments: vec![
                Segment::Move(p(cx + rx, cy)),
                Segment::Cubic(p(cx + rx, cy + ky), p(cx + kx, cy + ry), p(cx, cy + ry)),
                Segment::Cubic(p(cx - kx, cy + ry), p(cx - rx, cy + ky), p(cx - rx, cy)),
                Segment::Cubic(p(cx - rx, cy - ky), p(cx - kx, cy - ry), p(cx, cy - ry)),
                Segment::Cubic(p(cx + kx, cy - ry), p(cx + rx, cy - ky), p(cx + rx, cy)),
                Segment::Close,
            ],
        }
    }

    /// A rectangle whose corners are rounded by `rx` and `ry`, each at most
    /// half the side.
    pub(crate) fn rect(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Path {
        let (rx, ry) = (rx.clamp(0., (w / 2.).max(0.)), ry.clamp(0., (h / 2.).max(0.)));
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        let (r, b) = (x + w, y + h);
        let p = |x: f32, y: f32| Point { x, y };
        Path {
            segments: vec![
                Segment::Move(p(x + rx, y)),
                Segment::Line(p(r - rx, y)),
                Segment::Cubic(p(r - rx + kx, y), p(r, y + ry - ky), p(r, y + ry)),
                Segment::Line(p(r, b - ry)),
                Segment::Cubic(p(r, b - ry + ky), p(r - rx + kx, b), p(r - rx, b)),
                Segment::Line(p(x + rx, b)),
                Segment::Cubic(p(x + rx - kx, b), p(x, b - ry + ky), p(x, b - ry)),
                Segment::Line(p(x, y + ry)),
                Segment::Cubic(p(x, y + ry - ky), p(x + rx - kx, y), p(x + rx, y)),
                Segment::Close,
            ],
        }
    }

    pub(crate) fn line(a: Point, b: Point) -> Path {
        Path { segments: vec![Segment::Move(a), Segment::Line(b)] }
    }

    /// A polyline through `points`, closed back to the first when `close`.
    pub(crate) fn polyline(points: &[Point], close: bool) -> Path {
        let mut segments: Vec<Segment> =
            points.iter().enumerate().map(|(i, &p)| if i == 0 { Segment::Move(p) } else { Segment::Line(p) }).collect();
        if close && !points.is_empty() {
            segments.push(Segment::Close);
        }
        Path { segments }
    }

    /// Walks the outline as edges in device pixels, curves flattened. A
    /// subpath is closed back to its start when `close_all` is set, as a fill
    /// closes it. A `Z` closes it either way. Each subpath ends with an `End`.
    pub(crate) fn flatten(&self, map: Map, close_all: bool, mut sink: impl FnMut(Edge)) {
        let mut cur = Point::default();
        let mut start = Point::default();
        let (mut open, mut closed) = (false, false);
        for seg in &self.segments {
            match *seg {
                Segment::Move(p) => {
                    if open {
                        end_subpath(map, cur, start, closed, close_all, &mut sink);
                    }
                    cur = p;
                    start = p;
                    (open, closed) = (true, false);
                    sink(Edge::Start);
                }
                Segment::Line(p) => {
                    sink(Edge::Line(map.apply(cur), map.apply(p)));
                    cur = p;
                }
                Segment::Cubic(c1, c2, p) => {
                    flatten_cubic([cur, c1, c2, p], map, &mut sink);
                    cur = p;
                }
                Segment::Close => {
                    if cur != start {
                        sink(Edge::Line(map.apply(cur), map.apply(start)));
                    }
                    cur = start;
                    closed = true;
                }
            }
        }
        if open {
            end_subpath(map, cur, start, closed, close_all, &mut sink);
        }
    }
}

/// Ends a subpath. A fill that is not closed gets its closing edge here.
fn end_subpath(map: Map, cur: Point, start: Point, closed: bool, close_all: bool, sink: &mut impl FnMut(Edge)) {
    if close_all && !closed && cur != start {
        sink(Edge::Line(map.apply(cur), map.apply(start)));
    }
    sink(Edge::End { closed });
}

/// Straight edges along a cubic, as many as its curvature needs for the
/// tolerance. Points are in path units; `map` takes them to device pixels.
fn flatten_cubic([p0, p1, p2, p3]: [Point; 4], map: Map, sink: &mut impl FnMut(Edge)) {
    let (a, b, c, d) = (map.apply(p0), map.apply(p1), map.apply(p2), map.apply(p3));
    let curvature = (a - b * 2. + c).len().max((b - c * 2. + d).len());
    let n = ((3. * curvature / (4. * TOLERANCE)).sqrt().ceil() as usize).clamp(1, 1024);
    let mut prev = a;
    for i in 1..n {
        let q = bezier(a, b, c, d, i as f32 / n as f32);
        sink(Edge::Line(prev, q));
        prev = q;
    }
    sink(Edge::Line(prev, d));
}

fn bezier(a: Point, b: Point, c: Point, d: Point, t: f32) -> Point {
    let s = 1. - t;
    a * (s * s * s) + b * (3. * s * s * t) + c * (3. * s * t * t) + d * (t * t * t)
}

/// The command an implicit repeat of `cmd` stands for: a move repeats as a line.
fn repeated(cmd: u8) -> Option<u8> {
    match cmd {
        b'M' => Some(b'L'),
        b'm' => Some(b'l'),
        b'Z' | b'z' => None,
        c => Some(c),
    }
}

/// Reads one SVG command and its arguments, turning it into absolute segments.
#[derive(Default)]
struct Builder {
    path: Path,
    cur: Point,
    start: Point,
    /// The control point that a following S or T reflects.
    smooth: Option<Smooth>,
}

#[derive(Clone, Copy)]
enum Smooth {
    Cubic(Point),
    Quad(Point),
}

impl Builder {
    fn command(&mut self, cmd: u8, sc: &mut Scanner) -> Option<()> {
        if self.path.segments.is_empty() && !matches!(cmd, b'M' | b'm') {
            return None;
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { self.cur } else { Point::default() };
        let prev = self.smooth.take();
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let p = base + sc.point()?;
                self.path.segments.push(Segment::Move(p));
                self.cur = p;
                self.start = p;
            }
            b'L' => {
                let p = base + sc.point()?;
                self.line(p);
            }
            b'H' => {
                let x = sc.number()?;
                self.line(Point { x: if rel { self.cur.x + x } else { x }, y: self.cur.y });
            }
            b'V' => {
                let y = sc.number()?;
                self.line(Point { x: self.cur.x, y: if rel { self.cur.y + y } else { y } });
            }
            b'C' => {
                let c1 = base + sc.point()?;
                let c2 = base + sc.point()?;
                let p = base + sc.point()?;
                self.curve(c1, c2, p);
                self.smooth = Some(Smooth::Cubic(c2));
            }
            b'S' => {
                let c2 = base + sc.point()?;
                let p = base + sc.point()?;
                let c1 = match prev {
                    Some(Smooth::Cubic(c)) => self.reflect(c),
                    _ => self.cur,
                };
                self.curve(c1, c2, p);
                self.smooth = Some(Smooth::Cubic(c2));
            }
            b'Q' => {
                let c = base + sc.point()?;
                let p = base + sc.point()?;
                self.quad(c, p);
                self.smooth = Some(Smooth::Quad(c));
            }
            b'T' => {
                let p = base + sc.point()?;
                let c = match prev {
                    Some(Smooth::Quad(c)) => self.reflect(c),
                    _ => self.cur,
                };
                self.quad(c, p);
                self.smooth = Some(Smooth::Quad(c));
            }
            b'A' => {
                let (rx, ry, angle) = (sc.number()?, sc.number()?, sc.number()?);
                let (large, sweep) = (sc.flag()?, sc.flag()?);
                let p = base + sc.point()?;
                arc_curves(self.cur, rx, ry, angle, large, sweep, p, &mut self.path.segments);
                self.cur = p;
            }
            b'Z' => {
                self.path.segments.push(Segment::Close);
                self.cur = self.start;
            }
            _ => return None,
        }
        Some(())
    }

    fn line(&mut self, p: Point) {
        self.path.segments.push(Segment::Line(p));
        self.cur = p;
    }

    fn curve(&mut self, c1: Point, c2: Point, p: Point) {
        self.path.segments.push(Segment::Cubic(c1, c2, p));
        self.cur = p;
    }

    /// A quadratic curve, raised to the cubic with the same shape.
    fn quad(&mut self, c: Point, p: Point) {
        let c1 = self.cur + (c - self.cur) * (2. / 3.);
        let c2 = p + (c - p) * (2. / 3.);
        self.curve(c1, c2, p);
    }

    /// The current point mirrored about `c`.
    fn reflect(&self, c: Point) -> Point {
        self.cur * 2. - c
    }
}

/// Appends cubic curves for an SVG elliptical arc from `from` to `to`, as
/// the SVG implementation notes describe: radii scaled up when too small, and
/// one cubic per quarter turn at most.
#[allow(clippy::too_many_arguments)]
fn arc_curves(from: Point, rx: f32, ry: f32, angle: f32, large: bool, sweep: bool, to: Point, out: &mut Vec<Segment>) {
    if from == to {
        return;
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0. || ry == 0. {
        out.push(Segment::Line(to));
        return;
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    let half = (from - to) * 0.5;
    let (x1, y1) = (cos * half.x + sin * half.y, -sin * half.x + cos * half.y);
    let lambda = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if lambda > 1. {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let (rx2, ry2) = (rx * rx, ry * ry);
    let num = rx2 * ry2 - rx2 * y1 * y1 - ry2 * x1 * x1;
    let den = rx2 * y1 * y1 + ry2 * x1 * x1;
    let mut k = if den > 0. { (num.max(0.) / den).sqrt() } else { 0. };
    if large == sweep {
        k = -k;
    }
    let (cxp, cyp) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let mid = (from + to) * 0.5;
    let centre = Point { x: cos * cxp - sin * cyp + mid.x, y: sin * cxp + cos * cyp + mid.y };
    let start = angle_between(1., 0., (x1 - cxp) / rx, (y1 - cyp) / ry);
    let mut turn = angle_between((x1 - cxp) / rx, (y1 - cyp) / ry, (-x1 - cxp) / rx, (-y1 - cyp) / ry);
    if !sweep && turn > 0. {
        turn -= TAU;
    } else if sweep && turn < 0. {
        turn += TAU;
    }
    let parts = ((turn.abs() / FRAC_PI_2).ceil() as usize).max(1);
    let delta = turn / parts as f32;
    let handle = 4. / 3. * (delta / 4.).tan();
    let on = |t: f32| {
        let (c, s) = (t.cos(), t.sin());
        centre + Point { x: cos * rx * c - sin * ry * s, y: sin * rx * c + cos * ry * s }
    };
    let tangent = |t: f32| {
        let (c, s) = (t.cos(), t.sin());
        Point { x: -cos * rx * s - sin * ry * c, y: -sin * rx * s + cos * ry * c }
    };
    let mut t0 = start;
    for i in 0..parts {
        let t1 = t0 + delta;
        let end = if i + 1 == parts { to } else { on(t1) };
        out.push(Segment::Cubic(on(t0) + tangent(t0) * handle, end - tangent(t1) * handle, end));
        t0 = t1;
    }
}

/// The signed angle from vector u to vector v, in radians.
fn angle_between(ux: f32, uy: f32, vx: f32, vy: f32) -> f32 {
    (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
}

/// Reads numbers and flags from SVG attribute text and path data.
struct Scanner<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Scanner<'a> {
    fn new(s: &'a str) -> Self {
        Scanner { bytes: s.as_bytes(), at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn bump(&mut self) {
        self.at += 1;
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r' | b',')) {
            self.bump();
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.bump();
        }
        self.at - start
    }

    /// One number, with an optional sign, fraction and exponent.
    fn number(&mut self) -> Option<f32> {
        self.skip_separators();
        let start = self.at;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.bump();
        }
        let mut count = self.digits();
        if self.peek() == Some(b'.') {
            self.bump();
            count += self.digits();
        }
        if count == 0 {
            self.at = start;
            return None;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let before_exponent = self.at;
            self.bump();
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.bump();
            }
            if self.digits() == 0 {
                self.at = before_exponent;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.at]).ok()?.parse().ok()
    }

    fn point(&mut self) -> Option<Point> {
        let x = self.number()?;
        let y = self.number()?;
        Some(Point { x, y })
    }

    /// An arc flag: a single `0` or `1`, which needs no separator after it.
    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let flag = match self.peek()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.bump();
        Some(flag)
    }
}

/// A number at the start of `s`, as in an SVG attribute. `None` without one.
pub(crate) fn parse_number(s: &str) -> Option<f32> {
    Scanner::new(s).number()
}

/// Every number in `s`, in order, as in a `viewBox` attribute.
pub(crate) fn parse_numbers(s: &str) -> Vec<f32> {
    let mut sc = Scanner::new(s);
    std::iter::from_fn(|| sc.number()).collect()
}

/// The points of a `points` attribute: pairs of numbers. A lone last number is dropped.
pub(crate) fn parse_points(s: &str) -> Vec<Point> {
    parse_numbers(s).as_chunks::<2>().0.iter().map(|&[x, y]| Point { x, y }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Rect, point};

    fn parse(d: &str) -> Path {
        Path::parse(d).unwrap_or_else(|| panic!("{d:?} should parse"))
    }

    fn ends(path: &Path) -> Vec<Point> {
        path.segments
            .iter()
            .filter_map(|s| match *s {
                Segment::Move(p) | Segment::Line(p) | Segment::Cubic(_, _, p) => Some(p),
                Segment::Close => None,
            })
            .collect()
    }

    fn near(a: Point, b: Point) -> bool {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3
    }

    fn lines_of(path: &Path) -> Vec<Point> {
        let mut out = Vec::new();
        path.flatten(Map::identity(), false, |e| {
            if let Edge::Line(_, b) = e {
                out.push(b);
            }
        });
        out
    }

    fn bounds(path: &Path) -> Rect {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut include = |p: Point| {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        };
        path.flatten(Map::identity(), false, |e| match e {
            Edge::Start => {}
            Edge::Line(a, b) => {
                include(a);
                include(b);
            }
            Edge::End { .. } => {}
        });
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    #[test]
    fn absolute_and_relative_moves_lines_and_horizontal_and_vertical_lines() {
        let p = parse("M1 2 L3 4 H5 V6 m1 1 l2 0 h3 v4 z");
        assert_eq!(
            ends(&p),
            vec![
                point(1., 2.),
                point(3., 4.),
                point(5., 4.),
                point(5., 6.),
                point(6., 7.),
                point(8., 7.),
                point(11., 7.),
                point(11., 11.)
            ]
        );
        assert_eq!(p.segments.last(), Some(&Segment::Close));
    }

    #[test]
    fn coordinates_after_a_move_are_lines() {
        let p = parse("M0 0 10 10 20 0");
        assert_eq!(
            p.segments,
            vec![Segment::Move(point(0., 0.)), Segment::Line(point(10., 10.)), Segment::Line(point(20., 0.))]
        );
    }

    #[test]
    fn compact_numbers_read_like_svg() {
        let p = parse("M.5.5-1-2");
        assert_eq!(p.segments, vec![Segment::Move(point(0.5, 0.5)), Segment::Line(point(-1., -2.))]);
        let p = parse("M1e-3 2E1");
        assert!(near(ends(&p)[0], point(0.001, 20.)));
    }

    #[test]
    fn arc_flags_need_no_separators() {
        let p = parse("M0 0a1 1 0 011 1");
        assert!(p.segments.iter().any(|s| matches!(s, Segment::Cubic(..))));
        assert!(near(*ends(&p).last().unwrap(), point(1., 1.)));
    }

    #[test]
    fn a_semicircle_arc_lies_on_its_circle() {
        let pts = lines_of(&parse("M0 0 A1 1 0 0 1 2 0"));
        assert!(near(*pts.last().unwrap(), point(2., 0.)));
        assert!(pts.iter().all(|p| ((p.x - 1.).hypot(p.y) - 1.).abs() < 0.01));
    }

    #[test]
    fn a_too_small_arc_radius_is_scaled_up_to_fit() {
        let pts = lines_of(&parse("M0 0 A1 1 0 0 1 4 0"));
        assert!(pts.iter().all(|p| ((p.x - 2.).hypot(p.y) - 2.).abs() < 0.01));
    }

    #[test]
    fn quadratic_curves_are_elevated_to_cubics() {
        let p = parse("M0 0 Q1 2 2 0");
        let Segment::Cubic(c1, c2, end) = p.segments[1] else { panic!("cubic") };
        assert!(near(c1, point(2. / 3., 4. / 3.)));
        assert!(near(c2, point(4. / 3., 4. / 3.)));
        assert!(near(end, point(2., 0.)));
    }

    #[test]
    fn smooth_commands_reflect_the_previous_control_point() {
        let p = parse("M0 0 C0 1 1 1 1 0 S2 -1 2 0");
        let Segment::Cubic(c1, _, _) = p.segments[2] else { panic!("cubic") };
        assert!(near(c1, point(1., -1.)));
        let p = parse("M0 0 Q1 1 2 0 T4 0");
        let Segment::Cubic(c1, _, _) = p.segments[2] else { panic!("cubic") };
        assert!(near(c1, point(2. + 2. / 3., -2. / 3.)));
    }

    #[test]
    fn a_smooth_command_without_a_matching_curve_starts_from_the_current_point() {
        let p = parse("M0 0 L1 1 S2 2 3 3");
        let Segment::Cubic(c1, _, _) = p.segments[2] else { panic!("cubic") };
        assert!(near(c1, point(1., 1.)));
    }

    #[test]
    fn bad_path_data_does_not_parse() {
        for d in [
            "M",
            "L 1 2",
            "1 2 3 4",
            "M1 2 X3 4",
            "M1-",
            "M0 0 Z 5 5",
            "M0 0 A1 1 0 2 1 2 0",
            "M0 0 C1 2 3 4",
            "M0 0 a1 1 0 0 1 2",
        ] {
            assert!(Path::parse(d).is_none(), "{d:?}");
        }
    }

    #[test]
    fn shape_constructors_cover_their_boxes() {
        assert_eq!(bounds(&Path::ellipse(10., 20., 5., 3.)), Rect::new(5., 17., 10., 6.));
        assert_eq!(bounds(&Path::rect(1., 2., 10., 4., 0., 0.)), Rect::new(1., 2., 10., 4.));
        assert_eq!(bounds(&Path::rect(1., 2., 10., 4., 2., 1.)), Rect::new(1., 2., 10., 4.));
        assert_eq!(bounds(&Path::line(point(0., 1.), point(4., 5.))), Rect::new(0., 1., 4., 4.));
    }

    #[test]
    fn a_rounded_rect_cuts_its_corners() {
        let pts = lines_of(&Path::rect(0., 0., 10., 10., 4., 4.));
        assert!(pts.iter().all(|p| !(p.x < 1. && p.y < 1.)), "corner at the origin is cut");
    }

    #[test]
    fn points_read_pairs_and_drop_a_lone_number() {
        assert_eq!(parse_points("0,0 10 10 5"), vec![point(0., 0.), point(10., 10.)]);
    }

    #[test]
    fn a_number_reads_its_leading_value() {
        assert_eq!(parse_number("12px"), Some(12.));
        assert_eq!(parse_number("-.5"), Some(-0.5));
        assert_eq!(parse_number("px"), None);
    }

    #[test]
    fn a_move_starts_a_subpath_and_close_returns_to_its_start() {
        let p = parse("M0 0 L4 0 L4 4 Z");
        let mut starts = 0;
        p.flatten(Map::identity(), false, |e| {
            if matches!(e, Edge::Start) {
                starts += 1;
            }
        });
        assert_eq!(starts, 1);
        assert_eq!(lines_of(&p).last(), Some(&point(0., 0.)));
    }

    #[test]
    fn closing_an_open_subpath_only_when_asked() {
        let open = parse("M0 0 L4 0 L4 4");
        let mut closed = 0;
        open.flatten(Map::identity(), true, |_| closed += 1);
        let mut plain = 0;
        open.flatten(Map::identity(), false, |_| plain += 1);
        assert_eq!(closed, plain + 1);
    }

    #[test]
    fn finer_maps_give_more_segments_for_a_curve() {
        let curve = parse("M0 0 C0 10 10 10 10 0");
        let count = |scale: f32| {
            let mut n = 0;
            curve.flatten(Map { scale, offset: Point::default() }, false, |_| n += 1);
            n
        };
        assert!(count(100.) > count(1.));
    }
}
