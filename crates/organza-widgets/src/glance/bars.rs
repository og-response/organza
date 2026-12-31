//! A few bars with names, of which one is picked.

use std::cell::Cell;
use std::rc::Rc;

use organza::{Canvas, Corners, Cursor, El, Lasting, Local, Rect, Role, Slot, Ui, canvas, div, text};

use super::moving::{GLIDE, Moving};
use crate::choice::Choice;
use crate::value::Given;
use crate::{Theme, Value};

/// The height of the bars, the largest width of one, the space between two, and the least height.
const HEIGHT: f32 = 96.;
const WIDE: f32 = 32.;
const GAP: f32 = 8.;
const LOW: f32 = 6.;
/// The size of the names as a share of the theme's text, and the height of a line of them.
const SMALL: f32 = 0.8;
const LINE: f32 = 24.;

/// What the bars are drawn from.
struct Bars {
    shares: Given<Vec<f32>>,
    lit: Cell<usize>,
    face: Slot,
    moving: Local<Rc<Moving>>,
}

/// How high each bar is, and then how much each is lit.
fn drawn(shares: &[f32], lit: usize) -> Vec<f32> {
    shares.iter().copied().chain((0..shares.len()).map(|i| f32::from(u8::from(i == lit)))).collect()
}

impl Bars {
    fn go(&self, ui: &mut Ui) {
        let (moving, to) = (self.moving.get(), drawn(&self.shares.get(), self.lit.get()));
        // Other bars than before do not come from these.
        let time = if moving.now().len() == to.len() { GLIDE } else { std::time::Duration::ZERO };
        moving.go(ui, &self.face, to, time);
    }
}

impl Lasting for Bars {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        if self.shares.go_on(&next.shares) {
            self.go(ui);
        }
    }
}

impl Theme {
    /// A few bars side by side with a name under each, such as the days of a week, of which the `chosen` one has the
    /// accent colour. The highest has the full height. A press on another picks it and calls `on_change` with its index,
    /// for the page to show its amount in words. Tab stops at the picked one, and the arrow keys, Home and End pick
    /// another. With a `chosen` past the end none is picked. A screen reader says the names: give it the amounts in
    /// them, or an `access_label`. It is as wide as its parent and 120 px high. For values over an axis use
    /// [`Theme::chart`].
    pub fn pick_bars(
        &self,
        bars: &[(&str, f32)],
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let (count, held) = (bars.len(), chosen.into());
        let real = |v: f32| if v.is_finite() { v.max(0.) } else { 0. };
        let most = bars.iter().fold(0., |most: f32, bar| most.max(real(bar.1)));
        let shares: Vec<f32> = bars.iter().map(|bar| if most > 0. { real(bar.1) / most } else { 0. }).collect();
        let moving = Moving::new(drawn(&shares, held.get()));
        let state = Rc::new(Bars {
            shares: Given::new(shares),
            lit: Cell::new(held.get()),
            face: Slot::default(),
            moving: moving.clone(),
        });
        let shared = Local::of(&state);
        let labels: Vec<Slot> = bars.iter().map(|_| Slot::default()).collect();
        let (ink, faint, rest, lit) = (self.text, self.muted, self.pressed, self.accent);
        let now = held.get();
        let draw = {
            let (shared, labels) = (shared.clone(), labels.clone());
            move |ui: &mut Ui, index: usize, on: bool| {
                if let Some(label) = labels[index].get() {
                    ui.set_text_color(label, if on { ink } else { faint });
                }
                let bars = shared.get();
                match on {
                    true => bars.lit.set(index),
                    false if bars.lit.get() == index => bars.lit.set(usize::MAX),
                    false => {}
                }
                bars.go(ui);
            }
        };
        let choice = Choice::new(self, count, held, draw, on_change);
        let painted = moving.clone();
        let paint = move |c: &mut Canvas| {
            let now = painted.get().now();
            let count = now.len() / 2;
            let place = (c.size.w + GAP) / count.max(1) as f32;
            for i in 0..count {
                let wide = (place - GAP).clamp(1., WIDE);
                let high = LOW + (c.size.h - LOW) * now[i];
                let shape = Rect::new(i as f32 * place + (place - GAP - wide) / 2., c.size.h - high, wide, high);
                c.rounded_rect(shape, Corners::all(wide * 0.28), rest.lerp(lit, now[count + i]));
            }
        };
        let face = canvas(paint).slot(&state.face).access_hidden().absolute().left(0.).right(0.).top(0.).h(HEIGHT);
        let items = bars.iter().enumerate().map(|(i, (name, _))| {
            let name = text(*name)
                .slot(&labels[i])
                .truncate()
                .min_w_0()
                .text_size(self.text_size * SMALL)
                .line_height(LINE)
                .text_color(if i == now { ink } else { faint });
            let item = div()
                .cursor(Cursor::Pointer)
                .flex_1()
                .min_w_0()
                .pt(HEIGHT)
                .flex_col()
                .items_center()
                .rounded(self.radius)
                .focus_ring(self.focus, 2., 2.);
            choice.item(i, Role::RadioButton, item.child(name))
        });
        let row = div().relative().flex_row().gap(GAP).child(face).children(items);
        let el = div().local(&moving).local(&shared).role(Role::RadioGroup).w_full().min_w_0().flex_shrink_0();
        choice.root(choice.row(el.child(row)))
    }
}
