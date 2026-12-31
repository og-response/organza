//! How a node stands in depth: turned about its upright and its level axis,
//! nearer or further away, and seen by an eye in front of the page. What a flat box
//! becomes then is a [`Warp`]: each line stays a line, and parallel ones may meet.

use crate::geom::{Point, Rect};
use crate::tree::{Paint, Transform, mix};

/// How a node and all in it are turned out of the page, about the centre of its box.
///
/// The node is scaled and turned by its [`Transform`] first, then by `turn_y` and by `turn_x`, then moved by
/// [`Transform::translate`] and by `z`, and then seen from `eye`. Nodes with their centres at one place that
/// [`Transform::translate`] moves apart are seen by one eye, as the cards of a ring are.
///
/// ```
/// use organza::{Pose, div};
///
/// let card = div().w(240.).h(320.).pose(Pose { turn_y: -30., z: -80., ..Pose::FLAT });
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// The turn about the level axis, in degrees: above 0 the top edge goes away from the eye, as `rotateX` of CSS.
    pub turn_x: f32,
    /// The turn about the upright axis, in degrees: above 0 the right edge goes away from the eye, as `rotateY` of CSS.
    pub turn_y: f32,
    /// How far the node is moved towards the eye, in logical pixels. Below 0 it is further away than the page, and smaller.
    pub z: f32,
    /// How far the eye is from the page, in logical pixels, as `perspective` of CSS: a near eye sees a
    /// turned card change its shape more. At 0 or less the eye is so far away that nothing gets smaller.
    pub eye: f32,
}

impl Pose {
    /// In the page and not turned, for an eye 1000 logical pixels away.
    pub const FLAT: Pose = Pose { turn_x: 0., turn_y: 0., z: 0., eye: 1000. };

    /// Whether the node lies in the page, so that it is drawn as if it had no pose.
    pub fn is_flat(&self) -> bool {
        self.turn_x == 0. && self.turn_y == 0. && self.z == 0.
    }

    pub(crate) fn sum(&self) -> f32 {
        self.turn_x + self.turn_y + self.z + self.eye
    }

    pub(crate) fn repair(&mut self) {
        for (v, unset) in
            [(&mut self.turn_x, 0.), (&mut self.turn_y, 0.), (&mut self.z, 0.), (&mut self.eye, Pose::FLAT.eye)]
        {
            if !v.is_finite() {
                *v = unset;
            }
        }
    }

    pub(crate) fn lerp(self, to: Pose, t: f32) -> Pose {
        // A flat node is seen the same from everywhere, so it takes the eye of the other end.
        let eye = match (self.is_flat(), to.is_flat()) {
            (true, false) => to.eye,
            (false, true) => self.eye,
            _ => mix(self.eye, to.eye, t),
        };
        Pose {
            turn_x: mix(self.turn_x, to.turn_x, t),
            turn_y: mix(self.turn_y, to.turn_y, t),
            z: mix(self.z, to.z, t),
            eye,
        }
    }
}

impl Default for Pose {
    fn default() -> Self {
        Self::FLAT
    }
}

/// As near to the eye as a point is still taken for one in front of it: the share of the way from the page.
const NEAREST: f32 = 1e-3;

/// A map from one plane onto another as an eye sees it. The point `(x, y)` lands at the first two
/// numbers of `x * self.x + y * self.y + self.at` over the third, and is in front of the eye when that is above 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warp {
    /// What one step along the x axis adds.
    pub x: [f32; 3],
    /// What one step along the y axis adds.
    pub y: [f32; 3],
    /// Where the origin lands.
    pub at: [f32; 3],
}

impl Warp {
    /// The map of a layer that is scaled by `zoom`, turned by the angle with this cosine and sine, and moved by `offset`.
    pub(crate) fn flat(offset: Point, zoom: f32, [cos, sin]: [f32; 2]) -> Warp {
        Warp { x: [cos * zoom, sin * zoom, 0.], y: [-sin * zoom, cos * zoom, 0.], at: [offset.x, offset.y, 1.] }
    }

    /// How a node with this transform and pose maps the plane it is laid out in, when `centre` is the centre of its box.
    pub(crate) fn of(transform: Transform, pose: Pose, centre: Point) -> Warp {
        let [cos, sin] = transform.turn();
        let turn = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            (sin, cos)
        };
        let ((sin_x, cos_x), (sin_y, cos_y)) = (turn(pose.turn_x), turn(pose.turn_y));
        let per = if pose.eye > 0. { 1. / pose.eye } else { 0. };
        // The point (u, v) of the box, from its centre, in space, and then as the eye sees it.
        let seen = |x: f32, y: f32, z: f32, w: f32| {
            let w = w - z * per;
            [x + centre.x * w, y + centre.y * w, w]
        };
        let turned = |u: f32, v: f32| seen(u * cos_y, v * cos_x + u * sin_y * sin_x, v * sin_x - u * sin_y * cos_x, 0.);
        let s = transform.scale;
        let (x, y) = (turned(cos * s, sin * s), turned(-sin * s, cos * s));
        let middle = seen(transform.translate.x, transform.translate.y, pose.z, 1.);
        let at = std::array::from_fn(|k| middle[k] - centre.x * x[k] - centre.y * y[k]);
        Warp { x, y, at }
    }

    fn image(&self, [x, y, w]: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|k| x * self.x[k] + y * self.y[k] + w * self.at[k])
    }

    /// The map that does `inner` first and then this one.
    pub(crate) fn after(&self, inner: &Warp) -> Warp {
        Warp { x: self.image(inner.x), y: self.image(inner.y), at: self.image(inner.at) }
    }

    /// Where `p` lands, and none when it is beside the eye or behind it.
    pub fn map(&self, p: Point) -> Option<Point> {
        let [x, y, w] = self.image([p.x, p.y, 1.]);
        (w > NEAREST).then_some(Point { x: x / w, y: y / w })
    }

    /// Where `p` lands, with a point behind the eye taken for one just in front of it: far off, and finite.
    pub(crate) fn map_near(&self, p: Point) -> Point {
        let [x, y, w] = self.image([p.x, p.y, 1.]);
        let w = w.max(NEAREST);
        Point { x: x / w, y: y / w }
    }

    /// The upright box around where `r` lands, and none when some of it is behind the eye.
    pub fn around(&self, r: Rect) -> Option<Rect> {
        let [a, b, c, d] = r.corners().map(|p| self.map(p));
        Some(Rect::around([a?, b?, c?, d?]))
    }

    /// The map back, and none when the plane is seen from its edge, so that no point is known from where it lands.
    pub(crate) fn inverse(&self) -> Option<Warp> {
        let [a, b, c] = [self.x, self.y, self.at].map(|v| v.map(f64::from));
        let cross = |p: [f64; 3], q: [f64; 3]| {
            [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
        };
        // The rows of the inverse are these over the determinant.
        let rows = [cross(b, c), cross(c, a), cross(a, b)];
        let det = a[0] * rows[0][0] + a[1] * rows[0][1] + a[2] * rows[0][2];
        let long = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        // Next to how large the box is drawn: the cosine of a quarter turn is not quite 0.
        if !det.is_finite() || det.abs() <= 1e-6 * long(a) * long(b) {
            return None;
        }
        let column = |k: usize| rows.map(|row| (row[k] / det) as f32);
        Some(Warp { x: column(0), y: column(1), at: column(2) })
    }

    /// The point that lands on `p`. None when the plane is seen from its edge, or what lands there is behind the eye.
    pub fn unmap(&self, p: Point) -> Option<Point> {
        let q = self.inverse()?.image([p.x, p.y, 1.]);
        // The third number is one over how far the point is from the eye.
        (q[2] > 0. && q[2].is_finite()).then(|| Point { x: q[0] / q[2], y: q[1] / q[2] })
    }

    /// What a step of one pixel at `p` along each axis is drawn as, and none when `p` is not in front of the eye.
    fn steps(&self, p: Point) -> Option<[Point; 2]> {
        let [x, y, w] = self.image([p.x, p.y, 1.]);
        let step = |v: [f32; 3]| Point { x: (v[0] - x / w * v[2]) / w, y: (v[1] - y / w * v[2]) / w };
        (w > NEAREST).then(|| [step(self.x), step(self.y)])
    }

    /// The most that a step of one pixel at `p` is drawn as, in any direction: a card that leans is as wide as before
    /// along its axis, however far it leans. 1 when `p` is not in front of the eye.
    pub(crate) fn zoom_at(&self, p: Point) -> f32 {
        let Some([a, b]) = self.steps(p) else { return 1. };
        // The larger of the two singular values.
        let (sum, area) = (a.x * a.x + a.y * a.y + b.x * b.x + b.y * b.y, a.x * b.y - a.y * b.x);
        (0.5 * (sum + (sum * sum - 4. * area * area).max(0.).sqrt())).sqrt()
    }

    /// The least that a step of one pixel at `p` is drawn as, in any direction.
    fn least_step(&self, p: Point) -> f32 {
        let Some([a, b]) = self.steps(p) else { return 0. };
        let long = (a.x * a.x + a.y * a.y + b.x * b.x + b.y * b.y).sqrt();
        if long > 0. { (a.x * b.y - a.y * b.x).abs() / long } else { 0. }
    }

    /// The least that a step of one pixel in `r` is drawn as, and no less than a hundredth: a number for
    /// how far a smoothed edge reaches.
    pub(crate) fn least_zoom(&self, r: Rect) -> f32 {
        r.corners().into_iter().map(|p| self.least_step(p)).fold(1f32, f32::min).max(0.01)
    }
}

/// How a node moves what is in it: its transform and its pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Moved {
    pub transform: Transform,
    pub pose: Pose,
}

impl Paint {
    /// How the paint moves the node.
    pub(crate) fn moved(&self) -> Moved {
        Moved { transform: self.transform, pose: self.pose }
    }
}

impl Moved {
    /// Whether nothing is moved.
    pub fn is_identity(&self) -> bool {
        self.pose.is_flat() && self.transform.is_identity()
    }

    /// The map of a node that stands in depth, and none for one that lies in the page.
    pub fn warp(&self, centre: Point) -> Option<Warp> {
        (!self.pose.is_flat()).then(|| Warp::of(self.transform, self.pose, centre))
    }

    /// As [`Transform::apply`].
    pub fn apply(&self, centre: Point, p: Point) -> Point {
        match self.warp(centre) {
            Some(warp) => warp.map_near(p),
            None => self.transform.apply(centre, p),
        }
    }

    /// As [`Transform::inverse`]. None also when no point of the node is drawn at `p`.
    pub fn inverse(&self, centre: Point, p: Point) -> Option<Point> {
        match self.warp(centre) {
            Some(warp) if self.transform.is_drawable() => warp.unmap(p),
            Some(_) => None,
            None => self.transform.inverse(centre, p),
        }
    }

    /// As [`Transform::inverse_cut`]: a cut that lies askew in the node is asked for `p` here.
    pub fn inverse_cut(&self, centre: Point, r: Rect, p: Point) -> Option<Rect> {
        if self.pose.is_flat() {
            return self.transform.inverse_cut(centre, r, p);
        }
        r.contains(p).then_some(Rect::new(-1e7, -1e7, 2e7, 2e7))
    }
}
