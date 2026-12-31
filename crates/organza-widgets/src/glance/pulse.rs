//! A line that is written on all the time, as on the screen beside a bed in a hospital.

use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use organza::{Canvas, Color, El, Lasting, Local, Point, Role, Slot, Ui, canvas, point};

use super::{marker, unit};
use crate::Theme;
use crate::kept::Made;

/// The height of a line that the app does not size, the width of its stroke, and the radius of the dot at its head.
const HEIGHT: f32 = 56.;
const STROKE: f32 = 2.;
const DOT: f32 = 3.5;
/// The share of the line before its head that is wiped already.
const WIPED: f32 = 0.08;

/// The values that show, and the place that the next one gets.
struct Trace {
    values: RefCell<(Vec<Option<f32>>, usize)>,
    made: Made,
}

impl Lasting for Trace {
    /// A line that a view makes anew each time goes on with what it has. One that the app keeps has a trace of its own.
    fn fits(&self, next: &Self) -> bool {
        let is_as_long = self.values.borrow().0.len() == next.values.borrow().0.len();
        std::ptr::eq(self, next) || is_as_long && self.made.is_before(&next.made)
    }

    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}

impl std::fmt::Debug for Trace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Trace").field(&self.values.borrow().0).finish()
    }
}

/// A line that values are written on as they come: the beat of a heart, the load of a computer or a sound. Make one with
/// [`Theme::pulse_line`], put [`PulseLine::el`] on the page, and give it each value with [`PulseLine::push`]. The head
/// goes from left to right and begins again at the left, over what was there. A line that gets no value asks for no
/// frame. A clone is the same line.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::Theme;
///
/// let line = Theme::light().pulse_line(120, -1. ..=1.);
/// let page = div().size_full().child(line.el().access_label("Heart rate"));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// ui.prepare();
/// line.push(&mut ui, 0.4);
/// ```
#[derive(Clone, Debug)]
pub struct PulseLine {
    trace: Local<Rc<Trace>>,
    node: Slot,
    ends: (f32, f32),
    ink: Color,
    behind: Color,
}

impl Theme {
    /// A line with room for `count` values, two at least, which come one after the other. The ends of `range` are its foot
    /// and its top. See [`PulseLine`].
    pub fn pulse_line(&self, count: usize, range: RangeInclusive<f32>) -> PulseLine {
        PulseLine {
            trace: Local::of(&Rc::new(Trace {
                values: RefCell::new((vec![None; count.max(2)], 0)),
                made: Made::now(),
            })),
            node: Slot::default(),
            ends: (*range.start(), *range.end()),
            ink: self.accent,
            behind: self.surface,
        }
    }
}

impl PulseLine {
    /// The line for the page, as wide as its parent and 56 px high. It has one place there. Give it an `access_label`.
    pub fn el(&self) -> El {
        self.trace.get().made.note_drawn();
        let (trace, (least, most), ink, behind) = (self.trace.clone(), self.ends, self.ink, self.behind);
        canvas(move |c: &mut Canvas| {
            let trace = trace.get();
            let (values, next) = &*trace.values.borrow();
            let (count, edge, size) = (values.len(), 2.4 * DOT, c.size);
            let place = |i: usize| -> Option<Point> {
                let share = unit((values[i]? - least) / (most - least));
                let x = edge + (size.w - 2. * edge) * i as f32 / (count - 1) as f32;
                Some(point(x, size.h - edge - (size.h - 2. * edge) * share))
            };
            // How long ago the value at a place came, from 0 for the last one to 1.
            let age = |i: usize| ((next + count - 1 - i) % count) as f32 / count as f32;
            for i in 1..count {
                let old = age(i - 1).max(age(i));
                // The part from the last value to the oldest one is where the head begins to write again.
                if i == *next || old > 1. - WIPED {
                    continue;
                }
                if let (Some(a), Some(b)) = (place(i - 1), place(i)) {
                    let faint = ((1. - WIPED - old) / 0.5).min(1.);
                    c.line(a, b, STROKE, behind.lerp(ink, 0.12 + 0.88 * faint));
                }
            }
            if let Some(head) = place((next + count - 1) % count) {
                marker(c, head, DOT, ink, behind);
            }
        })
        .local(&self.trace)
        .slot(&self.node)
        .role(Role::Image)
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .h(HEIGHT)
    }

    /// Writes `value` at the head of the line. One that is not finite leaves a gap.
    pub fn push(&self, ui: &mut Ui, value: f32) {
        {
            let trace = self.trace.get();
            let (values, next) = &mut *trace.values.borrow_mut();
            values[*next] = Some(value).filter(|v| v.is_finite());
            *next = (*next + 1) % values.len();
        }
        if let Some(node) = self.node.get() {
            ui.repaint(node);
        }
    }
}
