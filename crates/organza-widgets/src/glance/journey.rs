//! A way from one place to another, with a mark that is on it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::style::LengthPercentageAuto;
use organza::{AccessValue, Canvas, El, Lasting, Local, NodeId, Point, Role, Slot, Ui, canvas, div, point};

use super::moving::{GLIDE, Moving};
use super::{dot, unit};
use crate::value::Show;
use crate::{Theme, Value};

/// The height of a way, the space above its highest point and at its ends, and the radius of the places there.
const HEIGHT: f32 = 56.;
const TOP: f32 = 14.;
const SIDE: f32 = 8.;
const PLACE: f32 = 4.;
/// The strokes that a way is drawn with, the width of one, and the side of the box around the mark.
const PIECES: usize = 48;
const STROKE: f32 = 2.;
const MARK: f32 = 28.;

/// How far from the top the way is at the share `t` of its length. It rises to the middle and falls again.
fn height(t: f32) -> f32 {
    let foot = HEIGHT - SIDE;
    TOP + (foot - TOP) * (2. * t - 1.).powi(2)
}

fn place(t: f32, width: f32) -> Point {
    point(SIDE + (width - 2. * SIDE) * t, height(t))
}

/// How the way leans at `t`, in degrees clockwise.
fn lean(t: f32, width: f32) -> f32 {
    let fall = 4. * (2. * t - 1.) * (HEIGHT - SIDE - TOP);
    fall.atan2((width - 2. * SIDE).max(1.)).to_degrees()
}

/// The state of a way.
struct Journey {
    value: Value<f32>,
    root: Slot,
    face: Slot,
    mark: Slot,
    moving: Local<Rc<Moving>>,
    /// The width that the mark was turned for.
    width: Cell<f32>,
}

/// Puts the mark at the share `t`.
fn put(ui: &mut Ui, mark: NodeId, t: f32, width: f32) {
    ui.set_style(mark, |s| s.inset.left = LengthPercentageAuto::Percent(t));
    ui.set_paint(mark, |p| {
        p.transform.translate.y = height(t);
        p.transform.rotate = lean(t, width);
    });
}

impl Lasting for Journey {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.value.go_on(ui, self, &next.value, false);
        // The description puts the mark where it was at first.
        if let Some(mark) = self.mark.get() {
            put(ui, mark, self.moving.get().first(), self.width.get());
        }
    }
}

impl Show<f32> for Journey {
    fn show(&self, ui: &mut Ui, value: f32) {
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.value = AccessValue::Number { now: value, min: 0., max: 1. });
        }
        let (mark, width) = (self.mark.clone(), self.width.get());
        // A small step is part of a movement by the app.
        let moving = self.moving.get();
        let is_step = (value - moving.first()).abs() < 0.02 && moving.rests();
        moving.go_with(ui, &self.face, vec![value], if is_step { Duration::ZERO } else { GLIDE }, move |ui, now| {
            if let Some(mark) = mark.get() {
                put(ui, mark, now[0], width);
            }
        });
    }
}

impl Theme {
    /// A way in a bow from one place to another, with `mark` on it as far as `value` says, from 0 to 1: a flight, a
    /// delivery or a ride. What lies behind the mark is a line in the accent colour, and what lies ahead is dashed. The mark
    /// leans with the way, so an icon should look to the right. Give it a [`Value`] and set that: the mark goes on along
    /// the way. It is as wide as its parent and 56 px high, and the names of the places are left to the app. Give it an
    /// `access_label`.
    pub fn journey(&self, value: impl Into<Value<f32>>, mark: impl Into<El>) -> El {
        let value = value.into().cleaned(unit);
        let at = value.get();
        let moving = Moving::new(vec![at]);
        let journey = Rc::new(Journey {
            value,
            root: Slot::default(),
            face: Slot::default(),
            mark: Slot::default(),
            moving: moving.clone(),
            width: Cell::new(0.),
        });
        journey.value.shown_by(&journey);
        let shared = Local::of(&journey);
        let (line, rest) = (self.accent, self.muted.lerp(self.surface, 0.4));
        let drawn = moving.clone();
        let face = canvas(move |c: &mut Canvas| {
            let (at, width) = (drawn.get().first(), c.size.w);
            let points = |from: f32, to: f32| {
                (0..=PIECES)
                    .map(move |i| place(from + (to - from) * i as f32 / PIECES as f32, width))
                    .collect::<Vec<_>>()
            };
            // Every second piece of the way ahead, from its end on, so that the dashes stand still.
            for pair in points(0., 1.).chunks(2) {
                if let &[a, b] = pair {
                    let (a, b) = (a, point((a.x + b.x) / 2., (a.y + b.y) / 2.));
                    if a.x > place(at, width).x {
                        c.line(a, b, STROKE, rest);
                    }
                }
            }
            if at > 0. {
                c.polyline(&points(0., at), STROKE, line);
            }
            for (t, ink) in [(0., line), (1., rest)] {
                dot(c, place(t, width), PLACE, ink);
            }
        });
        let face = face.slot(&journey.face).access_hidden().absolute().left(0.).top(0.).size_full();
        let mark = div()
            .slot(&journey.mark)
            .access_hidden()
            .absolute()
            .top(-MARK / 2.)
            .size(MARK)
            .flex_row()
            .items_center()
            .justify_center()
            .text_color(self.accent)
            .translate(0., height(at))
            .style(|s| {
                s.margin.left = LengthPercentageAuto::Length(-MARK / 2.);
                s.inset.left = LengthPercentageAuto::Percent(at);
            })
            .child(mark);
        // It has the width of the way, without the room at its ends. It tells when that changes.
        let track = div().absolute().left(SIDE).right(SIDE).top(0.).h(HEIGHT).child(mark);
        let sized = shared.clone();
        div()
            .local(&moving)
            .local(&shared)
            .slot(&journey.root)
            .role(Role::Progress)
            .access_value(AccessValue::Number { now: at, min: 0., max: 1. })
            .relative()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .h(HEIGHT)
            .child(face)
            .child(track)
            .child(super::on_width(move |ui, width| {
                let journey = sized.get();
                if let Some(mark) = journey.mark.get().filter(|_| journey.width.replace(width) != width) {
                    put(ui, mark, journey.moving.get().first(), width);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_starts_and_ends_at_the_foot_and_leans_up_and_down() {
        assert_eq!((height(0.), height(0.5), height(1.)), (HEIGHT - SIDE, TOP, HEIGHT - SIDE));
        assert!(lean(0.1, 200.) < 0. && lean(0.5, 200.) == 0. && lean(0.9, 200.) > 0.);
    }
}
