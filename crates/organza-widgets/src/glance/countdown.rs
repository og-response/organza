//! The time that is left, in hours, minutes and seconds.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use organza::{El, FONT_SEMIBOLD, Lasting, Local, Role, Slot, Ui, div, text};

use crate::callback::Callback;
use crate::value::Show;
use crate::{Theme, Value};

/// The least width of a box, the space around the number in it, and the size of the numbers as a share of the text.
const WIDTH: f32 = 44.;
const PAD: f32 = 8.;
const LARGE: f32 = 1.4;
const SECOND: Duration = Duration::from_secs(1);
/// What is left at most, a hundred years: a clock may not reach the end of a longer time.
const MOST: Duration = Duration::from_secs(100 * 365 * 24 * 3600);

/// The state of a countdown.
struct Countdown {
    left: Value<Duration>,
    /// When it comes to its end. None before its first frame.
    end: Cell<Option<Instant>>,
    root: Slot,
    /// The node with the timer, so that that of the root is left to the app.
    clock: Slot,
    /// The hours, the minutes and the seconds.
    parts: [Value<f64>; 3],
    on_end: Callback<()>,
    /// Itself, for the timer.
    me: Weak<Countdown>,
}

/// The seconds to show for `left`: one that has begun counts, so that 0 shows at the end and not before.
fn seconds(left: Duration) -> u64 {
    let left = left.min(MOST);
    left.as_secs() + u64::from(left.subsec_nanos() > 0)
}

fn split(seconds: u64) -> [f64; 3] {
    [seconds / 3600, seconds / 60 % 60, seconds % 60].map(|n| n as f64)
}

fn said(seconds: u64) -> String {
    let [h, m, s] = split(seconds);
    format!("{h}:{m:02}:{s:02}")
}

impl Countdown {
    /// Shows what is left at this frame, and waits for the next second.
    fn tick(&self, ui: &mut Ui) {
        let Some(clock) = self.clock.get() else { return };
        let now = ui.frame_time();
        let was = self.left.get();
        let end = self.end.get().unwrap_or(now + was.min(MOST));
        self.end.set(Some(end));
        let left = end.saturating_duration_since(now);
        self.left.put(left);
        self.say(ui, left);
        if left.is_zero() {
            if !was.is_zero() {
                // The end is no other value of the user, so a view that hears of it does not start it again.
                self.on_end.call(ui, ());
            }
            return;
        }
        let whole = Duration::from_secs(left.as_secs());
        let wait = if left == whole { SECOND } else { left - whole };
        let me = self.me.clone();
        ui.after(clock, wait, move |ui, _| {
            if let Some(countdown) = me.upgrade() {
                countdown.tick(ui);
            }
        });
    }

    fn say(&self, ui: &mut Ui, left: Duration) {
        let left = seconds(left);
        for (part, value) in self.parts.iter().zip(split(left)) {
            part.set(ui, value);
        }
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.label = Some(said(left)));
        }
    }
}

impl Show<Duration> for Countdown {
    fn show(&self, ui: &mut Ui, left: Duration) {
        self.end.set(None);
        self.left.put(left);
        self.tick(ui);
    }
}

impl Lasting for Countdown {
    fn fits(&self, next: &Self) -> bool {
        self.left.fits(&next.left)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_end.go_on(&next.on_end);
        self.left.go_on(ui, self, &next.left, false);
    }
}

impl Theme {
    /// The time that is `left`, in boxes for the hours, the minutes and the seconds, whose digits roll. It counts down by
    /// itself from its first frame on, wakes the app once a second, and calls `on_end` when nothing is left. Give it a
    /// [`Value`] to read what is left, or to set another time: it counts on from there. A time over a hundred years counts
    /// as a hundred. A screen reader finds the time as its label.
    pub fn countdown(&self, left: impl Into<Value<Duration>>, mut on_end: impl FnMut(&mut Ui) + 'static) -> El {
        let left = left.into();
        let shown = split(seconds(left.get()));
        let countdown = Rc::new_cyclic(|me| Countdown {
            left,
            end: Cell::new(None),
            root: Slot::default(),
            clock: Slot::default(),
            parts: shown.map(Value::from),
            on_end: Callback::new(move |ui, ()| on_end(ui)),
            me: me.clone(),
        });
        countdown.left.shown_by(&countdown);
        let shared = Local::of(&countdown);
        let size = self.text_size * LARGE;
        let part = |(i, value): (usize, &Value<f64>)| {
            let number = self
                .rolling_number(value.clone(), |n| format!("{n:02}"))
                .text_size(size)
                .font_weight(FONT_SEMIBOLD)
                .text_color(self.text);
            let boxed = div()
                .flex_row()
                .items_center()
                .justify_center()
                .min_w(WIDTH)
                .px(PAD)
                .py(PAD)
                .rounded(self.radius + 6.)
                .bg(self.hover)
                .child(number);
            let sign = text(":").text_size(size).font_weight(FONT_SEMIBOLD).text_color(self.muted);
            div().flex_row().items_center().gap(PAD / 2.).when(i > 0, |el| el.child(sign)).child(boxed)
        };
        let row = div().access_hidden().flex_row().gap(PAD / 2.).children(countdown.parts.iter().enumerate().map(part));
        let (clock, kept) = (shared.clone(), shared.clone());
        let row = row.slot(&countdown.clock).animate(Duration::ZERO, move |ui, _, _| clock.get().tick(ui));
        div()
            .local(&shared)
            .slot(&countdown.root)
            .role(Role::Group)
            .access_label(said(seconds(countdown.left.get())))
            .flex_row()
            .flex_shrink_0()
            .child(row)
            // It does not scroll, so this is never called. It keeps the state as long as its node.
            .on_scroll_metrics(move |_, _, _| _ = &kept)
    }
}
