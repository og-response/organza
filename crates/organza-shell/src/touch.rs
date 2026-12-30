//! What a finger on the page means. One that moves scrolls what it is on, and what it scrolls goes on for a moment. One
//! that goes up where it came down clicks, and one that rests there presses the second button. A slider, or anything
//! else with [`organza::El::on_drag`], goes with the finger from the start.

use std::time::{Duration, Instant};

use organza::{Point, PointerButton};

use crate::shell::{Shell, Wheel};

/// How far a finger moves, in logical pixels, before it is more than a click.
const SLACK: f32 = 8.;

/// How long a finger rests before it presses the second button.
const REST: Duration = Duration::from_millis(500);

/// A finger that stood still for this long before it went up throws nothing.
const STILL: Duration = Duration::from_millis(50);

/// What is left of the speed of what was thrown after a millisecond.
const FRICTION: f32 = 0.998;

/// The speed at which it stops, in logical pixels a millisecond.
const SLOWEST: f32 = 0.02;

/// What happens to a finger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// It came to the screen.
    Down,
    /// It is in another place.
    Moved,
    /// It left the screen.
    Up,
    /// The system took it, for a gesture of its own.
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    /// It may still click. `false`: it stopped what was moving, which is all it does.
    Rests(bool),
    Scrolls,
    Drags,
    /// It pressed the second button, and does no more.
    Done,
}

/// The finger that is on the page.
#[derive(Clone, Copy, Debug)]
struct Finger {
    down: Instant,
    from: Point,
    /// Its last place, and when it came there.
    at: Point,
    time: Instant,
    /// In logical pixels a millisecond.
    speed: Point,
    doing: Doing,
}

/// The finger on the page, and what it threw.
#[derive(Debug, Default)]
pub(crate) struct Fingers {
    finger: Option<Finger>,
    /// The speed of what goes on by itself, and when it moved last.
    thrown: Option<(Point, Instant)>,
}

impl Fingers {
    /// When the shell has to look at them again, without another event.
    pub(crate) fn due(&self) -> Option<Instant> {
        self.finger.filter(|finger| finger.doing == Doing::Rests(true)).map(|finger| finger.down + REST)
    }

    /// Nothing goes on any more.
    pub(crate) fn stop(&mut self) {
        *self = Fingers::default();
    }
}

fn milliseconds(time: Duration) -> f32 {
    time.as_secs_f32() * 1000.
}

impl Shell {
    /// A finger did `touch` at `at`, in logical pixels of the display. Call it for the first finger only.
    pub fn touch(&mut self, touch: Touch, at: Point, now: Instant) {
        if touch == Touch::Down {
            let stopped = self.fingers.thrown.take().is_some();
            self.ui().set_pointer_is_finger(true);
            self.move_pointer(at);
            let drags = self.page().drags_at(self.place());
            let doing = if drags { Doing::Drags } else { Doing::Rests(!stopped) };
            self.fingers.finger = Some(Finger { down: now, from: at, at, time: now, speed: Point::default(), doing });
            if drags {
                self.button(true);
            }
            return;
        }
        let Some(mut finger) = self.fingers.finger.take() else { return };
        match touch {
            Touch::Moved => {
                self.finger_moved(&mut finger, at, now);
                self.fingers.finger = Some(finger);
                return;
            }
            Touch::Up => match finger.doing {
                Doing::Rests(true) => {
                    self.button(true);
                    self.button(false);
                }
                Doing::Scrolls if now.saturating_duration_since(finger.time) < STILL => {
                    self.fingers.thrown = Some((finger.speed, now));
                    // The list stays below the pointer until it stops.
                    return self.request_frame();
                }
                Doing::Drags => {
                    self.move_pointer(at);
                    self.button(false);
                }
                _ => {}
            },
            _ if finger.doing == Doing::Drags => _ = self.button(false),
            _ => {}
        }
        // Nothing is below a finger that is gone.
        self.pointer_left();
    }

    fn finger_moved(&mut self, finger: &mut Finger, at: Point, now: Instant) {
        if finger.doing == Doing::Drags {
            return self.move_pointer(at);
        }
        let far = (at.x - finger.from.x).hypot(at.y - finger.from.y);
        if matches!(finger.doing, Doing::Rests(_)) && far >= SLACK {
            finger.doing = Doing::Scrolls;
        }
        if finger.doing != Doing::Scrolls {
            return;
        }
        let step = Point { x: at.x - finger.at.x, y: at.y - finger.at.y };
        let time = milliseconds(now.saturating_duration_since(finger.time)).max(1.);
        let mixed = |speed: f32, step: f32| 0.6 * speed + 0.4 * step / time;
        finger.speed = Point { x: mixed(finger.speed.x, step.x), y: mixed(finger.speed.y, step.y) };
        (finger.at, finger.time) = (at, now);
        self.wheel(Wheel::Pixels(step));
    }

    /// Goes on with what a finger threw, and presses the second button for one that rests.
    pub(crate) fn turn_fingers(&mut self, now: Instant) {
        if let Some((speed, last)) = self.fingers.thrown.take() {
            // A page that could not draw for long goes on where it was.
            let time = milliseconds(now.saturating_duration_since(last)).min(100.);
            let left = FRICTION.powf(time);
            let speed = Point { x: speed.x * left, y: speed.y * left };
            if speed.x.hypot(speed.y) < SLOWEST {
                return self.pointer_left();
            }
            self.wheel(Wheel::Pixels(Point { x: speed.x * time, y: speed.y * time }));
            self.fingers.thrown = Some((speed, now));
            self.request_frame();
        }
        if self.fingers.due().is_some_and(|due| due <= now) {
            if let Some(finger) = &mut self.fingers.finger {
                finger.doing = Doing::Done;
            }
            self.other_button(PointerButton::Secondary);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use organza::text::FakeText;
    use organza::{El, NodeId, Slot, Ui, div, size};

    use super::*;
    use crate::Turn;

    fn point(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    fn shell(page: El) -> Shell {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 100.), 1., page);
        ui.prepare();
        Shell::new(ui, Box::new(()), Vec::new())
    }

    /// A list of 1000 pixels in a page of 100, with the clicks on what it holds.
    fn list() -> (Shell, NodeId, Rc<Cell<u32>>) {
        let (list, clicks) = (Slot::default(), Rc::new(Cell::new(0)));
        let count = clicks.clone();
        let row = div().w_full().h(1000.).on_click(move |_: &mut Ui, _| count.set(count.get() + 1));
        let shell = shell(div().size_full().overflow_y_scroll().slot(&list).child(row));
        let list = list.get().unwrap();
        (shell, list, clicks)
    }

    fn scrolled(shell: &mut Shell, list: NodeId) -> f32 {
        shell.ui().scroll_y(list).unwrap()
    }

    #[test]
    fn a_finger_that_does_not_move_clicks() {
        let (mut shell, list, clicks) = list();
        let now = Instant::now();
        shell.touch(Touch::Down, point(50., 50.), now);
        assert_eq!(clicks.get(), 0);
        shell.touch(Touch::Moved, point(53., 52.), now + Duration::from_millis(20));
        shell.touch(Touch::Up, point(53., 52.), now + Duration::from_millis(40));
        assert_eq!((clicks.get(), scrolled(&mut shell, list)), (1, 0.));
        shell.touch(Touch::Down, point(50., 50.), now);
        shell.touch(Touch::Cancelled, point(50., 50.), now);
        shell.touch(Touch::Up, point(50., 50.), now);
        assert_eq!(clicks.get(), 1, "the system took it");
    }

    #[test]
    fn a_finger_scrolls_what_it_is_on_and_what_it_throws_goes_on_and_stops() {
        let (mut shell, list, clicks) = list();
        let start = Instant::now();
        let at = |time: u64| start + Duration::from_millis(time);
        shell.touch(Touch::Down, point(50., 90.), start);
        for i in 1..=5u8 {
            shell.touch(Touch::Moved, point(50., 90. - 10. * f32::from(i)), at(16 * u64::from(i)));
        }
        assert_eq!(scrolled(&mut shell, list), 50.);
        shell.touch(Touch::Up, point(50., 40.), at(85));
        let mut time = 85;
        let mut last = 50.;
        while shell.fingers.thrown.is_some() {
            time += 16;
            assert!(time < 10_000, "it stops");
            shell.turn(at(time));
            let now = scrolled(&mut shell, list);
            assert!(now >= last);
            last = now;
        }
        assert!(last > 150., "it went on: {last}");
        assert_eq!(clicks.get(), 0);
        assert!(!matches!(shell.turn(at(time + 16)), Turn::Draw), "and rests then");
    }

    #[test]
    fn a_finger_stops_what_moves_without_a_click_and_one_that_stood_still_throws_nothing() {
        let (mut shell, list, clicks) = list();
        let start = Instant::now();
        let at = |time: u64| start + Duration::from_millis(time);
        shell.touch(Touch::Down, point(50., 90.), start);
        shell.touch(Touch::Moved, point(50., 40.), at(16));
        shell.touch(Touch::Up, point(50., 40.), at(20));
        shell.turn(at(36));
        let moved = scrolled(&mut shell, list);
        assert!(moved > 50.);
        shell.touch(Touch::Down, point(50., 50.), at(40));
        shell.touch(Touch::Up, point(50., 50.), at(60));
        shell.turn(at(76));
        assert_eq!((scrolled(&mut shell, list), clicks.get()), (moved, 0));

        shell.touch(Touch::Down, point(50., 50.), at(100));
        shell.touch(Touch::Moved, point(50., 80.), at(116));
        shell.touch(Touch::Up, point(50., 80.), at(300));
        shell.turn(at(316));
        assert_eq!(scrolled(&mut shell, list), moved - 30.);
    }

    #[test]
    fn the_page_hears_whether_the_pointer_is_a_finger() {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let log = heard.clone();
        let page = div().size_full().on_hover(move |ui: &mut Ui, _, entered| {
            log.borrow_mut().push((entered, ui.pointer_is_finger()));
        });
        let (mut shell, now) = (shell(page), Instant::now());
        shell.touch(Touch::Down, point(50., 50.), now);
        shell.touch(Touch::Up, point(50., 50.), now);
        shell.pointer_moved(point(50., 50.));
        assert_eq!(*heard.borrow(), [(true, true), (false, true), (true, false)]);
    }

    #[test]
    fn a_finger_that_rests_presses_the_second_button_once() {
        let pressed = Rc::new(RefCell::new(Vec::new()));
        let presses = pressed.clone();
        let mut shell = shell(div().size_full().on_press(move |_, _, press| {
            presses.borrow_mut().push(press.button);
            true
        }));
        let now = Instant::now();
        shell.turn(now);
        shell.touch(Touch::Down, point(50., 50.), now);
        assert_eq!(shell.turn(now), Turn::WaitUntil(now + REST));
        shell.turn(now + REST);
        shell.turn(now + 2 * REST);
        shell.touch(Touch::Up, point(50., 50.), now + 3 * REST);
        assert_eq!(*pressed.borrow(), [PointerButton::Secondary]);
    }

    #[test]
    fn a_finger_on_a_thing_that_drags_moves_it_and_does_not_scroll() {
        let (list, places) = (Slot::default(), Rc::new(RefCell::new(Vec::new())));
        let seen = places.clone();
        let knob = div().w(100.).h(20.).on_drag(move |_, _, drag| seen.borrow_mut().push(drag.pos.y));
        let page = div().size_full().overflow_y_scroll().slot(&list);
        let mut shell = shell(page.child(knob).child(div().h(1000.).w_full()));
        let now = Instant::now();
        shell.touch(Touch::Down, point(50., 10.), now);
        shell.touch(Touch::Moved, point(50., 60.), now);
        shell.touch(Touch::Up, point(50., 70.), now);
        assert_eq!(places.borrow().first(), Some(&10.));
        assert_eq!(places.borrow().last(), Some(&70.));
        assert_eq!(scrolled(&mut shell, list.get().unwrap()), 0.);
    }
}
