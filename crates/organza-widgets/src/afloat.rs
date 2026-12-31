//! A node that lies where it is told to in its parent, and goes there on its own: a tile of a grid, an event of a week.

use std::cell::Cell;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{Point, Rect, Shadow, Slot, Transform, Ui, point};

use crate::effects::follow::Spring;

/// How fast it moves, in radians a second.
const QUICK: f32 = 18.;
/// How fast it comes to be seen.
const COMES: f32 = 14.;

/// Where it is drawn, how large, how far it is lifted and how much of it shows.
#[derive(Clone, Copy, Default)]
struct Look {
    x: Spring,
    y: Spring,
    w: Spring,
    h: Spring,
    lift: Spring,
    seen: Spring,
}

/// Which parts of it a hand holds, so that they do not go home.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Held {
    place: bool,
    size: bool,
}

#[derive(Default)]
pub(crate) struct Afloat {
    pub node: Slot,
    /// Its place in the parent. What it is away from that is drawn alone, without a layout.
    home: Cell<Option<Rect>>,
    look: Cell<Look>,
    held: Cell<Held>,
    drawn: Cell<Option<(Point, f32, f32)>>,
    /// The size that the node has.
    size: Cell<(f32, f32)>,
}

impl Afloat {
    pub fn home(&self) -> Option<Rect> {
        self.home.get()
    }

    fn change(&self, f: impl FnOnce(&mut Look)) {
        let mut look = self.look.get();
        f(&mut look);
        self.look.set(look);
    }

    /// Gives it a place, to which it goes on its own. The first one it has at once.
    pub fn aim(&self, ui: &mut Ui, home: Rect, at_once: bool) {
        let (had, held) = (self.home.replace(Some(home)), self.held.get());
        self.change(|look| {
            if !held.place {
                (look.x.aim, look.y.aim) = (home.x, home.y);
            }
            if !held.size {
                (look.w.aim, look.h.aim) = (home.w, home.h);
            }
            look.seen.aim = 1.;
            if at_once || had.is_none() {
                [&mut look.x, &mut look.y, &mut look.w, &mut look.h, &mut look.seen].into_iter().for_each(Spring::jump);
            }
        });
        if had.is_none_or(|had| (had.x, had.y) != (home.x, home.y))
            && let Some(node) = self.node.get()
        {
            ui.set_style(node, |s| {
                s.inset.left = LengthPercentageAuto::Length(home.x);
                s.inset.top = LengthPercentageAuto::Length(home.y);
            });
        }
    }

    /// Has it come softly to the place that it has just been given, from so far beside it.
    pub fn come_from(&self, beside: f32) {
        self.change(|look| {
            look.x.now += beside;
            look.seen = Spring::from(0., 1.);
        });
    }

    /// Lifts it, or lets it sink.
    pub fn lift(&self, is_lifted: bool) {
        self.change(|look| look.lift.aim = f32::from(is_lifted));
    }

    /// Holds it at this place.
    pub fn hold_at(&self, p: Point) {
        self.held.set(Held { place: true, ..self.held.get() });
        self.change(|look| (look.x, look.y) = (Spring::at(p.x), Spring::at(p.y)));
    }

    /// Holds it at this size.
    pub fn hold_size(&self, w: f32, h: f32) {
        self.held.set(Held { size: true, ..self.held.get() });
        self.change(|look| (look.w, look.h) = (Spring::at(w), Spring::at(h)));
    }

    /// Lets it go. It sinks, and goes to its place when that is given the next time.
    pub fn let_go(&self) {
        self.held.set(Held::default());
        self.lift(false);
    }

    /// Moves it on by `secs`, or to its place at once. Returns whether it rests.
    pub fn step(&self, ui: &mut Ui, secs: Option<f32>, shadow: impl Fn(f32) -> Shadow) -> bool {
        let (Some(home), Some(node)) = (self.home.get(), self.node.get()) else { return true };
        let mut look = self.look.get();
        let mut rests = true;
        let Look { x, y, w, h, lift, seen } = &mut look;
        for (spring, quick, calm, near) in [
            (x, QUICK, 0.86, 0.1),
            (y, QUICK, 0.86, 0.1),
            (w, QUICK, 0.86, 0.1),
            (h, QUICK, 0.86, 0.1),
            (lift, QUICK, 0.86, 0.004),
            (seen, COMES, 1., 0.004),
        ] {
            match secs {
                Some(secs) => spring.step(secs, quick, calm),
                None => spring.jump(),
            }
            rests &= spring.rests(near);
        }
        self.look.set(look);
        // Steps of half a pixel are enough for the size, which takes a layout.
        let size = (half(look.w.now), half(look.h.now));
        if self.size.replace(size) != size {
            ui.set_style(node, |s| {
                (s.size.width, s.size.height) = (Dimension::Length(size.0), Dimension::Length(size.1));
            });
        }
        let away = point(look.x.now - home.x, look.y.now - home.y);
        let (lift, seen) = (look.lift.now.max(0.), look.seen.now.clamp(0., 1.));
        if self.drawn.replace(Some((away, lift, seen))) != Some((away, lift, seen)) {
            ui.set_paint(node, |p| {
                (p.transform, p.opacity) = (Transform { translate: away, ..Transform::default() }, seen);
                p.shadows = shadow(lift).into();
            });
            // The lifted one is over those that make room for it.
            ui.set_z_index(node, i16::from(lift > 0.01) * 2 + i16::from(away != Point::default()));
        }
        rests
    }

    /// Goes on from where `was` is, which had the same node, or stood for the same thing.
    pub fn take(&self, was: &Afloat) {
        self.home.set(was.home.get());
        self.look.set(was.look.get());
        self.held.set(was.held.get());
        self.size.set(was.size.get());
    }

    /// Gives the node its look anew at the next step, as after a redraw has set it to that of its description.
    pub fn draw_again(&self) {
        self.drawn.set(None);
        self.size.set((-1., -1.));
    }
}

fn half(length: f32) -> f32 {
    (length * 2.).round() / 2.
}
