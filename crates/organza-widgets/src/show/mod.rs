//! Widgets that are a pleasure to use: icons that grow under the pointer, a card that opens to a page, a button that
//! shows how its work goes, and others that move for a reason.

mod before_after;
mod busy;
mod confetti;
mod endless;
mod hold;
mod island;
mod launch;
mod opening;
#[cfg(test)]
mod tests;
mod wheel;
mod work;

pub(crate) use busy::Lamps;
pub use work::Work;
pub(crate) use work::first_part;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{Curve, NodeId, Timing, Ui};

use crate::effects::follow::{LONGEST, Moves};
use crate::effects::is_shown;

/// How long something that nobody sees waits before it looks again.
const LOOK: Duration = Duration::from_secs(1);

/// What a widget does in a frame, given the seconds since the last one, or `None` with reduced motion. It returns whether
/// it goes on.
pub(crate) type Step = Rc<dyn Fn(&mut Ui, NodeId, Option<f32>) -> bool>;

/// Whether `at` is the node `id`, or one in it.
fn holds(ui: &Ui, id: NodeId, mut at: Option<NodeId>) -> bool {
    while at.is_some_and(|at| at != id) {
        at = at.and_then(|at| ui.parent(at));
    }
    at.is_some()
}

/// Calls `step` in each frame until it says that it is done, for what may move without an end. While `id` is out of view
/// no frame is asked for: it looks once a second whether it is seen again. With reduced motion `step` is called once, with
/// `None`, and again only when motion is back. `id` is a node of the widget alone, as this takes its timer.
pub(crate) fn roll(ui: &mut Ui, id: NodeId, moves: &Moves, step: Step) {
    if ui.reduced_motion() && !step(ui, id, None) {
        moves.0.set(false);
        ui.stop_timer(id);
        return ui.stop_own_animation(id);
    }
    if !moves.0.replace(true) {
        start(ui, id, moves.clone(), step);
    }
}

fn start(ui: &mut Ui, id: NodeId, moves: Moves, step: Step) {
    let last = Cell::new(None::<f32>);
    // The place in a loop of a second tells how long it is since the last frame.
    ui.animate_own_loop(id, Timing::ease(Duration::from_secs(1), Curve::Linear), move |ui, id, t| {
        let before = last.replace(Some(t));
        // Before its first layout it has no place in the window yet.
        if before.is_some() && !(is_shown(ui, id) && ui.seen_bounds(id).is_some()) {
            ui.stop_own_animation(id);
            let (moves, step) = (moves.clone(), step.clone());
            return ui.after(id, LOOK, move |ui, id| start(ui, id, moves, step));
        }
        let since = before.map_or(0., |last| (t - last).rem_euclid(1.).min(LONGEST));
        if !step(ui, id, (!ui.reduced_motion()).then_some(since)) {
            moves.0.set(false);
            ui.stop_own_animation(id);
        }
    });
}
