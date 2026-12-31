//! A text whose letters are drawn from a clock, which starts over with each new text and stops at the end.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{Curve, El, Lasting, Letter, Local, NodeId, Slot, Timing, Ui, text};

use crate::Value;
use crate::value::Show;

/// How the letters of a text play.
pub(super) trait Play: 'static {
    /// The text is `new` now, `secs` after the last change, when it became `old`. The clock starts over.
    fn change(&self, old: &str, new: &str, secs: f32);

    /// How long it plays, in seconds.
    fn length(&self) -> f32;

    /// Draws a letter `secs` after the last change. It is not called once the text has played.
    fn draw(&self, letter: &mut Letter, secs: f32);

    /// Takes what the app gives to `next`, with which a view has drawn this text again.
    fn take(&self, next: &Self);

    /// The step that the clock is in, for what does not move all the time: the text is drawn again when that changes.
    fn step(&self, _secs: f32) -> Option<u32> {
        None
    }
}

/// The state of such a text.
struct Playing<P> {
    value: Value<String>,
    /// What the text says.
    shown: RefCell<String>,
    root: Slot,
    /// The seconds since the last change. None at rest.
    now: Cell<Option<f32>>,
    play: P,
    /// Itself, for the animation.
    me: Weak<Playing<P>>,
}

impl<P: Play> Playing<P> {
    fn timing(&self) -> Timing {
        Timing::ease(Duration::from_secs_f32(self.play.length()), Curve::Linear)
    }

    /// Goes to `t` of the way through, from 0 to 1.
    fn go(&self, ui: &mut Ui, id: NodeId, t: f32) {
        let now = (t < 1.).then(|| t * self.play.length());
        let step = |now: Option<f32>| now.map(|now| self.play.step(now));
        let before = self.now.replace(now);
        if step(before) != step(now) || step(now) == Some(None) {
            ui.repaint(id);
        }
    }
}

impl<P: Play> Lasting for Playing<P> {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.play.take(&next.play);
        self.value.go_on(ui, self, &next.value, false);
        // The view has put the text of the description there, and the user's own may be another one.
        let value = self.value.get();
        self.root.get().into_iter().for_each(|root| ui.set_text(root, &value));
    }
}

impl<P: Play> Show<String> for Playing<P> {
    fn show(&self, ui: &mut Ui, value: String) {
        let Some(root) = self.root.get() else { return };
        ui.set_text(root, &value);
        let old = self.shown.replace(value.clone());
        self.play.change(&old, &value, self.now.get().unwrap_or(f32::MAX));
        self.now.set(Some(0.));
        ui.repaint(root);
        let me = self.me.clone();
        ui.animate_own(root, self.timing(), move |ui, id, t| {
            me.upgrade().into_iter().for_each(|playing| playing.go(ui, id, t));
        });
    }
}

/// A text that shows `value`, and plays it whenever it changes. The first text plays too.
pub(super) fn playing<P: Play>(value: Value<String>, play: P) -> El {
    let shown = value.get();
    play.change("", &shown, f32::MAX);
    let playing = Rc::new_cyclic(|me| Playing {
        value,
        shown: RefCell::new(shown.clone()),
        root: Slot::default(),
        now: Cell::new(Some(0.)),
        play,
        me: me.clone(),
    });
    playing.value.shown_by(&playing);
    let (timing, state) = (playing.timing(), Local::of(&playing));
    text(shown)
        .local(&state)
        .slot(&playing.root)
        .letter_effect({
            let state = state.clone();
            move |letter| {
                let state = state.get();
                if let Some(now) = state.now.get() {
                    state.play.draw(letter, now);
                }
            }
        })
        .animate_own(timing, move |ui, id, t| state.get().go(ui, id, t))
}
