//! What follows the pointer: springs that run while something moves, and no longer.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{Curve, NodeId, Point, Timing, Ui, point};

/// The longest step of a spring, in seconds. A frame that comes later counts as this.
pub(crate) const LONGEST: f32 = 0.05;

/// A value on a spring, which moves to its aim.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Spring {
    pub now: f32,
    pub aim: f32,
    speed: f32,
}

impl Spring {
    pub fn at(value: f32) -> Spring {
        Spring { now: value, aim: value, speed: 0. }
    }

    /// One that sets off from `now` to `aim`.
    pub fn from(now: f32, aim: f32) -> Spring {
        Spring { now, aim, speed: 0. }
    }

    /// Moves on by `secs`. `quick` is how fast it is, in radians a second, and `calm` is 1 without any overshoot.
    pub fn step(&mut self, secs: f32, quick: f32, calm: f32) {
        // Small steps keep it stable at any rate of frames.
        let steps = (secs / 0.004).ceil().max(1.);
        let dt = secs / steps;
        for _ in 0..steps as u32 {
            self.speed += ((self.aim - self.now) * quick * quick - 2. * calm * quick * self.speed) * dt;
            self.now += self.speed * dt;
        }
    }

    /// Whether it has come to rest, to within `near` of its aim. It is then on it.
    pub fn rests(&mut self, near: f32) -> bool {
        let rests = (self.aim - self.now).abs() < near && self.speed.abs() < near * 8.;
        if rests {
            *self = Spring::at(self.aim);
        }
        rests
    }

    /// Gives it a push of `speed` a second.
    pub fn push(&mut self, speed: f32) {
        self.speed += speed;
    }

    /// Has it jump off its aim, which is a floor, where it has fallen through that.
    pub fn bounce(&mut self) {
        if self.now < self.aim {
            (self.now, self.speed) = (2. * self.aim - self.now, self.speed.abs() * 0.5);
        }
    }

    /// Goes to its aim at once.
    pub fn jump(&mut self) {
        *self = Spring::at(self.aim);
    }
}

/// How far back it is looked for the speed of the pointer, and how long the pointer may stand still and still have it.
const LATELY: Duration = Duration::from_millis(80);

/// How fast the pointer goes in a drag, by its last few places.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pace(Option<[(Instant, Point); 2]>);

impl Pace {
    /// Notes that the pointer is at `p` now.
    pub fn note(&mut self, ui: &Ui, p: Point) {
        let now = ui.frame_time();
        let [from, last] = self.0.unwrap_or([(now, p); 2]);
        let from = if now.saturating_duration_since(from.0) > LATELY { last } else { from };
        self.0 = Some([from, (now, p)]);
    }

    /// The speed in logical pixels a second. A pointer that stood still before it let go has none.
    pub fn speed(&self, ui: &Ui) -> Point {
        let Some([from, last]) = self.0 else { return point(0., 0.) };
        let secs = last.0.saturating_duration_since(from.0).as_secs_f32();
        if secs < 0.008 || ui.frame_time().saturating_duration_since(last.0) > LATELY {
            return point(0., 0.);
        }
        point((last.1.x - from.1.x) / secs, (last.1.y - from.1.y) / secs)
    }
}

/// Whether something is on the move, so that what it does next needs no second clock.
#[derive(Clone, Default)]
pub(crate) struct Moves(pub Rc<Cell<bool>>);

/// Calls `step` in each frame with the seconds since the last one, until it says that nothing moves any more. While it
/// runs for `moves` already, that goes on alone. With reduced motion `step` is called once, with `None`: everything goes to
/// its end at once.
pub(crate) fn run(
    ui: &mut Ui,
    id: NodeId,
    moves: &Moves,
    step: impl Fn(&mut Ui, NodeId, Option<f32>) -> bool + 'static,
) {
    if ui.reduced_motion() {
        moves.0.set(false);
        ui.stop_own_animation(id);
        step(ui, id, None);
        return;
    }
    if moves.0.replace(true) {
        return;
    }
    let (moves, last) = (moves.clone(), Cell::new(None::<f32>));
    // The place in a loop of a second tells how long it is since the last frame.
    ui.animate_own_loop(id, Timing::ease(Duration::from_secs(1), Curve::Linear), move |ui, id, t| {
        let since = last.replace(Some(t)).map_or(0., |last| (t - last).rem_euclid(1.).min(LONGEST));
        if !step(ui, id, (!ui.reduced_motion()).then_some(since)) {
            moves.0.set(false);
            ui.stop_own_animation(id);
        }
    });
}
