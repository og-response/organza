//! Columns of dots, for how much there was on each day of a few weeks.

use std::ops::Range;

use organza::{Canvas, El, point};

use super::dot;
use super::spark::Plot;
use crate::{Theme, Value};

/// The height of the columns that the app does not size.
const HEIGHT: f32 = 72.;
/// The largest space from one dot to the next, and the radius of a dot as a share of it.
const PITCH: f32 = 7.;
const RADIUS: f32 = 0.31;

/// `values` from 0 to 1 for the most of them. One below zero, or that is not finite, is 0.
fn from_zero(values: &[f32]) -> Vec<f32> {
    let real = |v: f32| if v.is_finite() { v.max(0.) } else { 0. };
    let most = values.iter().fold(0., |most: f32, &v| most.max(real(v)));
    values.iter().map(|&v| if most > 0. { real(v) / most } else { 0. }).collect()
}

impl Theme {
    /// Columns of dots, one for each of `values`: the more dots, the larger the value. Those in `marked` have the accent
    /// colour, such as the days of this week, and the others are pale. Every column has one dot at least. Give it a
    /// [`Value`] and set that for other values: dots come and go from the top. It is as wide as its parent and 72 px
    /// high. Give it an `access_label` with what it shows.
    pub fn dot_columns(&self, values: impl Into<Value<Vec<f32>>>, marked: Range<usize>) -> El {
        let plot = Plot::new(values.into(), from_zero);
        let (moving, strong, pale) = (plot.moving(), self.accent, self.muted.lerp(self.surface, 0.6));
        plot.el(move |c: &mut Canvas| {
            let shares = moving.get().now();
            let wide = c.size.w / shares.len().max(1) as f32;
            let rows = (c.size.h / wide.min(PITCH)).floor().max(1.);
            let (pitch, radius) = (c.size.h / rows, wide.min(PITCH) * RADIUS);
            for (column, share) in shares.iter().enumerate() {
                let x = (column as f32 + 0.5) * wide;
                let count = 1. + (share * (rows - 1.)).round();
                let ink = if marked.contains(&column) { strong } else { pale };
                for row in 0..count as usize {
                    dot(c, point(x, c.size.h - (row as f32 + 0.5) * pitch), radius, ink);
                }
            }
        })
        .h(HEIGHT)
    }
}

#[cfg(test)]
mod tests {
    use super::from_zero;

    #[test]
    fn a_column_is_a_share_of_the_highest_one() {
        assert_eq!(from_zero(&[1., 4., -2., f32::NAN]), [0.25, 1., 0., 0.]);
        assert_eq!(from_zero(&[0., 0.]), [0., 0.]);
    }
}
