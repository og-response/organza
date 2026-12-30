//! Cards in depth, of which one is in front: a ring of them, a row that leans away on both sides, and a pile.

use std::time::Duration;

use organza::style::LengthPercentageAuto::{Length, Percent};
use organza::{Cursor, DragEvent, DragPhase, El, Local, Point, Pose, Role, Size, Slot, Timing, Ui, div, point};

use super::{CARD_RADIUS, fill_card};
use crate::choice::Choice;
use crate::{Theme, Value};

/// How the cards come to rest.
const GLIDE: Timing = Timing::Spring { response: Duration::from_millis(520), bounce: 0.16 };
/// How long the cards rest after a wheel before they go on to a whole one.
const REST: Duration = Duration::from_millis(120);
/// How far a card has to be turned, as a share of the way to the next one, for the next one to come.
const ENOUGH: f32 = 0.2;
/// How far the pointer moves before a press on a card is a drag, in logical pixels.
const SLOP: f32 = 4.;
/// How far the eye is from the cards.
const EYE: f32 = 1100.;
/// The room above and below the cards, for what is raised, thrown or larger.
const ROOM: f32 = 28.;
/// How far each card of a pile looks out over the one on it, as a share of its height, and how many are seen.
const LOOK_OUT: f32 = 0.045;
const SEEN: f32 = 4.;

/// How the cards stand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    /// On a ring that is seen from a little above.
    Ring,
    /// In a row. The cards beside the one in front lean away from it.
    Flow,
    /// One on another. The one on top goes under the others.
    Pile,
}

/// Where a card stands and how it looks there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    at: Point,
    pose: Pose,
    rotate: f32,
    /// How much of the page's colour is over the card, from 0 to 1.
    veil: f32,
    opacity: f32,
    /// How near to the eye it is among the cards.
    order: i16,
}

impl Shape {
    /// Whether the first card comes after the last one.
    fn goes_round(self) -> bool {
        self != Shape::Flow
    }

    /// The place of the card `index` of `count`, when the card `at` is in front. Between two cards both are on the way.
    fn place(self, index: usize, at: f32, count: usize, card: Size) -> Place {
        match self {
            Shape::Ring => on_ring(index as f32 - at, count, card),
            Shape::Flow => in_row(index as f32 - at, card),
            Shape::Pile => on_pile(index, (index as f32 - at).rem_euclid(count as f32), count, card),
        }
    }

    /// The height of the place that the cards need.
    fn height(self, card: Size) -> f32 {
        card.h + 2. * ROOM + if self == Shape::Pile { SEEN * LOOK_OUT * card.h } else { 0. }
    }

    /// How far the pointer goes to bring the next card to the front.
    fn step(self, card: Size) -> f32 {
        card.w
            * match self {
                Shape::Ring => 0.9,
                Shape::Flow => 0.5,
                Shape::Pile => 0.8,
            }
    }

    /// The way from `from` to the card `to`: on a ring or a pile the shorter one.
    fn way(self, from: f32, to: f32, count: usize) -> f32 {
        let (left, count) = (to - from, count as f32);
        if self.goes_round() && count > 0. { (left + count / 2.).rem_euclid(count) - count / 2. } else { left }
    }
}

/// How far the middle of the ring is from its cards: they touch neither each other nor, when they are few, the middle.
fn radius(count: usize, card: Size) -> f32 {
    let half = std::f32::consts::PI / count.max(3) as f32;
    (card.w * 0.7 / half.tan()).max(card.w * 0.8)
}

fn on_ring(offset: f32, count: usize, card: Size) -> Place {
    let turn = offset * 360. / count as f32;
    let (sin, cos) = turn.to_radians().sin_cos();
    let radius = radius(count, card);
    let behind = 1. - cos;
    Place {
        // Seen from above, what is behind stands higher.
        at: point(radius * sin, -radius * behind * 0.1),
        pose: Pose { turn_y: turn.rem_euclid(360.), z: -radius * behind, eye: EYE, ..Pose::FLAT },
        rotate: 0.,
        veil: behind * 0.36,
        opacity: 1.,
        order: (cos * 1000.) as i16,
    }
}

fn in_row(offset: f32, card: Size) -> Place {
    let (away, side) = (offset.abs(), offset.clamp(-1., 1.));
    // The nearest ones leave room for the one in front. The others follow closely on each other.
    let across = side * card.w * 0.66 + (offset - side) * card.w * 0.3;
    Place {
        at: point(across, 0.),
        pose: Pose { turn_y: -58. * side, z: -card.w * 0.55 * side.abs(), eye: EYE, ..Pose::FLAT },
        rotate: 0.,
        veil: (0.18 * side.abs() + 0.12 * (away - side.abs())).min(0.8),
        opacity: (6. - away).clamp(0., 1.),
        order: (-away * 100.).max(f32::from(i16::MIN)) as i16,
    }
}

/// A card with `depth` others on it. Past the last one it is on its way from the top to the bottom.
fn on_pile(index: usize, depth: f32, count: usize, card: Size) -> Place {
    // A pile put down by hand: no card lies as the one above it.
    let crooked = [0., 2.6, -2.1, 1.2, -3., 1.8, -1.][index % 7];
    let last = count as f32 - 1.;
    // How much of the way to the bottom is left, and how far beside the pile the card is, both from 0 to 1.
    let left = (depth - last).max(0.);
    let out = (left * std::f32::consts::PI).sin();
    let under = if left > 0. { last * (1. - left) } else { depth };
    let seen = under.min(SEEN);
    Place {
        at: point(-out * card.w * 0.95, (SEEN / 2. - seen) * card.h * LOOK_OUT - out * card.h * 0.04),
        pose: Pose { turn_y: 38. * out, z: -seen * card.w * 0.16, eye: EYE, ..Pose::FLAT },
        rotate: crooked * under.min(1.) - 9. * out,
        veil: (under * 0.13).min(0.6),
        opacity: (SEEN + 0.5 - under).clamp(0., 1.),
        // It stays on top until it is beside the pile, and then goes under it.
        order: if left > 0.5 { 1000 } else { (-depth * 100.).max(f32::from(i16::MIN)) as i16 },
    }
}

/// Where the cards are, and how they move.
#[derive(Clone, Debug, Default, PartialEq)]
struct Motion {
    /// The card in front, with the part of the way to the next one. None until the first move: it is the chosen one then.
    at: Option<f32>,
    /// Where the pointer was at the last step of a drag.
    last: f32,
    /// How far the pointer has gone in this drag.
    gone: f32,
}

/// The cards on the page.
#[derive(Clone)]
struct Stage {
    shape: Shape,
    card: Size,
    root: Slot,
    cards: Vec<Slot>,
    veils: Vec<Slot>,
    motion: Local<Motion>,
}

impl Stage {
    fn at(&self, chosen: usize) -> f32 {
        self.motion.get().at.unwrap_or(chosen as f32)
    }

    /// Puts every card where it is when the card `at` is in front.
    fn put(&self, ui: &mut Ui, at: f32) {
        self.motion.set(Motion { at: Some(at), ..self.motion.get() });
        for (index, (card, veil)) in self.cards.iter().zip(&self.veils).enumerate() {
            let (Some(card), Some(veil)) = (card.get(), veil.get()) else { continue };
            let place = self.shape.place(index, at, self.cards.len(), self.card);
            ui.set_paint(card, |p| {
                p.pose = place.pose;
                (p.transform.translate, p.transform.rotate) = (place.at, place.rotate);
                p.opacity = place.opacity;
            });
            ui.set_opacity(veil, place.veil);
            ui.set_z_index(card, place.order);
        }
    }

    /// Brings the card `to` to the front.
    fn glide(&self, ui: &mut Ui, to: usize) {
        let Some(root) = self.root.get() else { return };
        let from = self.at(to);
        let way = self.shape.way(from, to as f32, self.cards.len());
        ui.stop_timer(root);
        if way == 0. {
            return ui.stop_animation(root);
        }
        let stage = self.clone();
        // A view may have drawn the cards at their new places already: they start from where the user saw them.
        self.put(ui, from);
        ui.animate(root, GLIDE, move |ui, _, done| {
            // The turns of the ring do not add up.
            stage.put(ui, if done == 1. { to as f32 } else { from + way * done });
        });
    }

    /// Moves the cards by `by` of the way from one to the next.
    fn turn(&self, ui: &mut Ui, chosen: usize, by: f32) {
        let mut at = self.at(chosen) + by;
        if !self.shape.goes_round() {
            let last = self.cards.len().saturating_sub(1) as f32;
            // Past an end they follow the pointer less and less.
            let past = at - at.clamp(0., last);
            at = at.clamp(0., last) + past * 0.9;
        }
        if let Some(root) = self.root.get() {
            ui.stop_animation(root);
        }
        self.put(ui, at);
    }

    /// The card to come to rest at when the cards are let go and `chosen` was in front.
    fn landing(&self, chosen: usize) -> usize {
        let count = self.cards.len();
        let at = self.at(chosen);
        let turned = -self.shape.way(at, chosen as f32, count);
        // On a ring more than half of it may have gone by, so the shorter way says nothing: the nearest card then.
        let whole = if turned.abs() > 1. {
            at.round()
        } else {
            chosen as f32 + turned.signum() * (turned.abs() - ENOUGH).ceil().max(0.)
        };
        if self.shape.goes_round() {
            whole.rem_euclid(count as f32) as usize % count.max(1)
        } else {
            whole.clamp(0., count.saturating_sub(1) as f32) as usize
        }
    }

    /// Shows the card where the cards come to rest, for the user.
    fn settle<D: Fn(&mut Ui, usize, bool) + 'static>(&self, ui: &mut Ui, choice: &Choice<D>) {
        let to = self.landing(choice.now());
        if to == choice.now() {
            self.glide(ui, to);
        } else {
            choice.choose(ui, to);
        }
    }

    /// One step of a drag of the cards.
    fn drag<D: Fn(&mut Ui, usize, bool) + 'static>(&self, ui: &mut Ui, choice: &Choice<D>, event: &DragEvent) {
        let motion = self.motion.get();
        match event.phase {
            DragPhase::Start => {
                choice.set_deaf(false);
                self.motion.set(Motion { last: event.pos.x, gone: 0., ..motion });
            }
            DragPhase::Move => {
                let by = event.pos.x - motion.last;
                let gone = motion.gone + by.abs();
                self.motion.set(Motion { last: event.pos.x, gone, ..motion });
                if gone > SLOP {
                    choice.set_deaf(true);
                    self.turn(ui, choice.now(), -by / self.shape.step(self.card));
                }
            }
            DragPhase::End if motion.gone > SLOP => {
                self.settle(ui, choice);
                // The click of this release comes before the next frame.
                if let Some(root) = self.root.get() {
                    let choice = choice.clone();
                    ui.after(root, Duration::ZERO, move |_, _| choice.set_deaf(false));
                }
            }
            DragPhase::End => {}
        }
    }

    /// Goes on to a whole card once the wheel rests.
    fn rest<D: Fn(&mut Ui, usize, bool) + 'static>(&self, ui: &mut Ui, choice: &Choice<D>) {
        let Some(root) = self.root.get() else { return };
        let (stage, choice) = (self.clone(), choice.clone());
        ui.after(root, REST, move |ui, _| stage.settle(ui, &choice));
    }
}

impl Theme {
    /// Cards on a ring that turns, of which the one in front is chosen: for
    /// pictures, covers or products. `cards` are the names of the cards, which
    /// screen readers say, with what is on them, and `card` is the size of each.
    /// A drag or a wheel that goes sideways turns the ring and it stops at a
    /// whole card. A press on a card brings it to the front by the shorter way,
    /// and so do the arrow keys, Home and End. Then `on_change` is called with
    /// its index. The ring is as wide as its place and turns only when it is
    /// told to. It looks best with 5 to 12 cards. Give it an `access_label`,
    /// and a [`Value`] to read and set the card in front from outside.
    ///
    /// ```
    /// use organza::{div, rgb, size};
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::dark();
    /// let covers = [0xf97316, 0x22c55e, 0x3b82f6, 0xa855f7, 0xec4899].map(|c| ("Cover", div().bg(rgb(c))));
    /// let ring = theme.card_ring(covers, size(200., 260.), 0, |_, card| println!("card {card}"));
    /// # let _ = ring.access_label("Covers");
    /// ```
    pub fn card_ring<'a>(
        &self,
        cards: impl IntoIterator<Item = (&'a str, El)>,
        card: Size,
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        self.cards_in_depth(Shape::Ring, cards, card, chosen.into(), on_change)
    }

    /// Cards in a row, of which the chosen one stands in front and the others
    /// lean away from it on both sides, as covers on a shelf. It is used and
    /// told of as [`Theme::card_ring`], but the row has a first and a last card.
    ///
    /// ```
    /// use organza::{div, rgb, size};
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::dark();
    /// let covers = [0xf97316, 0x22c55e, 0x3b82f6].map(|c| ("Cover", div().bg(rgb(c))));
    /// let row = theme.card_flow(covers, size(220., 220.), 1, |_, card| println!("card {card}"));
    /// # let _ = row;
    /// ```
    pub fn card_flow<'a>(
        &self,
        cards: impl IntoIterator<Item = (&'a str, El)>,
        card: Size,
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        self.cards_in_depth(Shape::Flow, cards, card, chosen.into(), on_change)
    }

    /// Cards one on another, of which the chosen one is on top: a drag throws it
    /// to the side, from where it goes under the others. It is used and told of
    /// as [`Theme::card_ring`]. Of a high pile only the upper cards are seen.
    ///
    /// ```
    /// use organza::{div, rgb, size};
    /// use organza_widgets::Theme;
    ///
    /// let theme = Theme::light();
    /// let tips = ["Drag files in", "Press / to search"].map(|tip| (tip, div().bg(rgb(0xffffff))));
    /// let pile = theme.card_pile(tips, size(280., 180.), 0, |_, card| println!("card {card}"));
    /// # let _ = pile;
    /// ```
    pub fn card_pile<'a>(
        &self,
        cards: impl IntoIterator<Item = (&'a str, El)>,
        card: Size,
        chosen: impl Into<Value<usize>>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        self.cards_in_depth(Shape::Pile, cards, card, chosen.into(), on_change)
    }

    fn cards_in_depth<'a>(
        &self,
        shape: Shape,
        cards: impl IntoIterator<Item = (&'a str, El)>,
        card: Size,
        held: Value<usize>,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> El {
        let (names, faces): (Vec<&str>, Vec<El>) = cards.into_iter().unzip();
        let count = names.len();
        let chosen = held.get().min(count.saturating_sub(1));
        let slots = || names.iter().map(|_| Slot::default()).collect::<Vec<_>>();
        let stage = Stage {
            shape,
            card,
            root: Slot::default(),
            cards: slots(),
            veils: slots(),
            motion: Local::new(Motion::default()),
        };
        let draw = {
            let stage = stage.clone();
            move |ui: &mut Ui, index: usize, on: bool| {
                if stage.motion.get().at.is_none() {
                    // The card that was in front until now is told of first, unless its number was past the end.
                    let at = if on { chosen } else { index };
                    stage.motion.set(Motion { at: Some(at as f32), ..Motion::default() });
                }
                if on {
                    stage.glide(ui, index);
                }
            }
        };
        let choice = Choice::new(self, count, held, draw, on_change).always_one();
        let cards = faces.into_iter().enumerate().map(|(index, face)| {
            let place = shape.place(index, chosen as f32, count, card);
            let veil = div()
                .slot(&stage.veils[index])
                .absolute()
                .left(0.)
                .top(0.)
                .size_full()
                .rounded(CARD_RADIUS)
                .bg(self.background)
                .opacity(place.veil)
                .ignore_pointer();
            let card = div()
                .slot(&stage.cards[index])
                .access_label(names[index])
                .cursor(Cursor::Pointer)
                .absolute()
                .style(|s| {
                    (s.inset.left, s.margin.left) = (Percent(0.5), Length(-card.w / 2.));
                    (s.inset.top, s.margin.top) = (Percent(0.5), Length(-card.h / 2.));
                })
                .w(card.w)
                .h(card.h)
                .rounded(CARD_RADIUS)
                .translate(place.at.x, place.at.y)
                .rotate(place.rotate)
                .pose(place.pose)
                .opacity(place.opacity)
                .z_index(place.order)
                .focus_ring(self.focus, 3., 3.)
                .child(fill_card(face))
                .child(veil);
            choice.item(index, Role::ListItem, card)
        });
        let cards: Vec<El> = cards.collect();
        let (dragged, turned) = ((stage.clone(), choice.clone()), (stage.clone(), choice.clone()));
        let row = div()
            .slot(&stage.root)
            .local(&stage.motion)
            .role(Role::List)
            .w_full()
            .min_w_0()
            .relative()
            .h(shape.height(card))
            .children(cards)
            .on_drag(move |ui, _, event| {
                if count > 1 {
                    dragged.0.drag(ui, &dragged.1, &event);
                }
            })
            .on_wheel(move |ui, _, delta| {
                let (stage, choice) = &turned;
                let sideways = count > 1 && delta.x.abs() > delta.y.abs();
                if sideways {
                    stage.turn(ui, choice.now(), delta.x / stage.shape.step(stage.card));
                    stage.rest(ui, choice);
                }
                sideways
            });
        // What is thrown off a pile may go over what is beside it.
        let row = if shape == Shape::Pile { row } else { row.overflow_hidden() };
        choice.root(choice.row(row))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::{AccessValue, Event, NodeId, size};

    use super::*;
    use crate::test_support::*;

    const CARD: Size = Size { w: 100., h: 80. };

    fn gallery(shape: Shape, log: &Log<usize>, chosen: impl Into<Value<usize>>) -> Ui {
        let names = ["One", "Two", "Three", "Four", "Five"];
        let cards = names.map(|name| (name, div()));
        ui_with(Theme::light().cards_in_depth(shape, cards, CARD, chosen.into(), logging(log)))
    }

    /// Runs frames until the cards rest.
    fn rest(ui: &mut Ui, now: &mut Instant) {
        run_on(ui, now);
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    /// The card that is drawn over all the others.
    fn top(ui: &Ui) -> usize {
        let cards = ui.children(widget(ui));
        let mut order: Vec<_> = (0..cards.len()).collect();
        order.sort_by_key(|&index| ui.z_index(cards[index]));
        *order.last().unwrap()
    }

    fn drag(ui: &mut Ui, by: &[f32]) {
        let mut pos = centre(ui, widget(ui));
        ui.dispatch(Event::MouseMove { pos });
        ui.dispatch(Event::MouseDown { pos });
        for step in by {
            pos.x += step;
            ui.dispatch(Event::MouseMove { pos });
            ui.prepare();
        }
        ui.dispatch(Event::MouseUp { pos });
        ui.prepare();
    }

    #[test]
    fn the_chosen_card_is_flat_in_front_and_the_same_on_each_way_round() {
        for shape in [Shape::Ring, Shape::Flow, Shape::Pile] {
            for chosen in 0..5 {
                let places = [0, 1, 2, 3, 4].map(|index| shape.place(index, chosen as f32, 5, CARD));
                let front = places[chosen];
                assert!(front.pose.is_flat(), "{shape:?}: {front:?}");
                assert_eq!((front.rotate, front.veil, front.opacity, front.at.x), (0., 0., 1., 0.));
                assert!(places.iter().enumerate().all(|(i, p)| i == chosen || p.order < front.order && p.veil > 0.));
            }
            if shape.goes_round() {
                let near = |a: Place, b: Place| (a.at.x - b.at.x).abs() + (a.pose.z - b.pose.z).abs() < 0.1;
                assert!(near(shape.place(1, 0.4, 5, CARD), shape.place(1, 5.4, 5, CARD)));
            }
        }
    }

    #[test]
    fn a_card_thrown_off_the_pile_is_on_top_until_it_is_beside_it_and_never_jumps() {
        let mut before = Shape::Pile.place(0, 0., 5, CARD);
        for step in 1..=100 {
            let at = step as f32 / 100.;
            let now = Shape::Pile.place(0, at, 5, CARD);
            assert!((now.at.x - before.at.x).abs() < 4. && (now.pose.turn_y - before.pose.turn_y).abs() < 2.);
            let others = [1, 2, 3, 4].map(|index| Shape::Pile.place(index, at, 5, CARD).order);
            let over = others.iter().all(|&order| order < now.order);
            assert_eq!(over, at < 0.5, "at {at}");
            before = now;
        }
        assert!(before.opacity < 1. || before.order < 0);
    }

    #[test]
    fn a_press_on_a_card_and_the_keys_bring_a_card_to_the_front_and_tell_of_it_once() {
        let now = &mut Instant::now();
        for shape in [Shape::Ring, Shape::Flow, Shape::Pile] {
            let log = Log::default();
            let mut ui = gallery(shape, &log, 0);
            assert_eq!(top(&ui), 0);
            tab(&mut ui);
            assert!(key(&mut ui, "right"));
            rest(&mut ui, now);
            assert_eq!((top(&ui), log.take()), (1, vec![1]));
            key(&mut ui, "end");
            rest(&mut ui, now);
            assert_eq!((top(&ui), log.take()), (4, vec![4]));
            let cards = ui.children(widget(&ui));
            assert_eq!(ui.focused(), Some(cards[4]), "one stop for all the cards");
            key(&mut ui, "right");
            rest(&mut ui, now);
            assert_eq!((top(&ui), log.take()), (0, vec![0]), "it goes on past the last one");
        }
        let log = Log::default();
        let mut ui = gallery(Shape::Flow, &log, 0);
        let middle = centre(&ui, widget(&ui));
        click(&mut ui, point(middle.x + 70., middle.y));
        rest(&mut ui, now);
        assert_eq!((top(&ui), log.take()), (1, vec![1]), "where the card is drawn");
    }

    #[test]
    fn a_drag_turns_the_cards_and_its_release_is_no_press() {
        let now = &mut Instant::now();
        for shape in [Shape::Ring, Shape::Flow, Shape::Pile] {
            let log = Log::default();
            let mut ui = gallery(shape, &log, 0);
            let step = shape.step(CARD);
            drag(&mut ui, &[-step * 0.1, -step * 0.2]);
            rest(&mut ui, now);
            assert_eq!((top(&ui), log.take()), (1, vec![1]), "{shape:?}: past a fifth it goes on");
            drag(&mut ui, &[step * 0.1]);
            rest(&mut ui, now);
            assert_eq!((top(&ui), log.take()), (1, vec![]), "{shape:?}: too little, so it goes back");
            drag(&mut ui, &[step, step * 0.3]);
            rest(&mut ui, now);
            assert_eq!((top(&ui), log.take()), (0, vec![0]), "{shape:?}");
            drag(&mut ui, &[step, step]);
            rest(&mut ui, now);
            let to: &[usize] = if shape.goes_round() { &[3] } else { &[] };
            assert_eq!(log.take(), to, "{shape:?}: a row has an end");
            // A press works again.
            tab(&mut ui);
            key(&mut ui, "home");
            key(&mut ui, "right");
            rest(&mut ui, now);
            assert_eq!(top(&ui), 1);
        }
    }

    #[test]
    fn a_wheel_that_goes_sideways_turns_the_cards_and_one_that_goes_down_does_not() {
        let now = &mut Instant::now();
        let log = Log::default();
        let mut ui = gallery(Shape::Ring, &log, 0);
        let pos = centre(&ui, widget(&ui));
        assert!(!ui.dispatch(Event::Scroll { pos, delta: point(1., 50.) }));
        assert!(ui.dispatch(Event::Scroll { pos, delta: point(Shape::Ring.step(CARD) * 2., 0.) }));
        rest(&mut ui, now);
        assert_eq!((top(&ui), log.take()), (2, vec![2]));
    }

    #[test]
    fn the_app_sets_the_card_in_front_and_hears_nothing() {
        let now = &mut Instant::now();
        let (log, chosen) = (Log::default(), Value::new(9));
        let mut ui = gallery(Shape::Ring, &log, &chosen);
        assert_eq!(top(&ui), 4, "the last one for a number past the end");
        chosen.set(&mut ui, 2);
        rest(&mut ui, now);
        assert_eq!((top(&ui), log.borrow().len()), (2, 0));
    }

    #[test]
    fn with_reduced_motion_the_card_is_in_front_in_the_next_frame() {
        let mut ui = gallery(Shape::Ring, &Log::default(), 0);
        ui.set_reduced_motion(true);
        tab(&mut ui);
        key(&mut ui, "right");
        ui.prepare();
        assert_eq!((top(&ui), ui.wants_frame()), (1, false));
    }

    #[test]
    fn a_gallery_may_have_one_card_or_none() {
        let now = &mut Instant::now();
        for count in [0, 1, 2] {
            for shape in [Shape::Ring, Shape::Flow, Shape::Pile] {
                let cards = ["One", "Two"].into_iter().take(count).map(|name| (name, div()));
                let el = Theme::light().cards_in_depth(shape, cards, size(90., 90.), 0.into(), |_, _| {});
                let mut ui = ui_with(el);
                drag(&mut ui, &[-30., -80.]);
                tab(&mut ui);
                key(&mut ui, "right");
                rest(&mut ui, now);
                let paints = |id: NodeId| ui.paint(id).unwrap().transform.translate.x.is_finite();
                assert!(ui.children(widget(&ui)).into_iter().all(paints));
            }
        }
    }

    #[test]
    fn a_screen_reader_hears_the_cards_and_which_one_is_in_front() {
        let ui = gallery(Shape::Flow, &Log::default(), 1);
        let heard: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem).collect();
        assert_eq!(heard.iter().map(|n| n.label.as_str()).collect::<Vec<_>>(), ["One", "Two", "Three", "Four", "Five"]);
        assert_eq!(heard[1].value, AccessValue::Toggled(true));
    }
}
