//! The pointer, by the extension XInput 2: it says how far a wheel or a touchpad turned, in parts of a step.

use std::io;

use organza::PointerButton;
use organza_shell::Wheel;

use super::Wire;
use super::wire::{Extension, Request, u8_at, u16_at, u32_at, u32s};

/// The main button, and those that the older protocol has for the wheel: up, down, left and right.
const MAIN: u32 = 1;
const WHEEL: std::ops::RangeInclusive<u32> = 4..=7;

/// Every pointer that moves the shape on the screen.
const ALL_MASTERS: u16 = 1;

/// Events of the extension.
const PRESS: u16 = 4;
const RELEASE: u16 = 5;
const MOTION: u16 = 6;
const ENTER: u16 = 7;
const LEAVE: u16 = 8;
/// Another mouse of the user moves the pointer now, whose wheel is another one.
const CHANGED: u16 = 1;

/// What the pointer did, in pixels of the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did {
    Moved(f64, f64),
    /// It came over the window, or back over it.
    Entered,
    Left,
    Pressed,
    Released,
    /// Another button than the main one.
    Other(PointerButton),
    Wheel(Wheel),
}

/// A number that a pointer has and that grows as a wheel turns.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turner {
    number: u16,
    is_across: bool,
    /// How much a step adds.
    step: f64,
    last: f64,
}

/// Where the pointer was at an event, and what a request to move the window needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub root: (i32, i32),
    pub time: u32,
    pub device: u16,
}

/// The pointer of the user.
pub struct Pointer {
    pub extension: Extension,
    turners: Vec<Turner>,
    pub place: Place,
}

/// A number with 32 bits before the point and 32 after.
fn fixed(bytes: &[u8], at: usize) -> f64 {
    f64::from(u32_at(bytes, at) as i32) + f64::from(u32_at(bytes, at + 4)) / 4_294_967_296.
}

/// A number with 16 bits before the point and 16 after.
fn short_fixed(bytes: &[u8], at: usize) -> f64 {
    f64::from(u32_at(bytes, at) as i32) / 65536.
}

/// The wheels in the answer about a pointer.
fn turners(answer: &[u8]) -> Vec<Turner> {
    const NUMBER: u16 = 2;
    const WHEEL: u16 = 3;
    const ACROSS: u16 = 2;
    let (mut found, mut values) = (Vec::new(), Vec::new());
    let mut at = 32;
    for _ in 0..u16_at(answer, 8) {
        let (classes, name) = (u16_at(answer, at + 6), usize::from(u16_at(answer, at + 8)));
        at += 12 + name.next_multiple_of(4);
        for _ in 0..classes {
            let (kind, length, number) = (u16_at(answer, at), u16_at(answer, at + 2), u16_at(answer, at + 6));
            match kind {
                NUMBER => values.push((number, fixed(answer, at + 28))),
                WHEEL => {
                    let (is_across, step) = (u16_at(answer, at + 8) == ACROSS, fixed(answer, at + 16));
                    found.push(Turner { number, is_across, step, last: 0. });
                }
                _ => {}
            }
            at += usize::from(length) * 4;
        }
    }
    for turner in &mut found {
        turner.last = values.iter().find(|value| value.0 == turner.number).map_or(0., |value| value.1);
    }
    found.retain(|turner| turner.step != 0.);
    found
}

impl Pointer {
    /// The pointer, when the server has the extension.
    pub fn new(wire: &mut Wire) -> io::Result<Option<Pointer>> {
        const QUERY_VERSION: u8 = 47;
        let Some(extension) = wire.extension("XInputExtension")? else { return Ok(None) };
        let version = wire.ask(Request::new(extension.major, QUERY_VERSION).u16(2).u16(1))?.unwrap_or_default();
        if u16_at(&version, 8) < 2 {
            return Ok(None);
        }
        let mut pointer = Pointer { extension, turners: Vec::new(), place: Place::default() };
        pointer.find_wheels(wire, ALL_MASTERS)?;
        Ok(Some(pointer))
    }

    /// Has the server say what the pointer does over `window`.
    pub fn follow(&self, wire: &mut Wire, window: u32) {
        const SELECT_EVENTS: u8 = 46;
        let events = [CHANGED, PRESS, RELEASE, MOTION, ENTER, LEAVE].iter().fold(0, |all, event| all | 1 << event);
        let select = Request::new(self.extension.major, SELECT_EVENTS).u32(window).u16(1).u16(0);
        wire.send(select.u16(ALL_MASTERS).u16(1).u32(events));
    }

    /// Asks how far the wheels are: they may have turned over another window.
    fn find_wheels(&mut self, wire: &mut Wire, device: u16) -> io::Result<()> {
        const QUERY_DEVICE: u8 = 48;
        let answer = wire.ask(Request::new(self.extension.major, QUERY_DEVICE).u16(device).u16(0))?;
        self.turners = answer.as_deref().map(turners).unwrap_or_default();
        Ok(())
    }

    /// Lets the window manager have the pointer, whose button is down.
    pub fn let_go(&self, wire: &mut Wire) {
        const UNGRAB: u8 = 52;
        wire.send(Request::new(self.extension.major, UNGRAB).u32(self.place.time).u16(self.place.device).u16(0));
    }

    /// What an event of the extension says that the pointer did to `window`.
    pub fn hear(&mut self, wire: &mut Wire, window: u32, event: &[u8]) -> io::Result<Vec<Did>> {
        /// The server made the event from another one, for programs that do not know that.
        const MADE: u32 = 1 << 16;
        let (kind, device) = (u16_at(event, 8), u16_at(event, 10));
        // While a button is down, the server also tells that the pointer enters the windows of others.
        if (PRESS..=LEAVE).contains(&kind) && u32_at(event, 24) != window {
            return Ok(Vec::new());
        }
        let place = |at| (short_fixed(event, at), short_fixed(event, at + 4));
        let (x, y) = place(40);
        if matches!(kind, PRESS | RELEASE | MOTION | ENTER) {
            let (left, top) = place(32);
            self.place = Place { root: (left as i32, top as i32), time: u32_at(event, 12), device };
        }
        Ok(match kind {
            ENTER => {
                self.find_wheels(wire, device)?;
                vec![Did::Entered, Did::Moved(x, y)]
            }
            // A grab of the pointer, as a press starts one, does not take it off the window.
            LEAVE if u8_at(event, 18) == 0 => vec![Did::Left],
            CHANGED => {
                self.find_wheels(wire, device)?;
                Vec::new()
            }
            MOTION => {
                let mut did = vec![Did::Moved(x, y)];
                did.extend(self.turned(event).map(Did::Wheel));
                did
            }
            PRESS | RELEASE => {
                let (button, is_made) = (u32_at(event, 16), u32_at(event, 56) & MADE != 0);
                match button {
                    MAIN if kind == PRESS => vec![Did::Moved(x, y), Did::Pressed],
                    MAIN => vec![Did::Moved(x, y), Did::Released],
                    _ if kind == PRESS && !is_made && WHEEL.contains(&button) => vec![Did::Wheel(step_of(button))],
                    _ if kind == PRESS => {
                        other(button).map(|button| [Did::Moved(x, y), button]).into_iter().flatten().collect()
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        })
    }

    /// How far the wheels turned by an event of a motion, which lists the numbers that changed.
    fn turned(&mut self, event: &[u8]) -> Option<Wheel> {
        let (buttons, numbers) = (usize::from(u16_at(event, 48)), usize::from(u16_at(event, 50)));
        let mask = event.get(80 + buttons * 4..)?;
        let mut at = 80 + (buttons + numbers) * 4;
        let (mut across, mut down) = (0., 0.);
        for (word, bits) in u32s(mask).take(numbers).enumerate() {
            for bit in (0..32).filter(|bit| bits & 1 << bit != 0) {
                let value = fixed(event, at);
                at += 8;
                let number = (word * 32 + bit) as u16;
                if let Some(turner) = self.turners.iter_mut().find(|turner| turner.number == number) {
                    let steps = (value - std::mem::replace(&mut turner.last, value)) / turner.step;
                    *if turner.is_across { &mut across } else { &mut down } += steps;
                }
            }
        }
        // Zero has no sign.
        (across != 0. || down != 0.).then_some(Wheel::Lines { x: (0. - across) as f32, y: (0. - down) as f32 })
    }
}

/// The press of a button that is neither the main one nor the wheel.
fn other(button: u32) -> Option<Did> {
    Some(Did::Other(match button {
        2 => PointerButton::Middle,
        3 => PointerButton::Secondary,
        8 => PointerButton::Back,
        9 => PointerButton::Forward,
        _ => return None,
    }))
}

/// The step that a button of the wheel stands for.
fn step_of(button: u32) -> Wheel {
    let (x, y) = match button {
        4 => (0., 1.),
        5 => (0., -1.),
        6 => (1., 0.),
        _ => (-1., 0.),
    };
    Wheel::Lines { x, y }
}

/// What an event of the first protocol says that the pointer did, for a server without the extension.
pub fn hear_core(event: &[u8], place: &mut Place) -> Vec<Did> {
    use super::wire::i16_at;
    const PRESS: u8 = 4;
    const RELEASE: u8 = 5;
    const MOTION: u8 = 6;
    const ENTER: u8 = 7;
    const LEAVE: u8 = 8;
    let kind = u8_at(event, 0) & 0x7f;
    let moved = Did::Moved(i16_at(event, 24).into(), i16_at(event, 26).into());
    if (PRESS..=ENTER).contains(&kind) {
        let root = (i16_at(event, 20).into(), i16_at(event, 22).into());
        *place = Place { root, time: u32_at(event, 4), device: 0 };
    }
    match (kind, u32::from(u8_at(event, 1))) {
        (PRESS, MAIN) => vec![moved, Did::Pressed],
        (RELEASE, MAIN) => vec![moved, Did::Released],
        (PRESS, button) if WHEEL.contains(&button) => vec![Did::Wheel(step_of(button))],
        (PRESS, button) => other(button).map(|button| [moved, button]).into_iter().flatten().collect(),
        (MOTION, _) => vec![moved],
        (ENTER, _) => vec![Did::Entered, moved],
        (LEAVE, _) if u8_at(event, 30) == 0 => vec![Did::Left],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An event of a motion at (3.5, 4) over the window, where these numbers of the pointer changed.
    fn motion(numbers: &[(usize, f64)]) -> Vec<u8> {
        let mut event = vec![0; 80 + 4];
        event[50] = 1;
        let mask = numbers.iter().fold(0_u32, |mask, number| mask | 1 << number.0);
        event.extend(mask.to_ne_bytes());
        event[48] = 1;
        for (_, value) in numbers {
            event.extend((value.floor() as i32).to_ne_bytes());
            event.extend((((value - value.floor()) * 4_294_967_296.) as u32).to_ne_bytes());
        }
        event
    }

    #[test]
    fn a_wheel_turns_by_parts_of_a_step() {
        let turner = |number, is_across, step| Turner { number, is_across, step, last: 100. };
        let turners = vec![turner(2, true, 10.), turner(3, false, 120.)];
        let extension = Extension { major: 131, events: 0 };
        let mut pointer = Pointer { extension, turners, place: Place::default() };
        let lines = |x, y| Some(Wheel::Lines { x, y });
        assert_eq!(pointer.turned(&motion(&[(0, 5.), (3, 160.)])), lines(0., -0.5));
        assert_eq!(pointer.turned(&motion(&[(3, 100.)])), lines(0., 0.5));
        assert_eq!(pointer.turned(&motion(&[(2, 97.5), (3, 220.)])), lines(0.25, -1.));
        assert_eq!(pointer.turned(&motion(&[(0, 9.), (1, 7.)])), None);
        assert_eq!(pointer.turned(&motion(&[(3, 100.)])[..84]), None, "an event that ends early");
    }

    #[test]
    fn the_wheels_are_found_among_the_parts_of_a_pointer() {
        let words = |words: &[u16]| words.iter().flat_map(|word| word.to_ne_bytes()).collect::<Vec<u8>>();
        let number = |whole: i32| [whole.to_ne_bytes(), [0; 4]].concat();
        // A pointer called "abc" with a number, its wheel, and a part of a kind that nobody knows.
        let value = [words(&[2, 11, 2, 3, 0, 0]), number(0), number(0), number(77), vec![0; 8]].concat();
        let wheel = [words(&[3, 6, 2, 3, 1, 0, 0, 0]), number(-15)].concat();
        let device = [words(&[2, 1, 3, 3, 3, 1]), b"abc\0".to_vec(), words(&[9, 1]), value, wheel].concat();
        let mut answer = vec![0; 32];
        answer[8..10].copy_from_slice(&1_u16.to_ne_bytes());
        answer.extend(device);
        assert_eq!(turners(&answer), [Turner { number: 3, is_across: false, step: -15., last: 77. }]);
        // An answer that ends early gives what it has.
        (0..answer.len()).for_each(|length| drop(turners(&answer[..length])));
    }
}
