//! Meters: how full or how high something is, with the limits that it should keep.

use std::ops::RangeInclusive;
use std::rc::Rc;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{AccessValue, Color, El, Lasting, Local, Role, Slot, Ui, div};

use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The width of a meter that the app does not size.
const WIDTH: f32 = 160.;
/// The height of a meter.
const HEIGHT: f32 = 8.;
/// The width of the cut at a limit.
const MARK: f32 = 2.;

/// The state of a meter.
struct Meter {
    value: Value<f32>,
    scale: Given<Scale>,
    root: Slot,
    fill: Slot,
}

/// What a meter measures with, and the colours for it.
struct Scale {
    least: f32,
    most: f32,
    good: RangeInclusive<f32>,
    success: Color,
    warning: Color,
}

impl Scale {
    fn fit(&self, value: f32) -> f32 {
        if value.is_nan() { self.least } else { value.min(self.most).max(self.least) }
    }

    /// Where `value` is between the ends, from 0 to 1.
    fn share(&self, value: f32) -> f32 {
        let room = self.most - self.least;
        if room > 0. { (self.fit(value) - self.least) / room } else { 0. }
    }

    fn ink(&self, value: f32) -> Color {
        if self.good.contains(&value) { self.success } else { self.warning }
    }

    fn access(&self, now: f32) -> AccessValue {
        AccessValue::Number { now, min: self.least, max: self.most }
    }
}

impl Lasting for Meter {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.scale.take(&next.scale);
        self.value.go_on(ui, self, &next.value, false);
    }
}

impl Show<f32> for Meter {
    fn show(&self, ui: &mut Ui, value: f32) {
        let scale = self.scale.get();
        let value = scale.fit(value);
        self.value.put(value);
        if let (Some(root), Some(fill)) = (self.root.get(), self.fill.get()) {
            ui.set_access(root, |a| a.value = scale.access(value));
            ui.set_style(fill, |s| s.size.width = Dimension::Percent(scale.share(value)));
            ui.set_bg(fill, scale.ink(value));
        }
    }
}

impl Theme {
    /// A bar that shows where `value` is in `range`, such as the space used on a
    /// disk. `good` is the part of the range that is as it should be. The bar has
    /// the success colour there and the warning colour outside, and a cut marks
    /// each limit. A disk of 500 GB that should keep 50 free has the range
    /// `0. ..=500.` and is good in `0. ..=450.`; a battery is good in
    /// `20. ..=100.`. Give it a [`Value`] to set it later, and an `access_label`
    /// with what it measures. It is 160 px wide unless the app sets a width. For
    /// work that goes on use [`Theme::progress`].
    pub fn meter(&self, value: impl Into<Value<f32>>, range: RangeInclusive<f32>, good: RangeInclusive<f32>) -> El {
        let scale = Given::new(Scale {
            least: *range.start(),
            most: range.end().max(*range.start()),
            good,
            success: self.success,
            warning: self.warning,
        });
        let meter = Rc::new(Meter { value: value.into(), scale, root: Slot::default(), fill: Slot::default() });
        let scale = meter.scale.get();
        let value = scale.fit(meter.value.get());
        meter.value.put(value);
        meter.value.shown_by(&meter);
        let limits =
            [*scale.good.start(), *scale.good.end()].into_iter().filter(|&l| l > scale.least && l < scale.most);
        let marks = limits.map(|limit| {
            let at = LengthPercentageAuto::Percent(scale.share(limit));
            let mark = div().absolute().top(0.).bottom(0.).w(MARK).translate(-MARK / 2., 0.).bg(self.background);
            mark.style(|s| s.inset.left = at)
        });
        let fill = div()
            .slot(&meter.fill)
            .h_full()
            .rounded_full()
            .bg(scale.ink(value))
            .style(|s| s.size.width = Dimension::Percent(scale.share(value)));
        let shared = Local::of(&meter);
        div()
            .local(&shared)
            .slot(&meter.root)
            .role(Role::Progress)
            .access_value(scale.access(value))
            .relative()
            .flex_shrink_0()
            .w(WIDTH)
            .h(HEIGHT)
            .rounded_full()
            .overflow_hidden()
            .bg(self.border)
            .child(fill)
            .children(marks)
            // A bar does not scroll, so this is never called. It keeps the state as long as its node.
            .on_scroll_metrics(move |_, _, _| _ = &shared)
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, Role, Ui};

    use crate::test_support::*;
    use crate::{Theme, Value};

    fn number(now: f32, min: f32, max: f32) -> AccessValue {
        AccessValue::Number { now, min, max }
    }

    #[test]
    fn the_bar_is_filled_by_its_place_in_the_range_and_warns_past_a_limit() {
        let (theme, heat) = (Theme::light(), Value::new(60.));
        let mut ui = ui_with(theme.meter(&heat, 20. ..=100., 40. ..=80.).access_label("Heat"));
        let bar = widget(&ui);
        let look = |ui: &Ui| {
            let fill = child(ui, bar, 0);
            (ui.bounds(fill).unwrap().w, ui.paint(fill).unwrap().bg)
        };
        assert_eq!(look(&ui), (80., theme.success));
        for (to, now, wide, ink) in [
            (80., 80., 120., theme.success),
            (80.5, 80.5, 121., theme.warning),
            (30., 30., 20., theme.warning),
            (400., 100., 160., theme.warning),
            (f32::NAN, 20., 0., theme.warning),
        ] {
            heat.set(&mut ui, to);
            ui.prepare();
            assert_eq!((look(&ui), heat.get()), ((wide, ink), now), "set to {to}");
            assert_eq!(ui.access_tree()[0].value, number(now, 20., 100.));
        }
        let node = &ui.access_tree()[0];
        assert_eq!((node.role, node.label.as_str(), node.can_adjust), (Role::Progress, "Heat", false));
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn a_cut_marks_each_limit_within_the_range() {
        let marks = |good| {
            let ui = ui_with(Theme::light().meter(50., 0. ..=100., good));
            let bar = widget(&ui);
            ui.children(bar)[1..].iter().map(|&m| ui.drawn_bounds(m).unwrap().center().x).collect::<Vec<_>>()
        };
        assert_eq!(marks(25. ..=75.), [40., 120.]);
        assert_eq!(marks(0. ..=90.), [144.]);
        assert_eq!(marks(20. ..=100.), [32.]);
        assert!(marks(0. ..=100.).is_empty());
    }

    #[test]
    fn a_range_with_no_room_or_the_wrong_way_round_gives_an_empty_bar() {
        for (range, now) in [(5. ..=5., 5.), (9. ..=1., 9.)] {
            let ui = ui_with(Theme::light().meter(7., range, 0. ..=10.));
            assert_eq!(ui.bounds(child(&ui, widget(&ui), 0)).unwrap().w, 0.);
            assert_eq!(ui.access_tree()[0].value, number(now, now, now));
        }
    }
}
