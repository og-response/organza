/// A position in logical pixels: `x` runs to the right and `y` down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// The horizontal position, in logical pixels.
    pub x: f32,
    /// The vertical position, in logical pixels, counted down from the top.
    pub y: f32,
}

impl std::ops::Add for Point {
    type Output = Point;
    fn add(self, o: Point) -> Point {
        Point { x: self.x + o.x, y: self.y + o.y }
    }
}

impl std::ops::Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        Point { x: self.x - o.x, y: self.y - o.y }
    }
}

impl std::ops::Mul<f32> for Point {
    type Output = Point;
    fn mul(self, k: f32) -> Point {
        Point { x: self.x * k, y: self.y * k }
    }
}

impl Point {
    pub(crate) fn len(self) -> f32 {
        self.x.hypot(self.y)
    }
}

/// A width and a height in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// The width, in logical pixels.
    pub w: f32,
    /// The height, in logical pixels.
    pub h: f32,
}

/// An axis-aligned box: its top-left corner and its size, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// The left edge, in logical pixels.
    pub x: f32,
    /// The top edge, in logical pixels.
    pub y: f32,
    /// The width, in logical pixels.
    pub w: f32,
    /// The height, in logical pixels.
    pub h: f32,
}

/// A [`Point`] from its coordinates.
pub const fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// A [`Size`] from its width and height.
pub const fn size(w: f32, h: f32) -> Size {
    Size { w, h }
}

impl Rect {
    /// A box from its top-left corner and its size, in logical pixels.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// The x of the right edge: `x + w`.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    /// The y of the bottom edge: `y + h`.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// The centre of the box.
    pub fn center(&self) -> Point {
        Point { x: self.x + self.w * 0.5, y: self.y + self.h * 0.5 }
    }

    /// Whether `p` is inside. The left and top edges are inside, the right and bottom edges are not.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.right() && p.y < self.bottom()
    }

    /// The same size, moved by `dx` and `dy` logical pixels.
    pub fn offset(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    /// The overlap with `other`. It has zero size when the two do not overlap.
    pub fn intersect(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let r = self.right().min(other.right());
        let b = self.bottom().min(other.bottom());
        Rect::new(x, y, (r - x).max(0.), (b - y).max(0.))
    }

    /// The smallest box around this one and `other`.
    pub fn union(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(x, y, self.right().max(other.right()) - x, self.bottom().max(other.bottom()) - y)
    }

    /// The box that `f` maps the corners of this box to. The corners may come out swapped.
    pub(crate) fn mapped(&self, f: impl Fn(Point) -> Point) -> Rect {
        let a = f(Point { x: self.x, y: self.y });
        let b = f(Point { x: self.right(), y: self.bottom() });
        Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
    }

    /// The corners: top left, top right, bottom right and bottom left.
    pub(crate) fn corners(&self) -> [Point; 4] {
        let (r, b) = (self.right(), self.bottom());
        [(self.x, self.y), (r, self.y), (r, b), (self.x, b)].map(|(x, y)| Point { x, y })
    }

    /// The smallest box around `points`.
    pub(crate) fn around(points: [Point; 4]) -> Rect {
        let [a, b, c, d] = points;
        let least = |f: fn(Point) -> f32| f(a).min(f(b)).min(f(c)).min(f(d));
        let most = |f: fn(Point) -> f32| f(a).max(f(b)).max(f(c)).max(f(d));
        let (x, y) = (least(|p| p.x), least(|p| p.y));
        Rect::new(x, y, most(|p| p.x) - x, most(|p| p.y) - y)
    }

    /// Whether the width or the height is zero or less.
    pub fn is_empty(&self) -> bool {
        self.w <= 0. || self.h <= 0.
    }

    /// The box shrunk by `e` on each side. Its size never goes below zero.
    pub fn inset(&self, e: Edges) -> Rect {
        Rect::new(
            self.x + e.left,
            self.y + e.top,
            (self.w - e.left - e.right).max(0.),
            (self.h - e.top - e.bottom).max(0.),
        )
    }
}

/// The widths of the four sides, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    /// The width of the top side, in logical pixels.
    pub top: f32,
    /// The width of the right side, in logical pixels.
    pub right: f32,
    /// The width of the bottom side, in logical pixels.
    pub bottom: f32,
    /// The width of the left side, in logical pixels.
    pub left: f32,
}

impl Edges {
    /// The same width on all four sides.
    pub const fn all(v: f32) -> Self {
        Self { top: v, right: v, bottom: v, left: v }
    }

    /// Whether all four sides are equal.
    pub fn is_uniform(&self) -> bool {
        self.top == self.right && self.top == self.bottom && self.top == self.left
    }

    /// Whether all four sides are 0.
    pub fn is_zero(&self) -> bool {
        self.top == 0. && self.right == 0. && self.bottom == 0. && self.left == 0.
    }
}

/// The radii of the four corners, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    /// The top-left radius, in logical pixels.
    pub tl: f32,
    /// The top-right radius, in logical pixels.
    pub tr: f32,
    /// The bottom-right radius, in logical pixels.
    pub br: f32,
    /// The bottom-left radius, in logical pixels.
    pub bl: f32,
}

impl Corners {
    /// The same radius at all four corners.
    pub const fn all(v: f32) -> Self {
        Self { tl: v, tr: v, br: v, bl: v }
    }
}
