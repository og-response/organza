//! A card with two sides.

use std::time::Duration;

use organza::style::Display;
use organza::{AccessValue, Cursor, El, Local, Pose, Role, Slot, Timing, Ui, div};

use super::{CARD_RADIUS, fill_card};
use crate::theme::DISABLED;
use crate::toggle::Toggle;
use crate::{Theme, Value};

/// How the card turns over.
const TURN: Timing = Timing::Spring { response: Duration::from_millis(620), bounce: 0.24 };
/// How far the eye is from the card.
const EYE: f32 = 1000.;
/// How far the card comes towards the eye in the middle of a turn, so that it does not seem to go through the page.
const LIFT: f32 = 90.;

/// The pose of a side when the card is turned by `turn` degrees, and whether the eye sees that side. The back is the
/// front turned by half a turn.
fn side(turn: f32, back: bool) -> (Pose, bool) {
    let own = if back { turn - 180. } else { turn };
    let lift = turn.to_radians().sin().max(0.) * LIFT;
    (Pose { turn_y: own, z: lift, eye: EYE, ..Pose::FLAT }, own.to_radians().cos() > 0.)
}

/// How a node with this side is laid out: one that is turned away is not there for the pointer and the keyboard.
fn shown(seen: bool) -> Display {
    if seen { Display::Flex } else { Display::None }
}

impl Theme {
    /// A card with a `front` and a `back`, which turns over at a press, Enter or
    /// Space: a word and its meaning, a plan and what is in it. It then calls
    /// `on_change` with whether the back is up. Give it a size with `w` and `h`,
    /// which both sides fill, an `access_label`, and a [`Value`] to read
    /// and turn it from outside. A side may hold buttons: a press on one is for the
    /// button alone, and those of the side that is down are not there.
    ///
    /// ```
    /// use organza::{div, text};
    /// use organza_widgets::Theme;
    ///
    /// let (front, back) = (div().p(20.).child(text("la lune")), div().p(20.).child(text("the moon")));
    /// let card = Theme::light().flip_card(front, back, false, |_, back| println!("{back}")).w(240.).h(150.);
    /// # let _ = card.access_label("la lune");
    /// ```
    pub fn flip_card(
        &self,
        front: El,
        back: El,
        turned: impl Into<Value<bool>>,
        on_change: impl FnMut(&mut Ui, bool) + 'static,
    ) -> El {
        let value = turned.into();
        let turned = value.get();
        let sides = [Slot::default(), Slot::default()];
        // How far the card is turned. None until the first turn: it lies as it was made then.
        let turn: Local<Option<f32>> = Local::new(None);
        let put = {
            let (sides, turn) = (sides.clone(), turn.clone());
            move |ui: &mut Ui, now: f32| {
                turn.set(Some(now));
                for (slot, back) in sides.iter().zip([false, true]) {
                    let Some(id) = slot.get() else { continue };
                    let (pose, seen) = side(now, back);
                    ui.set_paint(id, |p| p.pose = pose);
                    if ui.style(id).is_some_and(|s| s.display != shown(seen)) {
                        ui.set_style(id, |s| s.display = shown(seen));
                    }
                }
            }
        };
        let show = {
            let (front, turn) = (sides[0].clone(), turn.clone());
            move |ui: &mut Ui, on: bool, moves: bool| {
                let Some(front) = front.get() else { return };
                let (to, other) = if on { (180., 0.) } else { (0., 180.) };
                if !moves {
                    ui.stop_animation(front);
                    return put(ui, to);
                }
                let from = turn.get().unwrap_or(other);
                // A view may have turned it already.
                put(ui, from);
                let put = put.clone();
                ui.animate(front, TURN, move |ui, _, done| put(ui, from + (to - from) * done));
            }
        };
        let toggle = Toggle::new(self, value, show, on_change);
        let sides = [(front, false), (back, true)].into_iter().zip(&sides).map(|((face, back), slot)| {
            let (pose, seen) = side(if turned { 180. } else { 0. }, back);
            div()
                .slot(slot)
                .absolute()
                .left(0.)
                .top(0.)
                .size_full()
                .style(|s| s.display = shown(seen))
                .rounded(CARD_RADIUS)
                .pose(pose)
                .child(fill_card(face))
        });
        let sides: Vec<El> = sides.collect();
        div()
            .local(&turn)
            .local(&toggle)
            .slot(&toggle.get().root)
            .role(Role::Button)
            .access_value(AccessValue::Toggled(turned))
            .focusable()
            .cursor(Cursor::Pointer)
            .relative()
            .rounded(CARD_RADIUS)
            .focus_ring(self.focus, 3., 3.)
            .disabled_opacity(DISABLED)
            .children(sides)
            .on_click(move |ui, _| toggle.get().flip(ui))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::test_support::*;

    fn card(log: &Log<bool>, turned: impl Into<Value<bool>>) -> Ui {
        let theme = Theme::light();
        let (front, back) = (theme.button("Front"), theme.button("Back"));
        ui_with(theme.flip_card(front, back, turned, logging(log)).w(200.).h(100.))
    }

    /// Which of the two sides are there.
    fn seen(ui: &Ui) -> [bool; 2] {
        [0, 1].map(|index| ui.style(child(ui, widget(ui), index)).unwrap().display != Display::None)
    }

    #[test]
    fn a_key_turns_the_card_and_only_the_side_that_is_up_is_there() {
        let now = &mut Instant::now();
        let log = Log::default();
        let mut ui = card(&log, false);
        assert_eq!(seen(&ui), [true, false]);
        tab(&mut ui);
        key(&mut ui, "enter");
        run_on(&mut ui, now);
        assert_eq!((seen(&ui), log.take()), ([false, true], vec![true]));
        let back = ui.paint(child(&ui, widget(&ui), 1)).unwrap().pose;
        assert!(back.turn_y == 0. && back.z.abs() < 0.01, "it lies in the page and is not mirrored: {back:?}");
        key(&mut ui, "space");
        run_on(&mut ui, now);
        assert_eq!((seen(&ui), log.take(), ui.wants_frame()), ([true, false], vec![false], false));
    }

    #[test]
    fn the_app_turns_the_card_and_hears_nothing() {
        let now = &mut Instant::now();
        let (log, turned) = (Log::default(), Value::new(true));
        let mut ui = card(&log, &turned);
        assert_eq!(seen(&ui), [false, true]);
        turned.set(&mut ui, false);
        run_on(&mut ui, now);
        assert_eq!((seen(&ui), log.borrow().len()), ([true, false], 0));
    }

    #[test]
    fn each_side_is_seen_for_half_of_the_turn() {
        for turn in [-20., 0., 45., 89.] {
            assert_eq!((side(turn, false).1, side(turn, true).1), (true, false), "{turn}");
        }
        for turn in [91., 135., 180., 200.] {
            assert_eq!((side(turn, false).1, side(turn, true).1), (false, true), "{turn}");
        }
    }
}
