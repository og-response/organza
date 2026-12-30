//! The steps of something that takes several pages, such as an order.

use std::rc::Rc;

use organza::style::Display;
use organza::{Canvas, Color, Cursor, El, FONT_MEDIUM, Lasting, Local, Role, Slot, Ui, canvas, div, text};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::toggle::check_mark;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The side of the circle of a step, and of the check mark in it.
const CIRCLE: f32 = 26.;
const MARK: f32 = 14.;
/// The least length of the line between two steps.
const LINE: f32 = 16.;

/// The nodes of a step.
#[derive(Clone, Default)]
struct Step {
    root: Slot,
    circle: Slot,
    number: Slot,
    mark: Slot,
    title: Slot,
    /// The line to the next step.
    line: Slot,
}

struct Stepper {
    theme: Given<Theme>,
    steps: Given<Vec<Step>>,
    at: Value<usize>,
    on_change: Callback<usize>,
}

/// How a step looks: the fill and the edge of its circle, its number, its title and the line after it.
struct Look {
    fill: Color,
    edge: Color,
    number: Color,
    title: Color,
    line: Color,
}

fn look(theme: &Theme, step: usize, at: usize) -> Look {
    let Theme { surface, border, text, muted, accent, on_accent, .. } = *theme;
    match step.cmp(&at) {
        std::cmp::Ordering::Less => Look { fill: accent, edge: accent, number: on_accent, title: text, line: accent },
        std::cmp::Ordering::Equal => Look { fill: surface, edge: accent, number: text, title: text, line: border },
        std::cmp::Ordering::Greater => Look { fill: surface, edge: border, number: muted, title: muted, line: border },
    }
}

/// Where Tab finds `step`: a done one is a stop, and the one that the user is at only keeps the focus that it has.
fn stop(step: usize, at: usize) -> i16 {
    if step < at { 0 } else { -1 }
}

impl Stepper {
    /// Goes back to `step` for the user.
    fn press(&self, ui: &mut Ui, step: usize) {
        if step < self.at.get() && self.at.put(step) {
            self.show(ui, step);
            self.at.tell(ui, &self.on_change, step);
        }
    }
}

impl Lasting for Stepper {
    fn fits(&self, next: &Self) -> bool {
        self.at.fits(&next.at)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let more = self.steps.get().len() != next.steps.get().len();
        self.steps.take(&next.steps);
        let anew = self.theme.go_on(&next.theme) || more;
        self.at.go_on(ui, self, &next.at, anew);
    }
}

impl Show<usize> for Stepper {
    fn show(&self, ui: &mut Ui, at: usize) {
        let theme = self.theme.get();
        for (index, step) in self.steps.get().iter().enumerate() {
            let (look, is_done) = (look(&theme, index, at), index < at);
            if let Some(root) = step.root.get() {
                ui.set_disabled(root, index > at);
                ui.set_tab_index(root, stop(index, at));
                ui.set_access(root, |a| a.selected = index == at);
            }
            if let Some(circle) = step.circle.get() {
                ui.set_paint(circle, |p| (p.bg, p.border_color) = (look.fill, look.edge));
            }
            if let Some(number) = step.number.get() {
                ui.set_text_color(number, look.number);
                ui.set_style(number, |s| s.display = if is_done { Display::None } else { Display::Block });
            }
            if let Some(mark) = step.mark.get() {
                ui.set_style(mark, |s| s.display = if is_done { Display::Block } else { Display::None });
            }
            if let Some(title) = step.title.get() {
                ui.set_text_color(title, look.title);
            }
            if let Some(line) = step.line.get() {
                ui.set_bg(line, look.line);
            }
        }
    }
}

impl Theme {
    /// The titles of `steps` in a row, each with its number and a line to the
    /// next one. Those before `at` have a check mark, the one `at` is where the
    /// user is, and an `at` past the end says that all are done. A press on a
    /// done step, or Enter, goes back to it and calls `on_change` with its
    /// index; to go on is for a button of the page, which sets the
    /// [`Value`] when the step is filled in. Tab stops at each step that is
    /// done. A screen reader hears a list, with the step `at` as the chosen one and those to come turned
    /// off. The lines fill the width that the app gives it, and a title that has no room is cut.
    ///
    /// ```
    /// use organza::{Ui, div, size, text::FakeText};
    /// use organza_widgets::{Theme, Value};
    ///
    /// let (theme, at) = (Theme::light(), Value::new(0));
    /// let steps = theme.stepper(&["Address", "Payment", "Check"], &at, |_, step| println!("back to {step}"));
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(500., 200.), 1., div().child(steps));
    /// at.set(&mut ui, 1);
    /// ```
    pub fn stepper(
        &self,
        steps: &[&str],
        at: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let stepper = Rc::new(Stepper {
            theme: Given::new(self.clone()),
            steps: Given::new(steps.iter().map(|_| Step::default()).collect()),
            at: at.into(),
            on_change: Callback::new(on_change),
        });
        stepper.at.shown_by(&stepper);
        let (now, slots) = (stepper.at.get(), stepper.steps.get());
        let stepper = Local::of(&stepper);
        let mut row = Vec::with_capacity(2 * steps.len());
        for (index, (title, slots)) in steps.iter().zip(slots.iter()).enumerate() {
            let (look, is_done, press) = (look(self, index, now), index < now, stepper.clone());
            if index > 0 {
                // The line belongs to the step before it.
                let line = div().slot(&self::line(&stepper, index - 1)).flex_1().min_w(LINE).h(2.);
                row.push(line.bg(self::look(self, index - 1, now).line));
            }
            let ink = self.on_accent;
            let number = text((index + 1).to_string())
                .slot(&slots.number)
                .access_hidden()
                .text_size(self.text_size * 0.85)
                .font_weight(FONT_MEDIUM)
                .text_color(look.number)
                .when(is_done, El::hidden);
            let mark = canvas(move |c: &mut Canvas| check_mark(c, ink))
                .slot(&slots.mark)
                .size(MARK)
                .when(!is_done, El::hidden);
            let circle = div()
                .slot(&slots.circle)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .size(CIRCLE)
                .rounded_full()
                .border(2.)
                .border_color(look.edge)
                .bg(look.fill)
                .child(number)
                .child(mark);
            let title =
                text(*title).slot(&slots.title).truncate().min_w_0().text_size(self.text_size).text_color(look.title);
            row.push(
                div()
                    .slot(&slots.root)
                    .role(Role::ListItem)
                    .access_selected(index == now)
                    .focusable()
                    .tab_index(stop(index, now))
                    .cursor(Cursor::Pointer)
                    .flex_row()
                    .items_center()
                    .min_w_0()
                    .gap(8.)
                    .rounded(self.radius)
                    .focus_ring(self.focus, 2., 2.)
                    .disabled(index > now)
                    .child(circle)
                    .child(title)
                    .on_click(move |ui, _| press.get().press(ui, index)),
            );
        }
        div()
            .local(&stepper)
            .role(Role::List)
            .flex_row()
            .items_center()
            .min_w_0()
            .gap(10.)
            .disabled_opacity(DISABLED)
            .children(row)
    }
}

/// The slot of the line after the step `index`.
fn line(stepper: &Local<Rc<Stepper>>, index: usize) -> Slot {
    stepper.get().steps.get()[index].line.clone()
}

#[cfg(test)]
mod tests {
    use organza::{NodeId, Role, Ui, div};

    use crate::test_support::*;
    use crate::{Theme, Value};

    const STEPS: [&str; 3] = ["Address", "Payment", "Check"];

    /// The step `index`: a line stands between two of them.
    fn step(ui: &Ui, index: usize) -> NodeId {
        child(ui, widget(ui), 2 * index)
    }

    #[test]
    fn a_done_step_goes_back_and_one_to_come_does_nothing() {
        let (theme, log, at) = (Theme::light(), Log::default(), Value::new(1));
        let mut ui = ui_with(theme.stepper(&STEPS, &at, logging(&log)));
        for index in [2, 1, 0] {
            let node = step(&ui, index);
            click_on(&mut ui, node);
        }
        assert_eq!((log.borrow().clone(), at.get()), (vec![0], 0));
        let circle = child(&ui, step(&ui, 0), 0);
        assert!(filled_with(&ui, circle, theme.surface), "it is done no more");
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn the_app_goes_on_and_the_steps_before_get_their_marks_and_lines() {
        let (theme, at) = (Theme::light(), Value::new(0));
        let mut ui = ui_with(theme.stepper(&STEPS, &at, |_, _| {}).w(390.));
        let marks = |ui: &Ui| {
            [0, 1, 2].map(|index| {
                let circle = child(ui, step(ui, index), 0);
                ui.layout_size(child(ui, circle, 1)).is_some_and(|size| size.w > 0.)
            })
        };
        assert_eq!(marks(&ui), [false; 3]);
        at.set(&mut ui, 2);
        ui.prepare();
        assert_eq!(marks(&ui), [true, true, false]);
        assert_eq!(ui.paint(child(&ui, widget(&ui), 3)).map(|p| p.bg), Some(theme.accent));
        at.set(&mut ui, 3);
        ui.prepare();
        assert_eq!(marks(&ui), [true; 3], "all are done");
        let line = ui.bounds(child(&ui, widget(&ui), 1)).expect("laid out");
        assert!(line.w > super::LINE, "the lines fill the width");
    }

    #[test]
    fn tab_stops_at_the_done_steps_alone_and_a_screen_reader_hears_which_they_are() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().stepper(&STEPS, 2, logging(&log)));
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(step(&ui, 0)));
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(step(&ui, 1)));
        key(&mut ui, "enter");
        assert_eq!(*log.borrow(), [1]);
        let tree = ui.access_tree();
        assert_eq!(tree[0].role, Role::List);
        let heard: Vec<_> = tree[1..].iter().map(|n| (n.role, n.label.as_str(), n.selected, n.disabled)).collect();
        let wanted = [("Address", false, false), ("Payment", true, false), ("Check", false, true)];
        assert_eq!(heard, wanted.map(|(title, here, off)| (Role::ListItem, title, here, off)));
    }

    #[test]
    fn the_focus_stays_at_the_step_that_enter_went_back_to() {
        let (theme, at) = (Theme::light(), Value::new(2));
        let steps = theme.stepper(&STEPS, &at, |_, _| {});
        let mut ui = ui_with(div().flex_col().child(steps).child(theme.button("Next")));
        let next = child(&ui, widget(&ui), 1);
        let first = child(&ui, child(&ui, widget(&ui), 0), 0);
        tab(&mut ui);
        key(&mut ui, "enter");
        assert_eq!((at.get(), ui.focused()), (0, Some(first)));
        for _ in 0..2 {
            tab(&mut ui);
            assert_eq!(ui.focused(), Some(next), "Tab does not stop at the step where the user is");
        }
        at.set(&mut ui, 1);
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(first), "until it is done again");
    }

    #[test]
    fn titles_without_room_are_cut_in_the_width_there_is() {
        let ui = ui_with(div().w(200.).child(Theme::light().stepper(&STEPS, 0, |_, _| {})));
        let row = child(&ui, widget(&ui), 0);
        let last = ui.bounds(child(&ui, row, 4)).expect("laid out");
        assert!(last.x + last.w <= 200.5, "{last:?}");
    }
}
