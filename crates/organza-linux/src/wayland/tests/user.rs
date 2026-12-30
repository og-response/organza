//! Whoever is at the other side of the compositor: a pointer, a keyboard and an input method that are no devices, over
//! the protocols that Sway has for them, and the programs that ask it what it shows.

use std::process::{Child, Command, Stdio};

use super::super::protocol::{self as p, Kind};
use super::super::{Arg, Connection, Globals, Proxy};
use crate::sys::memory;
use crate::sys::wayland::{Interface, interface, plain, with};

static POINTER_MANAGER: Interface = interface(
    Kind::Test,
    c"zwlr_virtual_pointer_manager_v1",
    1,
    &[with(c"create_virtual_pointer", c"?on", &[Some(&p::SEAT), Some(&POINTER)]), plain(c"destroy", c"")],
    &[],
);

static POINTER: Interface = interface(
    Kind::Test,
    c"zwlr_virtual_pointer_v1",
    1,
    &[
        plain(c"motion", c"uff"),
        plain(c"motion_absolute", c"uuuuu"),
        plain(c"button", c"uuu"),
        plain(c"axis", c"uuf"),
        plain(c"frame", c""),
        plain(c"axis_source", c"u"),
        plain(c"axis_stop", c"uu"),
        plain(c"axis_discrete", c"uufi"),
        plain(c"destroy", c""),
    ],
    &[],
);

static KEYBOARD_MANAGER: Interface = interface(
    Kind::Test,
    c"zwp_virtual_keyboard_manager_v1",
    1,
    &[with(c"create_virtual_keyboard", c"on", &[Some(&p::SEAT), Some(&KEYBOARD)])],
    &[],
);

static KEYBOARD: Interface = interface(
    Kind::Test,
    c"zwp_virtual_keyboard_v1",
    1,
    &[plain(c"keymap", c"uhu"), plain(c"key", c"uuu"), plain(c"modifiers", c"uuuu"), plain(c"destroy", c"")],
    &[],
);

static METHOD_MANAGER: Interface = interface(
    Kind::Test,
    c"zwp_input_method_manager_v2",
    1,
    &[with(c"get_input_method", c"on", &[Some(&p::SEAT), Some(&METHOD)]), plain(c"destroy", c"")],
    &[],
);

static METHOD: Interface = interface(
    Kind::Test,
    c"zwp_input_method_v2",
    1,
    &[
        plain(c"commit_string", c"s"),
        plain(c"set_preedit_string", c"sii"),
        plain(c"delete_surrounding_text", c"uu"),
        plain(c"commit", c"u"),
    ],
    &[
        plain(c"activate", c""),
        plain(c"deactivate", c""),
        plain(c"surrounding_text", c"suu"),
        plain(c"text_change_cause", c"u"),
        plain(c"content_type", c"uu"),
        plain(c"done", c""),
        plain(c"unavailable", c""),
    ],
);

/// The size of the desktop that the tests run on.
const DESKTOP: (u32, u32) = (1280, 800);

/// Keys as the kernel counts them.
pub const SHIFT: u32 = 42;
pub const CONTROL: u32 = 29;
pub const A: u32 = 30;
pub const C: u32 = 46;
pub const V: u32 = 47;

/// The layouts of the keyboard: of the US and of Russia.
const LAYOUTS: &str = "xkb_keymap {
    xkb_keycodes { include \"evdev\" };
    xkb_types { include \"complete\" };
    xkb_compat { include \"complete\" };
    xkb_symbols { include \"pc+us+ru:2+inet(evdev)\" };
};\0";

pub struct User {
    connection: &'static Connection,
    seat: Proxy,
    globals: Globals,
    pointer: Proxy,
    keyboard: Proxy,
    time: u32,
}

/// An input method, and how often it was told something.
pub struct Method {
    proxy: Proxy,
    pub is_active: bool,
    /// The hints for the text and its purpose.
    pub content: (u32, u32),
    told: u32,
}

impl User {
    pub fn new() -> User {
        let connection = Connection::open().expect("a compositor");
        let globals = Globals::of(connection).unwrap();
        let seat = globals.one(&p::SEAT).expect("a seat");
        let maker = |interface| globals.one(interface).expect("a compositor for tests");
        let pointer = maker(&POINTER_MANAGER).make(0, &[Arg::Object(&seat), Arg::New]);
        let keyboard = maker(&KEYBOARD_MANAGER).make(0, &[Arg::Object(&seat), Arg::New]);
        let layouts = memory::shared(LAYOUTS.as_bytes()).unwrap();
        let length = Arg::Uint(LAYOUTS.len() as u32);
        keyboard.send(0, &[Arg::Uint(1), Arg::File(std::os::fd::AsFd::as_fd(&layouts)), length]);
        connection.roundtrip().unwrap();
        User { connection, seat, globals, pointer, keyboard, time: 0 }
    }

    fn time(&mut self) -> Arg<'static> {
        self.time += 10;
        Arg::Uint(self.time)
    }

    /// Sends what was asked, and waits until the compositor has done it.
    fn done(&self) {
        self.connection.roundtrip().unwrap();
    }

    pub fn move_to(&mut self, (x, y): (f32, f32)) {
        let time = self.time();
        let place = [x as u32, y as u32, DESKTOP.0, DESKTOP.1].map(Arg::Uint);
        self.pointer.send(1, &[time, place[0], place[1], place[2], place[3]]);
        self.pointer.send(4, &[]);
        self.done();
    }

    pub fn button(&mut self, is_down: bool) {
        const MAIN: u32 = 0x110;
        let time = self.time();
        self.pointer.send(2, &[time, Arg::Uint(MAIN), Arg::Uint(is_down.into())]);
        self.pointer.send(4, &[]);
        self.done();
    }

    pub fn click(&mut self, place: (f32, f32)) {
        self.move_to(place);
        self.button(true);
        self.button(false);
    }

    /// Turns the wheel down by some steps.
    pub fn turn_wheel(&mut self, steps: i32) {
        const DOWN: Arg<'static> = Arg::Uint(0);
        let time = self.time();
        self.pointer.send(5, &[Arg::Uint(0)]);
        self.pointer.send(7, &[time, DOWN, Arg::Fixed(15. * f64::from(steps)), Arg::Int(steps)]);
        self.pointer.send(4, &[]);
        self.done();
    }

    /// Presses a key with others held, and lets all go. `layout` is the number of the layout.
    pub fn press(&mut self, held: &[u32], key: u32, layout: u32) {
        let mask = held.iter().fold(0, |mask, &key| mask | if key == SHIFT { 1 } else { 4 });
        let modifiers = |mask| [mask, 0, 0, layout].map(Arg::Uint);
        self.keyboard.send(2, &modifiers(mask));
        for state in [1, 0] {
            let time = self.time();
            self.keyboard.send(1, &[time, Arg::Uint(key), Arg::Uint(state)]);
        }
        self.keyboard.send(2, &modifiers(0));
        self.done();
    }

    /// Becomes the input method of the session.
    pub fn method(&self) -> Method {
        let manager = self.globals.one(&METHOD_MANAGER).expect("a compositor with input methods");
        let proxy = manager.make(0, &[Arg::Object(&self.seat), Arg::New]);
        self.done();
        Method { proxy, is_active: false, content: (0, 0), told: 0 }
    }

    /// Lets the input method hear what the compositor said.
    pub fn hear(&self, method: &mut Method) {
        self.done();
        while let Some(said) = self.connection.next() {
            if said.from == method.proxy.id() {
                match said.code {
                    0 => method.is_active = true,
                    1 => method.is_active = false,
                    4 => method.content = (said.uint(0), said.uint(1)),
                    5 => method.told += 1,
                    _ => {}
                }
            }
        }
    }

    /// Shows a text that is composed, with the caret at its end.
    pub fn compose(&self, method: &Method, text: &str) {
        let end = Arg::Int(text.len() as i32);
        method.proxy.send(1, &[Arg::Text(text), end, end]);
        method.proxy.send(3, &[Arg::Uint(method.told)]);
        self.done();
    }

    /// Types a text.
    pub fn commit(&self, method: &Method, text: &str) {
        method.proxy.send(0, &[Arg::Text(text)]);
        method.proxy.send(3, &[Arg::Uint(method.told)]);
        self.done();
    }
}

impl Drop for User {
    /// Takes the pointer to the last corner of the desktop, where it covers nothing that a later test looks at.
    fn drop(&mut self) {
        let corner = [DESKTOP.0 - 1, DESKTOP.1 - 1, DESKTOP.0, DESKTOP.1].map(Arg::Uint);
        let time = self.time();
        self.pointer.send(1, &[time, corner[0], corner[1], corner[2], corner[3]]);
        self.pointer.send(4, &[]);
        if let Err(error) = self.connection.roundtrip() {
            eprintln!("the pointer stays where it is: {error}");
        }
    }
}

/// Has Sway do something.
pub fn sway(command: &str) -> String {
    let output = Command::new("swaymsg").args(command.split(' ')).output().expect("swaymsg");
    assert!(output.status.success(), "{command}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

/// The pixel of the desktop at a place, as red, green and blue.
pub fn pixel((x, y): (f32, f32)) -> u32 {
    let place = format!("{},{} 1x1", x as i32, y as i32);
    let output = Command::new("grim").args(["-g", &place, "-t", "ppm", "-"]).output().expect("grim");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    // Three lines, and then the pixels.
    let pixels = output.stdout.splitn(4, |&byte| byte == b'\n').nth(3).expect("a picture");
    u32::from_be_bytes([0, pixels[0], pixels[1], pixels[2]])
}

/// Copies a text as another program does.
pub fn copy(text: &str, form: &str) {
    use std::io::Write;
    let mut child = Command::new("wl-copy")
        .args(["--type", form])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("wl-copy");
    child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
}

/// Pastes as another program does, which writes to the file of its output.
pub fn paste(to: std::fs::File, form: &str) -> Child {
    Command::new("wl-paste").args(["--no-newline", "--type", form]).stdout(to).spawn().expect("wl-paste")
}
