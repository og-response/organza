//! A text whose letters rise to the pointer.

use std::cell::Cell;
use std::rc::Rc;

use organza::{El, Lasting, Local, NodeId, Point, Ui, text};

use super::follow::{Moves, Spring, run};
use crate::Theme;

/// How far the pointer reaches, in heights of a line.
const REACH: f32 = 1.5;
/// How much a letter right at the pointer grows, and how far it rises in heights of a line.
const GROW: f32 = 0.38;
const RISE: f32 = 0.13;

/// Where the light is and how strong.
#[derive(Clone, Copy, Default)]
struct Lens {
    x: Spring,
    y: Spring,
    power: Spring,
}

#[derive(Default)]
struct State(Cell<Lens>, Moves);

impl Lasting for State {
    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}

/// Has the lens go to `to`, or away when that is `None`.
fn aim(ui: &mut Ui, id: NodeId, state: &Rc<State>, to: Option<Point>) {
    let mut lens = state.0.get();
    if let Some(to) = to {
        if lens.power.now < 0.01 {
            // It comes up where the pointer is, and not from where it was last.
            (lens.x, lens.y) = (Spring::at(to.x), Spring::at(to.y));
        }
        (lens.x.aim, lens.y.aim) = (to.x, to.y);
    }
    lens.power.aim = if to.is_some() { 1. } else { 0. };
    state.0.set(lens);
    let (moves, state) = (state.1.clone(), state.clone());
    run(ui, id, &moves, move |ui, id, secs| {
        let mut lens = state.0.get();
        let Lens { x, y, power } = &mut lens;
        match secs {
            Some(secs) => {
                x.step(secs, 26., 1.);
                y.step(secs, 26., 1.);
                power.step(secs, 14., 1.);
            }
            None => [x, y, power].into_iter().for_each(Spring::jump),
        }
        // Each is asked, as one that rests is put on its aim.
        let rests = [lens.x.rests(0.05), lens.y.rests(0.05), lens.power.rests(0.004)];
        state.0.set(lens);
        ui.repaint(id);
        rests.contains(&false)
    });
}

impl Theme {
    /// A text whose letters grow towards the pointer, as if it held a lens over them, in the colour of the theme's focus.
    /// They sink back when the pointer leaves. It suits a large title. It asks for frames only while the lens moves, and a
    /// finger does the same as a pointer.
    pub fn lens_text(&self, words: impl Into<String>) -> El {
        let bright = self.focus;
        let state = Local::of(&Rc::new(State::default()));
        let (shown, moved, left) = (state.clone(), state.clone(), state.clone());
        text(words)
            .local(&state)
            .letter_effect(move |letter| {
                let lens = shown.get().0.get();
                if lens.power.now <= 0. {
                    return;
                }
                let (middle, line) = (letter.cell.center(), letter.cell.h);
                let reach = line * REACH;
                let up = ((middle.y - lens.y.now) / reach).clamp(-1., 1.);
                let side = ((middle.x - lens.x.now) / reach).clamp(-1., 1.);
                let power = (1. - up * up).powi(2) * lens.power.now;
                let near = (1. - side * side).powi(2) * power;
                letter.scale = 1. + GROW * near;
                letter.translate.y = -RISE * line * near;
                // The letters make room for each other: each moves by what those from the pointer to it have grown.
                let room = side - 2. / 3. * side.powi(3) + side.powi(5) / 5.;
                letter.translate.x = GROW * reach * room * power;
                letter.color = letter.color.lerp(bright, near.clamp(0., 1.));
            })
            .on_move(move |ui, id, at| aim(ui, id, &moved.get(), Some(at)))
            .on_hover(move |ui, id, inside| {
                if !inside {
                    aim(ui, id, &left.get(), None);
                }
            })
    }
}
