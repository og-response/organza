//! Sliders: a value from 0 to 1, set by a press or a drag on the track and by
//! the arrow keys.

use std::rc::Rc;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{AccessValue, Cursor, DragEvent, DragPhase, El, Lasting, Local, Role, Slot, Ui, div};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::Show;
use crate::{Theme, Value};

/// The knob's side, and so the inset the track keeps at each end.
pub(crate) const KNOB: f32 = 18.;
/// The width of a slider the app does not size.
const WIDTH: f32 = 160.;
/// The height of a slider's box.
pub(crate) const HEIGHT: f32 = 20.;
/// How far an arrow key moves the value.
const STEP: f32 = 0.05;

/// The state a slider's handlers share.
struct Shared {
    value: Value<f32>,
    root: Slot,
    fill: Slot,
    knob: Slot,
    on_change: Callback<f32>,
}

impl Shared {
    /// Sets the value for the user, and calls `on_change` when it is another one.
    fn set(&self, ui: &mut Ui, value: f32) {
        let value = clamp_unit(value);
        if self.value.put(value) {
            self.show(ui, value);
            self.value.tell(ui, &self.on_change, value);
        }
    }
}

impl Lasting for Shared {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.value.go_on(ui, self, &next.value, false);
    }
}

impl Show<f32> for Shared {
    /// Moves the knob and the fill, and shows the value in the access tree.
    fn show(&self, ui: &mut Ui, value: f32) {
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.value = AccessValue::Number { now: value, min: 0., max: 1. });
        }
        if let Some(k) = self.knob.get() {
            ui.set_style(k, |s| {
                s.inset.left = LengthPercentageAuto::Percent(value);
            });
        }
        if let Some(f) = self.fill.get() {
            ui.set_style(f, |s| s.size.width = Dimension::Percent(value));
        }
    }
}

impl Theme {
    /// A slider at `value`, from 0 to 1. The value is clamped, and NaN counts as
    /// 0. A press on the track moves the knob there and starts a drag; the
    /// arrow keys move it by 0.05 and Home and End go to the ends. `on_change`
    /// is called only when the value changes; a change made inside it is shown
    /// but does not call it again. A key sent from inside `on_change` while the
    /// slider handles a key is not used. Its keyboard focus is a 2 px rounded
    /// ring 2 px outside its box. Give it a [`Value`] to read and set it from outside.
    pub fn slider(&self, value: impl Into<Value<f32>>, on_change: impl FnMut(&mut Ui, f32) + 'static) -> El {
        let held = value.into().cleaned(clamp_unit);
        let value = held.get();
        let shared = Rc::new(Shared {
            value: held,
            root: Slot::default(),
            fill: Slot::default(),
            knob: Slot::default(),
            on_change: Callback::new(on_change),
        });
        shared.value.shown_by(&shared);
        let root = shared.root.clone();
        let rail = div().absolute().left(0.).right(0.).top(8.).h(4.).rounded(2.).bg(self.border);
        let fill = div()
            .slot(&shared.fill)
            .absolute()
            .left(0.)
            .top(8.)
            .h(4.)
            .rounded(2.)
            .bg(self.accent)
            .style(|s| s.margin.left = LengthPercentageAuto::Length(-KNOB / 2.))
            .style(|s| s.size.width = Dimension::Percent(value));
        let knob = div()
            .slot(&shared.knob)
            .absolute()
            .top(1.)
            .size(KNOB)
            .rounded_full()
            .bg(self.surface)
            .border(2.)
            .border_color(self.accent)
            .invalid_border_color(self.danger)
            .style(|s| s.margin.left = LengthPercentageAuto::Length(-KNOB / 2.))
            .style(|s| s.inset.left = LengthPercentageAuto::Percent(value));
        let track = div().absolute().left(KNOB / 2.).right(KNOB / 2.).top(0.).bottom(0.).child(fill).child(knob);
        let shared = Local::of(&shared);
        let (drag, keys) = (shared.clone(), shared.clone());
        div()
            .local(&shared)
            .slot(&root)
            .role(Role::Slider)
            .access_value(AccessValue::Number { now: value, min: 0., max: 1. })
            .w(WIDTH)
            .h(HEIGHT)
            .focusable()
            .cursor(Cursor::Pointer)
            .rounded(self.radius)
            .focus_ring(self.focus, 2., 2.)
            .disabled_opacity(DISABLED)
            .child(rail)
            .child(track)
            .on_drag(move |ui, id, e: DragEvent| {
                if e.phase != DragPhase::End {
                    let width = ui.layout_size(id).map_or(WIDTH, |s| s.w);
                    drag.get().set(ui, fraction_at(e.local.x, width));
                }
            })
            .on_key(move |ui, _, key| {
                let keys = keys.get();
                let v = keys.value.get();
                let next = match key.name.as_str() {
                    "left" | "down" => v - STEP,
                    "right" | "up" => v + STEP,
                    "home" => 0.,
                    "end" => 1.,
                    _ => return false,
                };
                keys.set(ui, next);
                true
            })
    }
}

/// A value from 0 to 1, or 0 for NaN.
pub(crate) fn clamp_unit(v: f32) -> f32 {
    if v.is_nan() { 0. } else { v.clamp(0., 1.) }
}

/// The value under the knob's centre at `x`, in a slider of `width`.
pub(crate) fn fraction_at(x: f32, width: f32) -> f32 {
    if width <= KNOB { 0. } else { (x - KNOB / 2.) / (width - KNOB) }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{Ui, point};

    use crate::Theme;
    use crate::test_support::*;

    type Log = Rc<RefCell<Vec<f32>>>;

    fn logging(log: &Log) -> impl FnMut(&mut Ui, f32) + 'static {
        let log = log.clone();
        move |_, v| log.borrow_mut().push(v)
    }

    /// The knob's centre x, from its box in the last layout.
    fn knob_centre(ui: &Ui) -> f32 {
        let track = child(ui, widget(ui), 1);
        let knob = child(ui, track, 1);
        let b = ui.bounds(knob).expect("laid out");
        b.x + b.w / 2.
    }

    fn knob_centre_is(ui: &Ui, x: f32) -> bool {
        (knob_centre(ui) - x).abs() < 0.01
    }

    #[test]
    fn the_knob_centre_is_at_left_plus_half_the_knob_plus_the_value_times_the_travel() {
        let ui = ui_with(Theme::light().slider(0.4, |_, _| {}));
        assert!(knob_centre_is(&ui, 9. + 0.4 * (160. - 18.)), "{}", knob_centre(&ui));
    }

    #[test]
    fn the_value_is_clamped_and_nan_counts_as_zero() {
        let theme = Theme::light();
        assert!(knob_centre_is(&ui_with(theme.slider(2., |_, _| {})), 9. + 142.));
        assert!(knob_centre_is(&ui_with(theme.slider(-1., |_, _| {})), 9.));
        assert!(knob_centre_is(&ui_with(theme.slider(f32::NAN, |_, _| {})), 9.));
    }

    #[test]
    fn it_is_160_px_wide_unless_the_app_sets_a_width() {
        let ui = ui_with(Theme::light().slider(0., |_, _| {}));
        assert_eq!(ui.layout_size(widget(&ui)).map(|s| s.w), Some(160.));
        let ui = ui_with(Theme::light().slider(0., |_, _| {}).w(90.));
        assert_eq!(ui.layout_size(widget(&ui)).map(|s| s.w), Some(90.));
    }

    #[test]
    fn a_press_on_the_track_moves_the_knob_and_a_drag_follows_the_pointer_until_the_release() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().slider(0., logging(&log)));
        press(&mut ui, point(9. + 0.5 * 142., 10.));
        assert!(knob_centre_is(&ui, 9. + 0.5 * 142.));
        ui.dispatch(organza::Event::MouseMove { pos: point(9. + 0.75 * 142., 10.) });
        ui.prepare();
        assert!(knob_centre_is(&ui, 9. + 0.75 * 142.));
        release(&mut ui, point(9. + 0.75 * 142., 10.));
        ui.dispatch(organza::Event::MouseMove { pos: point(9. + 0.1 * 142., 10.) });
        ui.prepare();
        assert_eq!(log.borrow().len(), 2, "the drag stopped at the release: {:?}", log.borrow());
        assert!((log.borrow()[0] - 0.5).abs() < 0.01 && (log.borrow()[1] - 0.75).abs() < 0.01);
    }

    #[test]
    fn the_arrow_keys_step_by_0_05_and_home_and_end_go_to_the_ends() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().slider(0.5, logging(&log)));
        tab(&mut ui);
        key(&mut ui, "right");
        key(&mut ui, "up");
        key(&mut ui, "left");
        key(&mut ui, "down");
        assert_eq!(log.borrow().len(), 4);
        assert!((log.borrow()[0] - 0.55).abs() < 1e-5 && (log.borrow()[1] - 0.6).abs() < 1e-5);
        key(&mut ui, "end");
        key(&mut ui, "home");
        assert_eq!(log.borrow()[log.borrow().len() - 2..], [1., 0.]);
    }

    #[test]
    fn on_change_is_not_called_when_the_value_does_not_change() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().slider(0., logging(&log)));
        tab(&mut ui);
        key(&mut ui, "left");
        key(&mut ui, "home");
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_focused_slider_takes_the_focus_and_shows_a_2_px_rounded_ring_outside_its_box() {
        let theme = Theme::light();
        let mut ui = ui_with(theme.slider(0.4, |_, _| {}));
        let slider = widget(&ui);
        let knob = child(&ui, child(&ui, slider, 1), 1);
        let before = centre(&ui, knob);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(slider));
        assert_eq!(ring_around(&ui, slider, theme.focus, 4.), Some(theme.radius + 4.));
        assert_eq!(ui.layout_size(slider).map(|s| (s.w, s.h)), Some((160., 20.)));
        assert_eq!(centre(&ui, knob), before, "the knob does not move");
    }

    #[test]
    fn a_drag_under_a_scale_of_2_moves_the_knob_with_the_pointer() {
        let log = Log::default();
        let root =
            organza::div().absolute().left(150.).top(100.).scale(2.).child(Theme::light().slider(0., logging(&log)));
        let mut ui = ui_with(root);
        let wrapper = widget(&ui);
        let slider = child(&ui, wrapper, 0);
        let knob = child(&ui, child(&ui, slider, 1), 1);
        let at = drawn_centre_at_2(&ui, wrapper, knob);
        press(&mut ui, at);
        ui.dispatch(organza::Event::MouseMove { pos: point(at.x + 40., at.y) });
        ui.prepare();
        let v = *log.borrow().last().expect("the drag changed the value");
        assert!((v - 20. / 142.).abs() < 0.001, "20 px of local travel over 142 px: {v}");
        release(&mut ui, point(at.x + 40., at.y));
    }

    #[test]
    fn a_slot_given_to_a_slider_is_the_slider_and_its_knob_still_moves() {
        let slot = organza::Slot::default();
        let mut ui = ui_with(Theme::light().slider(0., |_, _| {}).slot(&slot));
        assert_eq!(slot.get(), Some(widget(&ui)));
        let track = widget(&ui);
        click_on(&mut ui, track);
        assert!(knob_centre_is(&ui, 9. + 0.5 * 142.), "{}", knob_centre(&ui));
    }

    #[test]
    fn on_change_may_change_the_slider_again_and_that_change_is_shown_without_a_second_call() {
        let log = Log::default();
        let slot = organza::Slot::default();
        let (inner, seen) = (slot.clone(), log.clone());
        let mut ui = ui_with(
            Theme::light()
                .slider(0.5, move |ui, v| {
                    seen.borrow_mut().push(v);
                    if let Some(id) = inner.get() {
                        ui.focus(id);
                        ui.key(&organza::Key { name: "right".into(), ..Default::default() });
                    }
                })
                .slot(&slot),
        );
        let slider = widget(&ui);
        press(&mut ui, point(9. + 0.6 * 142., 10.));
        assert_eq!(*log.borrow(), vec![0.6], "the nested change does not call on_change");
        assert!(knob_centre_is(&ui, 9. + 0.65 * 142.), "the nested change is shown: {}", knob_centre(&ui));
        release(&mut ui, point(9. + 0.6 * 142., 10.));
        assert_eq!(slot.get(), Some(slider));
    }

    #[test]
    fn the_knob_follows_a_resize_of_a_full_width_slider_without_a_handler() {
        let mut ui = ui_with(Theme::light().slider(0.5, |_, _| {}).w_full());
        assert!(knob_centre_is(&ui, 9. + 0.5 * (400. - 18.)));
        ui.set_viewport(organza::size(500., 300.), 1.);
        ui.prepare();
        assert!(knob_centre_is(&ui, 9. + 0.5 * (500. - 18.)), "{}", knob_centre(&ui));
    }
}
