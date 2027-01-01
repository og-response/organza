//! A card with a light that runs round its border.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::{Canvas, Color, Corners, El, Lasting, Local, Point, Rect, Slot, Ui, canvas, div, point};

use super::roll;
use crate::effects::follow::{Moves, Spring};
use crate::value::Show;
use crate::{Theme, Value};

/// How long the light takes for a round, in seconds.
const ROUND: f32 = 3.2;
/// How far it reaches, in logical pixels.
const REACH: f32 = 110.;
/// The lights of which it is made: how far each is behind the first one, as a share of a round, and how strong it is.
const LIGHTS: [(f32, f32); 3] = [(0., 1.), (0.035, 0.6), (0.075, 0.35)];
/// How strong it is on the card beside its border.
const ON_CARD: f32 = 0.13;
/// How far a light shines out of the card, for one that does.
const OUT: f32 = 90.;
/// How strong the whole border shines with reduced motion, when no light runs.
const STILL: f32 = 0.85;

/// The light of a card.
pub(crate) struct Lamps {
    /// The lights that run after each other: how far each is behind the first one, as a share of a round, and its colour.
    pub lights: Vec<(f32, Color)>,
    /// How strong they are on the card beside its border, and around the card.
    pub on_card: f32,
    pub around: f32,
}

struct Light {
    busy: Value<bool>,
    /// How far it is on its round, and how much it shows.
    at: Cell<f32>,
    power: Cell<Spring>,
    /// Whether it stands still, as motion is reduced.
    still: Cell<bool>,
    drawn: [Slot; 3],
    moves: Moves,
}

/// The place on the edge of a box that is `share` of the way round, from the middle of its upper edge to the right.
fn on_edge(w: f32, h: f32, share: f32) -> Point {
    let mut way = share.rem_euclid(1.) * 2. * (w + h);
    for (long, from, step) in [
        (w / 2., point(w / 2., 0.), point(1., 0.)),
        (h, point(w, 0.), point(0., 1.)),
        (w, point(w, h), point(-1., 0.)),
        (h, point(0., h), point(0., -1.)),
    ] {
        if way <= long {
            return point(from.x + step.x * way, from.y + step.y * way);
        }
        way -= long;
    }
    point(way, 0.)
}

impl Light {
    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let (mut power, busy) = (self.power.get(), self.busy.get());
        match secs {
            Some(secs) => {
                power.step(secs, 7., 1.);
                self.at.set((self.at.get() + secs / ROUND).fract());
            }
            None => power.jump(),
        }
        self.still.set(secs.is_none());
        let rests = power.rests(0.004);
        self.power.set(power);
        self.drawn.iter().filter_map(Slot::get).for_each(|id| ui.repaint(id));
        busy || !rests
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        if let Some(id) = self.drawn[0].get() {
            let light = self.clone();
            roll(ui, id, &self.moves, Rc::new(move |ui, _, secs| light.step(ui, secs)));
        }
    }
}

/// The light as the value of the card, with which a view may draw it again.
struct Card(Rc<Light>);

impl Lasting for Card {
    fn fits(&self, next: &Self) -> bool {
        self.0.busy.fits(&next.0.busy)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.0.busy.go_on(ui, self, &next.0.busy, false);
    }
}

impl Show<bool> for Card {
    fn show(&self, ui: &mut Ui, busy: bool) {
        let mut power = self.0.power.get();
        power.aim = if busy { 1. } else { 0. };
        self.0.power.set(power);
        self.0.play(ui);
    }
}

impl Theme {
    /// A card, as [`Theme::card`] is, with a light that runs round its border while it is `busy`: a model that writes an
    /// answer, or a build that goes on, where a bar would say too much. `content` is what the card holds. The light has the
    /// colour of the theme's focus. Give it a [`Value`] and set that when the work begins and ends: the light comes and goes
    /// softly, and at rest the card asks for no frame. With reduced motion the whole border shines instead. It says nothing
    /// to a screen reader, so have a [`Role::Status`](organza::Role::Status) in the card say what goes on.
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::{Theme, Value};
    ///
    /// let (theme, writes) = (Theme::dark(), Value::new(true));
    /// let answer = theme.busy_card(text("Thinking").text_color(theme.text), &writes).w(320.);
    /// # let _ = answer;
    /// ```
    pub fn busy_card(&self, content: impl Into<El>, busy: impl Into<Value<bool>>) -> El {
        let lights = LIGHTS.map(|(behind, share)| (behind, self.focus.opacity(share))).to_vec();
        self.busy_card_lit(content.into(), busy.into(), Lamps { lights, on_card: ON_CARD, around: 0. })
    }

    /// [`Theme::busy_card`] with other lights.
    pub(crate) fn busy_card_lit(&self, content: El, busy: Value<bool>, lamps: Lamps) -> El {
        let light = Rc::new(Light {
            busy: busy.clone(),
            at: Cell::new(0.),
            power: Cell::new(Spring::at(if busy.get() { 1. } else { 0. })),
            still: Cell::new(false),
            drawn: Default::default(),
            moves: Moves::default(),
        });
        let drawn = light.drawn.clone();
        let card = Rc::new(Card(light));
        busy.shown_by(&card);
        let card = Local::of(&card);
        let radius = self.card_radius();
        let Lamps { lights, on_card, around } = lamps;
        let lights: Rc<[(f32, Color)]> = lights.into();
        // The one on the border goes 1 px out over the card, so that the light is wider than the border at rest.
        let shine = |inset: f32, strong: f32| {
            let (card, lights) = (card.clone(), lights.clone());
            canvas(move |c: &mut Canvas| {
                let light = &card.get().0;
                let power = light.power.get().now.clamp(0., 1.) * strong;
                if power <= 0. {
                    return;
                }
                let (within, radii) = (Rect::new(0., 0., c.size.w, c.size.h), Corners::all(radius - inset));
                if light.still.get() {
                    let color = lights.first().map_or(Color::TRANSPARENT, |light| light.1);
                    return c.outline(within, radii, 2., color.opacity(power * STILL));
                }
                // Around the card they shine from its edge, which is that far in.
                let (out, reach) = if inset < -1. { (-inset, OUT) } else { (0., REACH) };
                for (behind, color) in &*lights {
                    let at = on_edge(c.size.w - 2. * out, c.size.h - 2. * out, light.at.get() - behind);
                    c.glow(point(at.x + out, at.y + out), reach, color.opacity(power), within, radii);
                }
            })
            .absolute()
            .top(inset)
            .left(inset)
            .right(inset)
            .bottom(inset)
            .ignore_pointer()
            .access_hidden()
        };
        let started = card.clone();
        // One that is not busy has it too: a view takes the node away whose own animation comes or goes.
        let border = shine(-1., 1.).slot(&drawn[0]).animate_own(Duration::ZERO, move |ui, _, _| {
            let light = &started.get().0;
            if light.busy.get() {
                light.play(ui);
            }
        });
        let surface = div()
            .relative()
            .flex_1()
            .flex_col()
            .min_w_0()
            .p(16.)
            .rounded(radius - 1.)
            .bg(self.surface)
            .child(shine(0., on_card).slot(&drawn[1]))
            .child(div().relative().flex_1().flex_col().min_w_0().gap(12.).child(content));
        div()
            .local(&card)
            .relative()
            .flex_col()
            .min_w_0()
            .p(1.)
            .rounded(radius)
            .bg(self.border)
            .children((around > 0.).then(|| shine(-OUT, around).slot(&drawn[2])))
            .child(border)
            .child(surface)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_goes_round_the_edge_evenly() {
        let (w, h) = (200., 80.);
        assert_eq!([0., 1.].map(|share| on_edge(w, h, share)), [point(100., 0.); 2]);
        for step in 0..1000 {
            let [a, b] = [step, step + 1].map(|step| on_edge(w, h, step as f32 / 1000.));
            let on =
                |p: Point| p.x.abs() < 0.01 || p.y.abs() < 0.01 || (p.x - w).abs() < 0.01 || (p.y - h).abs() < 0.01;
            assert!(on(a) && (a.x - b.x).abs() + (a.y - b.y).abs() < 0.57, "{a:?} {b:?}");
        }
    }
}
