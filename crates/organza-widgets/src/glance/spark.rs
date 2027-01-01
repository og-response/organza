//! A small line of values without an axis, and the state that it shares with the columns of dots.

use std::rc::Rc;

use organza::{Canvas, Color, El, Lasting, Local, Point, Role, Slot, Ui, canvas, point};

use super::moving::{GLIDE, Moving};
use super::{dot, marker};
use crate::value::Show;
use crate::{Theme, Value};

/// The height of a line that the app does not size, the width of its stroke, and the radius of the dot at its end.
const HEIGHT: f32 = 64.;
const STROKE: f32 = 2.;
const DOT: f32 = 3.5;
/// The radius of the dot at the last known value of a forecast, its edge included, and the space between its small dots.
const NOW: f32 = 7.;
const BETWEEN: f32 = 6.5;
/// How many short strokes a curve has between two values, and at most in all.
const PIECES: usize = 8;
const MOST: usize = 96;
/// The bands of the light fill under the line, those under a higher one, and the opacity of all of them together.
const BANDS: usize = 6;
const FINE: usize = 12;
const WASH: f32 = 0.2;
const STRONG: f32 = 0.28;

/// Values on a canvas, which go to new ones when the app sets them.
pub(super) struct Plot {
    value: Value<Vec<f32>>,
    face: Slot,
    moving: Local<Rc<Moving>>,
    /// Has the values lie between 0 and 1.
    scaled: fn(&[f32]) -> Vec<f32>,
}

impl Plot {
    pub(super) fn new(value: Value<Vec<f32>>, scaled: fn(&[f32]) -> Vec<f32>) -> Rc<Plot> {
        let moving = Moving::new(scaled(&value.get()));
        let plot = Rc::new(Plot { value, face: Slot::default(), moving, scaled });
        plot.value.shown_by(&plot);
        plot
    }

    pub(super) fn moving(&self) -> Local<Rc<Moving>> {
        self.moving.clone()
    }

    /// The canvas that shows it, for a screen reader a picture.
    pub(super) fn el(self: &Rc<Self>, paint: impl Fn(&mut Canvas) + 'static) -> El {
        let shared = Local::of(self);
        let kept = shared.clone();
        canvas(move |c: &mut Canvas| {
            // The canvas keeps the state as long as its node.
            let _ = &kept;
            paint(c);
        })
        .local(&self.moving)
        .local(&shared)
        .slot(&self.face)
        .role(Role::Image)
        .w_full()
        .min_w_0()
        .flex_shrink_0()
    }
}

impl Lasting for Plot {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.value.go_on(ui, self, &next.value, false);
    }
}

impl Show<Vec<f32>> for Plot {
    fn show(&self, ui: &mut Ui, value: Vec<f32>) {
        self.moving.get().go(ui, &self.face, (self.scaled)(&value), GLIDE);
    }
}

/// The finite ones of `values` from 0 for the least to 1 for the most. What is not finite is at the foot, and values
/// that are all the same are in the middle.
fn between(values: &[f32]) -> Vec<f32> {
    let real = values.iter().copied().filter(|v| v.is_finite());
    let (least, most) = real.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let room = most - least;
    let share = |&v: &f32| match v {
        _ if !v.is_finite() => 0.,
        _ if room > 0. => (v - least) / room,
        _ => 0.5,
    };
    values.iter().map(share).collect()
}

/// A smooth curve through `points`, which go from left to right. It never rises over the higher one of two neighbours,
/// nor falls under the lower one.
fn curve(points: &[Point]) -> Vec<Point> {
    let count = points.len();
    if count < 3 {
        return points.to_vec();
    }
    let slope = |i: usize| (points[i + 1].y - points[i].y) / (points[i + 1].x - points[i].x).max(1e-6);
    let slopes: Vec<f32> = (0..count - 1).map(slope).collect();
    // The slope at a point is that of the flatter side, more or less, and none at a top or a bottom.
    let at = |i: usize| match i {
        0 => slopes[0],
        _ if i == count - 1 => slopes[count - 2],
        _ => {
            let (a, b) = (slopes[i - 1], slopes[i]);
            if a * b <= 0. { 0. } else { 2. * a * b / (a + b) }
        }
    };
    let pieces = PIECES.min(MOST / count).max(1);
    let mut out = vec![points[0]];
    for i in 0..count - 1 {
        let (a, b, wide) = (points[i], points[i + 1], points[i + 1].x - points[i].x);
        let (from, to) = (at(i) * wide, at(i + 1) * wide);
        for piece in 1..pieces {
            let t = piece as f32 / pieces as f32;
            let (t2, t3) = (t * t, t * t * t);
            let y =
                (2. * t3 - 3. * t2 + 1.) * a.y + (t3 - 2. * t2 + t) * from + (3. * t2 - 2. * t3) * b.y + (t3 - t2) * to;
            out.push(point(a.x + wide * t, y));
        }
        out.push(b);
    }
    out
}

/// Fills under `line` with `color`, strongest at the line and gone at `foot`.
fn wash(c: &mut Canvas, line: &[Point], foot: f32, color: Color, (bands, wash): (usize, f32)) {
    for band in 1..=bands {
        let deep = band as f32 / bands as f32;
        for pair in line.windows(2) {
            let down = |p: Point| point(p.x, p.y + (foot - p.y).max(0.) * deep);
            c.quad([pair[0], pair[1], down(pair[1]), down(pair[0])], color.opacity(wash / bands as f32));
        }
    }
}

impl Theme {
    /// A small line through `values`, with a light fill under it and a dot at the last one, for the course of a number
    /// that stands beside it. It has no axis: the least value is at its foot and the largest at its top. Give it a
    /// [`Value`] and set that for other values, such as those of another month: the line bends to them. It is as wide as
    /// its parent and 64 px high. Give it an `access_label` with what it shows. For values to read off use
    /// [`Theme::chart`].
    pub fn sparkline(&self, values: impl Into<Value<Vec<f32>>>) -> El {
        let plot = Plot::new(values.into(), between);
        let (moving, ink, behind) = (plot.moving(), self.accent, self.surface);
        plot.el(move |c: &mut Canvas| {
            let shares = moving.get().now();
            let (left, right) = (STROKE / 2., c.size.w - 2.4 * DOT);
            let (top, foot) = (2.4 * DOT, c.size.h - 2.4 * DOT);
            let step = (right - left) / (shares.len().max(2) - 1) as f32;
            let place = |(i, share): (usize, &f32)| point(left + step * i as f32, foot + (top - foot) * share);
            let points: Vec<Point> = shares.iter().enumerate().map(place).collect();
            let line = curve(&points);
            wash(c, &line, c.size.h, ink, (BANDS, WASH));
            c.polyline(&line, STROKE, ink);
            if let Some(&last) = line.last() {
                marker(c, last, DOT, ink, behind);
            }
        })
        .h(HEIGHT)
    }
}

impl Theme {
    /// A line of what was, which goes on in dots to what is expected: `values` in even steps, of which the one at `now` is
    /// the last that is known. A large dot marks it, and a small ring the end. It begins at the very edge of its box, to
    /// lie across the whole width of a page under the number that it explains. It has no axis, as
    /// [`Theme::sparkline`], and bends to other values when you set its [`Value`]. It is as wide as its parent and 120 px
    /// high. Give it an `access_label` with what it shows.
    pub fn forecast_line(&self, values: impl Into<Value<Vec<f32>>>, now: usize) -> El {
        let plot = Plot::new(values.into(), between);
        let (moving, ink, behind, ground) = (plot.moving(), self.accent, self.surface, self.background);
        plot.el(move |c: &mut Canvas| {
            let shares = moving.get().now();
            let (right, top, foot) = (c.size.w - 2. * NOW, 2. * NOW, c.size.h - 3. * NOW);
            let step = right / (shares.len().max(2) - 1) as f32;
            let place = |(i, share): (usize, &f32)| point(step * i as f32, foot + (top - foot) * share);
            let points: Vec<Point> = shares.iter().enumerate().map(place).collect();
            let Some(&here) = points.get(now).or(points.last()) else { return };
            let (was, comes): (Vec<Point>, Vec<Point>) = {
                let line = curve(&points);
                (
                    line.iter().copied().filter(|p| p.x <= here.x).collect(),
                    line.into_iter().filter(|p| p.x >= here.x).collect(),
                )
            };
            wash(c, &was, c.size.h, ink, (FINE, STRONG));
            c.polyline(&was, 3., ink);
            dotted(c, &comes, ink);
            if let Some(&end) = points.last().filter(|end| end.x > here.x) {
                dot(c, end, NOW - 2., ink);
                dot(c, end, NOW - 4.5, ground);
            }
            dot(c, here, NOW, behind);
            dot(c, here, NOW - 2.5, ink);
        })
        .h(120.)
    }
}

/// Dots along `line`, one each `BETWEEN` px of its length.
fn dotted(c: &mut Canvas, line: &[Point], color: Color) {
    let mut left = BETWEEN;
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let long = (b.x - a.x).hypot(b.y - a.y);
        while left <= long {
            let t = left / long;
            dot(c, point(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t), 1.5, color);
            left += BETWEEN;
        }
        left -= long;
    }
}

#[cfg(test)]
mod tests {
    use organza::{Point, point};

    use super::{between, curve};

    #[test]
    fn values_lie_between_the_foot_and_the_top() {
        assert_eq!(between(&[2., 4., 3.]), [0., 1., 0.5]);
        assert_eq!(between(&[7., 7.]), [0.5, 0.5]);
        assert_eq!(between(&[1., f32::NAN, 3.]), [0., 0., 1.]);
        assert!(between(&[]).is_empty());
    }

    #[test]
    fn a_curve_goes_through_its_points_and_not_past_them() {
        let heights = [3., 9., 9., 1., 4., 40., 0.];
        let points: Vec<Point> = heights.iter().enumerate().map(|(i, &y)| point(i as f32 * 10., y)).collect();
        let line = curve(&points);
        for p in &points {
            assert!(line.iter().any(|q| (q.x - p.x).abs() < 1e-3 && (q.y - p.y).abs() < 1e-3), "{p:?}");
        }
        for q in &line {
            let i = ((q.x / 10.) as usize).min(points.len() - 2);
            let (a, b) = (heights[i].min(heights[i + 1]), heights[i].max(heights[i + 1]));
            assert!(q.y >= a - 1e-3 && q.y <= b + 1e-3, "{q:?}");
        }
    }
}
