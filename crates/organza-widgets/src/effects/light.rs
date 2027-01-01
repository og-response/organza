//! A card that the pointer lights, and an element that leans towards it.

use std::cell::Cell;
use std::rc::Rc;

use organza::{Canvas, Corners, El, Lasting, Local, NodeId, Point, Rect, Slot, Ui, canvas, div, point};

use super::follow::{Moves, Spring, run};
use crate::Theme;

/// How far the light reaches, in logical pixels.
const REACH: f32 = 220.;
/// How strong it is on the card and on its border.
const ON_CARD: f32 = 0.16;
const ON_BORDER: f32 = 0.9;

/// How far an element leans, as a share of how far the pointer is from its middle.
const LEAN: f32 = 0.28;

/// A place that follows the pointer, and how much it shows.
#[derive(Clone, Copy, Default)]
struct Place {
    x: Spring,
    y: Spring,
    power: Spring,
}

/// The state of either.
#[derive(Default)]
struct State {
    place: Cell<Place>,
    moves: Moves,
    /// What is drawn again or moved.
    drawn: [Slot; 2],
}

impl Lasting for State {
    fn go_on(self: &Rc<Self>, _: &mut Ui, _: &Rc<Self>) {}
}

/// Moves the light of `state` on by a step.
fn shine(ui: &mut Ui, state: &State, secs: Option<f32>) -> bool {
    let mut place = state.place.get();
    let Place { x, y, power } = &mut place;
    match secs {
        Some(secs) => {
            x.step(secs, 30., 1.);
            y.step(secs, 30., 1.);
            power.step(secs, 11., 1.);
        }
        None => [x, y, power].into_iter().for_each(Spring::jump),
    }
    let rests = [place.x.rests(0.1), place.y.rests(0.1), place.power.rests(0.004)];
    state.place.set(place);
    state.drawn.iter().filter_map(Slot::get).for_each(|id| ui.repaint(id));
    rests.contains(&false)
}

/// Has the light go to `to`, or out when that is `None`.
fn aim(ui: &mut Ui, id: NodeId, state: &Rc<State>, to: Option<Point>) {
    let mut place = state.place.get();
    if let Some(to) = to {
        if place.power.now < 0.01 {
            (place.x, place.y) = (Spring::at(to.x), Spring::at(to.y));
        }
        (place.x.aim, place.y.aim) = (to.x, to.y);
    }
    place.power.aim = if to.is_some() { 1. } else { 0. };
    state.place.set(place);
    let (moves, state) = (state.moves.clone(), state.clone());
    run(ui, id, &moves, move |ui, _, secs| shine(ui, &state, secs));
}

/// Moves what leans in `state` on by a step.
fn lean(ui: &mut Ui, state: &State, secs: Option<f32>) -> bool {
    let mut place = state.place.get();
    match secs {
        Some(secs) => {
            // Back to its place it swings a little.
            let (quick, calm) = if place.power.aim > 0. { (20., 0.9) } else { (16., 0.45) };
            place.x.step(secs, quick, calm);
            place.y.step(secs, quick, calm);
        }
        // With reduced motion it stays where it is.
        None => (place.x, place.y) = Default::default(),
    }
    let rests = [place.x.rests(0.02), place.y.rests(0.02)];
    state.place.set(place);
    if let Some(id) = state.drawn[0].get() {
        ui.set_paint(id, |p| p.transform.translate = point(place.x.now, place.y.now));
    }
    rests.contains(&false)
}

impl Theme {
    /// A card, as [`Theme::card`] is, on which a soft light follows the pointer, and lights its border where it is near.
    /// `content` is what the card holds. The light has the colour of the theme's focus. It asks for frames only while the
    /// light moves.
    ///
    /// ```
    /// use organza::{El, text};
    /// use organza_widgets::Theme;
    ///
    /// fn plan(theme: &Theme) -> El {
    ///     theme.lit_card(text("Team").text_color(theme.text)).w(240.)
    /// }
    /// ```
    pub fn lit_card(&self, content: impl Into<El>) -> El {
        let state = Rc::new(State::default());
        let radius = self.card_radius();
        let shared = Local::of(&state);
        let light = |inset: f32, power: f32| {
            let (state, color) = (shared.clone(), self.focus);
            canvas(move |c: &mut Canvas| {
                let place = state.get().place.get();
                if place.power.now <= 0. {
                    return;
                }
                let within = Rect::new(0., 0., c.size.w, c.size.h);
                let r = radius - inset;
                let color = color.opacity(power * place.power.now.clamp(0., 1.));
                let at = point(place.x.now - inset, place.y.now - inset);
                c.glow(at, REACH, color, within, Corners { tl: r, tr: r, br: r, bl: r });
            })
            .absolute()
            .top(0.)
            .left(0.)
            .right(0.)
            .bottom(0.)
            .ignore_pointer()
            .access_hidden()
        };
        let (moved, left) = (shared.clone(), shared.clone());
        let surface = div()
            .relative()
            .flex_1()
            .flex_col()
            .min_w_0()
            .p(16.)
            .rounded(radius - 1.)
            .bg(self.surface)
            .child(light(1., ON_CARD).slot(&state.drawn[1]))
            .child(div().relative().flex_1().flex_col().min_w_0().gap(12.).child(content));
        div()
            .local(&shared)
            .relative()
            .flex_col()
            .min_w_0()
            .p(1.)
            .rounded(radius)
            .bg(if self.has_borders { self.border } else { self.surface })
            .shadows(self.lift())
            .child(light(0., ON_BORDER).slot(&state.drawn[0]))
            .child(surface)
            .on_move(move |ui, id, at| aim(ui, id, &moved.get(), Some(at)))
            .on_hover(move |ui, id, inside| {
                if !inside {
                    aim(ui, id, &left.get(), None);
                }
            })
    }

    /// Has `el` lean towards the pointer while that is over it, and swing back when it leaves, as if one drew the other. It
    /// suits one button of a page, the one that matters. A click works as before, and the layout does not change. With
    /// reduced motion the element stays where it is.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::Theme;
    ///
    /// fn start(theme: &Theme) -> El {
    ///     theme.leaning(theme.primary_button("Get started"))
    /// }
    /// ```
    pub fn leaning(&self, el: impl Into<El>) -> El {
        let state = Rc::new(State::default());
        let shared = Local::of(&state);
        let (moved, left) = (shared.clone(), shared.clone());
        let go = |ui: &mut Ui, id: NodeId, state: Rc<State>, to: Point, near: f32| {
            let mut place = state.place.get();
            (place.x.aim, place.y.aim, place.power.aim) = (to.x, to.y, near);
            state.place.set(place);
            let moves = state.moves.clone();
            run(ui, id, &moves, move |ui, _, secs| lean(ui, &state, secs));
        };
        // The outer box stays, so what the pointer is over does not change as the inner one moves.
        div()
            .local(&shared)
            .flex_row()
            .flex_shrink_0()
            .child(div().flex_1().flex_col().min_w_0().layer().slot(&state.drawn[0]).child(el))
            .on_move(move |ui, id, at| {
                let Some(size) = ui.layout_size(id) else { return };
                let to = point((at.x - size.w / 2.) * LEAN, (at.y - size.h / 2.) * LEAN);
                go(ui, id, moved.get(), to, 1.);
            })
            .on_hover(move |ui, id, inside| {
                if !inside {
                    go(ui, id, left.get(), Point::default(), 0.);
                }
            })
    }
}
