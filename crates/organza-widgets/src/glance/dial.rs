//! A dial: a value on a scale that goes round, set by turning it.

use std::f32::consts::TAU;
use std::ops::RangeInclusive;

use organza::{Canvas, El, Point, Size, Ui, canvas, point};

use super::grip::{Gauge, Reach};
use crate::{Theme, Value};

/// The side of a dial that the app does not size.
const SIDE: f32 = 168.;
/// The part of the circle that the scale takes. What is left is open at the bottom.
const SWEEP: f32 = 0.75;
/// The lines of the scale.
const LINES: usize = 61;
/// The length of a line, how much longer that at the value is, and the width of one, for a dial of [`SIDE`].
const LONG: f32 = 9.;
const LONGER: f32 = 9.;
const WIDTH: f32 = 2.;
/// How many lines on each side rise towards the one at the value.
const NEAR: f32 = 2.6;

/// The angle of the share `share` of the scale, clockwise from the top.
fn angle(share: f32) -> f32 {
    (share - 0.5) * SWEEP * TAU
}

/// The share that a hand at `p` turns the dial to, from `now` if it is down already.
fn turned(p: Point, size: Size, now: Option<f32>) -> Option<f32> {
    let (x, y) = (p.x - size.w / 2., p.y - size.h / 2.);
    // Close to the middle a small move is a large turn.
    if x.hypot(y) < size.w.min(size.h) * 0.12 {
        return None;
    }
    let share = (x.atan2(-y) / TAU / SWEEP + 0.5).clamp(0., 1.);
    // A hand that goes on past an end does not come out at the other one.
    Some(now.filter(|now| (share - now).abs() > 0.6).map_or(share, f32::round))
}

impl Theme {
    /// A dial with a scale of lines from the first to the last value of `range`, lit up to `value`. A hand turns it, the
    /// arrow keys move it by `step`, and Home and End go to the ends. The value is always a whole number of steps from
    /// the start of the range, and `on_change` is called when the user makes it another one. For a temperature, a
    /// volume or a timer. What you chain with `child` stands in its middle, such as a [`Theme::rolling_number`]. Give
    /// it a [`Value`] to read and set it from outside, and an `access_label` with what it sets. It is 168 px wide; chain
    /// `size` for another.
    pub fn dial(
        &self,
        value: impl Into<Value<f32>>,
        range: RangeInclusive<f32>,
        step: f32,
        on_change: impl FnMut(&mut Ui, f32) + 'static,
    ) -> El {
        let reach = Reach { least: *range.start(), most: range.end().max(*range.start()), step, stops: true };
        let gauge = Gauge::new(value.into(), reach, turned);
        let (moving, lit, rest) = (gauge.moving.clone(), self.accent, self.border);
        let face = canvas(move |c: &mut Canvas| {
            let (middle, side) = (point(c.size.w / 2., c.size.h / 2.), c.size.w.min(c.size.h));
            let (zoom, at) = (side / SIDE, moving.get().first() * (LINES - 1) as f32);
            let outer = side / 2. - (WIDTH / 2. + 1.) * zoom;
            for line in 0..LINES {
                let away = line as f32 - at;
                let rise = (-(away / NEAR).powi(2)).exp();
                let (sin, cos) = angle(line as f32 / (LINES - 1) as f32).sin_cos();
                let on = |radius: f32| point(middle.x + sin * radius, middle.y - cos * radius);
                // The one at the value is lit as far as the value has come to it.
                let color = rest.lerp(lit, (0.5 - away).clamp(0., 1.));
                c.line(on(outer - (LONG + LONGER * rise) * zoom), on(outer), WIDTH * zoom, color);
            }
        });
        let el = gauge.set_by_hand(self, face, on_change);
        el.flex_col().items_center().justify_center().size(SIDE).rounded_full()
    }
}

#[cfg(test)]
mod tests {
    use organza::{point, size};

    use super::turned;

    #[test]
    fn a_hand_past_an_end_stays_at_that_end() {
        let at = |x, y, now| turned(point(x, y), size(100., 100.), Some(now));
        assert_eq!(at(50., 0., 0.5), Some(0.5));
        assert!(at(100., 50., 0.5).unwrap() > 0.8);
        // At the bottom, left and right of the open part.
        assert_eq!((at(48., 100., 0.1), at(52., 100., 0.1)), (Some(0.), Some(0.)));
        assert_eq!(at(48., 100., 0.95), Some(1.));
        assert_eq!(at(52., 51., 0.3), None, "too close to the middle");
        assert_eq!(turned(point(0., 100.), size(100., 100.), None), Some(0.), "a press goes to any place");
    }
}
