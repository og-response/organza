//! Numbers that go to new ones over a few frames, for what a canvas draws.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use organza::{Lasting, Local, NodeId, Slot, Ui};

/// How soon numbers get to the ones that the app sets: after this time a third of the way is left.
pub(super) const GLIDE: Duration = Duration::from_millis(120);
/// The same for what follows a hand.
pub(super) const FOLLOW: Duration = Duration::from_millis(35);
/// A number that is this close is there. All of them are shares, so this is less than a pixel.
const THERE: f32 = 0.002;
/// How long the frames go on at most. They end long before that.
const LONG: Duration = Duration::from_secs(3600);

/// Numbers as they are drawn now. They follow the ones that they go to, which may change at every frame, and so they never
/// stand still nor jump when a hand or the app sets them again and again. They go on when a view draws their widget anew.
pub(super) struct Moving {
    now: RefCell<Vec<f32>>,
    to: RefCell<Vec<f32>>,
    pace: Cell<Duration>,
    /// The time of the frame before, while they are on their way.
    before: Cell<Option<Instant>>,
    /// The node whose frames move them, and what these frames hold. They end with the node, and then nothing holds it.
    runs: RefCell<(Option<NodeId>, Weak<()>)>,
}

impl Lasting for Moving {
    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}

impl Moving {
    pub(super) fn new(at: Vec<f32>) -> Local<Rc<Moving>> {
        Local::of(&Rc::new(Moving::at(at)))
    }

    /// The numbers themselves, for a state that has more than them.
    pub(super) fn at(at: Vec<f32>) -> Moving {
        Moving {
            now: RefCell::new(at.clone()),
            to: RefCell::new(at),
            pace: Cell::new(GLIDE),
            before: Cell::new(None),
            runs: RefCell::default(),
        }
    }

    pub(super) fn now(&self) -> Vec<f32> {
        self.now.borrow().clone()
    }

    pub(super) fn first(&self) -> f32 {
        self.now.borrow().first().copied().unwrap_or(0.)
    }

    /// Whether they rest.
    pub(super) fn rests(&self) -> bool {
        self.runs.borrow().1.strong_count() == 0
    }

    /// Puts them at `at`, from where they go on.
    pub(super) fn put(&self, at: Vec<f32>) {
        self.now.replace(at);
    }

    /// Goes to `to`, and has the canvas `face` draw each step.
    pub(super) fn go(self: &Rc<Self>, ui: &mut Ui, face: &Slot, to: Vec<f32>, pace: Duration) {
        self.go_with(ui, face, to, pace, |_, _| {});
    }

    /// The same, and `step` hears the numbers of each step.
    pub(super) fn go_with(
        self: &Rc<Self>,
        ui: &mut Ui,
        face: &Slot,
        to: Vec<f32>,
        pace: Duration,
        step: impl Fn(&mut Ui, &[f32]) + 'static,
    ) {
        self.to.replace(to);
        self.pace.set(pace);
        // A number that comes new starts where the last one is.
        let (count, last) = (self.to.borrow().len(), self.now.borrow().last().copied().unwrap_or(0.));
        self.now.borrow_mut().resize(count, last);
        let Some(node) = face.get().filter(|_| !ui.reduced_motion() && !pace.is_zero()) else {
            self.now.replace(self.to.borrow().clone());
            self.runs.take();
            if let Some(node) = face.get() {
                ui.stop_own_animation(node);
                ui.repaint(node);
            }
            return step(ui, &self.now());
        };
        if !self.rests() && self.runs.borrow().0 == Some(node) {
            return;
        }
        self.before.set(None);
        let (me, held) = (self.clone(), Rc::new(()));
        self.runs.replace((Some(node), Rc::downgrade(&held)));
        // The app may animate the element too, so this is an animation of the widget.
        ui.animate_own_loop(node, LONG, move |ui, node, _| {
            // Another node may show them by now.
            if !std::ptr::eq(me.runs.borrow().1.as_ptr(), Rc::as_ptr(&held)) {
                return ui.stop_own_animation(node);
            }
            if me.step(ui) {
                me.runs.take();
                ui.stop_own_animation(node);
            }
            step(ui, &me.now());
            ui.repaint(node);
        });
    }

    /// Goes on for the time of a frame. Returns whether they are there.
    fn step(&self, ui: &Ui) -> bool {
        const FRAME: f32 = 1. / 60.;
        let time = ui.frame_time();
        let past = self.before.replace(Some(time)).map_or(FRAME, |before| (time - before).as_secs_f32());
        let share = if ui.reduced_motion() { 1. } else { 1. - (-past / self.pace.get().as_secs_f32()).exp() };
        let (mut now, to) = (self.now.borrow_mut(), self.to.borrow());
        for (now, to) in now.iter_mut().zip(&*to) {
            *now += (to - *now) * share;
        }
        let is_there = now.iter().zip(&*to).all(|(now, to)| (to - now).abs() < THERE);
        if is_there {
            now.clone_from(&to);
        }
        is_there
    }
}
