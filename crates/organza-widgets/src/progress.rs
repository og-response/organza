//! How far something has come: a bar, and a spinner for when nobody knows.

use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, Display};
use organza::{AccessValue, Canvas, Color, El, Lasting, Local, NodeId, Role, Slot, Ui, canvas, div, point};

use crate::value::Show;
use crate::{Theme, Value};

/// The width of a bar that the app does not size.
const WIDTH: f32 = 160.;
/// The height of a bar.
const HEIGHT: f32 = 6.;

/// The spokes of a spinner, and so the steps of one turn.
const SPOKES: u16 = 12;
/// How long a spinner rests on a step. Twelve make a turn of one second.
const STEP: Duration = Duration::from_millis(83);
/// How long a spinner that has no reason to turn waits before it looks again.
const LOOK: Duration = Duration::from_secs(1);

/// The state of a bar.
struct Bar {
    value: Value<f32>,
    root: Slot,
    fill: Slot,
}

impl Lasting for Bar {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.value.go_on(ui, self, &next.value, false);
    }
}

impl Show<f32> for Bar {
    fn show(&self, ui: &mut Ui, value: f32) {
        if let (Some(root), Some(fill)) = (self.root.get(), self.fill.get()) {
            ui.set_access(root, |a| a.value = share(value));
            ui.set_style(fill, |s| s.size.width = Dimension::Percent(value));
        }
    }
}

fn share(now: f32) -> AccessValue {
    AccessValue::Number { now, min: 0., max: 1. }
}

impl Theme {
    /// A bar that is filled as far as `value` says, from 0 to 1. The value is
    /// clamped, and NaN counts as 0. Give it a [`Value`] and set that as the work
    /// goes on: each change lays out the bar alone. It is 160 px wide unless the
    /// app sets a width. Give it an `access_label` with what is going on. When you
    /// cannot say how far it has come, use [`Theme::spinner`].
    pub fn progress(&self, value: impl Into<Value<f32>>) -> El {
        let held = value.into().cleaned(|v| if v.is_nan() { 0. } else { v.clamp(0., 1.) });
        let value = held.get();
        let bar = Rc::new(Bar { value: held.clone(), root: Slot::default(), fill: Slot::default() });
        held.shown_by(&bar);
        let shared = Local::of(&bar);
        let fill = div()
            .slot(&bar.fill)
            .h_full()
            .rounded_full()
            .bg(self.accent)
            .style(|s| s.size.width = Dimension::Percent(value));
        div()
            .local(&shared)
            .slot(&bar.root)
            .role(Role::Progress)
            .access_value(share(value))
            .flex_shrink_0()
            .w(WIDTH)
            .h(HEIGHT)
            .rounded_full()
            .overflow_hidden()
            .bg(self.border)
            .child(fill)
            // A bar does not scroll, so this is never called. It keeps the bar's state as long as its node.
            .on_scroll_metrics(move |_, _, _| _ = &shared)
    }

    /// A wheel of twelve spokes that turns while something goes on, 20 px wide
    /// unless the app sets a size. Remove it, or hide it, when that is done. It
    /// turns in twelve steps a second and the platform sleeps between them, so it
    /// costs a tenth of a smooth one on a fast display. With reduced motion, and
    /// while it is hidden, it stands still. Give it an `access_label` with what is
    /// going on. When you can say how far it has come, use [`Theme::progress`].
    pub fn spinner(&self) -> El {
        let ink = self.muted;
        canvas(move |c: &mut Canvas| spokes(c, ink))
            .role(Role::Progress)
            .flex_shrink_0()
            .size(20.)
            .animate(Duration::ZERO, |ui, id, _| turn(ui, id))
    }
}

/// Turns the spinner by a step, and again when the next one is due.
fn turn(ui: &mut Ui, id: NodeId) {
    let moves = !ui.reduced_motion() && is_shown(ui, id);
    if moves {
        ui.set_paint(id, |p| p.transform.rotate = (p.transform.rotate + 360. / f32::from(SPOKES)) % 360.);
    }
    ui.after(id, if moves { STEP } else { LOOK }, turn);
}

/// Whether the node and all that hold it are shown.
fn is_shown(ui: &Ui, id: NodeId) -> bool {
    let mut at = Some(id);
    while let Some(id) = at {
        if ui.style(id).is_none_or(|s| s.display == Display::None) {
            return false;
        }
        at = ui.parent(id);
    }
    true
}

/// Draws the spokes, each fainter than the one that comes after it in the turn.
fn spokes(c: &mut Canvas, ink: Color) {
    let radius = c.size.w.min(c.size.h) / 2.;
    let width = radius * 0.2;
    let centre = point(c.size.w / 2., c.size.h / 2.);
    for spoke in 0..SPOKES {
        let share = f32::from(spoke + 1) / f32::from(SPOKES);
        let (sin, cos) = (share * TAU).sin_cos();
        let at = |r: f32| point(centre.x + sin * r, centre.y - cos * r);
        c.line(at(radius * 0.5), at(radius - width / 2.), width, ink.opacity(0.15 + 0.85 * share * share));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::{AccessValue, Role, div};

    use super::*;
    use crate::test_support::*;

    #[test]
    fn the_bar_is_filled_as_far_as_its_value_and_says_so() {
        let done = Value::new(0.25);
        let mut ui = ui_with(Theme::light().progress(&done).access_label("Copying"));
        let width = |ui: &Ui| ui.bounds(child(ui, widget(ui), 0)).unwrap().w;
        assert_eq!(width(&ui), 40.);
        done.set(&mut ui, 0.5);
        ui.prepare();
        assert_eq!(width(&ui), 80.);
        done.set(&mut ui, f32::NAN);
        ui.prepare();
        assert_eq!((width(&ui), done.get()), (0., 0.));
        done.set(&mut ui, 3.);
        ui.prepare();
        let node = &ui.access_tree()[0];
        assert_eq!((node.role, node.label.as_str(), node.value.clone()), (Role::Progress, "Copying", share(1.)));
        assert!(!node.can_adjust && !node.focusable, "the user does not set it");
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    /// Runs the frames that the platform would in `time`, and gives how many there were.
    fn frames_in(ui: &mut Ui, from: Instant, time: Duration) -> u32 {
        let mut frames = 0;
        while let Some(at) = ui.next_wake().filter(|&at| at <= from + time) {
            ui.start_frame(at);
            assert!(ui.wants_frame());
            ui.prepare();
            assert!(!ui.wants_frame(), "it sleeps until the next step");
            frames += 1;
        }
        frames
    }

    fn started(el: El) -> (Ui, Instant) {
        let mut ui = ui_with(el);
        let start = Instant::now();
        ui.start_frame(start);
        ui.after(widget(&ui), Duration::ZERO, turn);
        ui.prepare();
        (ui, start)
    }

    #[test]
    fn a_spinner_turns_once_a_second_in_twelve_frames() {
        let (mut ui, start) = started(Theme::light().spinner());
        let id = widget(&ui);
        let before = ui.paint(id).unwrap().transform.rotate;
        assert_eq!(frames_in(&mut ui, start, Duration::from_secs(1)), 12);
        let after = ui.paint(id).unwrap().transform.rotate;
        assert!((after - before).abs() < 0.01, "a whole turn: {before} {after}");
        assert_eq!(ui.stats().instances_encoded, 0, "a step draws the same spokes again");
        let node = &ui.access_tree()[0];
        assert_eq!((node.role, node.value.clone()), (Role::Progress, AccessValue::None));
    }

    #[test]
    fn a_spinner_stands_still_when_hidden_or_with_reduced_motion_and_goes_on_after_it() {
        let (mut ui, start) = started(Theme::light().spinner());
        let id = widget(&ui);
        let angle = |ui: &Ui| ui.paint(id).unwrap().transform.rotate;
        let mut now = start;
        let mut run = |ui: &mut Ui| {
            let frames = frames_in(ui, now, Duration::from_secs(5));
            now += Duration::from_secs(5);
            frames
        };
        ui.set_reduced_motion(true);
        let still = angle(&ui);
        assert!(run(&mut ui) <= 6, "it looks once a second");
        assert_eq!(angle(&ui), still);
        ui.set_reduced_motion(false);
        assert!(run(&mut ui) > 40);
        ui.set_style(ui.root(), |s| s.display = Display::None);
        ui.prepare();
        run(&mut ui);
        let still = angle(&ui);
        assert!(run(&mut ui) <= 6);
        assert_eq!(angle(&ui), still);
    }

    #[test]
    fn a_removed_spinner_wakes_nothing() {
        let (mut ui, _) = started(div().child(Theme::light().spinner()));
        let id = widget(&ui);
        ui.remove(id);
        ui.prepare();
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }
}
