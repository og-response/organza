//! A button that has to be held, for what cannot be taken back.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, Display, Style};
use organza::{
    AccessValue, Color, Cursor, Curve, DragEvent, DragPhase, El, Lasting, Local, NodeId, Rect, Role, Slot, Timing, Ui,
    div, text,
};

use super::holds;
use crate::Theme;
use crate::button::ink_on;
use crate::callback::Callback;
use crate::effects::is_shown;
use crate::theme::DISABLED;

/// How long the button is held, and how long a full one takes to get empty again.
const HOLD: Duration = Duration::from_millis(900);
const BACK: Duration = Duration::from_millis(260);
/// How long a button that a key has filled waits for the press that confirms.
const WAIT: Duration = Duration::from_secs(3);
/// How long no key has to come after a key has confirmed until the next one counts. A key that is held down comes again and
/// again, for the second time after up to a second, and nothing tells when it is let go.
const LET_GO: Duration = Duration::from_millis(1200);
/// How many times the fill is drawn with reduced motion until it is full.
const STEPS: u32 = 4;
/// Less than this of the fill is nothing.
const LEAST: f32 = 0.001;

/// What the button does.
#[derive(Clone, Copy, PartialEq)]
enum State {
    Rests,
    /// Fills for the pointer, which has to stay.
    Held,
    /// Fills for a key or a screen reader, which tell of no release.
    Pressed,
    /// Is full, and the next press of a key confirms.
    Waits,
    /// Was confirmed by a key that may still be down.
    Confirmed,
}

struct Hold {
    root: Slot,
    /// The fill, and the words on it.
    fill: Slot,
    words: Slot,
    share: Cell<f32>,
    state: Cell<State>,
    /// Whether the pointer has pressed it, and the click of the release is still to come.
    clicks: Cell<bool>,
    on_confirm: Callback<NodeId>,
}

/// Lays out the fill of a button that is full to `share`.
fn filled(s: &mut Style, share: f32) {
    s.size.width = Dimension::Percent(share);
    s.display = if share < LEAST { Display::None } else { Display::Block };
}

/// Has the words on the fill stay where those under it are.
fn whole(s: &mut Style, share: f32) {
    s.size.width = Dimension::Percent(1. / share.max(LEAST));
}

impl Hold {
    fn put(&self, ui: &mut Ui, share: f32) {
        self.share.set(share);
        if let (Some(fill), Some(words)) = (self.fill.get(), self.words.get()) {
            ui.set_style(fill, |s| filled(s, share));
            ui.set_style(words, |s| whole(s, share));
        }
    }

    fn turn(&self, ui: &mut Ui, state: State) {
        self.state.set(state);
        if let Some(root) = self.root.get() {
            let waits = state == State::Waits;
            ui.set_access(root, |a| a.value = if waits { AccessValue::Toggled(true) } else { AccessValue::None });
        }
    }

    /// Fills the button from where it is.
    fn begin(self: &Rc<Self>, ui: &mut Ui, state: State) {
        let Some(fill) = self.fill.get() else { return };
        self.turn(ui, state);
        ui.stop_timer(fill);
        if ui.reduced_motion() {
            return self.step(ui);
        }
        let (hold, from) = (self.clone(), self.share.get());
        let time = Timing::ease(HOLD.mul_f32((1. - from).max(0.01)), Curve::Linear);
        ui.animate(fill, time, move |ui, _, done| {
            if hold.is_off(ui) {
                return;
            }
            if ui.reduced_motion() {
                // It was turned on just now, and ends what moves at once. The button is held as long as before.
                return hold.step(ui);
            }
            hold.put(ui, from + (1. - from) * done);
            if done == 1. {
                hold.full(ui);
            }
        });
    }

    /// Fills the button by a part when the time for it has gone by.
    fn step(self: &Rc<Self>, ui: &mut Ui) {
        let (Some(fill), hold) = (self.fill.get(), self.clone()) else { return };
        ui.after(fill, HOLD / STEPS, move |ui, _| {
            if hold.is_off(ui) {
                return;
            }
            let share = (hold.share.get() + 1. / STEPS as f32).min(1.);
            hold.put(ui, share);
            if share == 1. { hold.full(ui) } else { hold.step(ui) }
        });
    }

    /// Whether the app has disabled or hidden the button since it was pressed. It is then empty again.
    fn is_off(self: &Rc<Self>, ui: &mut Ui) -> bool {
        let off = self.root.get().is_none_or(|root| ui.disabled(root) || !is_shown(ui, root));
        if off {
            self.stop(ui);
        }
        off
    }

    fn full(self: &Rc<Self>, ui: &mut Ui) {
        if self.state.get() == State::Held {
            return self.confirm(ui, false);
        }
        self.turn(ui, State::Waits);
        if let Some(fill) = self.fill.get() {
            let hold = self.clone();
            ui.after(fill, WAIT, move |ui, _| hold.stop(ui));
        }
    }

    fn confirm(self: &Rc<Self>, ui: &mut Ui, by_key: bool) {
        self.stop(ui);
        if by_key {
            self.let_go(ui);
        }
        if let Some(root) = self.root.get() {
            self.on_confirm.call(ui, root);
        }
    }

    /// Takes no key until none has come for a while.
    fn let_go(self: &Rc<Self>, ui: &mut Ui) {
        let (Some(fill), hold) = (self.fill.get(), self.clone()) else { return };
        self.state.set(State::Confirmed);
        ui.after(fill, LET_GO, move |_, _| hold.state.set(State::Rests));
    }

    /// Empties the button.
    fn stop(self: &Rc<Self>, ui: &mut Ui) {
        if matches!(self.state.get(), State::Rests | State::Confirmed) {
            return;
        }
        self.turn(ui, State::Rests);
        let Some(fill) = self.fill.get() else { return };
        ui.stop_timer(fill);
        let (hold, from) = (self.clone(), self.share.get());
        ui.animate(fill, Timing::ease(BACK, Curve::Out), move |ui, _, done| hold.put(ui, from * (1. - done)));
    }

    /// A press by a key or a screen reader.
    fn press(self: &Rc<Self>, ui: &mut Ui, by_key: bool) {
        match self.state.get() {
            State::Confirmed if by_key => self.let_go(ui),
            State::Rests | State::Confirmed => self.begin(ui, State::Pressed),
            State::Waits => self.confirm(ui, by_key),
            State::Held | State::Pressed => {}
        }
    }

    /// One step of a press by the pointer, which is on the button when `inside`.
    fn drag(self: &Rc<Self>, ui: &mut Ui, event: &DragEvent, inside: bool) {
        match event.phase {
            DragPhase::Start => {
                self.clicks.set(true);
                self.begin(ui, State::Held);
            }
            DragPhase::Move if inside => {}
            DragPhase::Move | DragPhase::End => {
                if self.state.get() == State::Held {
                    self.stop(ui);
                }
                if event.phase == DragPhase::End {
                    // No click comes of a release beside the button, or while it is off, hidden or under something else.
                    self.clicks.set(self.root.get().is_some_and(|root| holds(ui, root, ui.hit_test(event.pos))));
                }
            }
        }
    }
}

impl Lasting for Hold {
    fn go_on(self: &Rc<Self>, _: &mut Ui, next: &Rc<Self>) {
        self.on_confirm.go_on(&next.on_confirm);
    }
}

impl Theme {
    /// A button with `label` that has to be held for nine tenths of a second, for what cannot be taken back, such as Delete
    /// all. It fills with the danger colour meanwhile, and calls `on_confirm` when it is full. A release before that, or a
    /// pointer that leaves the button, empties it and nothing happens. With the keyboard hold Enter or Space down. Whoever
    /// cannot, and a screen reader, presses it twice: the first press fills it, and one within the next three seconds
    /// confirms. Where a dialog is better, with the reasons, use [`Theme::open_confirm`].
    ///
    /// ```
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let delete = theme.hold_button("Hold to delete", |_, _| println!("deleted"));
    /// # let _ = delete;
    /// ```
    pub fn hold_button(&self, label: &str, on_confirm: impl FnMut(&mut Ui, NodeId) + 'static) -> El {
        let hold = Rc::new(Hold {
            root: Slot::default(),
            fill: Slot::default(),
            words: Slot::default(),
            share: Cell::new(0.),
            state: Cell::new(State::Rests),
            clicks: Cell::new(false),
            on_confirm: Callback::new(on_confirm),
        });
        let words = |ink: Color| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .px(14.)
                // The edge is around it.
                .h(self.control_height() - 2.)
                .child(text(label).whitespace_nowrap().text_size(self.text_size).text_color(ink))
        };
        let over = words(ink_on(self.danger, [self.on_accent, self.text])).h_full();
        let over = over.slot(&hold.words).absolute().left(0.).top(0.).style(|s| whole(s, 0.));
        let fill = div()
            .slot(&hold.fill)
            .absolute()
            .left(0.)
            .top(0.)
            .bottom(0.)
            .overflow_hidden()
            .rounded(self.round() - 1.)
            .bg(self.danger)
            .access_hidden()
            .style(|s| filled(s, 0.))
            .child(over);
        let root = hold.root.clone();
        let hold = Local::of(&hold);
        let (drag, keys, click) = (hold.clone(), hold.clone(), hold.clone());
        div()
            .local(&hold)
            .slot(&root)
            .role(Role::Button)
            .access_label(label)
            .focusable()
            .cursor(Cursor::Pointer)
            .relative()
            .flex_shrink_0()
            .flex_col()
            .rounded(self.round())
            .bg(self.resting()[0])
            .border(1.)
            .border_color(self.edge())
            .hover_bg(self.resting()[1])
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(words(self.danger))
            .child(fill)
            .on_drag(move |ui, id, event: DragEvent| {
                let size = ui.layout_size(id).unwrap_or_default();
                let inside = Rect::new(0., 0., size.w, size.h).contains(event.local);
                drag.get().drag(ui, &event, inside);
            })
            .on_key(move |ui, _, key| {
                let hold = keys.get();
                match key.name.as_str() {
                    "enter" | "space" if key.modifiers() == Default::default() => hold.press(ui, true),
                    "escape" if !matches!(hold.state.get(), State::Rests | State::Confirmed) => hold.stop(ui),
                    _ => return false,
                }
                true
            })
            .on_click(move |ui, _| {
                let hold = click.get();
                if !hold.clicks.take() {
                    hold.press(ui, false);
                }
            })
    }
}
