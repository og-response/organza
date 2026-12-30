//! A button that stands out of the page like a key and goes down under the finger.

use std::time::Duration;

use organza::{Color, Cursor, DragPhase, El, Local, Point, Pose, Role, Shadow, Slot, Timing, Ui, div, point, text};

use crate::Theme;
use crate::theme::DISABLED;

/// How the key goes down and up.
const PRESS: Timing = Timing::Spring { response: Duration::from_millis(210), bounce: 0.38 };
/// How long it stays down when the keyboard presses it.
const DIP: Duration = Duration::from_millis(110);
/// How high it stands, and how much of that a press leaves.
const HEIGHT: f32 = 7.;
const LEFT: f32 = 1.5;
/// How far it leans to the side it is pressed on, in degrees.
const LEAN: f32 = 9.;
/// The corner radius.
const RADIUS: f32 = 14.;

impl Theme {
    /// A button with `label` that stands out of the page like the key of a
    /// machine, in the accent colour: for the one action that an empty page, a game or
    /// a greeting is about. It goes down under the pointer, more on the side
    /// that is pressed, and springs back. Give it an `on_click`: a press, Enter or
    /// Space calls it. For the buttons of a form use [`Theme::primary_button`].
    ///
    /// ```
    /// use organza_widgets::Theme;
    ///
    /// let start = Theme::light().raised_button("Start").on_click(|_, _| println!("off we go"));
    /// # let _ = start;
    /// ```
    pub fn raised_button(&self, label: &str) -> El {
        let face = Slot::default();
        // Whether the pointer has pressed it, and the click that follows is of that press.
        let held = Local::new(false);
        let press = {
            let face = face.clone();
            move |ui: &mut Ui, at: Option<Point>| {
                let Some(face) = face.get() else { return };
                let still = ui.reduced_motion();
                ui.set_paint(face, |p| {
                    p.transform.translate.y = if at.is_some() { HEIGHT - LEFT } else { 0. };
                    p.pose = match at.filter(|_| !still) {
                        Some(at) => Pose { turn_x: -at.y * LEAN, turn_y: at.x * LEAN, eye: 500., ..Pose::FLAT },
                        None => Pose::FLAT,
                    };
                });
            }
        };
        let (bright, side) = (self.accent.lerp(Color::WHITE, 0.2), self.accent.lerp(Color::BLACK, 0.38));
        let top = Shadow::new(Color::WHITE.opacity(0.38), point(0., 1.5), 1., 0.).inset();
        let cap = div()
            .slot(&face)
            .flex_row()
            .items_center()
            .justify_center()
            .px(26.)
            .py(13.)
            .rounded(RADIUS)
            .bg_gradient(180., bright, self.accent)
            .shadows([top])
            .transition(PRESS)
            .child(text(label).text_size(self.text_size * 1.1).font_weight(600).text_color(self.on_accent));
        let (dip, down) = (press.clone(), held.clone());
        div()
            .local(&held)
            .role(Role::Button)
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_col()
            .flex_shrink_0()
            .pb(HEIGHT)
            .rounded(RADIUS)
            .bg(side)
            .shadow(Color::BLACK.opacity(0.28), point(0., 8.), 18., -4.)
            .focus_ring(self.focus, 3., 3.)
            .disabled_opacity(DISABLED)
            .child(cap)
            .on_drag(move |ui, id, event| {
                let Some(b) = ui.bounds(id) else { return };
                let share = |v: f32, size: f32| (v / size.max(1.) * 2. - 1.).clamp(-1., 1.);
                let inside = b.contains(event.pos);
                let on = event.phase != DragPhase::End && inside;
                held.set(inside);
                press(ui, on.then(|| point(share(event.local.x, b.w), share(event.local.y, b.h))));
            })
            .on_click(move |ui, id| {
                if down.get() {
                    return down.set(false);
                }
                if ui.reduced_motion() {
                    return;
                }
                dip(ui, Some(Point::default()));
                let dip = dip.clone();
                ui.after(id, DIP, move |ui, _| dip(ui, None));
            })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::test_support::*;

    fn down(ui: &Ui) -> f32 {
        ui.paint(child(ui, widget(ui), 0)).unwrap().transform.translate.y
    }

    fn key_with(log: &Log<()>) -> Ui {
        let log = log.clone();
        ui_with(Theme::light().raised_button("Start").on_click(move |_, _| log.borrow_mut().push(())).w(120.))
    }

    #[test]
    fn it_goes_down_on_the_side_that_is_pressed_and_comes_up() {
        let log = Log::default();
        let mut ui = key_with(&log);
        press(&mut ui, point(110., 20.));
        assert_eq!(down(&ui), HEIGHT - LEFT);
        assert!(ui.paint(child(&ui, widget(&ui), 0)).unwrap().pose.turn_y > 0.);
        move_to(&mut ui, point(300., 200.));
        assert_eq!(down(&ui), 0., "the pointer has left it");
        release(&mut ui, point(300., 200.));
        assert!(log.borrow().is_empty());
        click(&mut ui, point(60., 20.));
        assert_eq!((down(&ui), log.borrow().len()), (0., 1));
    }

    #[test]
    fn a_key_presses_it_for_a_moment() {
        let now = &mut Instant::now();
        let log = Log::default();
        let mut ui = key_with(&log);
        click(&mut ui, point(60., 20.));
        tab(&mut ui);
        key(&mut ui, "enter");
        assert_eq!((down(&ui), log.borrow().len()), (HEIGHT - LEFT, 2));
        run_on(&mut ui, now);
        assert_eq!((down(&ui), ui.wants_frame(), ui.next_wake()), (0., false, None));
    }
}
