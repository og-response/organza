//! Number fields: a text field for a number, with arrows that step it.

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;
use std::time::Duration;

use organza::{Canvas, Cursor, DragPhase, El, Key, Lasting, Local, NodeId, Slot, Ui, canvas, div};

use crate::callback::Callback;
use crate::select::chevron;
use crate::value::Show;
use crate::{Theme, Value};

/// The width of a number field the app does not size.
const WIDTH: f32 = 120.;
/// The width of the arrows.
const ARROWS: f32 = 24.;
/// How many steps Page Up, Page Down and Shift with an arrow go.
const MANY: f64 = 10.;
/// How long an arrow is held until it steps on by itself, and the time between two such steps.
const HOLD: Duration = Duration::from_millis(400);
const AGAIN: Duration = Duration::from_millis(60);
/// The opacity of an arrow that has no more to go.
const SPENT: f32 = 0.35;

/// The numbers that a field takes.
#[derive(Clone, Copy, PartialEq)]
struct Range {
    least: f64,
    most: f64,
    step: f64,
    /// The digits after the point, as many as the step has.
    places: usize,
}

struct Number {
    value: Value<f64>,
    range: Cell<Range>,
    field: Slot,
    arrows: [Slot; 2],
    /// Whether the arrow that is held goes up.
    up: Cell<bool>,
    on_change: Callback<f64>,
}

/// The digits after the point that `step` is written with, at most nine.
fn places(step: f64) -> usize {
    let words = format!("{step:.9}");
    let digits = words.split_once('.').map_or("", |(_, digits)| digits);
    digits.trim_end_matches('0').len()
}

/// The number that `words` say. A comma is a point when it is the only mark, and else it parts the thousands, as spaces do.
fn parse(words: &str) -> Option<f64> {
    let plain: String = words.chars().filter(|c| !c.is_whitespace() && *c != '_').collect();
    let plain = plain.replace('−', "-");
    let one_comma = plain.matches(',').count() == 1 && !plain.contains('.');
    let plain = plain.replace(',', if one_comma { "." } else { "" });
    plain.parse().ok().filter(|number: &f64| number.is_finite())
}

impl Number {
    /// `number` within the range and with the digits that the step has.
    fn fit(&self, number: f64) -> f64 {
        let Range { least, most, .. } = self.range.get();
        let number = if number.is_nan() { least } else { number.min(most).max(least) };
        // The text that is shown and the value are one number. A range may end between two of them.
        self.words(number).parse().unwrap_or(number).min(most).max(least)
    }

    fn words(&self, number: f64) -> String {
        let words = format!("{number:.*}", self.range.get().places);
        match words.strip_prefix('-') {
            Some(rest) if rest.chars().all(|c| matches!(c, '0' | '.')) => rest.to_string(),
            _ => words,
        }
    }

    /// The number in the field, or the last one when those words are none.
    fn typed(&self, ui: &Ui) -> f64 {
        self.field.get().and_then(|field| ui.input_text(field)).and_then(parse).unwrap_or(self.value.get())
    }

    /// Takes `number` for the user, and shows it.
    fn set(&self, ui: &mut Ui, number: f64) {
        let number = self.fit(number);
        let other = self.value.put(number);
        self.show(ui, number);
        if other {
            self.value.tell(ui, &self.on_change, number);
        }
    }

    /// Takes the number in the field.
    fn take(&self, ui: &mut Ui) {
        self.set(ui, self.typed(ui));
    }

    fn step(&self, ui: &mut Ui, by: f64) {
        self.set(ui, self.typed(ui) + by * self.range.get().step);
    }

    /// Steps for as long as an arrow is held.
    fn hold(self: &Rc<Self>, ui: &mut Ui, arrow: NodeId, wait: Duration) {
        let number = self.clone();
        ui.after(arrow, wait, move |ui, arrow| {
            let before = number.value.get();
            number.step(ui, if number.up.get() { 1. } else { -1. });
            if number.value.get() != before {
                number.hold(ui, arrow, AGAIN);
            }
        });
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let many = Key { shift: false, ..key.clone() }.modifiers() == Default::default() && key.shift;
        if !many && key.modifiers() != Default::default() {
            return false;
        }
        let by = if many { MANY } else { 1. };
        match key.name.as_str() {
            "up" => self.step(ui, by),
            "down" => self.step(ui, -by),
            "pageup" if !many => self.step(ui, MANY),
            "pagedown" if !many => self.step(ui, -MANY),
            _ => return false,
        }
        true
    }
}

impl Lasting for Number {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let anew = self.range.replace(next.range.get()) != next.range.get();
        self.value.go_on(ui, self, &next.value, anew);
    }
}

impl Show<f64> for Number {
    fn show(&self, ui: &mut Ui, number: f64) {
        let number = self.fit(number);
        self.value.put(number);
        let words = self.words(number);
        if let Some(field) = self.field.get()
            && ui.input_text(field) != Some(&words)
        {
            ui.set_input_text(field, &words);
        }
        let Range { least, most, .. } = self.range.get();
        for (arrow, spent) in self.arrows.iter().zip([number >= most, number <= least]) {
            if let Some(arrow) = arrow.get() {
                ui.set_opacity(arrow, if spent { SPENT } else { 1. });
            }
        }
    }
}

impl Theme {
    /// A field for a number within `range`, with two arrows at its right that
    /// change it by `step`, again and again while they are held. It shows as many digits
    /// after the point as `step` has. Up and Down step it too, and Page Up, Page
    /// Down and Shift with Up or Down go ten steps. The user may type any
    /// number: Enter and leaving the field take it, bring it into the range and
    /// call `on_change` when it is another one, and words that are no number
    /// give way to the last one. Give it a [`Value`] to read and set the number from outside.
    pub fn number_field(
        &self,
        number: impl Into<Value<f64>>,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl FnMut(&mut Ui, f64) + 'static,
    ) -> El {
        let step = if step.is_finite() && step != 0. { step.abs() } else { 1. };
        let (least, most) = (*range.start(), range.end().max(*range.start()));
        let number = Rc::new(Number {
            value: number.into(),
            range: Cell::new(Range { least, most, step, places: places(step) }),
            field: Slot::default(),
            arrows: Default::default(),
            up: Cell::new(true),
            on_change: Callback::new(on_change),
        });
        let first = number.fit(number.value.get());
        number.value.put(first);
        number.value.shown_by(&number);
        let shared = Local::of(&number);
        let (submit, leave, keys) = (shared.clone(), shared.clone(), shared.clone());
        let field = self
            .text_field(&number.words(first))
            .slot(&number.field)
            .tabular_numbers()
            .w_full()
            .pr(ARROWS + 6.)
            .on_submit(move |ui, _| submit.get().take(ui))
            .on_focus_visible(move |ui, _, on| {
                if !on {
                    leave.get().take(ui);
                }
            })
            .on_key(move |ui, _, key| keys.get().key(ui, key));
        let ink = self.muted;
        let arrow = |up: bool| {
            let (state, press) = (shared.clone(), shared.clone());
            let spent = if up { first >= most } else { first <= least };
            let mark = canvas(move |c: &mut Canvas| chevron(c, ink))
                .slot(&number.arrows[usize::from(!up)])
                .w(8.)
                .h(5.)
                .rotate(if up { 180. } else { 0. })
                .opacity(if spent { SPENT } else { 1. });
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .cursor(Cursor::Default)
                .hover_bg(self.hover)
                .active_bg(self.pressed)
                .child(mark)
                .on_press(move |ui, _, e| {
                    let press = press.get();
                    // The field keeps the focus, so that its keys go on from here.
                    if e.button == organza::PointerButton::Primary
                        && let Some(field) = press.field.get()
                    {
                        ui.focus(field);
                        press.step(ui, if up { 1. } else { -1. });
                    }
                    true
                })
                .on_drag(move |ui, arrow, e| match e.phase {
                    DragPhase::Start => {
                        state.get().up.set(up);
                        state.get().hold(ui, arrow, HOLD);
                    }
                    DragPhase::Move => {}
                    DragPhase::End => ui.stop_timer(arrow),
                })
        };
        let inner = (self.radius - 1.).max(0.);
        let arrows = div()
            .absolute()
            .right(1.)
            .top(1.)
            .bottom(1.)
            .w(ARROWS)
            .flex_col()
            .overflow_hidden()
            .rounded(inner)
            // A screen reader types the number, or steps it with the keys.
            .access_hidden()
            .child(arrow(true))
            .child(arrow(false));
        div().local(&shared).relative().w(WIDTH).min_w_0().child(field).child(arrows)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use organza::{EditCommand, Key, NodeId, Ui, div, point};

    use super::{parse, places};
    use crate::test_support::*;
    use crate::{Theme, Value};

    fn page(number: impl Into<Value<f64>>, step: f64, log: &Log<f64>) -> Ui {
        let field = Theme::light().number_field(number, -10. ..=100., step, logging(log));
        ui_with(div().flex_col().items_start().child(field).child(Theme::light().button("Next")))
    }

    fn field(ui: &Ui) -> NodeId {
        child(ui, child(ui, widget(ui), 0), 0)
    }

    fn shown(ui: &Ui) -> &str {
        ui.input_text(field(ui)).unwrap()
    }

    fn retype(ui: &mut Ui, words: &str) {
        ui.edit(EditCommand::SelectAll);
        ui.edit(EditCommand::Insert(words.into()));
        ui.prepare();
    }

    #[test]
    fn the_keys_step_the_number_within_the_range() {
        let log = Log::default();
        let mut ui = page(1.5, 0.5, &log);
        assert_eq!(shown(&ui), "1.5");
        tab(&mut ui);
        key(&mut ui, "up");
        key(&mut ui, "pagedown");
        key(&mut ui, "pageup");
        ui.key(&Key { name: "down".into(), shift: true, ..Default::default() });
        for _ in 0..3 {
            key(&mut ui, "pagedown");
        }
        assert_eq!(log.borrow().as_slice(), [2., -3., 2., -3., -8., -10.]);
        assert_eq!(shown(&ui), "-10.0");
    }

    #[test]
    fn enter_and_leaving_the_field_take_what_was_typed() {
        let log = Log::default();
        let mut ui = page(5., 1., &log);
        tab(&mut ui);
        retype(&mut ui, "250");
        assert!(log.borrow().is_empty(), "a number half typed is not taken");
        ui.edit(EditCommand::Enter);
        assert_eq!(shown(&ui), "100", "it is brought into the range");
        retype(&mut ui, "7,4");
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!(shown(&ui), "7", "and has the digits of the step");
        ui.focus(field(&ui));
        retype(&mut ui, "seven");
        tab(&mut ui);
        settle(&mut ui);
        assert_eq!((shown(&ui), log.borrow().as_slice()), ("7", &[100., 7.][..]));
    }

    #[test]
    fn an_arrow_steps_at_the_press_and_goes_on_while_it_is_held() {
        let log = Log::default();
        let mut ui = page(98., 1., &log);
        let start = Instant::now();
        ui.start_frame(start);
        let b = ui.bounds(field(&ui)).unwrap();
        press(&mut ui, point(b.right() - 10., b.y + 8.));
        assert_eq!((log.borrow().as_slice(), ui.focused()), (&[99.][..], Some(field(&ui))));
        for ms in [390, 410, 480, 550] {
            ui.start_frame(start + Duration::from_millis(ms));
            ui.prepare();
        }
        assert_eq!(log.borrow().as_slice(), [99., 100.], "and stops at the end of the range");
        release(&mut ui, point(b.right() - 10., b.y + 8.));
        press(&mut ui, point(b.right() - 10., b.bottom() - 8.));
        release(&mut ui, point(b.right() - 10., b.bottom() - 8.));
        ui.start_frame(start + Duration::from_secs(5));
        ui.prepare();
        assert_eq!(log.borrow().as_slice(), [99., 100., 99.], "a release ends it");
    }

    #[test]
    fn a_value_set_from_outside_is_brought_into_the_range() {
        let (log, value) = (Log::default(), Value::new(3.));
        let mut ui = page(&value, 0.25, &log);
        assert_eq!(shown(&ui), "3.00");
        value.set(&mut ui, 1e9);
        assert_eq!((value.get(), shown(&ui), log.borrow().len()), (100., "100.00", 0));
        value.set(&mut ui, -0.001);
        assert_eq!(shown(&ui), "0.00", "there is no minus before a zero");
    }

    #[test]
    fn numbers_are_read_as_people_write_them() {
        assert_eq!(
            ["1,5", "1 000", "1,000,000", "1,234.5", "−3", " 7 "].map(parse),
            [1.5, 1000., 1e6, 1234.5, -3., 7.].map(Some)
        );
        assert_eq!(["", "x", "1-2", "inf", "NaN"].map(parse), [None; 5]);
        assert_eq!([1., 0.5, 0.25, 0.001, 10.].map(places), [0, 1, 2, 3, 0]);
    }
}
