//! Timings for changes of paint, and timed animations: curves, springs, the
//! transition a node runs, and the calls an animation makes each frame.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use crate::color::Color;
use crate::geom::Point;
use crate::order::sort_by_key;
use crate::tree::{NodeId, Paint, Ui};

/// A spring ends when what is left to move is this fraction of its move.
const SETTLED: f32 = 1e-4;

/// The shape of an eased change, from 0 at its start to 1 at its end.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Curve {
    /// Constant speed.
    Linear,
    /// Starts slowly: the cube of the time.
    In,
    /// Ends slowly: `1 - (1 - t)^3`. The default.
    #[default]
    Out,
    /// Starts and ends slowly: a cubic that is symmetric about the middle.
    InOut,
    /// A CSS `cubic-bezier` through the control points `(x1, y1)` and `(x2, y2)`.
    /// `x1` and `x2` are kept between 0 and 1. `y` may leave that range, so the curve overshoots.
    Bezier(f32, f32, f32, f32),
}

impl Curve {
    /// The value of the curve at `t`, where `t` runs from 0 to 1.
    pub(crate) fn at(self, t: f32) -> f32 {
        match self {
            Curve::Linear => t,
            Curve::In => t * t * t,
            Curve::Out => 1. - (1. - t).powi(3),
            Curve::InOut if t < 0.5 => 4. * t * t * t,
            Curve::InOut => 1. - (2. - 2. * t).powi(3) / 2.,
            Curve::Bezier(x1, y1, x2, y2) => bezier(x1, y1, x2, y2, t),
        }
    }
}

/// The value at `t` of the bezier curve whose time, at parameter `s`, is `t`.
/// It is found in f64: where the time curve is flat, f32 rounding moves the parameter far.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    let (x1, x2) = (f64::from(x1.clamp(0., 1.)), f64::from(x2.clamp(0., 1.)));
    let at = |a: f64, b: f64, s: f64| 3. * (1. - s) * (1. - s) * s * a + 3. * (1. - s) * s * s * b + s * s * s;
    // Time rises with the parameter, so bisection finds the parameter of `t`.
    let (mut lo, mut hi) = (0f64, 1f64);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.;
        if at(x1, x2, mid) < f64::from(t) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(f64::from(y1), f64::from(y2), (lo + hi) / 2.) as f32
}

/// How a change of paint runs: an ease over a duration, or a spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Timing {
    /// Runs over `duration` on `curve`.
    Ease {
        /// How long the change takes.
        duration: Duration,
        /// The shape of the change.
        curve: Curve,
    },
    /// A damped spring. It has no duration: it ends when it has settled.
    Spring {
        /// The period of the undamped spring.
        response: Duration,
        /// How much it overshoots, from 0 (no overshoot) to 0.9 (a lot). Kept in that range.
        bounce: f32,
    },
}

impl Timing {
    /// An ease over `duration` on `curve`.
    pub fn ease(duration: Duration, curve: Curve) -> Self {
        Timing::Ease { duration, curve }
    }

    /// A spring with the period `response` and the given `bounce`. A NaN bounce is 0.
    pub fn spring(response: Duration, bounce: f32) -> Self {
        Timing::Spring { response, bounce }
    }

    /// How long the change takes. A spring takes as long as it needs to
    /// settle. Zero means the change ends at once.
    pub(crate) fn span(self) -> Duration {
        match self {
            Timing::Ease { duration, .. } => duration,
            Timing::Spring { response, .. } if response.is_zero() => Duration::ZERO,
            Timing::Spring { response, bounce } => {
                Duration::try_from_secs_f32(Spring::of(response, bounce).settle()).unwrap_or(Duration::MAX)
            }
        }
    }

    /// [`Self::span`] in seconds.
    pub(crate) fn length(self) -> f32 {
        self.span().as_secs_f32()
    }

    /// How far along the change is `secs` seconds after its start: 0 at the
    /// start and 1 at the end. A spring may pass 1 before it settles.
    pub(crate) fn position(self, secs: f32) -> f32 {
        if self.span().is_zero() {
            return 1.;
        }
        match self {
            Timing::Ease { duration, curve } => curve.at((secs / duration.as_secs_f32()).clamp(0., 1.)),
            Timing::Spring { response, bounce } => 1. - Spring::of(response, bounce).basis(secs).0,
        }
    }
}

impl From<Duration> for Timing {
    /// An ease over the duration on [`Curve::Out`].
    fn from(duration: Duration) -> Self {
        Timing::ease(duration, Curve::Out)
    }
}

/// A damped spring: the damping ratio and the undamped angular frequency.
#[derive(Clone, Copy)]
struct Spring {
    zeta: f32,
    omega: f32,
}

impl Spring {
    fn of(response: Duration, bounce: f32) -> Spring {
        let bounce = if bounce.is_nan() { 0. } else { bounce.clamp(0., 0.9) };
        Spring { zeta: 1. - bounce, omega: TAU / response.as_secs_f32() }
    }

    /// The frequency of the damped oscillation, for a damping ratio below 1.
    fn damped(self) -> f32 {
        self.omega * (1. - self.zeta * self.zeta).sqrt()
    }

    /// The two solutions of the spring equation at `t` seconds. `a` starts at
    /// 1 with no speed and `b` at 0 with speed 1. A spring from `d` with speed
    /// `v` is `d * a + v * b` away from its target.
    fn basis(self, t: f32) -> (f32, f32) {
        let (zeta, w) = (self.zeta, self.omega);
        if zeta >= 1. {
            let e = (-w * t).exp();
            return ((1. + w * t) * e, t * e);
        }
        let wd = self.damped();
        let e = (-zeta * w * t).exp();
        let (s, c) = (wd * t).sin_cos();
        (e * (c + zeta * w / wd * s), e * s / wd)
    }

    /// The speeds of the two solutions of [`Self::basis`] at `t` seconds, per second.
    fn slopes(self, t: f32) -> (f32, f32) {
        let (zeta, w) = (self.zeta, self.omega);
        if zeta >= 1. {
            let e = (-w * t).exp();
            return (-w * w * t * e, (1. - w * t) * e);
        }
        let wd = self.damped();
        let e = (-zeta * w * t).exp();
        let (s, c) = (wd * t).sin_cos();
        (-(w * w / wd) * e * s, e * (c - zeta * w / wd * s))
    }

    /// The time after which both solutions stay within [`SETTLED`] of their
    /// move, for any move and any speed a spring carries. The bound is the
    /// envelope of the solutions, so it holds for every later time too.
    fn settle(self) -> f32 {
        let (zeta, w) = (self.zeta, self.omega);
        if zeta >= 1. {
            // With speeds of at most `move * w`, the envelope is (1 + 2u) e^(-u) with u = w t.
            // It falls for u > 1/2, and at u = 13 it is 6.1e-5, under SETTLED: it stays there.
            return 13. / w;
        }
        // The envelope is (k |d| + |v| / wd) e^(-zeta w t) with k = sqrt(1 + c^2),
        // and |d| <= move, |v| <= move * w. Dividing by the move leaves a constant.
        let wd = self.damped();
        let c = zeta * w / wd;
        (((1. + c * c).sqrt() + w / wd) / SETTLED).ln() / (zeta * w)
    }
}

/// The speed of a spring's translation, scale, rotation and opacity, per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Velocity {
    pub opacity: f32,
    pub scale: f32,
    pub translate: Point,
    pub rotate: f32,
    /// Of the two turns of a pose and its distance.
    pub pose: [f32; 3],
}

/// A change of paint in progress: the paint it started from, when its clock
/// started, its timing and the speed a spring carries.
#[derive(Clone, Debug)]
pub(crate) struct Anim {
    pub from: Paint,
    /// When the clock started. None until the node is first drawn.
    pub start: Option<Instant>,
    pub timing: Timing,
    pub velocity: Velocity,
}

/// What a node shows just before its target paint changes.
pub(crate) struct Shown {
    pub paint: Paint,
    pub velocity: Velocity,
    pub target: Paint,
}

impl Anim {
    fn secs(&self, now: Instant) -> f32 {
        self.start.map_or(0., |s| now.saturating_duration_since(s).as_secs_f32())
    }

    /// Whether the change has ended by `now`.
    pub fn finished(&self, now: Instant) -> bool {
        self.secs(now) >= self.timing.length()
    }

    /// The paint shown at `now` on the way to `target`.
    pub fn paint_at(&self, target: &Paint, now: Instant) -> Paint {
        let secs = self.secs(now);
        if secs >= self.timing.length() {
            return target.clone();
        }
        let p = self.timing.position(secs);
        if p == 0. {
            return self.from.clone();
        }
        let mut paint = self.from.lerp(target, p);
        if let Timing::Spring { response, bounce } = self.timing {
            let (a, b) = Spring::of(response, bounce).basis(secs);
            let through = |from: f32, to: f32, speed: f32| to + (from - to) * a + speed * b;
            let (from, v) = (&self.from, self.velocity);
            paint.opacity = through(from.opacity, target.opacity, v.opacity);
            paint.transform.scale = through(from.transform.scale, target.transform.scale, v.scale);
            paint.transform.translate = Point {
                x: through(from.transform.translate.x, target.transform.translate.x, v.translate.x),
                y: through(from.transform.translate.y, target.transform.translate.y, v.translate.y),
            };
            paint.transform.rotate = through(from.transform.rotate, target.transform.rotate, v.rotate);
            paint.pose.turn_x = through(from.pose.turn_x, target.pose.turn_x, v.pose[0]);
            paint.pose.turn_y = through(from.pose.turn_y, target.pose.turn_y, v.pose[1]);
            paint.pose.z = through(from.pose.z, target.pose.z, v.pose[2]);
        }
        paint.clamp_valid();
        paint
    }

    /// The colour at `now` on the way from `from` to `to`.
    pub fn color_at(&self, from: Color, to: Color, now: Instant) -> Color {
        let secs = self.secs(now);
        if secs >= self.timing.length() {
            return to;
        }
        clamp_color(from.lerp(to, self.timing.position(secs)))
    }

    /// The speed of the translation, scale, rotation and opacity at `now`. Zero for an
    /// ease, and once the change has ended.
    pub fn velocity_at(&self, target: &Paint, now: Instant) -> Velocity {
        let secs = self.secs(now);
        let Timing::Spring { response, bounce } = self.timing else { return Velocity::default() };
        if secs >= self.timing.length() {
            return Velocity::default();
        }
        let (da, db) = Spring::of(response, bounce).slopes(secs);
        let rate = |from: f32, to: f32, speed: f32| (from - to) * da + speed * db;
        let (from, v) = (&self.from, self.velocity);
        Velocity {
            opacity: rate(from.opacity, target.opacity, v.opacity),
            scale: rate(from.transform.scale, target.transform.scale, v.scale),
            translate: Point {
                x: rate(from.transform.translate.x, target.transform.translate.x, v.translate.x),
                y: rate(from.transform.translate.y, target.transform.translate.y, v.translate.y),
            },
            rotate: rate(from.transform.rotate, target.transform.rotate, v.rotate),
            pose: [
                rate(from.pose.turn_x, target.pose.turn_x, v.pose[0]),
                rate(from.pose.turn_y, target.pose.turn_y, v.pose[1]),
                rate(from.pose.z, target.pose.z, v.pose[2]),
            ],
        }
    }
}

fn clamp_color(c: Color) -> Color {
    Color { r: c.r.clamp(0., 1.), g: c.g.clamp(0., 1.), b: c.b.clamp(0., 1.), a: c.a.clamp(0., 1.) }
}

impl Paint {
    /// Brings back into range what a spring past its target can carry out of
    /// it: opacity from 0 to 1, radii, the blurs and ring width and gap at
    /// 0 or more, and colours from 0 to 1. A value in range is unchanged.
    pub(crate) fn clamp_valid(&mut self) {
        self.opacity = self.opacity.clamp(0., 1.);
        let r = &mut self.radius;
        for v in [&mut r.tl, &mut r.tr, &mut r.br, &mut r.bl] {
            *v = v.max(0.);
        }
        self.bg = clamp_color(self.bg);
        self.border_color = clamp_color(self.border_color);
        for s in self.shadows.iter_mut() {
            s.blur = s.blur.max(0.);
            s.color = clamp_color(s.color);
        }
        if let Some(ring) = &mut self.ring {
            ring.width = ring.width.max(0.);
            ring.gap = ring.gap.max(0.);
            ring.color = clamp_color(ring.color);
        }
        self.backdrop_blur = self.backdrop_blur.max(0.);
        for g in [&mut self.gradient, &mut self.text_gradient].into_iter().flatten() {
            g.from = clamp_color(g.from);
            g.to = clamp_color(g.to);
        }
        if let Some(fill) = &mut self.shader {
            fill.colors = fill.colors.map(clamp_color);
        }
    }
}

/// The call of a timed animation: it gets the node and the position of the
/// animation, from 0 to 1.
pub(crate) type AnimFn = dyn FnMut(&mut Ui, NodeId, f32);

/// The paint an enter starts from, made by the app from the node's own paint.
pub(crate) type EnterFn = dyn FnOnce(&mut Paint);

/// A timed animation as it is started.
pub(crate) struct Animation {
    pub timing: Timing,
    pub looping: bool,
    pub call: Box<AnimFn>,
    /// Whether a widget has started it for itself. See [`Ui::animate_own`].
    pub own: bool,
}

impl Animation {
    pub(crate) fn new(timing: impl Into<Timing>, call: impl FnMut(&mut Ui, NodeId, f32) + 'static) -> Animation {
        Animation { timing: timing.into(), looping: false, call: Box::new(call), own: false }
    }
}

/// A timed animation that is running.
pub(crate) struct Timed {
    /// Tells this animation apart from the one that replaces it.
    pub serial: u64,
    pub node: NodeId,
    /// A node has one of its widget and one of the app.
    pub own: bool,
    pub timing: Timing,
    pub looping: bool,
    /// When the clock started. None until the next call.
    pub start: Option<Instant>,
    /// Whether a loop under reduced motion has made its one call and rests.
    pub resting: bool,
    pub call: Option<Box<AnimFn>>,
}

/// The call of a timer.
type TimerFn = dyn FnOnce(&mut Ui, NodeId);

/// A call that waits for its time.
pub(crate) struct Timer {
    pub node: NodeId,
    pub at: Instant,
    pub call: Box<TimerFn>,
}

impl Ui {
    /// The time that this frame is for, by which timers and animations go. For something that counts time: read it here
    /// and not from the clock, and it stays right also in a [`Headless`](https://docs.rs/organza-desktop) window, whose
    /// time goes by its frames.
    pub fn frame_time(&self) -> Instant {
        self.now
    }

    /// Calls `f` once, `wait` from now, for a message that goes away by itself
    /// or a step every second. No frame runs while it waits: the platform sleeps
    /// until then. The call comes before layout, so what it changes is shown in
    /// that frame. A node has one timer: this one replaces the node's own. It
    /// ends with its node, and does nothing for a node that is not live.
    ///
    /// Reduced motion does not shorten it, as it does [`Ui::animate`].
    pub fn after(&mut self, id: NodeId, wait: Duration, f: impl FnOnce(&mut Ui, NodeId) + 'static) {
        if !self.is_live(id) {
            return;
        }
        self.stop_timer(id);
        self.timers.push(Timer { node: id, at: self.now + wait, call: Box::new(f) });
    }

    /// Ends the timer of the node, if it has one. It is not called.
    pub fn stop_timer(&mut self, id: NodeId) {
        self.timers.retain(|t| t.node != id);
    }

    /// Calls the timers whose time has come, the earliest first. One that a call starts is not called now.
    pub(crate) fn run_timers(&mut self) {
        if self.timers.is_empty() {
            return;
        }
        let mut waiting = std::mem::take(&mut self.timers);
        waiting.retain(|t| self.is_live(t.node));
        let mut due: Vec<Timer> = waiting.extract_if(.., |t| t.at <= self.now).collect();
        self.timers = waiting;
        let first = due.iter().map(|t| t.at).min().unwrap_or(self.now);
        sort_by_key(&mut due, |t| (t.at - first).as_nanos() as u64);
        for t in due {
            // A call before this one may have removed the node.
            if self.is_live(t.node) {
                (t.call)(self, t.node);
            }
        }
    }

    /// When the next timer of a live node is due.
    pub(crate) fn next_timer(&self) -> Option<Instant> {
        self.timers.iter().filter(|t| self.is_live(t.node)).map(|t| t.at).min()
    }

    /// Calls `f` once a frame with the position of `timing`, from 0 at the
    /// first frame to 1 at the last. The last call is with 1, after which the
    /// animation is gone. The call comes before layout, so what it changes is
    /// shown in that frame. A node has one timed animation: this one replaces
    /// the node's own. Does nothing for a node that is not live.
    pub fn animate(&mut self, id: NodeId, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32) + 'static) {
        self.start_timed(id, Animation::new(timing, f));
    }

    /// Like [`Ui::animate`], but starts over at the end of each round and goes
    /// on until [`Ui::stop_animation`]. A spring's round is as long as it takes
    /// to settle. Each call is for the position in the current round.
    pub fn animate_loop(
        &mut self,
        id: NodeId,
        timing: impl Into<Timing>,
        f: impl FnMut(&mut Ui, NodeId, f32) + 'static,
    ) {
        self.start_timed(id, Animation { looping: true, ..Animation::new(timing, f) });
    }

    /// Ends the timed animation of the node. It is not called again. One of [`Ui::animate_own`] goes on.
    pub fn stop_animation(&mut self, id: NodeId) {
        self.timed.retain(|t| t.node != id || t.own);
    }

    /// Like [`Ui::animate`], for a widget that moves something in an element that it gives to the app. The app may
    /// animate that element too, and neither takes the place of the other: a node has one animation of its widget beside
    /// the one of the app. An app has no use for it.
    pub fn animate_own(
        &mut self,
        id: NodeId,
        timing: impl Into<Timing>,
        f: impl FnMut(&mut Ui, NodeId, f32) + 'static,
    ) {
        self.start_timed(id, Animation { own: true, ..Animation::new(timing, f) });
    }

    /// Like [`Ui::animate_own`], but starts over at the end of each round, as [`Ui::animate_loop`] does, and goes on until
    /// [`Ui::stop_own_animation`].
    pub fn animate_own_loop(
        &mut self,
        id: NodeId,
        timing: impl Into<Timing>,
        f: impl FnMut(&mut Ui, NodeId, f32) + 'static,
    ) {
        self.start_timed(id, Animation { own: true, looping: true, ..Animation::new(timing, f) });
    }

    /// Ends the animation that [`Ui::animate_own`] or [`Ui::animate_own_loop`] has started. It is not called again.
    pub fn stop_own_animation(&mut self, id: NodeId) {
        self.timed.retain(|t| t.node != id || !t.own);
    }

    /// Turns reduced motion on or off. While it is on, a change of paint
    /// shows at once, and each timed animation ends at the next frame. A loop
    /// shows its start once and rests until reduced motion is off again.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if self.reduced == reduced {
            return;
        }
        self.reduced = reduced;
        if !self.animating.is_empty() || !self.timed.is_empty() {
            self.wants_frame = true;
        }
    }

    /// Whether reduced motion is on. It is off at the start.
    pub fn reduced_motion(&self) -> bool {
        self.reduced
    }

    pub(crate) fn start_timed(&mut self, id: NodeId, animation: Animation) {
        if !self.is_live(id) {
            return;
        }
        let Animation { timing, looping, call, own } = animation;
        self.timed.retain(|t| t.node != id || t.own != own);
        self.timed_serial += 1;
        self.timed.push(Timed {
            serial: self.timed_serial,
            node: id,
            own,
            timing,
            looping,
            start: None,
            resting: false,
            call: Some(call),
        });
        self.wants_frame = true;
    }

    /// Calls the timed animations that are due, in the order they started.
    /// An animation that a call starts runs at the next frame.
    pub(crate) fn run_timed(&mut self) {
        let serials: Vec<u64> = self.timed.iter().map(|t| t.serial).collect();
        for serial in serials {
            if let Some((t, last)) = self.timed_due(serial) {
                self.call_timed(serial, t, last);
            }
        }
    }

    /// The position to call the animation `serial` with, and whether that call
    /// ends it. None when it has nothing to do this frame.
    fn timed_due(&mut self, serial: u64) -> Option<(f32, bool)> {
        let now = self.now;
        let reduced = self.reduced;
        let i = self.timed.iter().position(|t| t.serial == serial)?;
        if !self.is_live(self.timed[i].node) {
            self.timed.remove(i);
            return None;
        }
        let entry = &mut self.timed[i];
        let span = entry.timing.span();
        if span.is_zero() {
            return Some((1., true));
        }
        if reduced {
            if !entry.looping {
                return Some((1., true));
            }
            if entry.resting {
                return None;
            }
            entry.resting = true;
            return Some((0., false));
        }
        if entry.resting {
            entry.resting = false;
            entry.start = None;
        }
        let elapsed = now.saturating_duration_since(*entry.start.get_or_insert(now));
        if entry.looping {
            // The round is taken from whole nanoseconds: f32 seconds lose steps after a long run.
            let phase = (elapsed.as_nanos() % span.as_nanos()) as f64 / 1e9;
            Some((entry.timing.position(phase as f32), false))
        } else if elapsed >= span {
            Some((1., true))
        } else {
            Some((entry.timing.position(elapsed.as_secs_f32()), false))
        }
    }

    /// Calls the animation `serial` with `t`. It is ended when `last` is set,
    /// or when the call stopped or replaced it.
    fn call_timed(&mut self, serial: u64, t: f32, last: bool) {
        let Some(i) = self.timed.iter().position(|e| e.serial == serial) else { return };
        let Some(mut call) = self.timed[i].call.take() else { return };
        let node = self.timed[i].node;
        call(self, node, t);
        let Some(i) = self.timed.iter().position(|e| e.serial == serial) else { return };
        if last {
            self.timed.remove(i);
        } else {
            self.timed[i].call = Some(call);
        }
    }

    /// Whether a timed animation runs, so that a frame is wanted.
    pub(crate) fn timed_running(&self) -> bool {
        self.timed.iter().any(|t| !t.resting)
    }
}
