//! A tall level with an icon, for the volume or the light.

use organza::{Canvas, Corners, El, IconId, Rect, Ui, canvas, icon};

use super::grip::{Gauge, Reach};
use crate::{Theme, Value};

/// The size of a level, the space between its fill and its edge, and the side of its icon.
const WIDTH: f32 = 56.;
const HEIGHT: f32 = 148.;
const INSET: f32 = 5.;
const ICON: f32 = 20.;

impl Theme {
    /// A tall level that is filled from its foot as far as `value` says, from 0 to 1, with `picture` in the fill: for the
    /// volume or the light, where a thumb takes it. A press puts it there and a drag goes on from it, the arrow keys move
    /// it by 0.05, and Home and End go to the ends. `on_change` is called when the user changes it. Give it a [`Value`] to
    /// read and set it from outside, and an `access_label` with what it sets. It is 56 by 148 px; chain `w` and `h` for
    /// another size. For one that lies in a form use [`Theme::slider`].
    pub fn level(
        &self,
        picture: IconId,
        value: impl Into<Value<f32>>,
        on_change: impl FnMut(&mut Ui, f32) + 'static,
    ) -> El {
        let gauge = Gauge::new(value.into(), Reach::UNIT, |p, size, _| {
            // The fill is as high as wide at 0, so that the icon has its place in it.
            let (foot, room) = (size.h - size.w / 2., size.h - size.w);
            (room > 0.).then_some((foot - p.y) / room)
        });
        let (moving, fill) = (gauge.moving.clone(), self.accent);
        let face = canvas(move |c: &mut Canvas| {
            let (w, h) = (c.size.w - 2. * INSET, c.size.h - 2. * INSET);
            let high = w + (h - w).max(0.) * moving.get().first();
            let foot = c.size.h - INSET;
            c.rounded_rect(Rect::new(INSET, foot - high, w, high), Corners::all(w / 2.), fill);
        });
        gauge
            .set_by_hand(self, face, on_change)
            .flex_col()
            .items_center()
            .justify_end()
            .w(WIDTH)
            .h(HEIGHT)
            .pb((WIDTH - ICON) / 2.)
            .rounded_full()
            .bg(self.pressed)
            .child(icon(picture).size(ICON).text_color(self.on_accent))
    }
}
