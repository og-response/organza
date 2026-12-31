//! Drawing that is not boxes or text: strokes, filled shapes and arcs, each
//! one instance in the same buffer and draw call as the boxes around it.

use std::f32::consts::TAU;
use std::rc::Rc;

use crate::color::Color;
use crate::geom::{Corners, Point, Rect, Size, point};
use crate::scene::{Instance, KIND_ARC, KIND_POLY4, KIND_QUAD, KIND_SEGMENT, KIND_SHADOW, intersect};

/// Paints a canvas node. It runs when the node's layer is encoded and when
/// [`crate::Ui::repaint`] asks for it. A repaint that draws as many shapes as
/// before is patched in place; a different number re-encodes the layer.
pub type Painter = Rc<dyn Fn(&mut Canvas)>;

/// What a [`Painter`] draws on. Coordinates are logical pixels from the
/// node's top-left corner.
pub struct Canvas<'a> {
    /// The node's border box size.
    pub size: Size,
    pub(crate) origin: Point,
    pub(crate) clip: [f32; 4],
    pub(crate) alpha: f32,
    pub(crate) out: &'a mut Vec<Instance>,
}

/// The renderers cut the edge of a [`Canvas::quad`] hard when its ends are this near to each other, from side to side.
const UPRIGHT: f32 = 1e-4;

/// The place nearest to `x` that is not in the middle of a pixel, at any usual scale. Of two shapes that share an edge
/// there, none may fill the pixel, or both, as each rounds the place of the middle in its own way. A GPU may be off by 1/256
/// of a pixel in that.
fn beside_middles(x: f32) -> f32 {
    // At a scale of quarters, steps of 1/8 are on the middle of a pixel or at least 1/32 of one away from it. This is a
    // little to the right of each step, by more than the GPU is off and by less than that.
    (x * 8.).round() / 8. + 0.01
}

impl Canvas<'_> {
    fn push(&mut self, rect: [f32; 4], data: [f32; 4], color: Color, kind: u32) {
        self.out.push(Instance {
            rect,
            data,
            clip: self.clip,
            color: color.opacity(self.alpha).pack_premul(),
            border_color: 0,
            border: 0.,
            kind,
        });
    }

    fn at(&self, p: Point) -> Point {
        point(self.origin.x + p.x, self.origin.y + p.y)
    }

    /// Fills the rectangle `r`, in logical pixels from the node's top-left corner.
    pub fn rect(&mut self, r: Rect, color: Color) {
        self.push([self.origin.x + r.x, self.origin.y + r.y, r.w, r.h], [0.; 4], color, KIND_QUAD);
    }

    /// Fills the rectangle `r` with its corners rounded by `radii`, each by at most half of its shorter side.
    pub fn rounded_rect(&mut self, r: Rect, radii: Corners, color: Color) {
        let most = r.w.min(r.h).max(0.) / 2.;
        let data = [radii.tl, radii.tr, radii.br, radii.bl].map(|radius| radius.max(0.).min(most));
        self.push([self.origin.x + r.x, self.origin.y + r.y, r.w, r.h], data, color, KIND_QUAD);
    }

    /// The outline of the rectangle `r`, `width` wide and inside of its edge, with corners as those of
    /// [`Canvas::rounded_rect`].
    pub fn outline(&mut self, r: Rect, radii: Corners, width: f32, color: Color) {
        self.rounded_rect(r, radii, Color::TRANSPARENT);
        if let Some(inst) = self.out.last_mut().filter(|_| width > 0.) {
            (inst.border, inst.border_color) = (width, color.opacity(self.alpha).pack_premul());
        }
    }

    /// A soft light: `color` at `centre`, which fades out to nothing at `radius`. It shows only in the rectangle
    /// `within` with its corners rounded by `radii`, as light on a card does.
    pub fn glow(&mut self, centre: Point, radius: f32, color: Color, within: Rect, radii: Corners) {
        let own = self.clip;
        // A patch reads the clip of the node from its first instance, so that one is not cut.
        self.rect(Rect::new(0., 0., 0., 0.), Color::TRANSPARENT);
        if !(radius > 0. && radius.is_finite() && centre.x.is_finite() && centre.y.is_finite()) {
            return;
        }
        // A blurred disc, whose blur ends at the radius.
        let (disc, blur) = (radius * 0.34, radius * 0.44);
        let c = self.at(centre);
        let light = Instance {
            rect: [c.x - radius, c.y - radius, 2. * radius, 2. * radius],
            data: [disc; 4],
            color: color.opacity(self.alpha).pack_premul(),
            border: blur,
            kind: KIND_SHADOW,
            ..Default::default()
        };
        let (left, top) = (self.origin.x + within.x, self.origin.y + within.y);
        let mut row = |y0: f32, y1: f32, from: f32, to: f32| {
            let clip = intersect(own, [left + from, top + y0, left + within.w - to, top + y1]);
            self.out.push(Instance { clip, ..light });
        };
        let most = within.w.min(within.h).max(0.) / 2.;
        let [tl, tr, br, bl] = [radii.tl, radii.tr, radii.br, radii.bl].map(|r| r.max(0.).min(most));
        // How far a corner of radius `r` cuts in, `y` from its end.
        let cut = |r: f32, y: f32| if y >= r { 0. } else { r - (r * r - (r - y) * (r - y)).max(0.).sqrt() };
        let (upper, lower) = (tl.max(tr), br.max(bl));
        let rows = |height: f32| (height * 2.).ceil() as usize;
        for k in 0..rows(upper) {
            let (y0, y1) = (k as f32 / 2., ((k + 1) as f32 / 2.).min(upper));
            row(y0, y1, cut(tl, y0), cut(tr, y0));
        }
        row(upper, within.h - lower, 0., 0.);
        for k in 0..rows(lower) {
            let (y0, y1) = (k as f32 / 2., ((k + 1) as f32 / 2.).min(lower));
            row(within.h - y1, within.h - y0, cut(bl, y0), cut(br, y0));
        }
    }

    /// A straight stroke with round ends.
    pub fn line(&mut self, a: Point, b: Point, width: f32, color: Color) {
        let (a, b) = (self.at(a), self.at(b));
        self.push([a.x, a.y, b.x, b.y], [width * 0.5, 0., 0., 0.], color, KIND_SEGMENT);
    }

    /// Strokes through the points, one round-ended segment between each pair.
    pub fn polyline(&mut self, points: &[Point], width: f32, color: Color) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], width, color);
        }
    }

    /// Dashes `dash` long with `gap` between them, from `a` towards `b`. A
    /// period (`dash + gap`) that is not positive, or more than 4096 dashes,
    /// draws one solid line instead.
    pub fn dashed_line(&mut self, a: Point, b: Point, width: f32, dash: f32, gap: f32, color: Color) {
        const MAX_DASHES: f32 = 4096.;
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 0. {
            return;
        }
        let period = dash + gap;
        if period.is_nan() || period <= 0. || (len / period).ceil() > MAX_DASHES {
            self.line(a, b, width, color);
            return;
        }
        if dash <= 0. {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let mut s = 0.;
        while s < len {
            let e = (s + dash).min(len);
            self.line(point(a.x + ux * s, a.y + uy * s), point(a.x + ux * e, a.y + uy * e), width, color);
            s += period;
        }
    }

    /// A convex quadrilateral, corners in either winding. Two equal corners
    /// make a triangle. Vertical edges are not smoothed, so shapes that
    /// share one meet without a seam.
    pub fn quad(&mut self, corners: [Point; 4], color: Color) {
        let mut at = corners.map(|p| self.at(p));
        for i in 0..4 {
            let next = (i + 1) % 4;
            if (at[i].x - at[next].x).abs() < UPRIGHT {
                (at[i].x, at[next].x) = (beside_middles(at[i].x), beside_middles(at[next].x));
            }
        }
        let [p0, p1, p2, p3] = at;
        self.push([p0.x, p0.y, p1.x, p1.y], [p2.x, p2.y, p3.x, p3.y], color, KIND_POLY4);
    }

    /// Fills the triangle with corners `a`, `b` and `c`, in either winding.
    pub fn triangle(&mut self, a: Point, b: Point, c: Point, color: Color) {
        self.quad([a, b, c, c], color);
    }

    /// Fills between a polyline, left to right, and the line `y = base`.
    pub fn area(&mut self, points: &[Point], base: f32, color: Color) {
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            self.quad([a, b, point(b.x, base), point(a.x, base)], color);
        }
    }

    /// A stroke along a circle: `start` and `sweep` in radians, clockwise
    /// from 12 o'clock. Its ends are cut square.
    pub fn arc(&mut self, center: Point, radius: f32, start: f32, sweep: f32, width: f32, color: Color) {
        let c = self.at(center);
        self.push([c.x, c.y, radius, width * 0.5], [start.rem_euclid(TAU), sweep.min(TAU), 0., 0.], color, KIND_ARC);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::NO_CLIP;

    fn dashes(dash: f32, gap: f32, len: f32) -> usize {
        let mut out = Vec::new();
        let mut canvas =
            Canvas { size: Size { w: 0., h: 0. }, origin: Point::default(), clip: NO_CLIP, alpha: 1., out: &mut out };
        canvas.dashed_line(point(0., 0.), point(len, 0.), 1., dash, gap, Color::BLACK);
        out.len()
    }

    #[test]
    fn the_corners_of_a_rectangle_are_rounded_by_no_more_than_half_a_side() {
        let mut out = Vec::new();
        let origin = point(3., 4.);
        let mut canvas = Canvas { size: Size { w: 0., h: 0. }, origin, clip: NO_CLIP, alpha: 1., out: &mut out };
        let radii = Corners { tl: 2., tr: 9., br: -1., bl: f32::NAN };
        canvas.rounded_rect(Rect::new(1., 1., 20., 10.), radii, Color::BLACK);
        assert_eq!((out[0].rect, out[0].data), ([4., 5., 20., 10.], [2., 5., 0., 0.]));
    }

    #[test]
    fn a_glow_stays_within_the_round_corners() {
        let mut out = Vec::new();
        let size = Size { w: 100., h: 60. };
        let mut canvas = Canvas { size, origin: point(5., 5.), clip: NO_CLIP, alpha: 1., out: &mut out };
        let radii = Corners { tl: 10., tr: 0., br: 10., bl: 10. };
        canvas.glow(point(0., 0.), 40., Color::BLACK, Rect::new(0., 0., 100., 60.), radii);
        assert_eq!((out[0].clip, out[0].color), (NO_CLIP, 0), "the first one has the clip of the node");
        let lit = |x: f32, y: f32| {
            let inside = |i: &&Instance| x >= i.clip[0] && y >= i.clip[1] && x < i.clip[2] && y < i.clip[3];
            out[1..].iter().filter(inside).count()
        };
        assert_eq!((lit(6., 6.), lit(103., 6.), lit(103., 63.)), (0, 1, 0), "only one corner is square");
        for y in 0..60 {
            assert_eq!(lit(55., 5.25 + y as f32), 1, "each row is lit once");
        }
        canvas = Canvas { size, origin: point(5., 5.), clip: NO_CLIP, alpha: 1., out: &mut out };
        canvas.glow(point(f32::NAN, 0.), 40., Color::BLACK, Rect::new(0., 0., 100., 60.), radii);
        assert!(out.iter().all(|i| i.rect[0].is_finite()));
    }

    #[test]
    fn a_period_of_zero_or_less_or_nan_draws_one_solid_line() {
        assert_eq!(dashes(0., 0., 100.), 1);
        assert_eq!(dashes(2., -2., 100.), 1);
        assert_eq!(dashes(f32::NAN, 2., 100.), 1);
        assert_eq!(dashes(2., f32::NAN, 100.), 1);
    }

    #[test]
    fn more_than_4096_dashes_draw_one_solid_line() {
        assert_eq!(dashes(1., 1., 8192.), 4096);
        assert_eq!(dashes(1., 1., 8194.), 1);
        assert_eq!(dashes(1e-30, 1e-30, 100.), 1);
    }
}
