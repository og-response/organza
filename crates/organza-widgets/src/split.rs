//! Split panes: two parts of a page with an edge between them that the user moves.

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{AccessValue, Cursor, DragPhase, El, Lasting, Local, Role, Slot, Ui, div};

use crate::callback::Callback;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The width of the zone that takes the pointer, with the line in its middle.
const GRIP: f32 = 9.;
/// How far an arrow key moves the edge.
const STEP: f32 = 16.;

struct Split {
    /// Whether the parts stand side by side.
    row: bool,
    size: Value<f32>,
    /// The least size and the largest one.
    range: Cell<(f32, f32)>,
    /// The size at first, which a double press gives back.
    first: f32,
    part: Slot,
    grip: Slot,
    line: Slot,
    /// Whether the pointer is over the line.
    over: Cell<bool>,
    theme: Given<Theme>,
    /// Where a drag began: the pointer, and the size.
    drag: Cell<(f32, f32)>,
    on_change: Callback<f32>,
}

impl Split {
    fn fit(&self, size: f32) -> f32 {
        let (least, most) = self.range.get();
        if size.is_nan() { least } else { size.min(most).max(least).round() }
    }

    /// Gives the first part a size for the user.
    fn set(&self, ui: &mut Ui, size: f32) {
        let size = self.fit(size);
        if self.size.put(size) {
            self.show(ui, size);
            self.size.tell(ui, &self.on_change, size);
        }
    }

    fn number(&self, now: f32) -> AccessValue {
        let (min, max) = self.range.get();
        AccessValue::Number { now, min, max }
    }
}

impl Split {
    /// Gives the line its colour, another one under the pointer.
    fn color(&self, ui: &mut Ui) {
        if let Some(line) = self.line.get() {
            let theme = self.theme.get();
            ui.set_bg(line, if self.over.get() { theme.muted } else { theme.border });
        }
    }
}

impl Lasting for Split {
    fn fits(&self, next: &Self) -> bool {
        self.row == next.row && self.size.fits(&next.size)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let anew = self.range.replace(next.range.get()) != next.range.get();
        self.size.go_on(ui, self, &next.size, anew);
        if self.theme.go_on(&next.theme) {
            self.color(ui);
        }
    }
}

impl Show<f32> for Split {
    fn show(&self, ui: &mut Ui, size: f32) {
        let size = self.fit(size);
        self.size.put(size);
        if let Some(part) = self.part.get() {
            ui.set_style(part, |s| {
                let side = if self.row { &mut s.size.width } else { &mut s.size.height };
                *side = Dimension::Length(size);
            });
        }
        if let Some(grip) = self.grip.get() {
            ui.set_style(grip, |s| {
                let side = if self.row { &mut s.inset.left } else { &mut s.inset.top };
                *side = LengthPercentageAuto::Length(size - GRIP / 2.);
            });
            ui.set_access(grip, |a| a.value = self.number(size));
        }
    }
}

impl Theme {
    /// Two parts side by side with a line between them: `first` is `width`
    /// logical pixels wide and `second` takes what is left. A drag of the line
    /// changes the width within `range`, and so do Left, Right, Home and End
    /// while the line has the focus. A double press on it gives the first width
    /// back. `on_change` is called with each new width. The parts cut what is
    /// larger than they are, so give one that is long a scroll area. Give it a
    /// [`Value`] to read and set the width from outside, for a button that hides
    /// a sidebar say. The app sets the size of the returned element.
    pub fn split_row(
        &self,
        first: El,
        second: El,
        width: impl Into<Value<f32>>,
        range: RangeInclusive<f32>,
        on_change: impl FnMut(&mut Ui, f32) + 'static,
    ) -> El {
        self.split(true, [first, second], width.into(), range, on_change)
    }

    /// Two parts one above the other with a line between them: `first` is
    /// `height` logical pixels high and `second` takes what is left. Up and
    /// Down move the line while it has the focus. Else it is as [`Theme::split_row`].
    pub fn split_column(
        &self,
        first: El,
        second: El,
        height: impl Into<Value<f32>>,
        range: RangeInclusive<f32>,
        on_change: impl FnMut(&mut Ui, f32) + 'static,
    ) -> El {
        self.split(false, [first, second], height.into(), range, on_change)
    }

    fn split(
        &self,
        row: bool,
        [first, second]: [El; 2],
        size: Value<f32>,
        range: RangeInclusive<f32>,
        on_change: impl FnMut(&mut Ui, f32) + 'static,
    ) -> El {
        let mut split = Split {
            row,
            range: Cell::new((range.start().max(0.), range.end().max(range.start().max(0.)))),
            first: 0.,
            size,
            part: Slot::default(),
            grip: Slot::default(),
            line: Slot::default(),
            over: Cell::new(false),
            theme: Given::new(self.clone()),
            drag: Cell::new((0., 0.)),
            on_change: Callback::new(on_change),
        };
        let size = split.fit(split.size.get());
        split.first = size;
        split.size.put(size);
        let split = Rc::new(split);
        split.size.shown_by(&split);
        let part =
            div().slot(&split.part).flex_shrink_0().flex_col().min_w_0().min_h_0().overflow_hidden().child(first);
        let rest = div().flex_1().flex_col().min_w_0().min_h_0().overflow_hidden().child(second);
        let line_el = div().slot(&split.line).absolute().bg(self.border);
        let shared = Local::of(&split);
        let (hover, drag, keys, press) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
        let grip = div()
            .slot(&split.grip)
            .role(Role::Slider)
            .access_value(split.number(size))
            .absolute()
            .focusable()
            .focus_ring(self.focus, 2., -3.)
            .on_hover(move |ui, _, on| {
                hover.get().over.set(on);
                hover.get().color(ui);
            })
            .on_drag(move |ui, _, e| {
                let (drag, at) = (drag.get(), if row { e.pos.x } else { e.pos.y });
                match e.phase {
                    DragPhase::Start => drag.drag.set((at, drag.size.get())),
                    DragPhase::Move => {
                        let (from, size) = drag.drag.get();
                        drag.set(ui, size + at - from);
                    }
                    DragPhase::End => {}
                }
            })
            .on_press(move |ui, _, e| {
                if e.count == 2 {
                    let press = press.get();
                    press.set(ui, press.first);
                    press.drag.set((if row { e.pos.x } else { e.pos.y }, press.first));
                }
                false
            })
            .on_key(move |ui, _, key| {
                if key.modifiers() != Default::default() {
                    return false;
                }
                let keys = keys.get();
                let (size, (least, most)) = (keys.size.get(), keys.range.get());
                let to = match key.name.as_str() {
                    "right" => size + STEP,
                    "left" => size - STEP,
                    "down" if !row => size + STEP,
                    "up" if !row => size - STEP,
                    "home" => least,
                    "end" => most,
                    _ => return false,
                };
                keys.set(ui, to);
                true
            });
        let middle = (GRIP - 1.) / 2.;
        let root = div().local(&shared).relative().min_w_0().min_h_0();
        if row {
            let line = line_el.left(middle).w(1.).top(0.).bottom(0.);
            let grip = grip.left(size - GRIP / 2.).w(GRIP).top(0.).bottom(0.).cursor(Cursor::ResizeX);
            root.flex_row().child(part.w(size)).child(rest).child(grip.child(line))
        } else {
            let line = line_el.top(middle).h(1.).left(0.).right(0.);
            let grip = grip.top(size - GRIP / 2.).h(GRIP).left(0.).right(0.).cursor(Cursor::ResizeY);
            root.flex_col().child(part.h(size)).child(rest).child(grip.child(line))
        }
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, Rect, Ui, div, point};

    use crate::test_support::*;
    use crate::{Theme, Value};

    fn page(row: bool, size: impl Into<Value<f32>>, log: &Log<f32>) -> Ui {
        let theme = Theme::light();
        let (a, b) = (div().size_full(), div().size_full());
        let split = if row {
            theme.split_row(a, b, size, 80. ..=300., logging(log))
        } else {
            theme.split_column(a, b, size, 80. ..=300., logging(log))
        };
        ui_with(split.size_full())
    }

    fn parts(ui: &Ui) -> [Rect; 3] {
        [0, 1, 2].map(|i| ui.bounds(child(ui, widget(ui), i)).unwrap())
    }

    #[test]
    fn a_drag_of_the_line_moves_it_within_the_range() {
        let log = Log::default();
        let mut ui = page(true, 120., &log);
        press(&mut ui, point(121., 50.));
        for x in [161., 500., 10.] {
            move_to(&mut ui, point(x, 50.));
        }
        release(&mut ui, point(10., 50.));
        assert_eq!(log.borrow().as_slice(), [160., 300., 80.]);
        let [first, second, grip] = parts(&ui);
        assert_eq!((first.w, second.x, second.w), (80., 80., 320.));
        assert_eq!(grip.x + grip.w / 2., 80., "the line stands at the edge");
        settle(&mut ui);
        assert!(!ui.wants_frame(), "it rests");
    }

    #[test]
    fn the_keys_move_the_line_and_a_double_press_gives_the_first_size_back() {
        let log = Log::default();
        let mut ui = page(false, 120., &log);
        tab(&mut ui);
        for name in ["down", "up", "end", "home"] {
            assert!(key(&mut ui, name), "{name}");
        }
        assert_eq!(log.borrow().as_slice(), [136., 120., 300., 80.]);
        for _ in 0..2 {
            click(&mut ui, point(50., 80.));
        }
        assert_eq!(parts(&ui)[0].h, 120.);
    }

    #[test]
    fn a_screen_reader_sees_a_number_and_can_change_it() {
        let log = Log::default();
        let mut ui = page(true, 120., &log);
        let grip = ui.access_tree().into_iter().find(|n| n.can_adjust).unwrap();
        assert_eq!(grip.value, AccessValue::Number { now: 120., min: 80., max: 300. });
        assert!(ui.access_adjust(grip.id, true));
        assert_eq!(log.borrow().as_slice(), [136.]);
    }

    #[test]
    fn a_size_out_of_the_range_is_brought_into_it() {
        let (log, size) = (Log::default(), Value::new(1000.));
        let mut ui = page(true, &size, &log);
        assert_eq!((size.get(), parts(&ui)[0].w), (300., 300.));
        size.set(&mut ui, f32::NAN);
        ui.prepare();
        assert_eq!((size.get(), parts(&ui)[0].w, log.borrow().len()), (80., 80., 0));
    }
}
