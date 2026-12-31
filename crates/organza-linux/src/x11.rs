//! The window in a session of X11.
//!
//! The window speaks the protocol of the server itself. Its parts:
//!
//! - `wire`: requests, answers and events. `server`: the way to the server.
//! - `screens`: the displays and the scale.
//! - `pointer` and `cursor`: what the pointer does, and its shape.
//! - `data`: the clipboard, and files that are dragged over the window. `drag`: files that are dragged out of it.
//!
//! The driver of the GPU has a connection of its own, so that none of its threads takes an event of the window.

mod cursor;
mod data;
mod drag;
mod pointer;
mod screens;
mod server;
mod wire;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{Clipboard, Cursor, Point, WindowIcon, WindowOptions};
use organza_shell::{Edge, KeyName};

use self::cursor::Cursors;
use self::data::{Data, message};
use self::pointer::{Did, Place, Pointer};
use self::screens::Screens;
use self::server::Stream;
use self::wire::{Extension, Request, i16_at, u8_at, u16_at, u32_at, u32s};
use crate::access;
use crate::keyboard::Keyboard;
use crate::renderer::Renderer;
use crate::sys::poll::{self, Wait};
use crate::sys::xkb::Held;
use crate::sys::{vulkan, xcb};
use crate::window::{Caret, Event, Host, Page, Shape, has_room, program};

type Wire = wire::Wire<Stream>;

const CREATE_WINDOW: u8 = 1;
const CHANGE_WINDOW: u8 = 2;
const DESTROY_WINDOW: u8 = 4;
const MAP_WINDOW: u8 = 8;
const CHANGE_PROPERTY: u8 = 18;
const GET_PROPERTY: u8 = 20;
const SEND_EVENT: u8 = 25;
const UNGRAB_POINTER: u8 = 27;
const TRANSLATE: u8 = 40;

/// Types that the protocol has from the start.
const ATOM: u32 = 4;
const CARDINAL: u32 = 6;
const RESOURCES: u32 = 23;
const TEXT: u32 = 31;
const HINTS: u32 = 35;
const WM_CLASS: u32 = 67;
const WM_NAME: u32 = 39;
const SIZE_HINTS_TYPE: u32 = 41;
const NORMAL_HINTS: u32 = 40;
const CLIENT_MACHINE: u32 = 36;

/// Events that a window asks for.
const STRUCTURE: u32 = 1 << 17;
const PROPERTIES: u32 = 1 << 22;
const FOCUS: u32 = 1 << 21;
const EXPOSURE: u32 = 1 << 15;
const KEYS: u32 = 1;
/// Presses, releases, motions, and coming and going, of the first protocol.
const POINTER: u32 = 1 << 2 | 1 << 3 | 1 << 6 | 1 << 4 | 1 << 5;
/// Those that a window manager takes.
const TO_THE_MANAGER: u32 = 1 << 19 | 1 << 20;

/// How often a server without the extension that tells is taken to show a frame.
const TICK: Duration = Duration::from_nanos(16_666_667);

macro_rules! atoms {
    ($($name:ident = $text:literal),* $(,)?) => {
        /// The numbers that the server has for names.
        #[derive(Clone, Copy, Debug)]
        struct Atoms { $($name: u32),* }

        impl Atoms {
            fn new(wire: &mut Wire) -> io::Result<Atoms> {
                let [$($name),*] = wire.atoms([$($text),*])?;
                Ok(Atoms { $($name),* })
            }
        }
    };
}

atoms! {
    wm_protocols = "WM_PROTOCOLS",
    wm_delete = "WM_DELETE_WINDOW",
    wm_change_state = "WM_CHANGE_STATE",
    ping = "_NET_WM_PING",
    net_name = "_NET_WM_NAME",
    net_pid = "_NET_WM_PID",
    net_icon = "_NET_WM_ICON",
    net_state = "_NET_WM_STATE",
    wide = "_NET_WM_STATE_MAXIMIZED_HORZ",
    tall = "_NET_WM_STATE_MAXIMIZED_VERT",
    hidden = "_NET_WM_STATE_HIDDEN",
    fullscreen = "_NET_WM_STATE_FULLSCREEN",
    move_resize = "_NET_WM_MOVERESIZE",
    user_time = "_NET_WM_USER_TIME",
    active_window = "_NET_ACTIVE_WINDOW",
    motif_hints = "_MOTIF_WM_HINTS",
    utf8 = "UTF8_STRING",
    string = "STRING",
    text = "TEXT",
    plain = "text/plain;charset=utf-8",
    uri_list = "text/uri-list",
    gnome_files = "x-special/gnome-copied-files",
    png = "image/png",
    jpeg = "image/jpeg",
    bmp = "image/bmp",
    targets = "TARGETS",
    incr = "INCR",
    clipboard = "CLIPBOARD",
    organza = "_ORGANZA",
    xdnd_aware = "XdndAware",
    xdnd_enter = "XdndEnter",
    xdnd_position = "XdndPosition",
    xdnd_status = "XdndStatus",
    xdnd_leave = "XdndLeave",
    xdnd_drop = "XdndDrop",
    xdnd_finished = "XdndFinished",
    xdnd_selection = "XdndSelection",
    xdnd_type_list = "XdndTypeList",
    xdnd_copy = "XdndActionCopy",
    xdnd_proxy = "XdndProxy",
}

/// What says when the window can take the next frame.
struct Pace {
    /// The extension Present. A clock stands for it where the server has none.
    present: Option<Extension>,
    /// The number of the frame that was drawn last.
    frame: u32,
    /// When the next one may come, by the clock.
    at: Option<Instant>,
    /// When the last one might have come, by the clock.
    was: Option<Instant>,
}

/// The window, and what is known of the session.
struct State {
    wire: Wire,
    /// The connection of the driver and of the library of layouts.
    library: Rc<xcb::Connection>,
    window: u32,
    atoms: Atoms,
    screens: Screens,
    pointer: Option<Pointer>,
    /// The last place of the pointer for a server without the extension that says more.
    place: Place,
    /// Whether it is over something else, though a press may still have it.
    is_away: bool,
    cursors: Cursors,
    keyboard: Keyboard,
    /// The number of the events of the keyboard's extension, and the keys that are held.
    keys: Option<Extension>,
    held: Held,
    has_focus: bool,
    pace: Pace,
    data: Data,
    /// The time of the last event that the user made, as the server counts it.
    time: u32,
    size: (u32, u32),
    scale: f64,
    maximized: bool,
    /// Where the middle of the window is on the desktop.
    middle: (i32, i32),
    shape: Shape,
    has_edges: bool,
    events: VecDeque<Event>,
}

/// A window of the server.
pub struct Window {
    /// Both in this order: the driver gives back what it has of the window first.
    state: Rc<RefCell<State>>,
}

/// Sets a property of a window, whose numbers have `bits` bits.
fn change_property(wire: &mut Wire, window: u32, name: u32, kind: u32, bits: u8, data: &[u8]) {
    const REPLACE: u8 = 0;
    let request = Request::new(CHANGE_PROPERTY, REPLACE).u32(window).u32(name).u32(kind);
    let count = data.len() as u32 / u32::from(bits / 8);
    wire.send(request.u8(bits).u8(0).u16(0).u32(count).bytes(data));
}

fn set_numbers(wire: &mut Wire, window: u32, name: u32, kind: u32, numbers: &[u32]) {
    let data: Vec<u8> = numbers.iter().flat_map(|number| number.to_ne_bytes()).collect();
    change_property(wire, window, name, kind, 32, &data);
}

/// The type and the bytes of a property. With `takes` it is gone then.
fn get_property(wire: &mut Wire, window: u32, name: u32, takes: bool) -> io::Result<Option<(u32, Vec<u8>)>> {
    const ANY_TYPE: u32 = 0;
    /// In numbers of 32 bits, as many as one answer may have.
    const ALL: u32 = 1 << 28;
    let ask = Request::new(GET_PROPERTY, takes.into()).u32(window).u32(name).u32(ANY_TYPE).u32(0).u32(ALL);
    let Some(answer) = wire.ask(ask)? else { return Ok(None) };
    let (bits, kind) = (usize::from(u8_at(&answer, 1)), u32_at(&answer, 8));
    let length = u32_at(&answer, 16) as usize * (bits / 8);
    Ok((kind != 0).then(|| (kind, answer.get(32..32 + length).unwrap_or_default().to_vec())))
}

/// The place in the window of a place on the desktop.
fn place_in(wire: &mut Wire, window: u32, (x, y): (i16, i16)) -> io::Result<Option<(f64, f64)>> {
    let root = wire.setup.root;
    let answer = wire.ask(Request::new(TRANSLATE, 0).u32(root).u32(window).i16(x).i16(y))?;
    Ok(answer.map(|answer| (i16_at(&answer, 12).into(), i16_at(&answer, 14).into())))
}

/// A place in points, from one in pixels.
fn points((x, y): (f64, f64), scale: f64) -> Point {
    Point { x: (x / scale) as f32, y: (y / scale) as f32 }
}

impl Window {
    /// Opens the window that `options` ask for.
    pub fn open(options: &WindowOptions) -> io::Result<Rc<Window>> {
        let mut wire = server::connect()?;
        let library = Rc::new(xcb::Connection::open()?);
        let atoms = Atoms::new(&mut wire)?;
        let screens = Screens::new(&mut wire)?;
        let root = wire.setup.root;
        let scale = resources(&mut wire)?;
        let pixels = |side: f64| ((side * scale).round() as u32).clamp(1, u16::MAX.into());
        let size = (pixels(options.width), pixels(options.height));
        // The scale is a property of the desktop.
        const EVENTS: u32 = 1 << 11;
        wire.send(Request::new(CHANGE_WINDOW, 0).u32(root).u32(EVENTS).u32(PROPERTIES));
        let window = wire.new_id();
        let pointer = Pointer::new(&mut wire)?;
        let events = STRUCTURE | PROPERTIES | FOCUS | EXPOSURE | KEYS | if pointer.is_some() { 0 } else { POINTER };
        create(&mut wire, window, size, events);
        if let Some(pointer) = &pointer {
            pointer.follow(&mut wire, window);
        }
        let mut state = State {
            cursors: Cursors::new(&mut wire)?,
            pace: Pace::new(&mut wire, window)?,
            keys: follow_keyboard(&mut wire)?,
            wire,
            library,
            window,
            atoms,
            screens,
            pointer,
            place: Place::default(),
            is_away: false,
            keyboard: Keyboard::new(),
            held: Held::default(),
            has_focus: false,
            data: Data::default(),
            time: 0,
            size,
            scale,
            maximized: false,
            middle: (0, 0),
            shape: Shape::Of(Cursor::Default),
            has_edges: !options.decorations,
            events: VecDeque::new(),
        };
        state.read_layouts()?;
        state.describe(options);
        state.wire.send(Request::new(MAP_WINDOW, 0).u32(window));
        state.show_shape(Shape::Of(Cursor::Default));
        state.find_middle()?;
        state.wire.flush()?;
        Ok(Rc::new(Window { state: Rc::new(RefCell::new(state)) }))
    }

    /// The number of the window.
    #[cfg(test)]
    fn number(&self) -> u32 {
        self.state.borrow().window
    }
}

/// The scale in the resources of the user.
fn resources(wire: &mut Wire) -> io::Result<f64> {
    let root = wire.setup.root;
    let found = get_property(wire, root, RESOURCES, false)?;
    Ok(found.map_or(1., |(_, text)| screens::scale(&String::from_utf8_lossy(&text))))
}

/// Makes the window, which nobody sees yet.
fn create(wire: &mut Wire, window: u32, (width, height): (u32, u32), events: u32) {
    const SAME_DEPTH: u8 = 0;
    const DRAWN_INTO: u16 = 1;
    /// What is given: no background, what is kept at the top left when the size changes, and the events.
    const GIVEN: u32 = 1 | 1 << 4 | 1 << 11;
    const TOP_LEFT: u32 = 1;
    let root = wire.setup.root;
    let request = Request::new(CREATE_WINDOW, SAME_DEPTH).u32(window).u32(root).i16(0).i16(0);
    let request = request.u16(width as u16).u16(height as u16).u16(0).u16(DRAWN_INTO).u32(0);
    wire.send(request.u32(GIVEN).u32(0).u32(TOP_LEFT).u32(events));
}

/// Has the server say when keys are held and when the layouts are others.
fn follow_keyboard(wire: &mut Wire) -> io::Result<Option<Extension>> {
    const USE: u8 = 0;
    const SELECT_EVENTS: u8 = 1;
    const CORE_KEYBOARD: u16 = 0x100;
    /// Another keyboard, other layouts, and keys that are held.
    const WANTED: u16 = 1 | 1 << 1 | 1 << 2;
    const ALL_PARTS: u16 = 0xff;
    let Some(own) = wire.extension("XKEYBOARD")? else { return Ok(None) };
    if wire.ask(Request::new(own.major, USE).u16(1).u16(0))?.is_none_or(|answer| u8_at(&answer, 1) == 0) {
        return Ok(None);
    }
    let select = Request::new(own.major, SELECT_EVENTS).u16(CORE_KEYBOARD).u16(WANTED).u16(0).u16(WANTED);
    wire.send(select.u16(ALL_PARTS).u16(ALL_PARTS));
    Ok(Some(own))
}

impl Pace {
    fn new(wire: &mut Wire, window: u32) -> io::Result<Pace> {
        const SELECT_INPUT: u8 = 3;
        const COMPLETE: u32 = 1 << 1;
        let present = wire.extension("Present")?;
        if let Some(own) = present {
            wire.ask(Request::new(own.major, 0).u32(1).u32(0))?;
            let id = wire.new_id();
            wire.send(Request::new(own.major, SELECT_INPUT).u32(id).u32(window).u32(COMPLETE));
        }
        Ok(Pace { present, frame: 0, at: None, was: None })
    }

    /// A frame follows: the one after it comes when the display starts to show another. It is asked
    /// for before the frame is drawn, so the time that takes is not added to the time between two.
    fn frame(&mut self, wire: &mut Wire, window: u32, every: Duration) {
        const NOTIFY: u8 = 2;
        self.frame = self.frame.wrapping_add(1);
        match self.present {
            // Every frame of the display is one to wait for: those that divide by one with no rest.
            Some(own) => {
                let ask = Request::new(own.major, NOTIFY).u32(window).u32(self.frame).u32(0);
                wire.send(ask.u32s(&[0, 0]).u32s(&wide(1)).u32s(&[0, 0]));
            }
            None => self.at = Some(next_by_the_clock(self.was, Instant::now(), every)),
        }
    }

    /// Whether an event of the extension says that the display started to show another frame than the last one drawn.
    fn is_ready(&self, event: &[u8]) -> bool {
        const COMPLETE: u16 = 1;
        const ASKED: u8 = 1;
        u16_at(event, 8) == COMPLETE && u8_at(event, 10) == ASKED && u32_at(event, 20) == self.frame
    }
}

/// When the frame may come that follows one that begins `now`, with a frame `every` so often. `was` is when the one
/// that begins might have come: from there on, or from now after a rest.
fn next_by_the_clock(was: Option<Instant>, now: Instant, every: Duration) -> Instant {
    was.filter(|&was| now < was + every).unwrap_or(now) + every
}

/// A number of 64 bits, as two of 32 in the order of this computer.
fn wide(number: u64) -> [u32; 2] {
    let bytes = number.to_ne_bytes();
    let [a, b, c, d, e, f, g, h] = bytes;
    [u32::from_ne_bytes([a, b, c, d]), u32::from_ne_bytes([e, f, g, h])]
}

/// The pixels of an icon as window managers take them: its sides, then a number for each pixel, the alpha highest.
fn icon(icon: &WindowIcon) -> Vec<u32> {
    let (width, height) = icon.size();
    let pixels = icon.rgba().as_chunks().0.iter().map(|&[r, g, b, a]| u32::from_be_bytes([a, r, g, b]));
    [width, height].into_iter().chain(pixels).collect()
}

impl State {
    /// Tells the window manager of the window what `options` ask for.
    fn describe(&mut self, options: &WindowOptions) {
        let (window, atoms, scale) = (self.window, self.atoms, self.scale);
        let wire = &mut self.wire;
        let program = program();
        change_property(wire, window, atoms.net_name, atoms.utf8, 8, options.title.as_bytes());
        change_property(wire, window, WM_NAME, atoms.utf8, 8, options.title.as_bytes());
        change_property(wire, window, WM_CLASS, TEXT, 8, format!("{program}\0{program}\0").as_bytes());
        set_numbers(wire, window, atoms.wm_protocols, ATOM, &[atoms.wm_delete, atoms.ping]);
        // A manager ends a program that does not answer by its number, which holds on its computer.
        set_numbers(wire, window, atoms.net_pid, CARDINAL, &[std::process::id()]);
        let computer = std::fs::read("/proc/sys/kernel/hostname").unwrap_or_default();
        change_property(wire, window, CLIENT_MACHINE, TEXT, 8, computer.trim_ascii());
        // It takes the keyboard when it is given to it.
        const TAKES_KEYS: u32 = 1;
        set_numbers(wire, window, HINTS, HINTS, &[TAKES_KEYS, 1, 0, 0, 0, 0, 0, 0, 0]);
        if let Some((width, height)) = options.min_size {
            const LEAST: u32 = 1 << 4;
            let mut hints = [0; 18];
            let pixels = |side: f64| (side * scale).round() as u32;
            (hints[0], hints[5], hints[6]) = (LEAST, pixels(width), pixels(height));
            set_numbers(wire, window, NORMAL_HINTS, SIZE_HINTS_TYPE, &hints);
        }
        if !options.decorations {
            const HAS_DECORATIONS: u32 = 1 << 1;
            set_numbers(wire, window, atoms.motif_hints, atoms.motif_hints, &[HAS_DECORATIONS, 0, 0, 0, 0]);
        }
        if let Some(own) = &options.icon {
            let numbers = icon(own);
            if numbers.len() * 4 + 64 < wire.setup.longest {
                set_numbers(wire, window, atoms.net_icon, CARDINAL, &numbers);
            }
        }
        if !options.activate {
            // The time zero: the user did nothing for this window.
            set_numbers(wire, window, atoms.user_time, CARDINAL, &[0]);
        }
        let whole = (self.wire.setup.size.0.into(), self.wire.setup.size.1.into());
        let (width, height) = self.screens.at((0, 0)).map_or(whole, |screen| screen.size);
        let is_too_large =
            options.fit_screen && !has_room(options, (f64::from(width) / scale, f64::from(height) / scale));
        if options.maximized || is_too_large {
            set_numbers(&mut self.wire, window, atoms.net_state, ATOM, &[atoms.wide, atoms.tall]);
        }
        data::accept_drags(&mut self.wire, window, &atoms);
    }

    /// Reads the layouts of the keyboard and which of its keys are held.
    #[allow(unsafe_code)]
    fn read_layouts(&mut self) -> io::Result<()> {
        const GET_STATE: u8 = 4;
        const CORE_KEYBOARD: u16 = 0x100;
        let library = self.library.clone();
        self.keyboard.set(|xkb| {
            // SAFETY: the connection is alive as long as `library`.
            let read = unsafe { xkb.of_x11(library.raw()) };
            // Without the library that reads them it is a keyboard of the US.
            read.or_else(|| xkb.named(""))
        });
        let Some(keys) = self.keys else { return Ok(()) };
        if let Some(answer) = self.wire.ask(Request::new(keys.major, GET_STATE).u16(CORE_KEYBOARD).u16(0))? {
            let [depressed, latched, locked] = [9, 10, 11].map(|at| u8_at(&answer, at).into());
            let layouts = [i16_at(&answer, 14) as u32, i16_at(&answer, 16) as u32, u8_at(&answer, 13).into()];
            self.hold(Held { depressed, latched, locked, layouts });
        }
        Ok(())
    }

    fn hold(&mut self, held: Held) {
        self.held = held;
        let held = self.keyboard.hold(held);
        self.events.extend(self.has_focus.then_some(Event::Held(held)));
    }

    /// Finds where the window is, and with that its display.
    fn find_middle(&mut self) -> io::Result<()> {
        let root = self.wire.setup.root;
        let (x, y) = (self.size.0 / 2, self.size.1 / 2);
        let ask = Request::new(TRANSLATE, 0).u32(self.window).u32(root).i16(x as i16).i16(y as i16);
        if let Some(answer) = self.wire.ask(ask)? {
            self.middle = (i16_at(&answer, 12).into(), i16_at(&answer, 14).into());
        }
        Ok(())
    }

    fn rate(&self) -> Option<f32> {
        self.screens.at(self.middle)?.rate
    }

    fn show_shape(&mut self, shape: Shape) {
        const CURSOR: u32 = 1 << 14;
        self.shape = shape;
        let shape = self.shape_outside().unwrap_or(shape);
        let number = self.cursors.number(&mut self.wire, shape, self.scale);
        self.wire.send(Request::new(CHANGE_WINDOW, 0).u32(self.window).u32(CURSOR).u32(number));
    }

    /// Sends the window manager a message about the window.
    fn tell_the_manager(&mut self, kind: u32, numbers: [u32; 5]) {
        let event = message(self.window, kind, numbers);
        self.wire.send(Request::new(SEND_EVENT, 0).u32(self.wire.setup.root).u32(TO_THE_MANAGER).bytes(&event));
    }

    /// Lets the window manager move or resize the window with the pointer, whose button is down.
    fn give_pointer(&mut self, direction: u32) {
        const MAIN_BUTTON: u32 = 1;
        const BY_THE_PROGRAM: u32 = 1;
        let place = self.pointer.as_ref().map_or(self.place, |pointer| pointer.place);
        // The press has the pointer until then.
        if let Some(pointer) = &self.pointer {
            pointer.let_go(&mut self.wire);
        }
        self.wire.send(Request::new(UNGRAB_POINTER, 0).u32(0));
        let (x, y) = (place.root.0 as u32, place.root.1 as u32);
        self.tell_the_manager(self.atoms.move_resize, [x, y, direction, MAIN_BUTTON, BY_THE_PROGRAM]);
    }

    fn page(&self) -> Page {
        Page { width: self.size.0, height: self.size.1, scale: self.scale, maximized: self.maximized }
    }

    /// Takes an event of the server.
    fn hear(&mut self, event: &[u8]) -> io::Result<()> {
        const KEY_PRESS: u8 = 2;
        const FOCUS_IN: u8 = 9;
        const FOCUS_OUT: u8 = 10;
        const EXPOSE: u8 = 12;
        const UNMAP: u8 = 18;
        const MAP: u8 = 19;
        const CONFIGURE: u8 = 22;
        const PROPERTY: u8 = 28;
        const SELECTION_CLEAR: u8 = 29;
        const SELECTION_REQUEST: u8 = 30;
        const SELECTION_NOTIFY: u8 = 31;
        const CLIENT_MESSAGE: u8 = 33;
        const OF_AN_EXTENSION: u8 = 35;
        let kind = u8_at(event, 0) & 0x7f;
        match kind {
            KEY_PRESS => {
                self.time = u32_at(event, 4);
                let press = self.keyboard.press(u8_at(event, 1).into());
                if self.is_dragging_out() && press.as_ref().is_some_and(|press| press.key == KeyName::Named("escape")) {
                    self.cancel_drag_out();
                } else {
                    self.events.extend(press.map(Event::Key));
                }
            }
            4..=8 if self.pointer.is_none() => {
                let did = pointer::hear_core(event, &mut self.place);
                self.time = self.place.time;
                self.point(did)?;
            }
            FOCUS_IN | FOCUS_OUT => {
                /// A grab of the keyboard, as a shortcut of the desktop starts one, and focus that is only passed on.
                const GRABS: std::ops::RangeInclusive<u8> = 1..=2;
                const PASSED: [u8; 2] = [2, 5];
                if !GRABS.contains(&u8_at(event, 8)) && !PASSED.contains(&u8_at(event, 1)) {
                    self.focus(kind == FOCUS_IN);
                }
            }
            EXPOSE if u16_at(event, 16) == 0 => self.events.push_back(Event::Redraw),
            UNMAP => self.events.push_back(Event::Visible(false)),
            MAP => self.events.push_back(Event::Visible(true)),
            CONFIGURE => {
                let size = (u16_at(event, 20).into(), u16_at(event, 22).into());
                if std::mem::replace(&mut self.size, size) != size {
                    self.events.push_back(Event::Resized);
                }
                let rate = self.rate();
                self.find_middle()?;
                if self.rate() != rate {
                    self.events.push_back(Event::Display);
                }
            }
            PROPERTY => self.hear_property(event)?,
            SELECTION_CLEAR => self.lose_clipboard(event),
            SELECTION_REQUEST => self.give(event),
            SELECTION_NOTIFY => self.hear_files(event)?,
            CLIENT_MESSAGE => {
                let (kind, numbers) = (u32_at(event, 8), data::numbers(event));
                if kind != self.atoms.wm_protocols {
                    self.hear_drag(kind, numbers)?;
                } else if numbers[0] == self.atoms.wm_delete {
                    self.events.push_back(Event::Close);
                } else if numbers[0] == self.atoms.ping {
                    // The manager takes the same message as the answer when it comes to the desktop.
                    let root = self.wire.setup.root;
                    let answer = message(root, kind, numbers);
                    self.wire.send(Request::new(SEND_EVENT, 0).u32(root).u32(TO_THE_MANAGER).bytes(&answer));
                }
            }
            OF_AN_EXTENSION => {
                let major = u8_at(event, 1);
                if let Some(pointer) = self.pointer.as_mut().filter(|pointer| pointer.extension.major == major) {
                    let did = pointer.hear(&mut self.wire, self.window, event)?;
                    self.time = pointer.place.time;
                    self.point(did)?;
                } else if self.pace.present.is_some_and(|own| own.major == major) && self.pace.is_ready(event) {
                    self.events.push_back(Event::Ready);
                }
            }
            _ if self.keys.is_some_and(|keys| keys.events == kind) => self.hear_keyboard(event)?,
            _ if self.screens.extension.is_some_and(|own| (own.events..own.events + 2).contains(&kind)) => {
                self.screens.find(&mut self.wire)?;
                self.events.push_back(Event::Display);
            }
            _ => {}
        }
        Ok(())
    }

    /// Takes what the pointer did.
    fn point(&mut self, did: Vec<Did>) -> io::Result<()> {
        for did in &did {
            match did {
                Did::Entered | Did::Pressed => self.is_away = false,
                Did::Left => self.is_away = true,
                _ => {}
            }
        }
        if self.is_dragging_out() {
            return self.point_files(&did);
        }
        let (scale, is_away) = (self.scale, self.is_away);
        let (width, height) = (f64::from(self.size.0), f64::from(self.size.1));
        self.events.extend(did.into_iter().filter_map(|did| match did {
            // It is over another window that covers a part of this one, which is no place of the page.
            Did::Moved(x, y) if is_away && (0. ..width).contains(&x) && (0. ..height).contains(&y) => None,
            Did::Moved(x, y) => Some(Event::Moved(points((x, y), scale))),
            Did::Entered => None,
            Did::Left => Some(Event::Left),
            Did::Pressed => Some(Event::Button(true)),
            Did::Released => Some(Event::Button(false)),
            Did::Other(button) => Some(Event::Other(button)),
            Did::Wheel(wheel) => Some(Event::Wheel(wheel)),
        }));
        Ok(())
    }

    fn focus(&mut self, has: bool) {
        if std::mem::replace(&mut self.has_focus, has) == has {
            return;
        }
        self.keyboard.leave();
        let held = if has { self.keyboard.hold(self.held) } else { self.keyboard.held() };
        self.events.extend([Event::Held(held), Event::Focus(has)]);
    }

    fn hear_keyboard(&mut self, event: &[u8]) -> io::Result<()> {
        const NEW_KEYBOARD: u8 = 0;
        const NEW_LAYOUTS: u8 = 1;
        const HELD: u8 = 2;
        match u8_at(event, 1) {
            HELD => {
                let [depressed, latched, locked] = [10, 11, 12].map(|at| u8_at(event, at).into());
                let layouts = [i16_at(event, 14) as u32, i16_at(event, 16) as u32, u8_at(event, 18).into()];
                self.hold(Held { depressed, latched, locked, layouts });
            }
            NEW_KEYBOARD | NEW_LAYOUTS => self.read_layouts()?,
            _ => {}
        }
        Ok(())
    }

    /// A property of the window or of the desktop is another one now.
    fn hear_property(&mut self, event: &[u8]) -> io::Result<()> {
        let (window, name) = (u32_at(event, 4), u32_at(event, 8));
        if window == self.wire.setup.root {
            if name == RESOURCES {
                let scale = resources(&mut self.wire)?;
                if std::mem::replace(&mut self.scale, scale) != scale {
                    self.cursors.forget(&mut self.wire);
                    self.show_shape(self.shape);
                    self.events.push_back(Event::Resized);
                }
            }
        } else if window != self.window {
            self.give_more(event);
        } else if name == self.atoms.net_state {
            let list = get_property(&mut self.wire, window, name, false)?;
            let states: Vec<u32> = list.map_or(Vec::new(), |(_, list)| u32s(&list).collect());
            let is = |state| states.contains(&state);
            let maximized = is(self.atoms.wide) && is(self.atoms.tall) || is(self.atoms.fullscreen);
            if std::mem::replace(&mut self.maximized, maximized) != maximized {
                self.events.push_back(Event::Resized);
            }
            self.events.push_back(Event::Visible(!is(self.atoms.hidden)));
        }
        Ok(())
    }

    /// Takes the events that came, until one is for the page.
    fn next(&mut self) -> io::Result<Option<Event>> {
        loop {
            if let Some(event) = self.events.pop_front() {
                return Ok(Some(event));
            }
            match self.wire.next() {
                Some(event) => self.hear(&event)?,
                // Of many moves only the last one is followed.
                None if self.follow_files()? => {}
                None => break,
            }
        }
        if self.pace.at.is_some_and(|at| at <= Instant::now()) {
            self.pace.was = self.pace.at.take();
            return Ok(Some(Event::Ready));
        }
        Ok(None)
    }
}

impl Drop for State {
    fn drop(&mut self) {
        self.wire.send(Request::new(DESTROY_WINDOW, 0).u32(self.window));
        let _ = self.wire.flush();
    }
}

/// The time of the server at which a click made `token`, as the specification of startup notifications writes it.
fn time_of(token: &str) -> Option<u32> {
    token.rsplit_once("_TIME").and_then(|(_, time)| time.parse().ok())
}

/// The direction of an edge as `_NET_WM_MOVERESIZE` counts them.
fn number_of(edge: Edge) -> u32 {
    match edge {
        Edge::TopLeft => 0,
        Edge::Top => 1,
        Edge::TopRight => 2,
        Edge::Right => 3,
        Edge::BottomRight => 4,
        Edge::Bottom => 5,
        Edge::BottomLeft => 6,
        Edge::Left => 7,
    }
}

impl Host for Window {
    #[allow(unsafe_code)]
    fn renderer(&self) -> io::Result<Renderer> {
        let state = self.state.borrow();
        let window = vulkan::Window::X11 { connection: state.library.raw(), window: state.window };
        // SAFETY: the loop drops the renderer before this window, which holds the connection. Nothing else draws into
        // the window. It was made before the greeting of the connection ended, so the server knows it.
        unsafe { Renderer::for_window(window) }
    }

    fn page(&self) -> Page {
        self.state.borrow().page()
    }

    fn place(&self) -> access::Place {
        let state = self.state.borrow();
        let [x, y] = [(state.middle.0, state.size.0), (state.middle.1, state.size.1)]
            .map(|(middle, side)| f64::from(middle) - f64::from(side / 2));
        access::Place { x, y, unit: state.scale }
    }

    fn wait(&self, others: &[RawFd], until: Wait) -> io::Result<()> {
        let mut state = self.state.borrow_mut();
        state.wire.flush()?;
        if !state.events.is_empty() {
            return Ok(());
        }
        if let Some(event) = state.wire.next() {
            return state.hear(&event);
        }
        let until = until.sooner(state.pace.at.map_or(Wait::Forever, Wait::Until));
        if poll::poll(state.wire.stream().as_raw_fd(), false, others, until)? {
            state.wire.read()?;
        }
        Ok(())
    }

    fn hears(&self) -> (Vec<RawFd>, Wait) {
        let state = &mut *self.state.borrow_mut();
        let waits = !state.events.is_empty() || state.wire.has_next();
        let until = if waits { Wait::Not } else { state.pace.at.map_or(Wait::Forever, Wait::Until) };
        (vec![state.wire.stream().as_raw_fd()], until)
    }

    fn next(&self) -> Option<Event> {
        // An error ends the connection, which the next wait says.
        self.state.borrow_mut().next().ok().flatten()
    }

    fn frame(&self) {
        let state = &mut *self.state.borrow_mut();
        let every = state.rate().map_or(TICK, |rate| Duration::from_secs_f32(1. / rate.max(1.)));
        state.pace.frame(&mut state.wire, state.window, every);
        // An error ends the connection, which the next wait says.
        let _ = state.wire.flush();
    }

    fn drawn(&self) {}

    fn refresh_rate(&self) -> Option<f32> {
        self.state.borrow().rate()
    }

    fn has_edges(&self) -> bool {
        self.state.borrow().has_edges
    }

    fn move_by_pointer(&self) {
        const MOVE: u32 = 8;
        self.state.borrow_mut().give_pointer(MOVE);
    }

    fn resize_by_pointer(&self, edge: Edge) {
        self.state.borrow_mut().give_pointer(number_of(edge));
    }

    fn minimize(&self) {
        const ICONIC: u32 = 3;
        let mut state = self.state.borrow_mut();
        let kind = state.atoms.wm_change_state;
        state.tell_the_manager(kind, [ICONIC, 0, 0, 0, 0]);
    }

    fn toggle_maximize(&self) {
        const TOGGLE: u32 = 2;
        const BY_THE_PROGRAM: u32 = 1;
        let mut state = self.state.borrow_mut();
        let Atoms { net_state, wide, tall, .. } = state.atoms;
        state.tell_the_manager(net_state, [TOGGLE, wide, tall, BY_THE_PROGRAM, 0]);
    }

    fn to_front(&self, token: Option<String>) {
        const BY_THE_PROGRAM: u32 = 1;
        let mut state = self.state.borrow_mut();
        let (kind, last) = (state.atoms.active_window, state.time);
        let time = token.as_deref().and_then(time_of).unwrap_or(last);
        state.tell_the_manager(kind, [BY_THE_PROGRAM, time, 0, 0, 0]);
    }

    fn show_shape(&self, shape: Shape) {
        self.state.borrow_mut().show_shape(shape);
    }

    fn show_caret(&self, _caret: Option<Caret>) {}

    fn stop_composing(&self) {}

    fn name(&self) -> String {
        format!("x11:{:x}", self.state.borrow().window)
    }

    fn drag_out(&self, files: Vec<PathBuf>) {
        self.state.borrow_mut().drag_out(files);
    }

    fn clipboard(&self) -> Box<dyn Clipboard> {
        Box::new(data::Pasteboard(self.state.clone()))
    }
}

#[cfg(test)]
mod tests;
