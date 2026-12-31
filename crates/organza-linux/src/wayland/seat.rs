//! The pointer, the keyboard and the input method of the user.

use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};

use organza::{Cursor, Point, PointerButton, Rect};
use organza_shell::Wheel;

use super::frame::Frame;
use super::protocol::{self as p, Kind};
use super::{Arg, Globals, Id, Proxy, Said, State};
use crate::keyboard::{FIRST_CODE, Keyboard};
use crate::sys::xkb::Held;
use crate::window::{Caret, Event, Shape};

/// The main button and the one for menus, as the kernel counts them.
const MAIN_BUTTON: u32 = 0x110;
const OTHER_BUTTON: u32 = 0x111;

/// The page's name for a button other than the main one.
fn other_button(button: u32) -> Option<PointerButton> {
    Some(match button {
        OTHER_BUTTON => PointerButton::Secondary,
        0x112 => PointerButton::Middle,
        // The side and the extra button, and those that say back and forward.
        0x113 | 0x116 => PointerButton::Back,
        0x114 | 0x115 => PointerButton::Forward,
        _ => return None,
    })
}

/// How many of these a wheel turns by in a step.
const STEP: f64 = 120.;

/// How long a key is held until it repeats, and how often then, for a compositor that says neither.
const DELAY: Duration = Duration::from_millis(600);
const RATE: u32 = 25;

/// The layouts of a keyboard are not longer than this.
const MAX_LAYOUTS: u32 = 1 << 24;

/// What the user works with.
pub(super) struct Seat {
    seat: Proxy,
    pointer: Option<Pointer>,
    keys: Option<Keys>,
    writer: Option<Writer>,
    /// The numbers of the last event that the user made, and of the last press of a button: a request that needs one
    /// is refused without it.
    last: u32,
    pressed: u32,
}

struct Pointer {
    proxy: Proxy,
    /// What the shape is said to, if the compositor has shapes.
    shapes: Option<Proxy>,
    /// The surface that it is over, and the number of the event that said so.
    over: Option<(Id, u32)>,
    wheel: Turned,
}

/// How far the wheels turned since the last event ended, down and to the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Turned {
    points: [f64; 2],
    steps: [f64; 2],
}

impl Turned {
    /// The movement in the direction that the page has.
    fn wheel(self) -> Option<Wheel> {
        let [down, right] = if self.steps == [0.; 2] { self.points } else { self.steps };
        // Zero has no sign.
        let (x, y) = ((0. - right) as f32, (0. - down) as f32);
        match self {
            _ if (x, y) == (0., 0.) => None,
            Turned { steps: [0., 0.], .. } => Some(Wheel::Pixels(Point { x, y })),
            _ => Some(Wheel::Lines { x, y }),
        }
    }
}

struct Keys {
    proxy: Proxy,
    board: Keyboard,
    delay: Duration,
    /// How long it is from one repeat to the next. `None`: no key repeats.
    every: Option<Duration>,
    /// The key that is held, and when it repeats.
    held: Option<(u32, Instant)>,
}

/// The input method.
struct Writer {
    proxy: Proxy,
    /// Whether it is for this window now, and whether it was told of a place to write.
    is_here: bool,
    is_on: bool,
    /// Whether it was told that a password is written.
    hides: bool,
    caret: Option<Caret>,
    /// What it said since the last event ended.
    text: Option<String>,
    composed: Option<(String, Option<(usize, usize)>)>,
    /// Whether the page shows something that is composed.
    shows: bool,
}

impl Seat {
    pub fn new(seat: Proxy, globals: &Globals) -> Seat {
        let writer = globals.one(&p::TEXT_INPUT_MANAGER).map(|manager| {
            let proxy = manager.make(p::text_input_manager::GET_TEXT_INPUT, &[Arg::New, Arg::Object(&seat)]);
            Writer {
                proxy,
                is_here: false,
                is_on: false,
                hides: false,
                caret: None,
                text: None,
                composed: None,
                shows: false,
            }
        });
        Seat { seat, pointer: None, keys: None, writer, last: 0, pressed: 0 }
    }

    pub fn proxy(&self) -> &Proxy {
        &self.seat
    }

    /// Gives it and all that is made of it back to the compositor.
    pub fn end(self) {
        if let Some(writer) = self.writer {
            writer.proxy.end(p::text_input::DESTROY);
        }
        if let Some(pointer) = self.pointer {
            if let Some(shapes) = pointer.shapes {
                shapes.end(p::cursor_shape_device::DESTROY);
            }
            pointer.proxy.release(p::pointer::RELEASE, 3);
        }
        if let Some(keys) = self.keys {
            keys.proxy.release(p::keyboard::RELEASE, 3);
        }
        self.seat.release(p::seat::RELEASE, 5);
    }

    /// The number of the last event that the user made.
    pub fn last(&self) -> u32 {
        self.last
    }

    /// The number of the last press of a button.
    pub fn pressed(&self) -> u32 {
        self.pressed
    }

    /// When the key that is held repeats.
    pub fn next_repeat(&self) -> Option<Instant> {
        self.keys.as_ref()?.held.map(|held| held.1)
    }

    /// The press of the key that is held, if it repeats by `now`.
    pub fn repeat(&mut self, now: Instant) -> Option<Event> {
        let keys = self.keys.as_mut()?;
        let (code, due) = keys.held.filter(|held| held.1 <= now)?;
        // What was missed is not made up for.
        keys.held = keys.every.map(|every| (code, (due + every).max(now)));
        keys.board.press(code).map(Event::Key)
    }

    /// Tells the input method where the caret is. `None`: nothing takes text.
    pub fn show_caret(&mut self, caret: Option<Caret>) {
        if let Some(writer) = &mut self.writer {
            writer.caret = caret;
            writer.update();
        }
    }

    /// Has the input method forget what it composes.
    pub fn stop_composing(&mut self) {
        if let Some(writer) = &mut self.writer {
            // It starts over when it is turned on again.
            (writer.is_on, writer.shows) = (false, false);
            writer.update();
        }
    }
}

impl Writer {
    /// Tells the input method what changed.
    fn update(&mut self) {
        use p::text_input;
        if !self.is_here {
            return;
        }
        match self.caret {
            Some(Caret { rect: Rect { x, y, w, h }, is_password }) => {
                let was_on = std::mem::replace(&mut self.is_on, true);
                // Another kind of text is another input, which starts anew.
                if std::mem::replace(&mut self.hides, is_password) != is_password || !was_on {
                    self.proxy.send(text_input::ENABLE, &[]);
                    let (hints, purpose) = match is_password {
                        true => (text_input::HIDDEN_TEXT | text_input::SENSITIVE_DATA, text_input::PASSWORD),
                        false => (0, text_input::NORMAL),
                    };
                    self.proxy.send(text_input::SET_CONTENT_TYPE, &[Arg::Uint(hints), Arg::Uint(purpose)]);
                }
                let [x, y, w, h] = [x, y, w.max(1.), h].map(|side| Arg::Int(side.round() as i32));
                self.proxy.send(text_input::SET_CURSOR_RECTANGLE, &[x, y, w, h]);
            }
            None if std::mem::replace(&mut self.is_on, false) => self.proxy.send(text_input::DISABLE, &[]),
            None => return,
        }
        self.proxy.send(text_input::COMMIT, &[]);
    }

    /// Takes note of what the input method says. What it wrote comes at the end of all.
    fn hear(&mut self, said: &Said) -> Vec<Event> {
        match said.code {
            p::text_input::ON_ENTER => {
                self.is_here = true;
                self.update();
            }
            p::text_input::ON_LEAVE => {
                (self.is_here, self.is_on) = (false, false);
                (self.text, self.composed) = (None, None);
                return self.done();
            }
            p::text_input::ON_PREEDIT_STRING => {
                let place = |at| usize::try_from(said.int(at)).ok();
                self.composed = said.text(0).map(|text| (text.to_owned(), place(1).zip(place(2))));
            }
            p::text_input::ON_COMMIT_STRING => self.text = said.text(0).map(str::to_owned),
            p::text_input::ON_DONE => return self.done(),
            _ => {}
        }
        Vec::new()
    }

    fn done(&mut self) -> Vec<Event> {
        let mut events: Vec<Event> =
            self.text.take().filter(|text| !text.is_empty()).map(Event::Commit).into_iter().collect();
        let (text, chosen) = self.composed.take().unwrap_or_default();
        let shows = !text.is_empty();
        if std::mem::replace(&mut self.shows, shows) || shows {
            events.push(Event::Compose(text, chosen));
        }
        events
    }
}

impl State {
    /// The user has a pointer or a keyboard now, or none any more.
    pub(super) fn hear_seat(&mut self, said: &Said) {
        const POINTER: u32 = 1;
        const KEYBOARD: u32 = 2;
        if said.code != p::seat::ON_CAPABILITIES {
            return;
        }
        let Some(seat) = &mut self.seat else { return };
        let has = |what| said.uint(0) & what != 0;
        if !has(POINTER) {
            seat.pointer = None;
        } else if seat.pointer.is_none() {
            let proxy = seat.seat.make(p::seat::GET_POINTER, &[Arg::New]);
            let shapes = self
                .globals
                .one(&p::CURSOR_SHAPE_MANAGER)
                .map(|manager| manager.make(p::cursor_shape_manager::GET_POINTER, &[Arg::New, Arg::Object(&proxy)]));
            seat.pointer = Some(Pointer { proxy, shapes, over: None, wheel: Turned::default() });
        }
        if !has(KEYBOARD) {
            seat.keys = None;
        } else if seat.keys.is_none() {
            let proxy = seat.seat.make(p::seat::GET_KEYBOARD, &[Arg::New]);
            let every = Some(Duration::from_secs(1) / RATE);
            seat.keys = Some(Keys { proxy, board: Keyboard::new(), delay: DELAY, every, held: None });
        }
    }

    pub(super) fn hear_pointer(&mut self, said: &Said) {
        use p::pointer;
        let main = self.surface.id();
        let Some(seat) = &mut self.seat else { return };
        let Some(pointer) = seat.pointer.as_mut().filter(|pointer| pointer.proxy.id() == said.from) else { return };
        let place = |at| Point { x: said.fixed(at) as f32, y: said.fixed(at + 1) as f32 };
        let on_frame = |id, at| Some((id, (said.fixed(at), said.fixed(at + 1))));
        let over = pointer.over.map(|over| over.0);
        let is_here = over == Some(main);
        match said.code {
            pointer::ON_ENTER => {
                // The oldest compositors do not say that a drag is over. Nobody has the pointer until it is.
                self.data.end_out(&mut self.events);
                pointer.over = said.object(1).map(|surface| (surface, said.uint(0)));
                if said.object(1) == Some(main) {
                    self.events.push_back(Event::Moved(place(2)));
                }
                self.point_at_frame(said.object(1).and_then(|id| on_frame(id, 2)));
                self.show_shape();
            }
            pointer::ON_LEAVE => {
                pointer.over = None;
                self.point_at_frame(None);
                if is_here {
                    self.events.push_back(Event::Left);
                }
            }
            pointer::ON_MOTION if is_here => self.events.push_back(Event::Moved(place(1))),
            pointer::ON_MOTION => self.point_at_frame(over.and_then(|id| on_frame(id, 1))),
            pointer::ON_BUTTON => {
                let is_down = said.uint(3) == 1;
                seat.last = said.uint(0);
                if is_down {
                    seat.pressed = said.uint(0);
                }
                let is_main = said.uint(2) == MAIN_BUTTON;
                if !is_here && (is_main || said.uint(2) == OTHER_BUTTON) {
                    self.press_on_frame(is_main, is_down, said.uint(1));
                } else if is_here && is_main {
                    self.events.push_back(Event::Button(is_down));
                } else if is_here && is_down {
                    self.events.extend(other_button(said.uint(2)).map(Event::Other));
                }
            }
            pointer::ON_AXIS | pointer::ON_AXIS_DISCRETE | pointer::ON_AXIS_VALUE120 => {
                let (axis, by) = match said.code {
                    pointer::ON_AXIS => (said.uint(1), said.fixed(2)),
                    pointer::ON_AXIS_DISCRETE => (said.uint(0), said.int(1).into()),
                    _ => (said.uint(0), f64::from(said.int(1)) / STEP),
                };
                let turned = &mut pointer.wheel;
                let to = if said.code == pointer::ON_AXIS { &mut turned.points } else { &mut turned.steps };
                if let Some(to) = to.get_mut(axis as usize) {
                    *to += by;
                }
                // The first versions do not say where an event ends.
                if pointer.proxy.version() < 5 {
                    self.end_turn(is_here);
                }
            }
            pointer::ON_FRAME => self.end_turn(is_here),
            _ => {}
        }
    }

    /// The end of an event of the pointer: the wheel turned as far as was said.
    fn end_turn(&mut self, is_here: bool) {
        let pointer = self.seat.as_mut().and_then(|seat| seat.pointer.as_mut());
        let turned = pointer.map(|pointer| std::mem::take(&mut pointer.wheel)).unwrap_or_default();
        self.events.extend(turned.wheel().filter(|_| is_here).map(Event::Wheel));
    }

    /// Gives the pointer the shape of the page while it is over that, and of the frame while it is over that.
    pub(super) fn show_shape(&mut self) {
        let Some(pointer) = self.seat.as_ref().and_then(|seat| seat.pointer.as_ref()) else { return };
        let Some((_, serial)) = pointer.over else { return };
        let shape = self.frame.as_ref().and_then(Frame::shape).unwrap_or(self.shape);
        match &pointer.shapes {
            // The shapes of the compositor are all to be seen.
            Some(shapes) if shape != Shape::Of(Cursor::Hidden) => {
                let number = super::picture::number_of(shape);
                shapes.send(p::cursor_shape_device::SET_SHAPE, &[Arg::Uint(serial), Arg::Uint(number)]);
            }
            _ => self.pictures.show_shape(&pointer.proxy, serial, shape, self.scale),
        }
    }

    pub(super) fn hear_keyboard(&mut self, said: &mut Said) {
        use p::keyboard;
        let Some(seat) = &mut self.seat else { return };
        let Some(keys) = seat.keys.as_mut().filter(|keys| keys.proxy.id() == said.from) else { return };
        match said.code {
            keyboard::ON_KEYMAP => {
                const TEXT: u32 = 1;
                let mut text = vec![0; said.uint(2).min(MAX_LAYOUTS) as usize];
                let file = said.take_file(1).filter(|_| said.uint(0) == TEXT).map(std::fs::File::from);
                if file.is_some_and(|file| file.read_exact_at(&mut text, 0).is_ok()) {
                    keys.board.set(|xkb| xkb.of_text(&text));
                }
            }
            keyboard::ON_ENTER => {
                seat.last = said.uint(0);
                self.events.push_back(Event::Focus(true));
            }
            keyboard::ON_LEAVE => {
                keys.held = None;
                keys.board.leave();
                self.events.extend([Event::Held(keys.board.held()), Event::Focus(false)]);
            }
            keyboard::ON_KEY => {
                let code = said.uint(2) + FIRST_CODE;
                seat.last = said.uint(0);
                if said.uint(3) == 1 {
                    keys.held =
                        (keys.every.is_some() && keys.board.repeats(code)).then(|| (code, Instant::now() + keys.delay));
                    self.events.extend(keys.board.press(code).map(Event::Key));
                } else if keys.held.is_some_and(|held| held.0 == code) {
                    keys.held = None;
                }
            }
            keyboard::ON_MODIFIERS => {
                let [depressed, latched, locked, layout] = [1, 2, 3, 4].map(|at| said.uint(at));
                let held = keys.board.hold(Held { depressed, latched, locked, layouts: [0, 0, layout] });
                self.events.push_back(Event::Held(held));
            }
            keyboard::ON_REPEAT_INFO => {
                let rate = u32::try_from(said.int(0)).ok().filter(|&rate| rate > 0);
                keys.every = rate.map(|rate| Duration::from_secs(1) / rate);
                keys.delay = Duration::from_millis(said.int(1).max(1) as u64);
            }
            _ => {}
        }
    }

    pub(super) fn hear_input_method(&mut self, said: &Said) {
        debug_assert_eq!(said.kind, Kind::TextInput);
        if let Some(writer) = self.seat.as_mut().and_then(|seat| seat.writer.as_mut()) {
            self.events.extend(writer.hear(said));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_turns_in_steps_and_a_touchpad_moves_by_points() {
        let points = Turned { points: [15., -3.], steps: [0.; 2] };
        assert_eq!(points.wheel(), Some(Wheel::Pixels(Point { x: 3., y: -15. })));
        assert_eq!(Turned { steps: [0.5, 0.], ..points }.wheel(), Some(Wheel::Lines { x: 0., y: -0.5 }));
        assert_eq!(Turned::default().wheel(), None);
    }
}
