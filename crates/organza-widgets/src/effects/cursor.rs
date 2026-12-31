//! What is drawn over a page around the pointer: a trail, a ring and sparks.

use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::rc::Rc;

use organza::{
    Canvas, Color, Corners, El, Lasting, Local, NodeId, Point, PointerButton, Rect, Slot, Ui, canvas, div, point,
};

use super::follow::{Moves, Spring, run};
use super::{chance, ease_out, part};
use crate::Theme;

/// A state that is drawn over a page.
pub(crate) trait Drawn: 'static {
    /// Moves on by so many seconds, or to the end when that is `None`. Returns whether something still moves.
    fn step(&self, secs: Option<f32>) -> bool;
    fn draw(&self, c: &mut Canvas);
    /// Takes the colours of `next`, with which a view has drawn this again.
    fn take(&self, next: &Self);
}

/// The state with the canvas that it is drawn on.
pub(crate) struct Over<S> {
    pub state: S,
    canvas: Slot,
    moves: Moves,
}

impl<S: Drawn> Lasting for Over<S> {
    fn go_on(self: &Rc<Self>, _: &mut Ui, next: &Rc<Self>) {
        // The canvas is drawn again anyway, as it has a new painter.
        self.state.take(&next.state);
    }
}

pub(crate) type Shared<S> = Local<Rc<Over<S>>>;

/// Draws `over` in each frame until it is at rest.
pub(crate) fn play<S: Drawn>(ui: &mut Ui, over: Rc<Over<S>>) {
    let Some(id) = over.canvas.get() else { return };
    let moves = over.moves.clone();
    run(ui, id, &moves, move |ui, id, secs| {
        let moves = over.state.step(secs);
        ui.repaint(id);
        moves
    });
}

/// The page with a canvas over it that shows `state`, and hears nothing itself.
pub(crate) fn over<S: Drawn>(page: El, state: S) -> (El, Shared<S>) {
    let over = Rc::new(Over { state, canvas: Slot::default(), moves: Moves::default() });
    let shared = Local::of(&over);
    let drawn = shared.clone();
    let sheet = canvas(move |c: &mut Canvas| drawn.get().state.draw(c))
        .slot(&over.canvas)
        .absolute()
        .top(0.)
        .left(0.)
        .right(0.)
        .bottom(0.)
        .layer()
        .ignore_pointer()
        .access_hidden();
    (div().local(&shared).relative().size_full().flex_col().child(page).child(sheet), shared)
}

/// How long a point of the trail lasts, in seconds, and how wide the trail is at the pointer.
const LIFE: f32 = 0.34;
const WIDE: f32 = 7.;
/// The strokes that the trail is made of.
const STROKES: usize = 56;

struct Trail {
    /// Where the pointer was, the oldest first, and how long ago in seconds.
    points: RefCell<Vec<(Point, f32)>>,
    /// At the pointer and at the end.
    colors: Cell<[Color; 2]>,
}

/// The place `t` of the way from `b` to `c` on a smooth curve through all four.
fn curve([a, b, c, d]: [Point; 4], t: f32) -> Point {
    let along = |a: f32, b: f32, c: f32, d: f32| {
        b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
    };
    point(along(a.x, b.x, c.x, d.x), along(a.y, b.y, c.y, d.y))
}

impl Drawn for Trail {
    fn step(&self, secs: Option<f32>) -> bool {
        let mut points = self.points.borrow_mut();
        let Some(secs) = secs else {
            points.clear();
            return false;
        };
        points.iter_mut().for_each(|p| p.1 += secs);
        points.retain(|p| p.1 < LIFE);
        !points.is_empty()
    }

    fn draw(&self, c: &mut Canvas) {
        let points = self.points.borrow();
        if points.len() < 2 {
            return;
        }
        let last = points.len() - 1;
        let [color, tail] = self.colors.get();
        let sample = |s: f32| {
            let s = s * last as f32;
            let k = (s as usize).min(last - 1);
            let at = |k: usize| points[k.min(last)].0;
            let t = s - k as f32;
            let age = points[k].1 + (points[k + 1].1 - points[k].1) * t;
            (curve([at(k.saturating_sub(1)), at(k), at(k + 1), at(k + 2)], t), 1. - age / LIFE)
        };
        let mut before = sample(0.);
        for k in 1..=STROKES {
            let next = sample(k as f32 / STROKES as f32);
            // It gets thin and changes its colour rather than fade, as strokes that show through would show their joints.
            let fresh = next.1.clamp(0., 1.);
            c.line(before.0, next.0, WIDE * fresh * fresh.sqrt(), tail.lerp(color, fresh));
            before = next;
        }
    }

    fn take(&self, next: &Self) {
        self.colors.set(next.colors.get());
    }
}

/// The size of the ring around the pointer alone, and how far it stays off what it frames.
const RING: f32 = 30.;
const OFF: f32 = 4.;
/// The largest thing that it frames.
const FRAMED: (f32, f32) = (280., 72.);

#[derive(Clone, Copy, Default)]
struct Shape {
    x: Spring,
    y: Spring,
    w: Spring,
    h: Spring,
    radius: Spring,
    power: Spring,
    /// 1 while it frames something.
    frames: Spring,
    /// Smaller right after a press.
    press: Spring,
    dot: Point,
}

struct Ring {
    shape: Cell<Shape>,
    color: Cell<Color>,
}

impl Ring {
    /// Has the ring go to `at`, or around the box `on` with its corner radius.
    fn aim(&self, at: Point, on: Option<(Rect, f32)>) {
        let mut s = self.shape.get();
        let around = Rect::new(at.x - RING / 2., at.y - RING / 2., RING, RING);
        let (to, radius) = match on {
            Some((r, radius)) => (Rect::new(r.x - OFF, r.y - OFF, r.w + 2. * OFF, r.h + 2. * OFF), radius + OFF),
            None => (around, RING / 2.),
        };
        let middle = to.center();
        if s.power.now < 0.01 {
            (s.x, s.y, s.w, s.h) = (Spring::at(at.x), Spring::at(at.y), Spring::at(RING * 0.3), Spring::at(RING * 0.3));
            (s.radius, s.press) = (Spring::at(RING / 2.), Spring::at(1.));
        }
        (s.x.aim, s.y.aim, s.w.aim, s.h.aim, s.radius.aim) = (middle.x, middle.y, to.w, to.h, radius);
        (s.power.aim, s.frames.aim, s.dot) = (1., if on.is_some() { 1. } else { 0. }, at);
        self.shape.set(s);
    }
}

impl Drawn for Ring {
    fn step(&self, secs: Option<f32>) -> bool {
        let mut s = self.shape.get();
        let springs = [
            (&mut s.x, 24., 0.8, 0.05),
            (&mut s.y, 24., 0.8, 0.05),
            (&mut s.w, 22., 0.7, 0.05),
            (&mut s.h, 22., 0.7, 0.05),
            (&mut s.radius, 22., 1., 0.05),
            (&mut s.power, 16., 1., 0.004),
            (&mut s.frames, 18., 1., 0.004),
            (&mut s.press, 20., 0.4, 0.002),
        ];
        let mut moves = false;
        for (spring, quick, calm, near) in springs {
            match secs {
                Some(secs) => spring.step(secs, quick, calm),
                None => spring.jump(),
            }
            moves |= !spring.rests(near);
        }
        self.shape.set(s);
        moves
    }

    fn draw(&self, c: &mut Canvas) {
        let s = self.shape.get();
        let power = s.power.now.clamp(0., 1.);
        if power == 0. {
            return;
        }
        let (w, h) = ((s.w.now * s.press.now).max(0.), (s.h.now * s.press.now).max(0.));
        let r = Rect::new(s.x.now - w / 2., s.y.now - h / 2., w, h);
        let round = |r: f32| Corners { tl: r, tr: r, br: r, bl: r };
        let (frames, color) = (s.frames.now.clamp(0., 1.), self.color.get());
        c.rounded_rect(r, round(s.radius.now), color.opacity(power * (0.08 + 0.04 * frames)));
        c.outline(r, round(s.radius.now), 1.5, color.opacity(power * 0.9));
        let dot = 2.5 * (1. - frames);
        let at = Rect::new(s.dot.x - dot, s.dot.y - dot, 2. * dot, 2. * dot);
        c.rounded_rect(at, round(dot), color.opacity(power));
    }

    fn take(&self, next: &Self) {
        self.color.set(next.color.get());
    }
}

/// How long the sparks of a click fly, in seconds, how many there are, and how far they get.
const FLY: f32 = 0.55;
const SPARKS: usize = 9;
const FAR: f32 = 30.;

struct Sparks {
    /// Where the clicks were, how long ago, and a number for each.
    clicks: RefCell<Vec<(Point, f32, usize)>>,
    count: Cell<usize>,
    colors: Cell<[Color; 2]>,
}

impl Drawn for Sparks {
    fn step(&self, secs: Option<f32>) -> bool {
        let mut clicks = self.clicks.borrow_mut();
        let Some(secs) = secs else {
            clicks.clear();
            return false;
        };
        clicks.iter_mut().for_each(|click| click.1 += secs);
        clicks.retain(|click| click.1 < FLY);
        !clicks.is_empty()
    }

    fn draw(&self, c: &mut Canvas) {
        let colors = self.colors.get();
        for &(at, age, seed) in self.clicks.borrow().iter() {
            let t = age / FLY;
            let ripple = ease_out(part(t, 0., 0.8));
            let faint = colors[0].opacity(0.35 * (1. - part(t, 0.1, 0.8)));
            c.arc(at, 4. + 16. * ripple, 0., TAU, 1.5, faint);
            for k in 0..SPARKS {
                let dice = |n: usize| chance(seed * 97 + k * 7 + n);
                let angle = (k as f32 + 0.7 * (dice(0) - 0.5)) / SPARKS as f32 * TAU;
                let far = FAR * (0.65 + 0.5 * dice(1));
                let (sin, cos) = angle.sin_cos();
                // Its end sets off later than its tip, and catches up with it.
                let place = |r: f32| point(at.x + cos * r, at.y + sin * r);
                let (tip, end) = (6. + far * ease_out(t), 6. + far * ease_out(part(t, 0.18, 1.)));
                c.line(place(end), place(tip), 2.4 * (1. - t).sqrt(), colors[k % 2]);
            }
        }
    }

    fn take(&self, next: &Self) {
        self.colors.set(next.colors.get());
    }
}

/// The box and the corner radius of what the pointer is over and that reacts to it, in the box of `page`.
fn framed(ui: &Ui, page: NodeId) -> Option<(Rect, f32)> {
    let on = ui.hovered()?;
    let (r, page) = (ui.drawn_bounds(on)?, ui.drawn_bounds(page)?);
    let fits = r.w <= FRAMED.0 && r.h <= FRAMED.1;
    fits.then(|| (r.offset(-page.x, -page.y), ui.paint(on).map_or(0., |p| p.radius.tl.min(r.h / 2.))))
}

impl Theme {
    /// `page` with a trail behind the pointer, which is thin at its end and gone a third of a second later. It takes no
    /// clicks, and asks for frames only while the pointer moves. With reduced motion there is none, and a finger draws none.
    /// It fills what it is in, as a page does.
    pub fn pointer_trail(&self, page: impl Into<El>) -> El {
        let trail = Trail {
            points: RefCell::default(),
            colors: Cell::new([self.focus, self.focus.lerp(self.background, 0.75)]),
        };
        let (el, shared) = over(page.into(), trail);
        el.on_move(move |ui, _, at| {
            if ui.reduced_motion() || ui.pointer_is_finger() {
                return;
            }
            let over = shared.get();
            over.state.points.borrow_mut().push((at, 0.));
            play(ui, over);
        })
    }

    /// `page` with a ring that follows the pointer on a spring. Over a button, or what else shows that the pointer is over
    /// it, the ring lies around that. It takes no clicks and asks for frames only while it moves. The pointer of the system
    /// stays, so nothing is harder to hit. To have the ring alone, chain `cursor(Cursor::Hidden)`. A finger shows none.
    /// It fills what it is in, as a page does.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::Theme;
    ///
    /// fn page(theme: &Theme, content: El) -> El {
    ///     theme.pointer_ring(theme.press_burst(content))
    /// }
    /// ```
    pub fn pointer_ring(&self, page: impl Into<El>) -> El {
        let (el, shared) = over(page.into(), Ring { shape: Cell::default(), color: Cell::new(self.focus) });
        let (left, pressed) = (shared.clone(), shared.clone());
        el.on_move(move |ui, id, at| {
            if !ui.pointer_is_finger() {
                let over = shared.get();
                over.state.aim(at, framed(ui, id));
                play(ui, over);
            }
        })
        .on_hover(move |ui, _, inside| {
            if !inside {
                let over = left.get();
                let mut shape = over.state.shape.get();
                shape.power.aim = 0.;
                over.state.shape.set(shape);
                play(ui, over);
            }
        })
        .on_any_press(move |ui, _, _| {
            let over = pressed.get();
            let mut shape = over.state.shape.get();
            if shape.power.aim > 0. && !ui.reduced_motion() {
                shape.press.now = if shape.frames.aim > 0. { 0.95 } else { 0.7 };
                over.state.shape.set(shape);
                play(ui, over);
            }
        })
    }

    /// `page` on which each click sends out sparks. It takes no clicks from the page, and asks for frames only while they
    /// fly. With reduced motion there are none. It fills what it is in, as a page does.
    pub fn press_burst(&self, page: impl Into<El>) -> El {
        let sparks =
            Sparks { clicks: RefCell::default(), count: Cell::new(0), colors: Cell::new([self.focus, self.warning]) };
        let (el, shared) = over(page.into(), sparks);
        el.on_any_press(move |ui, _, press| {
            if press.button != PointerButton::Primary || ui.reduced_motion() {
                return;
            }
            let over = shared.get();
            let seed = over.state.count.replace(over.state.count.get() + 1);
            over.state.clicks.borrow_mut().push((press.local, 0., seed));
            play(ui, over);
        })
    }
}
