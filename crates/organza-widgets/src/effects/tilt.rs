//! A card that leans to the pointer, with light that moves over it.

use std::time::Duration;

use organza::{Color, El, Gradient, NodeId, Point, Pose, Shadow, Slot, Timing, Ui, div, point};

use super::{CARD_RADIUS, fill_card};
use crate::Theme;

/// How the card follows the pointer.
const FOLLOW: Timing = Timing::Spring { response: Duration::from_millis(420), bounce: 0.22 };
/// How far the card leans at its edges, in degrees.
const LEAN: f32 = 13.;
/// How far it comes towards the eye while the pointer is over it.
const LIFT: f32 = 36.;
/// How far the eye is from the card.
const EYE: f32 = 900.;
/// How strong the light is.
const LIGHT: f32 = 0.34;

/// The light on a card that leans as the pointer at `at` says, from -1 to 1 both ways: it falls from the side that the
/// pointer is on.
fn light(at: Point, strong: f32) -> Gradient {
    let angle = if at == Point::default() { 135. } else { at.x.atan2(-at.y).to_degrees() + 180. };
    let far = at.x.hypot(at.y).min(1.);
    Gradient { angle, from: Color::WHITE.opacity(strong * (0.35 + 0.65 * far)), to: Color::WHITE.opacity(0.) }
}

impl Theme {
    /// A card that leans to the pointer, comes a little nearer and catches the
    /// light, for something to pick up: a product, a plan, a member. `content` is
    /// what is on it, and may hold buttons. Give the card a size with `w` and `h`,
    /// and an `on_click` if it can be pressed. What the pointer finds does not lean, so
    /// the card does not tremble at its edges. With reduced motion it stays flat.
    ///
    /// ```
    /// use organza::{div, rgb};
    /// use organza_widgets::Theme;
    ///
    /// let card = Theme::dark().tilt_card(div().bg(rgb(0x1d4ed8))).w(260.).h(340.);
    /// # let _ = card;
    /// ```
    pub fn tilt_card(&self, content: El) -> El {
        let (card, shine) = (Slot::default(), Slot::default());
        let shadow = |far: f32| [Shadow::new(Color::BLACK.opacity(0.32), point(0., far), far * 2., -4.)];
        let lean = {
            let (card, shine) = (card.clone(), shine.clone());
            move |ui: &mut Ui, at: Option<Point>| {
                let (Some(card), Some(shine)) = (card.get(), shine.get()) else { return };
                let still = ui.reduced_motion();
                ui.set_paint(card, |p| {
                    p.pose = match at.filter(|_| !still) {
                        Some(at) => Pose { turn_x: -at.y * LEAN, turn_y: at.x * LEAN, z: LIFT, eye: EYE },
                        None => Pose::FLAT,
                    };
                    p.shadows = shadow(if at.is_some() { 26. } else { 10. }).into();
                });
                ui.set_paint(shine, |p| {
                    let to = at.unwrap_or_default();
                    let mut light = light(to, if at.is_some() { LIGHT } else { 0. });
                    if at.is_some() {
                        light.angle = nearest_turn(p.gradient.map_or(0., |g| g.angle), light.angle);
                    }
                    p.gradient = Some(light);
                });
            }
        };
        let left = lean.clone();
        let light = light(Point::default(), 0.);
        let shine = div()
            .slot(&shine)
            .absolute()
            .left(0.)
            .top(0.)
            .size_full()
            .rounded(CARD_RADIUS)
            .bg_gradient(light.angle, light.from, light.to)
            .transition(FOLLOW)
            .ignore_pointer();
        let card = div()
            .slot(&card)
            .relative()
            .size_full()
            .rounded(CARD_RADIUS)
            .shadows(shadow(10.))
            .transition(FOLLOW)
            .child(fill_card(content))
            .child(shine);
        div()
            .rounded(CARD_RADIUS)
            .focus_ring(self.focus, 3., 3.)
            .child(card)
            .on_move(move |ui: &mut Ui, id: NodeId, at: Point| {
                let Some(b) = ui.bounds(id) else { return };
                let share = |v: f32, size: f32| (v / size.max(1.) * 2. - 1.).clamp(-1., 1.);
                lean(ui, Some(point(share(at.x, b.w), share(at.y, b.h))));
            })
            .on_hover(move |ui, _, inside| {
                if !inside {
                    left(ui, None);
                }
            })
    }
}

/// `to` by whole turns nearer to `from`, both in degrees: the light goes round the short way.
fn nearest_turn(from: f32, to: f32) -> f32 {
    from + (to - from + 180.).rem_euclid(360.) - 180.
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use organza::Event;

    use super::*;
    use crate::test_support::*;

    fn pose(ui: &Ui) -> Pose {
        ui.paint(child(ui, widget(ui), 0)).unwrap().pose
    }

    #[test]
    fn the_card_leans_to_the_pointer_and_lies_down_when_it_leaves() {
        let now = &mut Instant::now();
        let mut ui = ui_with(Theme::light().tilt_card(div()).w(200.).h(100.));
        assert!(pose(&ui).is_flat());
        move_to(&mut ui, point(199., 50.));
        assert_eq!((pose(&ui).turn_x, pose(&ui).turn_y > 12.), (0., true), "the edge at the pointer goes down");
        move_to(&mut ui, point(100., 0.));
        assert_eq!((pose(&ui).turn_x, pose(&ui).turn_y), (LEAN, 0.));
        move_to(&mut ui, point(300., 200.));
        assert!(pose(&ui).is_flat());
        run_on(&mut ui, now);
        assert!(!ui.wants_frame());
    }

    #[test]
    fn a_button_on_the_card_is_pressed_where_it_is_drawn() {
        let now = &mut Instant::now();
        let log = Log::default();
        let heard = log.clone();
        let button = Theme::light().button("Buy").on_click(move |_, _| heard.borrow_mut().push(()));
        let mut ui = ui_with(Theme::light().tilt_card(div().child(button)).w(200.).h(100.));
        move_to(&mut ui, point(20., 20.));
        run_on(&mut ui, now);
        click(&mut ui, point(20., 20.));
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn with_reduced_motion_the_card_stays_flat() {
        let mut ui = ui_with(Theme::light().tilt_card(div()).w(200.).h(100.));
        ui.set_reduced_motion(true);
        move_to(&mut ui, point(10., 10.));
        assert!(pose(&ui).is_flat());
        ui.dispatch(Event::MouseExit);
    }

    #[test]
    fn the_light_goes_round_the_short_way() {
        assert_eq!((nearest_turn(350., 10.), nearest_turn(10., 350.), nearest_turn(730., 0.)), (370., -10., 720.));
    }
}
