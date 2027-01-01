//! Radio groups: a column of choices, of which one is chosen.

use organza::{Color, Cursor, El, Role, Slot, Ui, div, text};

use crate::choice::Choice;
use crate::{Theme, Value};

/// The side of a radio button's circle, as large as the box of a checkbox.
const CIRCLE: f32 = 18.;
/// The side of the dot in the chosen circle.
const DOT: f32 = 8.;

impl Theme {
    /// A column of `options` with a circle before each, of which the `chosen`
    /// one is filled. A press on a circle or its label chooses it and calls
    /// `on_change` with its index. Tab stops at the chosen one, and the arrow
    /// keys, Home and End choose another. With a `chosen` past the end none is
    /// filled. Give it a [`Value`] to read and set the choice from outside, and
    /// an `access_label` with the question that it answers.
    pub fn radio_group(
        &self,
        options: &[&str],
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let held = chosen.into();
        let chosen = held.get();
        let circles: Vec<Slot> = options.iter().map(|_| Slot::default()).collect();
        let dots: Vec<Slot> = options.iter().map(|_| Slot::default()).collect();
        // The fill of the circle, its border and the dot.
        let look = [(self.resting()[0], self.edge(), Color::TRANSPARENT), (self.accent, self.accent, self.on_accent)];
        let choice = Choice::new(
            self,
            options.len(),
            held,
            {
                let (circles, dots) = (circles.clone(), dots.clone());
                move |ui: &mut Ui, index: usize, on: bool| {
                    let (fill, edge, dot) = look[usize::from(on)];
                    if let (Some(circle), Some(mark)) = (circles[index].get(), dots[index].get()) {
                        ui.set_paint(circle, |p| (p.bg, p.border_color) = (fill, edge));
                        ui.set_bg(mark, dot);
                    }
                }
            },
            on_change,
        );
        let rows = options.iter().enumerate().map(|(i, option)| {
            let (fill, edge, dot) = look[usize::from(i == chosen)];
            let circle = div()
                .slot(&circles[i])
                .flex_shrink_0()
                .size(CIRCLE)
                .flex_row()
                .items_center()
                .justify_center()
                .rounded_full()
                .border(1.)
                .border_color(edge)
                .invalid_border_color(self.danger)
                .bg(fill)
                .child(div().slot(&dots[i]).size(DOT).rounded_full().bg(dot));
            let row = div()
                .cursor(Cursor::Pointer)
                .flex_row()
                .items_center()
                .gap(8.)
                .rounded(self.radius)
                .focus_ring(self.focus, 2., 2.)
                .child(circle)
                .child(text(*option).text_size(self.text_size).text_color(self.text));
            choice.item(i, Role::RadioButton, row)
        });
        choice.root(choice.row(div().role(Role::RadioGroup).flex_col().items_start().gap(10.).children(rows)))
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, NodeId, Role, Ui};

    use crate::test_support::*;
    use crate::{Theme, Value};

    const OPTIONS: [&str; 3] = ["Every day", "Every week", "Never"];

    fn filled(ui: &Ui) -> Vec<bool> {
        let accent = Theme::light().accent;
        let circle = |row: NodeId| ui.paint(child(ui, row, 0)).map(|p| p.bg);
        ui.children(widget(ui)).into_iter().map(|row| circle(row) == Some(accent)).collect()
    }

    #[test]
    fn a_press_on_a_label_chooses_it_alone() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().radio_group(&OPTIONS, 0, logging(&log)));
        assert_eq!(filled(&ui), [true, false, false]);
        let label = child(&ui, child(&ui, widget(&ui), 2), 1);
        click_on(&mut ui, label);
        click_on(&mut ui, label);
        assert_eq!((filled(&ui), log.borrow().clone()), (vec![false, false, true], vec![2]));
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn tab_stops_once_and_the_arrow_keys_choose() {
        let log = Log::default();
        let page = organza::div()
            .flex_col()
            .child(Theme::light().radio_group(&OPTIONS, 1, logging(&log)))
            .child(Theme::light().button("Next"));
        let mut ui = ui_with(page);
        let group = child(&ui, widget(&ui), 0);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(child(&ui, group, 1)));
        assert_eq!(ring_around(&ui, child(&ui, group, 1), Theme::light().focus, 4.), Some(10.));
        key(&mut ui, "down");
        key(&mut ui, "down");
        assert_eq!(*log.borrow(), [2, 0]);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(child(&ui, widget(&ui), 1)), "Tab leaves the group");
    }

    #[test]
    fn a_choice_set_from_outside_shows_and_is_heard_and_calls_nothing() {
        let (log, chosen) = (Log::default(), Value::new(5));
        let mut ui = ui_with(Theme::light().radio_group(&OPTIONS, &chosen, logging(&log)).access_label("Remind me"));
        assert_eq!(filled(&ui), [false; 3]);
        chosen.set(&mut ui, 1);
        assert_eq!(filled(&ui), [false, true, false]);
        let tree = ui.access_tree();
        assert_eq!((tree[0].role, tree[0].label.as_str()), (Role::RadioGroup, "Remind me"));
        assert_eq!((tree[2].role, tree[2].value.clone()), (Role::RadioButton, AccessValue::Toggled(true)));
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn with_no_options_nothing_happens() {
        let mut ui = ui_with(Theme::light().radio_group(&[], 0, |_, _| {}));
        tab(&mut ui);
        assert!(!key(&mut ui, "down"));
    }
}
