//! What the widgets share that a hand sets: a value between two ends, a drag, and the arrow keys.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use organza::{AccessValue, Cursor, DragPhase, El, Lasting, Local, Point, Role, Size, Slot, Ui, div};

use super::moving::{FOLLOW, GLIDE, Moving};
use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The ends of a value and its steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reach {
    pub(super) least: f32,
    pub(super) most: f32,
    /// What an arrow key moves the value by.
    pub(super) step: f32,
    /// Whether the value stops only at whole steps from the least one.
    pub(super) stops: bool,
}

impl Reach {
    /// From 0 to 1, with steps of 0.05 for the keys.
    pub(super) const UNIT: Reach = Reach { least: 0., most: 1., step: 0.05, stops: false };

    pub(super) fn fit(self, value: f32) -> f32 {
        let value = if value.is_nan() { self.least } else { value };
        let value = if self.stops && self.step > 0. {
            self.least + ((value - self.least) / self.step).round() * self.step
        } else {
            value
        };
        value.min(self.most).max(self.least)
    }

    /// How far `value` is from the least to the most, from 0 to 1.
    pub(super) fn share(self, value: f32) -> f32 {
        let room = self.most - self.least;
        if room > 0. { super::unit((value - self.least) / room) } else { 0. }
    }
}

/// Where a hand at a point puts the value, as a share, in a widget of a size. A hand that is down already comes with the
/// share now.
type Place = fn(Point, Size, Option<f32>) -> Option<f32>;

/// The state of a widget with a grip.
pub(super) struct Grip {
    value: Value<f32>,
    reach: Given<Reach>,
    root: Slot,
    face: Slot,
    moving: Local<Rc<Moving>>,
    place: Place,
    on_change: RefCell<Option<Callback<f32>>>,
}

impl Grip {
    /// Sets the value for the user, and calls `on_change` when it is another one.
    fn set(&self, ui: &mut Ui, value: f32) {
        let value = self.reach.get().fit(value);
        if self.value.put(value) {
            self.draw(ui, value, true);
            if let Some(on_change) = &*self.on_change.borrow() {
                self.value.tell(ui, on_change, value);
            }
        }
    }

    fn draw(&self, ui: &mut Ui, value: f32, by_hand: bool) {
        let reach = self.reach.get();
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.value = access(*reach, value));
        }
        let (moving, to) = (self.moving.get(), reach.share(value));
        // What the app sets all the time, such as the place in a sound, is a movement already.
        let is_step = (to - moving.first()).abs() < 0.02 && moving.rests();
        let time = match by_hand {
            true => FOLLOW,
            false if is_step => Duration::ZERO,
            false => GLIDE,
        };
        moving.go(ui, &self.face, vec![to], time);
    }
}

fn access(reach: Reach, now: f32) -> AccessValue {
    AccessValue::Number { now, min: reach.least, max: reach.most }
}

impl Lasting for Grip {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        Callback::go_on_any(&self.on_change, &next.on_change);
        let anew = self.reach.go_on(&next.reach);
        self.value.go_on(ui, self, &next.value, anew);
        if anew {
            self.show(ui, self.value.get());
        }
    }
}

impl Show<f32> for Grip {
    fn show(&self, ui: &mut Ui, value: f32) {
        let value = self.reach.get().fit(value);
        self.value.put(value);
        self.draw(ui, value, false);
    }
}

/// A widget that shows a value on a canvas, before a hand can set it.
pub(super) struct Gauge {
    pub(super) grip: Rc<Grip>,
    /// The same state for the handlers. An element takes it once, or its callback would be taken twice.
    shared: Local<Rc<Grip>>,
    /// The share that is drawn now, for the canvas.
    pub(super) moving: Local<Rc<Moving>>,
}

impl Gauge {
    pub(super) fn new(value: Value<f32>, reach: Reach, place: Place) -> Gauge {
        value.put(reach.fit(value.get()));
        let moving = Moving::new(vec![reach.share(value.get())]);
        let grip = Rc::new(Grip {
            value,
            reach: Given::new(reach),
            root: Slot::default(),
            face: Slot::default(),
            moving: moving.clone(),
            place,
            on_change: RefCell::new(None),
        });
        grip.value.shown_by(&grip);
        Gauge { shared: Local::of(&grip), grip, moving }
    }

    /// A box with `face`, the canvas, over all of it. Nobody sets it but the app.
    pub(super) fn el(&self, role: Role, face: El) -> El {
        let shared = self.shared.clone();
        let face = face.slot(&self.grip.face).access_hidden().absolute().left(0.).top(0.).size_full();
        div()
            .local(&self.moving)
            .local(&shared)
            .slot(&self.grip.root)
            .role(role)
            .access_value(access(*self.grip.reach.get(), self.grip.value.get()))
            .relative()
            .flex_shrink_0()
            .child(face)
            // It does not scroll, so this is never called. It keeps the state as long as its node.
            .on_scroll_metrics(move |_, _, _| _ = &shared)
    }

    /// The same for a hand and the keys: Role::Slider, with `on_change` for the values that the user sets.
    pub(super) fn set_by_hand(self, theme: &Theme, face: El, on_change: impl FnMut(&mut Ui, f32) + 'static) -> El {
        self.grip.on_change.replace(Some(Callback::new(on_change)));
        let (drag, keys) = (self.shared.clone(), self.shared.clone());
        self.el(Role::Slider, face)
            .focusable()
            .cursor(Cursor::Pointer)
            .focus_ring(theme.focus, 2., 2.)
            .disabled_opacity(DISABLED)
            .on_drag(move |ui, id, e| {
                let grip = drag.get();
                let reach = *grip.reach.get();
                let size = ui.layout_size(id).filter(|_| e.phase != DragPhase::End);
                let now = (e.phase == DragPhase::Move).then(|| reach.share(grip.value.get()));
                if let Some(share) = size.and_then(|size| (grip.place)(e.local, size, now)) {
                    grip.set(ui, reach.least + (reach.most - reach.least) * super::unit(share));
                }
            })
            .on_key(move |ui, _, key| {
                let grip = keys.get();
                let (reach, now) = (*grip.reach.get(), grip.value.get());
                let next = match key.name.as_str() {
                    _ if key.modifiers() != Default::default() => return false,
                    "left" | "down" => now - reach.step,
                    "right" | "up" => now + reach.step,
                    "home" => reach.least,
                    "end" => reach.most,
                    _ => return false,
                };
                grip.set(ui, next);
                true
            })
    }
}
