//! Drawing that is not boxes or text: strokes, filled shapes and arcs, each
//! one instance in the same buffer and draw call as the boxes around it.

use std::f32::consts::TAU;
use std::rc::Rc;

use crate::color::Color;
use crate::geom::{Point, Rect, Size, point};
use crate::scene::{Instance, KIND_ARC, KIND_POLY4, KIND_QUAD, KIND_SEGMENT};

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

    pub fn rect(&mut self, r: Rect, color: Color) {
        self.push([self.origin.x + r.x, self.origin.y + r.y, r.w, r.h], [0.; 4], color, KIND_QUAD);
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

    /// Dashes `dash` long with `gap` between them, from `a` towards `b`.
    pub fn dashed_line(&mut self, a: Point, b: Point, width: f32, dash: f32, gap: f32, color: Color) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 0. || dash <= 0. {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let mut s = 0.;
        while s < len {
            let e = (s + dash).min(len);
            self.line(point(a.x + ux * s, a.y + uy * s), point(a.x + ux * e, a.y + uy * e), width, color);
            s += dash + gap;
        }
    }

    /// A convex quadrilateral, corners in either winding. Two equal corners
    /// make a triangle. Vertical edges are not smoothed, so shapes that
    /// share one meet without a seam.
    pub fn quad(&mut self, corners: [Point; 4], color: Color) {
        let [p0, p1, p2, p3] = corners.map(|p| self.at(p));
        self.push([p0.x, p0.y, p1.x, p1.y], [p2.x, p2.y, p3.x, p3.y], color, KIND_POLY4);
    }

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
