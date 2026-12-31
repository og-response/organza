//! Rolling numbers: digits that turn to their next value like those of a counter.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::LengthPercentageAuto;
use organza::{Color, El, Lasting, Local, NodeId, Role, Slot, Ui, div, text};

use crate::value::{Given, Show};
use crate::{Theme, Value};

/// How long the digits take to their new places.
const ROLL: Duration = Duration::from_millis(450);
/// The height of a line, in sizes of the text: a digit follows closely on the one before.
const LINE: f32 = 1.2;
/// The digits under one another. The zero is there twice, so that a nine rolls on to it.
const STRIP: &str = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n0";

/// One digit: a window of one line onto the strip.
struct Digit {
    cell: Slot,
    strip: Slot,
    /// The line that the strip's place on the page shows. What it is moved by on top of that is paint.
    base: Cell<u8>,
    /// How many lines the strip has rolled by, where it is and where it goes. Both count on past nine, and below zero.
    at: Cell<f32>,
    from: Cell<f32>,
    to: Cell<f32>,
}

impl Digit {
    fn new(digit: u8) -> Digit {
        let at = f32::from(digit);
        Digit {
            cell: Slot::default(),
            strip: Slot::default(),
            base: Cell::new(digit),
            at: Cell::new(at),
            from: Cell::new(at),
            to: Cell::new(at),
        }
    }

    fn el(&self) -> El {
        let strip = text(STRIP).slot(&self.strip).absolute().left(0.);
        // The strip takes no room. A digit that is not seen, as wide as all the others, gives the cell its size.
        div()
            .slot(&self.cell)
            .access_hidden()
            .relative()
            .flex_shrink_0()
            .overflow_hidden()
            .child(text("0").text_color(Color::TRANSPARENT))
            .child(strip.style(|s| s.inset.top = lines(self.base.get())))
    }

    /// Goes on from where it is to `digit`, forward or back.
    fn aim(&self, digit: u8, forward: bool) {
        let left = f32::from(digit) - self.to.get();
        let way = if forward { left.rem_euclid(10.) } else { -(-left).rem_euclid(10.) };
        self.from.set(self.at.get());
        self.to.set(self.to.get() + way);
    }

    /// Has a digit that comes new roll in from zero.
    fn come(&self, forward: bool) {
        for place in [&self.at, &self.from] {
            place.set(if forward { 0. } else { 10. });
        }
    }

    /// Shows the strip `t` of the way from where it was to where it goes. Its lines are `line` high.
    fn roll(&self, ui: &mut Ui, t: f32, line: f32) {
        self.at.set(self.from.get() + (self.to.get() - self.from.get()) * t);
        let Some(strip) = self.strip.get() else { return };
        let by = f32::from(self.base.get()) - self.at.get().rem_euclid(10.);
        ui.set_paint(strip, |p| p.transform.translate.y = by * line);
    }

    /// Puts the strip where it was going. It stays there when the size of the text changes.
    fn rest(&self, ui: &mut Ui) {
        let digit = self.to.get().rem_euclid(10.).round() as u8 % 10;
        for place in [&self.at, &self.from, &self.to] {
            place.set(f32::from(digit));
        }
        let Some(strip) = self.strip.get() else { return };
        ui.set_paint(strip, |p| p.transform.translate.y = 0.);
        if self.base.replace(digit) != digit {
            ui.set_style(strip, |s| s.inset.top = lines(digit));
        }
    }
}

/// The place of the strip that shows `digit`: a line of the cell is all of its height.
fn lines(digit: u8) -> LengthPercentageAuto {
    LengthPercentageAuto::Percent(-f32::from(digit))
}

/// A part of the number: a digit, or what is between two of them.
enum Part {
    Digit(Digit),
    Text(Slot, String),
}

impl Part {
    fn el(&self) -> El {
        match self {
            Part::Digit(digit) => digit.el(),
            Part::Text(slot, s) => text(s.as_str()).slot(slot).access_hidden().flex_shrink_0().whitespace_nowrap(),
        }
    }

    fn node(&self) -> Option<NodeId> {
        match self {
            Part::Digit(digit) => digit.cell.get(),
            Part::Text(slot, _) => slot.get(),
        }
    }
}

/// The digits of a text, and the texts between them.
fn parts(shown: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    for c in shown.chars() {
        match (c, parts.last_mut()) {
            ('0'..='9', _) => parts.push(Part::Digit(Digit::new(c as u8 - b'0'))),
            (_, Some(Part::Text(_, s))) => s.push(c),
            _ => parts.push(Part::Text(Slot::default(), c.into())),
        }
    }
    parts
}

/// The state of a rolling number.
struct Rolling {
    value: Value<f64>,
    format: Given<Box<dyn Fn(f64) -> String>>,
    last: Cell<f64>,
    /// What the number says.
    shown: RefCell<String>,
    root: Slot,
    parts: RefCell<Vec<Part>>,
    /// Itself, for the animation.
    me: Weak<Rolling>,
}

impl Rolling {
    /// Has the parts say `shown`. They are matched from the right, where the ones are. The first pair of two kinds and
    /// all before it are made new.
    fn change(&self, ui: &mut Ui, root: NodeId, shown: &str, forward: bool) {
        let (mut old, new) = (self.parts.borrow_mut(), parts(shown));
        let mut kept = 0;
        for (old, new) in old.iter_mut().rev().zip(new.iter().rev()) {
            match (old, new) {
                (Part::Digit(old), Part::Digit(new)) => old.aim(new.base.get(), forward),
                (Part::Text(slot, old), Part::Text(_, new)) => {
                    if old != new {
                        old.clone_from(new);
                        slot.get().into_iter().for_each(|id| ui.set_text(id, new));
                    }
                }
                _ => break,
            }
            kept += 1;
        }
        let gone = old.len() - kept;
        for part in old.drain(..gone) {
            part.node().into_iter().for_each(|id| ui.remove(id));
        }
        let mut added = new;
        added.truncate(added.len() - kept);
        for (i, part) in added.iter().enumerate() {
            let mut el = part.el();
            if let Part::Digit(digit) = part {
                digit.come(forward);
                el = el.transition(ROLL).enter_from(|p| p.opacity = 0.);
            }
            ui.insert(root, i, el);
        }
        old.splice(..0, added);
    }

    /// How high a line is: as high as a digit that was laid out already.
    fn line(&self, ui: &Ui) -> f32 {
        let height = |part: &Part| part.node().and_then(|id| ui.bounds(id)).map_or(0., |b| b.h);
        self.parts.borrow().iter().map(height).fold(0., f32::max)
    }

    fn each_digit(&self, mut f: impl FnMut(&Digit)) {
        for part in self.parts.borrow().iter() {
            if let Part::Digit(digit) = part {
                f(digit);
            }
        }
    }
}

impl Lasting for Rolling {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.format.take(&next.format);
        self.value.go_on(ui, self, &next.value, false);
        let value = self.value.get();
        if (self.format.get())(value) != *self.shown.borrow() {
            self.show(ui, value);
        }
    }
}

impl Show<f64> for Rolling {
    fn show(&self, ui: &mut Ui, value: f64) {
        let Some(root) = self.root.get() else { return };
        let forward = value >= self.last.replace(value);
        let shown = (self.format.get())(value);
        self.change(ui, root, &shown, forward);
        self.shown.replace(shown.clone());
        ui.set_access(root, |a| a.label = Some(shown));
        if ui.reduced_motion() {
            ui.stop_animation(root);
            return self.each_digit(|digit| digit.rest(ui));
        }
        let me = self.me.clone();
        ui.animate(root, ROLL, move |ui, _, t| {
            let Some(rolling) = me.upgrade() else { return };
            let line = rolling.line(ui);
            rolling.each_digit(|digit| if t < 1. { digit.roll(ui, t, line) } else { digit.rest(ui) });
        });
    }
}

impl Theme {
    /// A number whose digits roll to their next value, like those of a counter: up when it grows, and down when it
    /// falls. `format` says how a number is written, with its separators, its currency or its unit. Give it a
    /// [`Value`] and set that when the number changes. A change in the middle of another one goes on from where the
    /// digits are. With reduced motion the new number is there at once. A screen reader hears the whole number.
    ///
    /// It has the size and the colour of the text around it, or those that the app sets on it. The digits are the
    /// Arabic ones, `0` to `9`. Other digits are changed like any other text, and do not roll.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::{Theme, Value};
    ///
    /// fn price(theme: &Theme, price: &Value<f64>) -> El {
    ///     theme.rolling_number(price, |v| format!("€{v:.2}")).text_size(28.)
    /// }
    /// ```
    pub fn rolling_number(&self, value: impl Into<Value<f64>>, format: impl Fn(f64) -> String + 'static) -> El {
        let value = value.into();
        let shown = format(value.get());
        let rolling = Rc::new_cyclic(|me| Rolling {
            last: Cell::new(value.get()),
            value,
            format: Given::new(Box::new(format)),
            root: Slot::default(),
            parts: RefCell::new(parts(&shown)),
            shown: RefCell::new(shown.clone()),
            me: me.clone(),
        });
        rolling.value.shown_by(&rolling);
        let parts: Vec<El> = rolling.parts.borrow().iter().map(Part::el).collect();
        let (root, rolling) = (rolling.root.clone(), Local::of(&rolling));
        div()
            .local(&rolling)
            .keep_children()
            .slot(&root)
            .role(Role::Text)
            .access_label(shown)
            .flex_row()
            // A digit is a window of one line, also in a number that is higher than its line.
            .items_start()
            .tabular_numbers()
            .line_height_times(LINE)
            .children(parts)
            // A number does not scroll, so this is never called. It keeps the state as long as its node.
            .on_scroll_metrics(move |_, _, _| _ = &rolling)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use organza::{NodeId, Role, Ui, div};

    use super::ROLL;
    use crate::test_support::*;
    use crate::{Theme, Value};

    fn number(value: &Value<f64>) -> organza::El {
        Theme::light().rolling_number(value, |v| format!("€{v:.1}"))
    }

    /// The parts of a number as they are seen: the text of one, or the line of the strip at the top of a digit.
    fn seen(ui: &Ui) -> Vec<String> {
        let part = |&id: &NodeId| match ui.children(id)[..] {
            [_, strip] => {
                let (cell, strip) = (ui.drawn_bounds(id).unwrap(), ui.drawn_bounds(strip).unwrap());
                // Plus zero: the start of the strip is not "-0.00".
                format!("{:.2}", ((cell.y - strip.y) / cell.h * 100.).round() / 100. + 0.)
            }
            _ => ui.text(id).expect("a text").to_string(),
        };
        ui.children(widget(ui)).iter().map(part).collect()
    }

    fn label(ui: &Ui) -> String {
        let tree = ui.access_tree();
        assert_eq!((tree.len(), tree[0].role), (1, Role::Text), "one text for a screen reader");
        tree[0].label.clone()
    }

    /// Goes to a time after `from` and draws.
    fn frame(ui: &mut Ui, from: Instant, after: Duration) {
        ui.start_frame(from + after);
        ui.prepare();
    }

    #[test]
    fn the_digits_roll_up_to_a_larger_number_and_down_to_a_smaller_one() {
        let value = Value::new(18.9);
        let mut ui = ui_with(number(&value));
        assert_eq!(
            (seen(&ui), label(&ui)),
            (["€", "1.00", "8.00", ".", "9.00"].map(String::from).to_vec(), "€18.9".into())
        );
        assert!(!ui.wants_frame());

        let start = Instant::now();
        value.set(&mut ui, 21.0);
        assert_eq!(label(&ui), "€21.0", "a screen reader has the new number at once");
        frame(&mut ui, start, Duration::ZERO);
        assert_eq!(seen(&ui)[1], "1.00");
        // Half of the way of an ease is at the time where 1 - (1 - t)^3 is a half.
        let half = ROLL.mul_f32(1. - 0.5f32.cbrt());
        frame(&mut ui, start, half);
        // From 1 to 2, from 8 over 9 and 0 to 1, and from 9 to 0.
        assert_eq!(seen(&ui), ["€", "1.50", "9.50", ".", "9.50"]);
        frame(&mut ui, start, ROLL);
        assert_eq!(seen(&ui), ["€", "2.00", "1.00", ".", "0.00"]);
        frame(&mut ui, start, ROLL * 2);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None), "nothing moves at rest");

        let start = start + ROLL * 3;
        value.set(&mut ui, 19.5);
        frame(&mut ui, start, Duration::ZERO);
        frame(&mut ui, start, half);
        // From 2 to 1, from 1 over 0 to 9, and from 0 (which is 10) to 5.
        assert_eq!(seen(&ui), ["€", "1.50", "0.00", ".", "7.50"]);
        frame(&mut ui, start, ROLL);
        assert_eq!(seen(&ui), ["€", "1.00", "9.00", ".", "5.00"]);
    }

    #[test]
    fn a_change_in_the_middle_of_another_goes_on_from_where_the_digits_are() {
        let value = Value::new(0.0);
        let mut ui = ui_with(number(&value));
        let start = Instant::now();
        value.set(&mut ui, 4.0);
        frame(&mut ui, start, Duration::ZERO);
        frame(&mut ui, start, ROLL.mul_f32(1. - 0.5f32.cbrt()));
        assert_eq!(seen(&ui)[1], "2.00");
        value.set(&mut ui, 6.0);
        let again = start + ROLL;
        frame(&mut ui, again, Duration::ZERO);
        assert_eq!(seen(&ui)[1], "2.00", "it does not jump");
        frame(&mut ui, again, ROLL);
        assert_eq!(seen(&ui)[1], "6.00");
    }

    #[test]
    fn a_number_gets_more_digits_and_loses_them_again() {
        let value = Value::new(9.9);
        let mut ui = ui_with(div().child(number(&value)));
        let page = |ui: &Ui| ui.children(widget(ui))[0];
        let ones = *ui.children(page(&ui)).last().unwrap();
        ui.set_reduced_motion(true);
        for (to, shown, parts) in [(10.0, "€10.0", 5), (1234.5, "€1234.5", 7), (0.5, "€0.5", 4), (-0.5, "€-0.5", 4)]
        {
            value.set(&mut ui, to);
            ui.prepare();
            assert_eq!((label(&ui).as_str(), ui.children(page(&ui)).len()), (shown, parts));
            assert_eq!(ui.children(page(&ui)).last(), Some(&ones), "the last digit is the same one");
            assert!(!ui.wants_frame(), "with reduced motion it is there at once");
        }
    }

    #[test]
    fn a_new_digit_rolls_in_from_zero_as_it_fades_in() {
        let value = Value::new(9.0);
        let mut ui = ui_with(number(&value));
        let start = Instant::now();
        value.set(&mut ui, 30.0);
        frame(&mut ui, start, Duration::ZERO);
        assert_eq!(seen(&ui), ["€", "0.00", "9.00", ".", "0.00"]);
        frame(&mut ui, start, ROLL.mul_f32(1. - 0.5f32.cbrt()));
        assert_eq!(seen(&ui)[1], "1.50");
        frame(&mut ui, start, ROLL);
        assert_eq!(seen(&ui), ["€", "3.00", "0.00", ".", "0.00"]);
    }

    #[test]
    fn its_lines_follow_the_size_of_the_text_around_it() {
        for (size, line) in [(20., 24.), (40., 48.)] {
            let ui = ui_with(div().text_size(size).child(number(&Value::new(1.0))));
            let number = child(&ui, widget(&ui), 0);
            assert_eq!(ui.bounds(child(&ui, number, 1)).unwrap().h, line);
        }
    }

    #[test]
    fn a_number_that_a_row_makes_higher_has_its_digits_beside_its_words() {
        let row = div().flex_row().child(number(&Value::new(9.0))).child(div().w(10.).h(90.));
        let ui = ui_with(row);
        let number = child(&ui, widget(&ui), 0);
        let of = |index| ui.bounds(child(&ui, number, index)).unwrap();
        assert_eq!((ui.bounds(number).unwrap().h, of(0).h), (90., of(1).h));
        // The strip begins nine lines above the first one.
        let strip = child(&ui, child(&ui, number, 1), 1);
        assert_eq!(ui.bounds(strip).unwrap().y, of(1).y - 9. * (of(1).h));
        assert!(of(1).h < 30., "a digit is one line high");
    }

    #[test]
    fn every_digit_is_as_wide_as_any_other_and_one_line_high() {
        let (one, eight) = (ui_with(number(&Value::new(1.1))), ui_with(number(&Value::new(8.8))));
        let size = |ui: &Ui| ui.bounds(widget(ui)).map(|b| (b.w, b.h));
        assert_eq!(size(&one), size(&eight));
        let digit = one.bounds(child(&one, widget(&one), 1)).unwrap();
        assert_eq!(digit.h, one.bounds(child(&one, widget(&one), 0)).unwrap().h);
    }
}
