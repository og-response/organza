//! A text with a band of light that runs over it while something goes on.

use std::cell::Cell;
use std::time::Duration;

use organza::{Color, Curve, El, Local, NodeId, Timing, Ui, text};

use super::is_shown;
use crate::Theme;

/// How long the band takes over the text, and how long it stays away.
const RUN: Duration = Duration::from_millis(1500);
const PAUSE: Duration = Duration::from_millis(700);
/// How long a text whose band has no reason to run waits before it looks again.
const LOOK: Duration = Duration::from_secs(1);
/// How far the light reaches to each side of its middle, in heights of a line.
const REACH: f32 = 1.9;

/// How bright the band is `far` from its middle, both in the same unit as its `reach`.
fn light(far: f32, reach: f32) -> f32 {
    let near = (1. - (far / reach).abs()).max(0.);
    near * near * (3. - 2. * near)
}

/// The place of a band that is not there.
const AWAY: f32 = -1.;

/// Sends the band over the text once, and again after a pause. `at` is how far it has come, from 0 to 1.
fn run(ui: &mut Ui, id: NodeId, at: Local<f32>) {
    if ui.reduced_motion() || !is_shown(ui, id) {
        if at.get() != AWAY {
            at.set(AWAY);
            ui.repaint(id);
        }
        return ui.after(id, LOOK, move |ui, id| run(ui, id, at));
    }
    ui.animate(id, Timing::ease(RUN, Curve::Linear), move |ui, id, t| {
        at.set(t);
        ui.repaint(id);
        if t >= 1. {
            let at = at.clone();
            ui.after(id, PAUSE, move |ui, id| run(ui, id, at));
        }
    });
}

impl Theme {
    /// A text with a band of light that runs over it, for a line that says what goes on, such as "Thinking…". It has the
    /// muted colour, and the light that of the theme's text: [`Theme::shimmer_text_in`] takes others. Remove it, or hide it,
    /// when that is done: while it is there it asks for frames, except in the pause between two runs. With reduced motion,
    /// and while it is hidden, it stands still.
    pub fn shimmer_text(&self, words: impl Into<String>) -> El {
        self.shimmer_text_in(words, self.muted.opacity(0.8), self.text)
    }

    /// [`Theme::shimmer_text`] in the colour `rest` with a light in the colour `bright`.
    pub fn shimmer_text_in(&self, words: impl Into<String>, rest: Color, bright: Color) -> El {
        let at = Local::new(AWAY);
        let (shown, wide, next) = (at.clone(), Cell::new(0f32), Cell::new(0f32));
        text(words)
            .local(&at)
            .letter_effect(move |letter| {
                let (cell, line) = (letter.cell, letter.cell.h);
                // How wide the lines are is known when all letters were drawn once, in the frame before.
                if letter.index == 0 {
                    wide.set(next.take());
                }
                next.set(next.get().max(cell.right()));
                let reach = line * REACH;
                let middle = shown.get() * (wide.get() + 2. * reach) - reach;
                // It leans, so in a lower line it is further left.
                let far = |x: f32| x + cell.y * 0.4 - middle;
                letter.color = rest.lerp(bright, light(far(cell.x), reach));
                letter.color_end = Some(rest.lerp(bright, light(far(cell.right()), reach)));
            })
            .animate(Duration::ZERO, move |ui, id, _| run(ui, id, at.clone()))
    }
}
