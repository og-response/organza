//! A segmented control: a few short choices side by side, with a pill on the chosen one.

use std::cell::Cell;
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{Cursor, Curve, El, NodeId, Role, Slot, Timing, Ui, div, point, text};

use crate::choice::Choice;
use crate::{Theme, Value};

/// The space between the pill and the edge of the control.
pub(crate) const INSET: f32 = 2.;
/// The height of a segment, without the inset.
pub(crate) const HEIGHT: f32 = 28.;
/// How long the pill takes to reach another segment.
const SLIDE: Duration = Duration::from_millis(160);

impl Theme {
    /// A segmented control: two to five short `options` side by side, all as wide
    /// as the widest, with a pill on the `chosen` one. A press on another moves
    /// the pill there and calls `on_change` with its index. Tab stops at the
    /// chosen one, and the arrow keys, Home and End choose another. With a
    /// `chosen` past the end there is no pill. Give it a [`Value`] to read and
    /// set the choice from outside. For pages with titles use [`Theme::tabs`].
    pub fn segmented(
        &self,
        options: &[&str],
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let count = options.len();
        let held = chosen.into();
        let chosen = held.get();
        let labels: Vec<Slot> = options.iter().map(|_| Slot::default()).collect();
        let pill = Slot::default();
        let (ink, on_ink) = (self.text, self.on_accent);
        let share = move |index: usize| index as f32 / count as f32;
        let choice = Choice::new(
            self,
            count,
            held,
            {
                let (labels, pill) = (labels.clone(), pill.clone());
                let before = Cell::new(None);
                move |ui: &mut Ui, index: usize, on: bool| {
                    if let Some(label) = labels[index].get() {
                        ui.set_text_color(label, if on { on_ink } else { ink });
                    }
                    let Some(pill) = pill.get() else { return };
                    // The item that was chosen is drawn first, so the pill stays hidden when none is now.
                    ui.set_opacity(pill, if on { 1. } else { 0. });
                    if on {
                        slide(ui, pill, before.take(), share(index), count);
                    } else {
                        before.set(Some(share(index)));
                        ui.set_style(pill, |s| s.inset.left = LengthPercentageAuto::Percent(0.));
                    }
                }
            },
            on_change,
        );
        let segments = options.iter().enumerate().map(|(i, option)| {
            let label = text(*option)
                .slot(&labels[i])
                .truncate()
                .min_w_0()
                .text_size(self.text_size)
                .text_color(if i == chosen { on_ink } else { ink });
            let segment = div()
                .cursor(Cursor::Pointer)
                .min_w_0()
                .h(HEIGHT)
                .px(12.)
                .flex_row()
                .items_center()
                .justify_center()
                .rounded(self.radius - INSET)
                .focus_ring(self.focus, 2., INSET)
                .child(label);
            choice.item(i, Role::RadioButton, segment)
        });
        let pill = div()
            .slot(&pill)
            .absolute()
            .top(0.)
            .bottom(0.)
            .rounded(self.radius - INSET)
            .bg(self.accent)
            .opacity(if chosen < count { 1. } else { 0. })
            .style(|s| {
                s.inset.left = LengthPercentageAuto::Percent(if chosen < count { share(chosen) } else { 0. });
                s.size.width = Dimension::Percent(share(1));
            });
        let row = div().relative().grid_cols(count).child(pill).children(segments);
        let el = div().role(Role::RadioGroup).flex_shrink_0().p(INSET).rounded(self.radius).bg(self.hover).child(row);
        choice.root(choice.row(el))
    }
}

/// Moves the pill from `before` to `to`, shares of the control with `count` segments. It is
/// laid out there at once, and drawn on its way there from where it is now, so
/// that the slide itself lays out nothing.
pub(crate) fn slide(ui: &mut Ui, pill: NodeId, before: Option<f32>, to: f32, count: usize) {
    let (Some(paint), Some(bounds)) = (ui.paint(pill), ui.bounds(pill)) else { return };
    let left = before.unwrap_or(to);
    let from = paint.transform.translate.x + (left - to) * bounds.w * count as f32;
    ui.set_style(pill, |s| s.inset.left = LengthPercentageAuto::Percent(to));
    let at = move |ui: &mut Ui, pill: NodeId, x: f32| ui.set_paint(pill, |p| p.transform.translate = point(x, 0.));
    at(ui, pill, from);
    ui.animate(pill, Timing::ease(SLIDE, Curve::Out), move |ui, pill, t| at(ui, pill, from * (1. - t)));
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, NodeId, Role, Ui};

    use crate::test_support::*;
    use crate::{Theme, Value};

    const OPTIONS: [&str; 3] = ["Day", "Week", "The whole year"];

    fn row(ui: &Ui) -> NodeId {
        child(ui, widget(ui), 0)
    }

    /// The left edge and the width of the pill, and of the segment `index`, as they are drawn.
    fn pill_and(ui: &Ui, index: usize) -> [(f32, f32); 2] {
        [0, index + 1].map(|i| ui.drawn_bounds(child(ui, row(ui), i)).map(|b| (b.x, b.w)).expect("laid out"))
    }

    fn control(log: &Log<usize>, chosen: impl Into<Value<usize>>) -> Ui {
        ui_with(organza::div().flex_row().child(Theme::light().segmented(&OPTIONS, chosen, logging(log))))
    }

    fn in_row(ui: &Ui) -> NodeId {
        child(ui, child(ui, widget(ui), 0), 0)
    }

    #[test]
    fn the_segments_are_as_wide_as_the_widest_and_the_pill_covers_the_chosen_one() {
        let ui = ui_with(Theme::light().segmented(&OPTIONS, 1, |_, _| {}));
        let [pill, segment] = pill_and(&ui, 1);
        assert_eq!(pill, segment);
        assert_eq!(pill_and(&ui, 0)[1].1, pill_and(&ui, 2)[1].1);
        let ui = control(&Log::default(), 0);
        let label = ui.children(in_row(&ui)).into_iter().skip(1).map(|s| ui.bounds(child(&ui, s, 0)).unwrap().w);
        let widest = label.fold(0., f32::max);
        assert!((ui.bounds(in_row(&ui)).unwrap().w - 3. * (widest + 24.)).abs() < 1., "no wider than it needs");
    }

    #[test]
    fn a_press_slides_the_pill_there_and_then_nothing_moves() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().segmented(&OPTIONS, 0, logging(&log)));
        let start = std::time::Instant::now();
        ui.advance_to(start);
        let last = child(&ui, row(&ui), 3);
        click_on(&mut ui, last);
        ui.advance_to(start + super::SLIDE / 2);
        ui.prepare();
        let [pill, segment] = pill_and(&ui, 2);
        assert!(pill.0 > pill_and(&ui, 0)[1].0 && pill.0 < segment.0, "on its way at half the time");
        let back = child(&ui, row(&ui), 1);
        click_on(&mut ui, back);
        assert!((pill_and(&ui, 2)[0].0 - pill.0).abs() < 0.01, "it turns round where it is");
        click_on(&mut ui, last);
        ui.advance_to(start + super::SLIDE * 2);
        ui.prepare();
        let [pill, segment] = pill_and(&ui, 2);
        assert!((pill.0 - segment.0).abs() < 0.01);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
        assert_eq!(*log.borrow(), [2, 0, 2]);
    }

    #[test]
    fn with_reduced_motion_the_pill_is_there_at_once() {
        let mut ui = ui_with(Theme::light().segmented(&OPTIONS, 0, |_, _| {}));
        ui.set_reduced_motion(true);
        let last = child(&ui, row(&ui), 3);
        click_on(&mut ui, last);
        let [pill, segment] = pill_and(&ui, 2);
        assert!((pill.0 - segment.0).abs() < 0.01);
        assert!(!ui.wants_frame());
    }

    #[test]
    fn past_the_end_there_is_no_pill_until_one_is_chosen() {
        let chosen = Value::new(7);
        let mut ui = ui_with(Theme::light().segmented(&OPTIONS, &chosen, |_, _| {}));
        let opacity = |ui: &Ui| ui.paint(child(ui, row(ui), 0)).unwrap().opacity;
        assert_eq!(opacity(&ui), 0.);
        chosen.set(&mut ui, 1);
        assert_eq!(opacity(&ui), 1.);
        chosen.set(&mut ui, 7);
        assert_eq!(opacity(&ui), 0.);
    }

    #[test]
    fn the_arrow_keys_choose_and_a_screen_reader_hears_radio_buttons() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().segmented(&OPTIONS, 0, logging(&log)));
        tab(&mut ui);
        assert!(focus_drawn(&ui, Theme::light().focus));
        key(&mut ui, "right");
        assert_eq!(*log.borrow(), [1]);
        let tree = ui.access_tree();
        assert_eq!(tree[0].role, Role::RadioGroup);
        let heard: Vec<_> = tree[1..].iter().map(|n| (n.role, n.label.as_str(), n.value.clone())).collect();
        let button = |label, on| (Role::RadioButton, label, AccessValue::Toggled(on));
        assert_eq!(heard, [button("Day", false), button("Week", true), button("The whole year", false)]);
    }
}
