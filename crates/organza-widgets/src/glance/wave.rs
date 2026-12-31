//! The wave of a sound, with the place where it plays.

use organza::{Canvas, Corners, El, Rect, Ui, canvas};

use super::grip::{Gauge, Reach};
use super::unit;
use crate::{Theme, Value};

/// The height of a wave, and the width of a bar and of the space after it.
const HEIGHT: f32 = 36.;
const BAR: f32 = 3.;
const GAP: f32 = 2.;

/// The loudest of `levels` in the part `from` to `to` of them, both from 0 to 1. So no peak is lost in a narrow wave.
fn loudest(levels: &[f32], from: f32, to: f32) -> f32 {
    let count = levels.len();
    let first = ((from * count as f32) as usize).min(count.saturating_sub(1));
    let last = ((to * count as f32).ceil() as usize).clamp(first, count);
    levels[first..last.max(first + 1).min(count)].iter().fold(0., |most: f32, &level| most.max(unit(level)))
}

impl Theme {
    /// The wave of a sound as a row of bars, for a voice message or a player. `levels` say how loud it is from its start
    /// to its end, each from 0 to 1, as many as you like. `place` is how much of it has played, from 0 to 1: the bars
    /// before it have the accent colour. A press or a drag goes to another place, as the arrow keys, Home and End do,
    /// and calls `on_change` with it. Give it a [`Value`] and set that while the sound plays. It is as wide as its parent
    /// and 36 px high. Give it an `access_label`.
    pub fn waveform(
        &self,
        levels: impl IntoIterator<Item = f32>,
        place: impl Into<Value<f32>>,
        on_change: impl FnMut(&mut Ui, f32) + 'static,
    ) -> El {
        let levels: Vec<f32> = levels.into_iter().collect();
        let gauge = Gauge::new(place.into(), Reach::UNIT, |p, size, _| (size.w > 0.).then_some(p.x / size.w));
        let (moving, played, rest) = (gauge.moving.clone(), self.accent, self.muted.lerp(self.surface, 0.55));
        let face = canvas(move |c: &mut Canvas| {
            let count = ((c.size.w + GAP) / (BAR + GAP)).floor().max(1.);
            // The bars fill the width to its end.
            let pitch = (c.size.w + GAP) / count;
            let at = moving.get().first() * count;
            for bar in 0..count as usize {
                let i = bar as f32;
                let loud = if levels.is_empty() { 0. } else { loudest(&levels, i / count, (i + 1.) / count) };
                // The bar that plays just now stands up a little.
                let up = (1. - (i + 0.5 - at).abs() / 2.).max(0.) * f32::from(u8::from(at > 0. && at < count));
                let high = (loud * (c.size.h - BAR) * (0.86 + 0.14 * up) + BAR).min(c.size.h);
                let shape = Rect::new(i * pitch, (c.size.h - high) / 2., BAR, high);
                c.rounded_rect(shape, Corners::all(BAR / 2.), rest.lerp(played, (at - i).clamp(0., 1.)));
            }
        });
        gauge.set_by_hand(self, face, on_change).w_full().min_w_0().h(HEIGHT).rounded(4.)
    }
}

#[cfg(test)]
mod tests {
    use super::loudest;

    #[test]
    fn a_bar_is_as_high_as_the_loudest_level_it_stands_for() {
        let levels = [0.1, 0.9, 0.2, f32::NAN, 0.3, 7.];
        assert_eq!(loudest(&levels, 0., 0.5), 0.9);
        assert_eq!(loudest(&levels, 0.5, 0.8), 0.3);
        assert_eq!(loudest(&levels, 0.99, 1.), 1.);
        assert_eq!(loudest(&[0.4], 0.7, 0.71), 0.4, "fewer levels than bars");
    }
}
