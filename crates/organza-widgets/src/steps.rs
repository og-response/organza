//! The two arrows at the right of a field, which step its value for as long as
//! they are held: what the number field and the time field share.

use std::rc::Rc;
use std::time::Duration;

use organza::{Canvas, Cursor, DragPhase, El, Local, NodeId, PointerButton, Slot, Ui, canvas, div};

use crate::Theme;
use crate::select::chevron;

/// The width of the arrows.
pub(crate) const ARROWS: f32 = 24.;
/// How long an arrow is held until it steps on by itself, and the time between two such steps.
const HOLD: Duration = Duration::from_millis(400);
const AGAIN: Duration = Duration::from_millis(60);
/// The opacity of an arrow that has no more to go.
const SPENT: f32 = 0.35;

/// A field whose value the arrows step.
pub(crate) trait Steps: 'static {
    /// Goes one step up or down. Returns whether the value is another one now.
    fn step(&self, ui: &mut Ui, up: bool) -> bool;
    /// The text input. It has the focus while an arrow is used, so that its keys go on from there.
    fn field(&self) -> Option<NodeId>;
}

/// The marks of the arrows: the one that points up, and the one that points down.
#[derive(Default)]
pub(crate) struct Arrows([Slot; 2]);

impl Arrows {
    /// The arrows, for the right edge of a box with the field in it. `spent` says which of them have no more to go.
    pub fn el<S: Steps>(&self, theme: &Theme, of: &Local<Rc<S>>, spent: [bool; 2]) -> El {
        let arrow = |place: usize| {
            let (up, ink) = (place == 0, theme.muted);
            let (hold, press) = (of.clone(), of.clone());
            let mark = canvas(move |c: &mut Canvas| chevron(c, ink))
                .slot(&self.0[place])
                .w(8.)
                .h(5.)
                .rotate(if up { 180. } else { 0. })
                .opacity(if spent[place] { SPENT } else { 1. });
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .cursor(Cursor::Default)
                .hover_bg(theme.hover)
                .active_bg(theme.pressed)
                .child(mark)
                .on_press(move |ui, _, e| {
                    let press = press.get();
                    if e.button == PointerButton::Primary
                        && let Some(field) = press.field()
                    {
                        ui.focus(field);
                        press.step(ui, up);
                    }
                    true
                })
                .on_drag(move |ui, arrow, e| match e.phase {
                    DragPhase::Start => step_on(&hold.get(), ui, arrow, up, HOLD),
                    DragPhase::Move => {}
                    DragPhase::End => ui.stop_timer(arrow),
                })
        };
        div()
            .absolute()
            .right(1.)
            .top(1.)
            .bottom(1.)
            .w(ARROWS)
            .flex_col()
            .overflow_hidden()
            .rounded((theme.radius - 1.).max(0.))
            // A screen reader types the value, or steps it with the keys.
            .access_hidden()
            .child(arrow(0))
            .child(arrow(1))
    }

    /// Shows which of the arrows have no more to go.
    pub fn show(&self, ui: &mut Ui, spent: [bool; 2]) {
        for (arrow, spent) in self.0.iter().zip(spent) {
            if let Some(arrow) = arrow.get() {
                ui.set_opacity(arrow, if spent { SPENT } else { 1. });
            }
        }
    }
}

/// Steps after `wait`, and again and again for as long as the arrow is held and the value changes.
fn step_on<S: Steps>(state: &Rc<S>, ui: &mut Ui, arrow: NodeId, up: bool, wait: Duration) {
    let state = state.clone();
    ui.after(arrow, wait, move |ui, arrow| {
        if state.step(ui, up) {
            step_on(&state, ui, arrow, up, AGAIN);
        }
    });
}
