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

    /// The box that `f` maps the corners of this box to. The corners may come out swapped.
    pub(crate) fn mapped(&self, f: impl Fn(Point) -> Point) -> Rect {
        let a = f(Point { x: self.x, y: self.y });
        let b = f(Point { x: self.right(), y: self.bottom() });
        Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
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
