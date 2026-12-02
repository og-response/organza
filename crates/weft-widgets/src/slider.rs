//! Sliders: a value from 0 to 1, set by a press or a drag on the track and by
//! the arrow keys.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use weft::taffy::prelude::{Dimension, LengthPercentageAuto};
use weft::{Cursor, DragEvent, DragPhase, El, Slot, Ui, div, point};

use crate::Theme;

/// The knob's side, and so the inset the track keeps at each end.
const KNOB: f32 = 18.;
/// The width of a slider the app does not size.
const WIDTH: f32 = 160.;
/// The height of a slider's box.
const HEIGHT: f32 = 20.;
/// How far an arrow key moves the value.
const STEP: f32 = 0.05;

/// What a slider calls when the value changes.
type OnChange = Box<dyn FnMut(&mut Ui, f32)>;

/// The state a slider's handlers share.
struct Shared {
    value: Cell<f32>,
    fill: Slot,
    knob: Slot,
    on_change: RefCell<OnChange>,
}

impl Shared {
    /// Sets the value, moves the knob and the fill, and calls `on_change` when
    /// the value changed.
    fn set(&self, ui: &mut Ui, value: f32) {
        let value = clamp_unit(value);
        if value == self.value.get() {
            return;
        }
        self.value.set(value);
        if let Some(k) = self.knob.get() {
            ui.set_style(k, |s| {
                s.inset.left = LengthPercentageAuto::percent(value);
            });
        }
        if let Some(f) = self.fill.get() {
            ui.set_style(f, |s| s.size.width = Dimension::percent(value));
        }
        (self.on_change.borrow_mut())(ui, value);
    }
}

impl Theme {
    /// A slider at `value`, from 0 to 1. The value is clamped, and NaN counts as
    /// 0. A press on the track moves the knob there and starts a drag; the
    /// arrow keys move it by 0.05 and Home and End go to the ends. `on_change`
    /// is called only when the value changes.
    pub fn slider(&self, value: f32, on_change: impl FnMut(&mut Ui, f32) + 'static) -> El {
        let value = clamp_unit(value);
        let shared = Rc::new(Shared {
            value: Cell::new(value),
            fill: Slot::default(),
            knob: Slot::default(),
            on_change: RefCell::new(Box::new(on_change)),
        });
        let rail = div().absolute().left(0.).right(0.).top(8.).h(4.).rounded(2.).bg(self.border);
        let fill = div()
            .slot(&shared.fill)
            .absolute()
            .left(0.)
            .top(8.)
            .h(4.)
            .rounded(2.)
            .bg(self.accent)
            .style(|s| s.margin.left = LengthPercentageAuto::length(-KNOB / 2.))
            .style(|s| s.size.width = Dimension::percent(value));
        let knob = div()
            .slot(&shared.knob)
            .absolute()
            .top(1.)
            .size(KNOB)
            .rounded_full()
            .bg(self.surface)
            .border(2.)
            .border_color(self.accent)
            .style(|s| s.margin.left = LengthPercentageAuto::length(-KNOB / 2.))
            .style(|s| s.inset.left = LengthPercentageAuto::percent(value));
        let track = div().absolute().left(KNOB / 2.).right(KNOB / 2.).top(0.).bottom(0.).child(fill).child(knob);
        let (drag, keys) = (shared.clone(), shared);
        div()
            .w(WIDTH)
            .h(HEIGHT)
            .focusable()
            .cursor(Cursor::Pointer)
            .focus_shadow(self.focus, point(0., 0.), 0., 2.)
            .child(rail)
            .child(track)
            .on_drag(move |ui, id, e: DragEvent| {
                if e.phase != DragPhase::End {
                    let width = ui.layout_size(id).map_or(WIDTH, |s| s.w);
                    drag.set(ui, fraction_at(e.local.x, width));
                }
            })
            .on_key(move |ui, _, key| {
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
fn clamp_unit(v: f32) -> f32 {
    if v.is_nan() { 0. } else { v.clamp(0., 1.) }
}

/// The value under the knob's centre at `x`, in a slider of `width`.
fn fraction_at(x: f32, width: f32) -> f32 {
    if width <= KNOB { 0. } else { (x - KNOB / 2.) / (width - KNOB) }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use weft::{Ui, point};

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
        ui.dispatch(weft::Event::MouseMove { pos: point(9. + 0.75 * 142., 10.) });
        ui.prepare();
        assert!(knob_centre_is(&ui, 9. + 0.75 * 142.));
        release(&mut ui, point(9. + 0.75 * 142., 10.));
        ui.dispatch(weft::Event::MouseMove { pos: point(9. + 0.1 * 142., 10.) });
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
    fn the_knob_follows_a_resize_of_a_full_width_slider_without_a_handler() {
        let mut ui = ui_with(Theme::light().slider(0.5, |_, _| {}).w_full());
        assert!(knob_centre_is(&ui, 9. + 0.5 * (400. - 18.)));
        ui.set_viewport(weft::size(500., 300.), 1.);
        ui.prepare();
        assert!(knob_centre_is(&ui, 9. + 0.5 * (500. - 18.)), "{}", knob_centre(&ui));
    }
}
