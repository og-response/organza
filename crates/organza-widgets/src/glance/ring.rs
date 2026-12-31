//! A ring that fills as something comes to its end.

use std::f32::consts::TAU;

use organza::{Canvas, Color, El, Role, canvas, point};

use super::dot;
use super::grip::{Gauge, Reach};
use crate::{Theme, Value};

/// The side of a ring that the app does not size, and the width of its band as a share of it.
const SIDE: f32 = 96.;
const BAND: f32 = 0.085;

/// Strokes the share `share` of a circle from its top on, with round ends.
fn band(c: &mut Canvas, share: f32, width: f32, color: Color) {
    let (middle, radius) = (point(c.size.w / 2., c.size.h / 2.), (c.size.w.min(c.size.h) - width) / 2.);
    if radius <= 0. || share <= 0. {
        return;
    }
    c.arc(middle, radius, 0., share * TAU, width, color);
    if share < 1. {
        for angle in [0., share * TAU] {
            dot(c, point(middle.x + angle.sin() * radius, middle.y - angle.cos() * radius), width / 2., color);
        }
    }
}

impl Theme {
    /// A ring that is filled as far as `value` says, from 0 to 1, in the accent colour. What you chain with `child`
    /// stands in its middle, such as a [`Theme::rolling_number`] with the percent. Give it a [`Value`] and set that:
    /// the ring turns to the new one. It is 96 px wide; chain `size` for another. Give it an `access_label` with what it
    /// measures.
    pub fn progress_ring(&self, value: impl Into<Value<f32>>) -> El {
        let gauge = Gauge::new(value.into(), Reach::UNIT, |_, _, _| None);
        let (moving, full, rest) = (gauge.moving.clone(), self.accent, self.border.lerp(self.surface, 0.4));
        let face = canvas(move |c: &mut Canvas| {
            let width = c.size.w.min(c.size.h) * BAND;
            band(c, 1., width, rest);
            band(c, moving.get().first(), width, full);
        });
        gauge.el(Role::Progress, face).flex_row().items_center().justify_center().size(SIDE)
    }
}
