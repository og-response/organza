//! A real window on a real server gets what a user, a window manager and other programs do, which is a second
//! connection here. They need a display of their own, such as that of Xvfb:
//!
//! ```sh
//! xvfb-run -a cargo test -p organza-linux x11 -- --ignored --test-threads=1
//! ```

use std::path::PathBuf;
use std::thread;

use organza::WindowOptions;

use super::*;
use crate::copied::Copied;
use crate::window::testing::{self, Stage, options};

const CONFIGURE_WINDOW: u8 = 12;
const UNMAP_WINDOW: u8 = 10;
const SET_FOCUS: u8 = 42;
const GET_IMAGE: u8 = 73;
const CONVERT_SELECTION: u8 = 24;
const SET_OWNER: u8 = 22;

const PRESS: u8 = 4;
const CLIENT_MESSAGE: u8 = 33;
const SELECTION_NOTIFY: u8 = 31;
const SELECTION_REQUEST: u8 = 30;
const PROPERTY_NOTIFY: u8 = 28;

/// Keys by their numbers.
const SHIFT: u8 = 50;
const CONTROL: u8 = 37;
const A: u8 = 38;
const C: u8 = 54;
const V: u8 = 55;
const LEFT: u8 = 113;

#[test]
fn the_time_a_frame_takes_to_draw_does_not_slow_the_clock() {
    let ms = Duration::from_millis;
    let start = Instant::now();
    // Each frame begins a little after it might, since the loop sleeps and draws.
    let (mut was, mut now) = (None, start);
    for n in 1..=100 {
        let at = next_by_the_clock(was, now, ms(16));
        assert_eq!(at, start + ms(16) * n);
        (was, now) = (Some(at), at + ms(u64::from(n) % 12));
    }
    // After a rest the clock starts anew, and gives no frame to make up for the ones not drawn.
    let later = start + ms(5000);
    assert_eq!(next_by_the_clock(Some(start), later, ms(16)), later + ms(16));
}

/// Whoever is at the other side of the server: the user, the manager of windows, or another program.
struct Other {
    wire: Wire,
    test: Extension,
    atoms: Atoms,
    /// A window of its own, which selections go through.
    window: u32,
}

impl Other {
    fn new() -> Other {
        let mut wire = server::connect().expect("a server");
        let test = wire.extension("XTEST").unwrap().expect("a server for tests");
        let atoms = Atoms::new(&mut wire).unwrap();
        let window = wire.new_id();
        create(&mut wire, window, (1, 1), PROPERTIES);
        wire.flush().unwrap();
        Other { wire, test, atoms, window }
    }

    /// Does what a user does with a device: `kind` is that of the event.
    fn fake(&mut self, kind: u8, detail: u8, (x, y): (i16, i16)) {
        const FAKE_INPUT: u8 = 2;
        let request = Request::new(self.test.major, FAKE_INPUT).u8(kind).u8(detail).u16(0).u32(0).u32(0).u32s(&[0, 0]);
        self.wire.send(request.i16(x).i16(y).u32s(&[0, 0]));
        self.wire.flush().unwrap();
    }

    fn move_to(&mut self, (x, y): (f32, f32)) {
        const MOTION: u8 = 6;
        self.fake(MOTION, 0, (x as i16, y as i16));
    }

    fn button(&mut self, button: u8) {
        self.fake(PRESS, button, (0, 0));
        self.fake(PRESS + 1, button, (0, 0));
    }

    fn click(&mut self, place: (f32, f32)) {
        self.move_to(place);
        self.button(1);
    }

    /// Presses a key with others held, and lets all go.
    fn press(&mut self, held: &[u8], key: u8) {
        const PRESS: u8 = 2;
        const RELEASE: u8 = 3;
        for &key in held.iter().chain([&key]) {
            self.fake(PRESS, key, (0, 0));
        }
        for &key in [&key].into_iter().chain(held.iter().rev()) {
            self.fake(RELEASE, key, (0, 0));
        }
    }

    fn focus(&mut self, window: u32) {
        self.wire.send(Request::new(SET_FOCUS, 0).u32(window).u32(0));
        self.wire.flush().unwrap();
    }

    /// The pixel of `window` at a place, as red, green and blue.
    fn pixel(&mut self, window: u32, (x, y): (f32, f32)) -> Option<u32> {
        const WHOLE_PIXELS: u8 = 2;
        let ask = Request::new(GET_IMAGE, WHOLE_PIXELS).u32(window).i16(x as i16).i16(y as i16).u16(1).u16(1);
        let image = self.wire.ask(ask.u32(u32::MAX)).unwrap()?;
        Some(u32_at(&image, 32) & 0xff_ffff)
    }

    fn property(&mut self, window: u32, name: u32) -> Vec<u8> {
        get_property(&mut self.wire, window, name, false).unwrap().unwrap_or_default().1
    }

    /// Waits for an event of `kind` while the window goes on.
    #[track_caller]
    fn event(&mut self, stage: &mut Stage, kind: u8) -> Vec<u8> {
        let mut found = None;
        stage.run_until(&format!("event {kind}"), |_| {
            // An answer brings the events before it.
            self.wire.ask(Request::new(SET_FOCUS + 1, 0)).unwrap();
            while let Some(event) = self.wire.next() {
                if u8_at(&event, 0) & 0x7f == kind {
                    found = Some(event);
                    return true;
                }
            }
            false
        });
        found.unwrap()
    }

    /// A message for the manager of windows, which this is.
    #[track_caller]
    fn message(&mut self, stage: &mut Stage, kind: u32) -> [u32; 5] {
        loop {
            let event = self.event(stage, CLIENT_MESSAGE);
            if u32_at(&event, 8) == kind {
                return data::numbers(&event);
            }
        }
    }

    fn send(&mut self, window: u32, event: [u8; 32]) {
        self.wire.send(Request::new(SEND_EVENT, 0).u32(window).u32(0).bytes(&event));
        self.wire.flush().unwrap();
    }

    /// Hears what windows ask of the manager. They are shown only if it does so.
    fn manage(&mut self) {
        const EVENTS: u32 = 1 << 11;
        let root = self.wire.setup.root;
        self.wire.send(Request::new(CHANGE_WINDOW, 0).u32(root).u32(EVENTS).u32(1 << 19));
        self.wire.flush().unwrap();
    }

    /// Asks for the clipboard as a text, and gives what comes.
    fn paste(&mut self, stage: &mut Stage, form: u32) -> String {
        self.paste_from(stage, self.atoms.clipboard, form)
    }

    fn paste_from(&mut self, stage: &mut Stage, selection: u32, form: u32) -> String {
        let (window, name) = (self.window, self.atoms.organza);
        let ask = Request::new(CONVERT_SELECTION, 0).u32(window).u32(selection).u32(form);
        self.wire.send(ask.u32(name).u32(0));
        let answer = self.event(stage, SELECTION_NOTIFY);
        assert_eq!(u32_at(&answer, 20), name, "the window gives its text");
        let (kind, mut text) = get_property(&mut self.wire, window, name, true).unwrap().unwrap();
        if kind == self.atoms.incr {
            text.clear();
            loop {
                self.event(stage, PROPERTY_NOTIFY);
                match get_property(&mut self.wire, window, name, true).unwrap() {
                    Some((_, part)) if part.is_empty() => break,
                    Some((_, part)) => text.extend(part),
                    None => {}
                }
            }
        }
        String::from_utf8(text).unwrap()
    }

    /// Has the clipboard, and gives it on a thread until it was asked for as `form`. The text goes in parts of `part`.
    fn give(mut self, text: String, form: u32, part: usize) -> thread::JoinHandle<()> {
        self.wire.send(Request::new(SET_OWNER, 0).u32(self.window).u32(self.atoms.clipboard).u32(0));
        self.wire.ask(Request::new(SET_FOCUS + 1, 0)).unwrap();
        thread::spawn(move || {
            let next = |wire: &mut Wire, kind: u8| {
                loop {
                    match wire.next() {
                        Some(event) if u8_at(&event, 0) & 0x7f == kind => return event,
                        Some(_) => {}
                        None => wire.read().unwrap(),
                    }
                }
            };
            let wire = &mut self.wire;
            let asked = next(wire, SELECTION_REQUEST);
            let [time, window, selection, target, property] = [4, 12, 16, 20, 24].map(|at| u32_at(&asked, at));
            assert_eq!(target, form);
            let is_long = text.len() > part;
            if is_long {
                const EVENTS: u32 = 1 << 11;
                wire.send(Request::new(CHANGE_WINDOW, 0).u32(window).u32(EVENTS).u32(PROPERTIES));
                set_numbers(wire, window, property, self.atoms.incr, &[text.len() as u32]);
            } else {
                change_property(wire, window, property, target, 8, text.as_bytes());
            }
            let mut answer = [0; 32];
            answer[0] = SELECTION_NOTIFY;
            for (to, number) in
                answer[4..].as_chunks_mut().0.iter_mut().zip([time, window, selection, target, property])
            {
                *to = number.to_ne_bytes();
            }
            wire.send(Request::new(SEND_EVENT, 0).u32(window).u32(0).bytes(&answer));
            // The server drops what it has not read of a program that has gone, so this waits for its answer.
            wire.ask(Request::new(SET_FOCUS + 1, 0)).unwrap();
            let mut parts = text.as_bytes().chunks(part).chain([&[][..]]);
            if !is_long {
                return;
            }
            loop {
                let event = next(wire, PROPERTY_NOTIFY);
                if u32_at(&event, 4) == window && u32_at(&event, 8) == property && event[16] == 1 {
                    let Some(part) = parts.next() else { break };
                    change_property(wire, window, property, target, 8, part);
                    wire.flush().unwrap();
                }
            }
        })
    }
}

/// A page in a window, whose number comes with it.
fn stage(options: WindowOptions) -> (Stage, Rc<Window>, u32) {
    let window = Window::open(&options).expect("a window");
    (Stage::new(window.clone(), options), window.clone(), window.number())
}

/// A page whose window has the keyboard, and whoever types.
fn focused() -> (Stage, Rc<Window>, u32, Other) {
    let (mut stage, window, number) = stage(options());
    let mut other = Other::new();
    other.focus(number);
    other.click(testing::ON_THE_INPUT);
    stage.run_until("a focused input", |stage| stage.ui().focused_input().is_some());
    (stage, window, number, other)
}

#[test]
#[ignore = "needs an X server"]
fn a_window_shows_its_page_and_says_what_it_is() {
    let (mut stage, _window, number) = stage(options());
    let mut other = Other::new();
    stage.run_until("the page on the screen", |_| other.pixel(number, testing::EMPTY) == Some(testing::PAGE));
    assert_eq!(other.pixel(number, testing::ON_THE_BAR), Some(testing::BAR));
    assert_eq!(other.pixel(number, testing::ON_THE_BUTTON), Some(testing::BUTTON));
    assert_eq!((other.pixel(number, (399., 299.)), other.pixel(number, (400., 0.))), (Some(testing::PAGE), None));
    let atoms = other.atoms;
    assert_eq!(other.property(number, atoms.net_name), "A page \u{44f}".as_bytes());
    let own: Vec<u32> = u32s(&other.property(number, atoms.wm_protocols)).collect();
    assert_eq!(own, [atoms.wm_delete, atoms.ping]);
    assert!(stage.ui().viewport().w == 400.);
}

#[test]
#[ignore = "needs an X server"]
fn a_window_draws_only_when_something_changes_and_in_the_pace_of_its_display() {
    let (mut stage, ..) = stage(options());
    stage.run_for(Duration::from_millis(300));
    let frames = stage.frames();
    stage.run_for(Duration::from_millis(300));
    assert_eq!(stage.frames(), frames, "a page that stands still costs nothing");
    stage.animate();
    let start = Instant::now();
    stage.run_for(Duration::from_secs(1));
    let (drawn, seconds) = (f64::from(stage.frames() - frames), start.elapsed().as_secs_f64());
    println!("{:.1} frames a second", drawn / seconds);
    assert!(drawn / seconds > 10. && drawn / seconds < 130., "{drawn} in {seconds}");
}

#[test]
#[ignore = "needs an X server"]
fn the_pointer_clicks_scrolls_and_leaves() {
    let (mut stage, _window, _) = stage(options());
    let mut other = Other::new();
    other.click(testing::ON_THE_BUTTON);
    stage.run_until("a click", |stage| stage.clicks() == 1);
    other.move_to(testing::ON_THE_LIST);
    other.button(5);
    stage.run_until("a turn of the wheel", |stage| stage.scrolled() > 0.);
    other.move_to(testing::ON_THE_BUTTON);
    let is_over = |stage: &mut Stage| stage.ui().pointer().is_some();
    stage.run_until("a pointer on the page", is_over);
    other.move_to((600., 500.));
    stage.run_until("a pointer elsewhere", |stage| !is_over(stage));
}

#[test]
#[ignore = "needs an X server"]
fn keys_type_and_shortcuts_copy_and_paste() {
    let (mut stage, window, _, mut other) = focused();
    other.press(&[], A);
    other.press(&[SHIFT], C);
    stage.run_until("two letters", |stage| stage.typed() == "aC");
    other.press(&[CONTROL], A);
    other.press(&[CONTROL], C);
    stage.run_until("a copy", |_| window.state.borrow().data.copied.is_some());
    let utf8 = other.atoms.utf8;
    assert_eq!(other.paste(&mut stage, utf8), "aC");
    other.press(&[], LEFT);
    other.press(&[CONTROL], V);
    stage.run_until("what the window itself copied", |stage| stage.typed() == "aCaC");
}

#[test]
#[ignore = "needs an X server"]
fn long_texts_are_copied_and_pasted_in_parts() {
    let long: String = (0..5000).map(|number| format!("{number}\u{44f} ")).collect();
    let (mut stage, window, _, mut other) = focused();
    let utf8 = other.atoms.utf8;
    let giver = Other::new().give(long.clone(), utf8, 10_000);
    other.press(&[CONTROL], V);
    stage.run_until("the text of another program", |stage| stage.typed() == long);
    giver.join().unwrap();
    let giver = Other::new().give("short".into(), utf8, 100);
    other.press(&[CONTROL], A);
    other.press(&[CONTROL], V);
    stage.run_until("a short text", |stage| stage.typed() == "short");
    giver.join().unwrap();
    window.state.borrow_mut().wire.setup.longest = 5000;
    window.state.borrow_mut().copy(Copied::Text(long.as_str().into())).unwrap();
    assert!(other.paste(&mut stage, utf8) == long);
    assert!(window.state.borrow().data.outgoing.is_empty());
}

#[test]
#[ignore = "needs an X server"]
fn files_are_copied_and_pasted() {
    let (mut stage, window, _, mut other) = focused();
    let files = ["/tmp/a b.txt", "/tmp/Ё"].map(PathBuf::from);
    stage.ui().copy_files(&files);
    let Atoms { uri_list, gnome_files, .. } = other.atoms;
    let list = other.paste(&mut stage, uri_list);
    assert_eq!(list, "file:///tmp/a%20b.txt\r\nfile:///tmp/%D0%81\r\n");
    assert_eq!(other.paste(&mut stage, gnome_files), "copy\nfile:///tmp/a%20b.txt\nfile:///tmp/%D0%81");
    assert_eq!(stage.ui().copied_files(), files);
    let giver = Other::new().give("file:///tmp/other%20file\r\n".into(), uri_list, 1000);
    stage.run_until("the files of another program", |_| window.state.borrow().data.copied.is_none());
    assert_eq!(stage.ui().copied_files(), [PathBuf::from("/tmp/other file")]);
    giver.join().unwrap();
}

#[test]
#[ignore = "needs an X server"]
fn a_picture_is_copied_and_pasted() {
    let (mut stage, window, _, mut other) = focused();
    let Atoms { png, utf8, .. } = other.atoms;
    stage.ui().copy_picture(b"PNG\0one");
    assert_eq!(other.paste(&mut stage, png), "PNG\0one");
    assert_eq!(stage.ui().copied_picture().as_deref(), Some(&b"PNG\0one"[..]));
    stage.ui().copy_text("a");
    assert_eq!((other.paste(&mut stage, utf8).as_str(), stage.ui().copied_picture()), ("a", None));
    let long = "PNG\0".repeat(5000);
    let giver = Other::new().give(long.clone(), png, 1000);
    stage.run_until("the picture of another program", |_| window.state.borrow().data.copied.is_none());
    assert!(stage.ui().copied_picture().is_some_and(|picture| picture == long.as_bytes()));
    giver.join().unwrap();
}

#[test]
#[ignore = "needs an X server"]
fn a_window_follows_its_size_its_scale_and_whether_it_is_shown() {
    let (mut stage, _window, number) = stage(options());
    let mut other = Other::new();
    const SIDES: u16 = 1 << 2 | 1 << 3;
    other.wire.send(Request::new(CONFIGURE_WINDOW, 0).u32(number).u16(SIDES).u16(0).u32(600).u32(500));
    other.wire.flush().unwrap();
    stage.run_until("a larger page", |stage| stage.size() == (600., 500.));
    stage.run_until("its pixels", |_| other.pixel(number, (599., 499.)) == Some(testing::PAGE));
    let root = other.wire.setup.root;
    change_property(&mut other.wire, root, RESOURCES, TEXT, 8, b"Xft.dpi:\t192\n");
    other.wire.flush().unwrap();
    stage.run_until("a page of another scale", |stage| stage.size() == (300., 250.));
    stage.run_until("a bar twice as high", |_| other.pixel(number, (10., 55.)) == Some(testing::BAR));
    change_property(&mut other.wire, root, RESOURCES, TEXT, 8, b"");
    other.wire.send(Request::new(UNMAP_WINDOW, 0).u32(number));
    other.wire.flush().unwrap();
    stage.run_until("a hidden window", |stage| !stage.is_seen());
    let frames = stage.frames();
    stage.animate();
    stage.run_for(Duration::from_millis(200));
    assert!(stage.frames() <= frames + 1, "nobody sees them");
    other.wire.send(Request::new(MAP_WINDOW, 0).u32(number));
    other.wire.flush().unwrap();
    stage.run_until("a window that is seen again", |stage| stage.is_seen() && stage.frames() > frames + 2);
}

#[test]
#[ignore = "needs an X server"]
fn the_manager_of_windows_is_asked_and_heard() {
    let mut manager = Other::new();
    manager.manage();
    let atoms = manager.atoms;
    let own = WindowOptions { decorations: false, maximized: true, ..options() };
    let window = Window::open(&own).expect("a window");
    let number = window.number();
    manager.wire.send(Request::new(MAP_WINDOW, 0).u32(number));
    manager.wire.flush().unwrap();
    let mut stage = Stage::new(window.clone(), own);
    let states: Vec<u32> = u32s(&manager.property(number, atoms.net_state)).collect();
    assert_eq!(states, [atoms.wide, atoms.tall]);
    let decorations: Vec<u32> = u32s(&manager.property(number, atoms.motif_hints)).collect();
    assert_eq!(decorations, [2, 0, 0, 0, 0]);

    let is_maximized = |stage: &mut Stage| stage.ui().window_maximized();
    assert!(is_maximized(&mut stage));
    set_numbers(&mut manager.wire, number, atoms.net_state, ATOM, &[]);
    manager.wire.flush().unwrap();
    stage.run_until("a window that is not maximized", |stage| !is_maximized(stage));

    // A press on the bar moves the window, and one on an edge resizes it.
    manager.move_to(testing::ON_THE_BAR);
    manager.fake(PRESS, 1, (0, 0));
    stage.run_for(Duration::from_millis(50));
    manager.move_to((120., 25.));
    assert_eq!(manager.message(&mut stage, atoms.move_resize)[2..], [8, 1, 1]);
    manager.fake(PRESS + 1, 1, (0, 0));
    manager.move_to((399., 298.));
    manager.fake(PRESS, 1, (0, 0));
    assert_eq!(manager.message(&mut stage, atoms.move_resize), [399, 298, 4, 1, 1]);
    manager.fake(PRESS + 1, 1, (0, 0));

    window.minimize();
    assert_eq!(manager.message(&mut stage, atoms.wm_change_state)[0], 3);
    window.toggle_maximize();
    assert_eq!(manager.message(&mut stage, atoms.net_state), [2, atoms.wide, atoms.tall, 1, 0]);
    set_numbers(&mut manager.wire, number, atoms.net_state, ATOM, &[atoms.tall, atoms.wide]);
    manager.wire.flush().unwrap();
    stage.run_until("a maximized window", is_maximized);

    window.to_front(Some("mail-1_TIME4711".into()));
    assert_eq!(manager.message(&mut stage, atoms.active_window), [1, 4711, 0, 0, 0], "the time of the click");
    stage.ui().bring_window_to_front();
    assert_eq!(manager.message(&mut stage, atoms.active_window)[0], 1);

    let root = manager.wire.setup.root;
    manager.send(number, message(number, atoms.wm_protocols, [atoms.ping, 77, number, 0, 0]));
    assert_eq!(manager.message(&mut stage, atoms.wm_protocols), [atoms.ping, 77, number, 0, 0], "{root}");
    manager.send(number, message(number, atoms.wm_protocols, [atoms.wm_delete, 0, 0, 0, 0]));
    stage.run_until("the end", |stage| stage.is_closed());
    assert_eq!(stage.log.borrow().closings, 1);
}

#[test]
#[ignore = "needs an X server"]
fn files_are_dropped_on_the_page() {
    let (mut stage, _window, number) = stage(options());
    let mut other = Other::new();
    let (atoms, from) = (other.atoms, other.window);
    let list = b"file:///tmp/a%20file\r\nfile:///tmp/other\r\n";
    let place = |(x, y): (f32, f32)| (x as u32) << 16 | y as u32;
    let is_waited_for = |stage: &mut Stage| stage.log.borrow().is_waited_for;
    for lets_go in [false, true] {
        other.wire.send(Request::new(SET_OWNER, 0).u32(from).u32(atoms.xdnd_selection).u32(0));
        other.send(number, message(number, atoms.xdnd_enter, [from, 5 << 24, atoms.uri_list, 0, 0]));
        let at = place(testing::ON_THE_TARGET);
        other.send(number, message(number, atoms.xdnd_position, [from, 0, at, 0, atoms.xdnd_copy]));
        assert_eq!(other.message(&mut stage, atoms.xdnd_status), [number, 3, 0, 0, atoms.xdnd_copy]);
        let asked = other.event(&mut stage, SELECTION_REQUEST);
        let property = u32_at(&asked, 24);
        change_property(&mut other.wire, number, property, atoms.uri_list, 8, list);
        let mut answer = [0; 32];
        answer[0] = SELECTION_NOTIFY;
        let numbers = [0, number, atoms.xdnd_selection, atoms.uri_list, property];
        for (to, number) in answer[4..].as_chunks_mut().0.iter_mut().zip(numbers) {
            *to = number.to_ne_bytes();
        }
        other.send(number, answer);
        stage.run_until("files over the page", is_waited_for);
        let end = if lets_go { atoms.xdnd_drop } else { atoms.xdnd_leave };
        other.send(number, message(number, end, [from, 0, 0, 0, 0]));
        stage.run_until("no files over it", |stage| !is_waited_for(stage));
        assert_eq!(stage.log.borrow().dropped.len(), if lets_go { 2 } else { 0 });
    }
    assert_eq!(other.message(&mut stage, atoms.xdnd_finished), [number, 1, atoms.xdnd_copy, 0, 0]);
    assert_eq!(stage.log.borrow().dropped, ["/tmp/a file", "/tmp/other"].map(std::path::PathBuf::from));
}

/// Two pages: one at the corner of the desktop, and one at this place, before the other.
fn two_stages((x, y): (i32, i32), other: &mut Other) -> [Stage; 2] {
    const PLACE: u16 = 1 | 1 << 1;
    let ((first, _, number), (second, _, moved)) = (stage(options()), stage(options()));
    other.wire.send(Request::new(CONFIGURE_WINDOW, 0).u32(moved).u16(PLACE).u16(0).u32(x as u32).u32(y as u32));
    other.focus(number);
    [first, second]
}

/// Takes hold of the files of the page at the corner.
fn take_hold(from: &mut Stage, other: &mut Other) {
    let (x, y) = testing::ON_THE_FILES;
    other.move_to((x, y));
    other.fake(PRESS, 1, (0, 0));
    other.move_to((x - 10., y));
    from.run_until("a drag", Stage::is_dragging);
}

const ESCAPE: u8 = 9;

#[test]
#[ignore = "needs an X server"]
fn files_are_dragged_to_another_window() {
    let short = Duration::from_millis(5);
    let mut other = Other::new();
    // Beside the page, and over a part of it.
    for corner in [(500., 0.), (-20., -60.)] {
        let [mut from, mut to] = two_stages((corner.0 as i32, corner.1 as i32), &mut other);
        let there = |(x, y): (f32, f32)| (x + corner.0, y + corner.1);
        for (time, lets_go) in [(1, true), (2, false)] {
            take_hold(&mut from, &mut other);
            for step in 0..=5 {
                other.move_to(there((testing::ON_THE_TARGET.0 + step as f32, testing::ON_THE_TARGET.1)));
                from.run_for(short);
                to.run_for(short);
            }
            to.run_until("files over the page", |to| {
                from.run_for(short);
                to.is_waited_for()
            });
            assert!(from.is_dragging());
            if lets_go {
                other.fake(PRESS + 1, 1, (0, 0));
            } else {
                other.press(&[], ESCAPE);
            }
            from.run_until("the end of the drag", |from| {
                to.run_for(short);
                !from.is_dragging()
            });
            to.run_until("no files over the page", |to| {
                from.run_for(short);
                !to.is_waited_for()
            });
            assert_eq!(from.log.borrow().went_out, time);
            assert_eq!(to.log.borrow().dropped, testing::FILES_OUT.map(PathBuf::from));
            if !lets_go {
                other.fake(PRESS + 1, 1, (0, 0));
            }
        }
        let log = from.log.borrow();
        assert_eq!((log.dropped.len(), log.came_back, log.clicks), (0, 0, 0));
    }
}

#[test]
#[ignore = "needs an X server"]
fn files_that_come_back_are_dropped_on_their_own_page() {
    let (mut from, _window, _) = stage(options());
    let mut other = Other::new();
    for time in 1..=2 {
        take_hold(&mut from, &mut other);
        other.move_to((700., 500.));
        from.run_until("files outside", |from| from.log.borrow().went_out == time);
        other.move_to(testing::ON_THE_TARGET);
        from.run_until("files over the page", |from| from.is_waited_for());
        other.move_to((700., 500.));
        from.run_until("files outside again", |from| !from.is_waited_for());
        other.move_to(testing::ON_THE_TARGET);
        other.fake(PRESS + 1, 1, (0, 0));
        from.run_until("the drop", |from| from.log.borrow().came_back == time);
        assert!(!from.is_dragging());
    }
    assert!(from.log.borrow().dropped.is_empty(), "they are no files of another program");
    other.click(testing::ON_THE_BUTTON);
    from.run_until("a click", |from| from.clicks() == 1);
}

#[test]
#[ignore = "needs an X server"]
fn a_slow_program_is_told_the_last_place_alone_and_gets_the_files_once_it_takes_them() {
    let (mut from, _window, number) = stage(options());
    let mut other = Other::new();
    let atoms = other.atoms;
    let taker = other.wire.new_id();
    create(&mut other.wire, taker, (200, 200), 0);
    // A window that stands for another one gets its messages.
    set_numbers(&mut other.wire, taker, atoms.xdnd_proxy, 33, &[other.window]);
    set_numbers(&mut other.wire, other.window, atoms.xdnd_proxy, 33, &[other.window]);
    set_numbers(&mut other.wire, other.window, atoms.xdnd_aware, ATOM, &[4]);
    const PLACE: u16 = 1 | 1 << 1;
    other.wire.send(Request::new(CONFIGURE_WINDOW, 0).u32(taker).u16(PLACE).u16(0).u32(600).u32(300));
    other.wire.send(Request::new(MAP_WINDOW, 0).u32(taker));
    for takes in [true, false] {
        take_hold(&mut from, &mut other);
        other.move_to((610., 310.));
        assert_eq!(other.message(&mut from, atoms.xdnd_enter), [number, 4 << 24, atoms.uri_list, 0, 0]);
        let told = other.message(&mut from, atoms.xdnd_position);
        assert_eq!((told[0], told[2], told[4]), (number, 610 << 16 | 310, atoms.xdnd_copy));
        for x in [620., 630., 640.] {
            other.move_to((x, 310.));
            from.run_for(Duration::from_millis(10));
        }
        other.send(number, message(number, atoms.xdnd_status, [taker, 1, 0, 0, atoms.xdnd_copy]));
        assert_eq!(other.message(&mut from, atoms.xdnd_position)[2], 640 << 16 | 310);
        other.fake(PRESS + 1, 1, (0, 0));
        from.run_until("the end of the drag", |from| !from.is_dragging());
        let answer = [taker, takes.into(), 0, 0, if takes { atoms.xdnd_copy } else { 0 }];
        other.send(number, message(number, atoms.xdnd_status, answer));
        let end = if takes { atoms.xdnd_drop } else { atoms.xdnd_leave };
        assert_eq!(other.message(&mut from, end)[0], number);
        let list = other.paste_from(&mut from, atoms.xdnd_selection, atoms.uri_list);
        assert_eq!(list, "file:///tmp/a%20file\r\nfile:///tmp/other\r\n");
    }
}

#[test]
#[ignore = "needs an X server"]
fn the_pointer_shows_whether_files_can_be_dropped() {
    let mut other = Other::new();
    let [mut from, mut to] = two_stages((500, 0), &mut other);
    let shape = shapes(&mut other);
    take_hold(&mut from, &mut other);
    from.run_for(Duration::from_millis(50));
    let held = shape(&mut other);
    other.move_to((700., 600.));
    from.run_until("the shape over the desktop", |_| shape(&mut other) != held);
    let refused = shape(&mut other);
    other.move_to((600., 95.));
    from.run_until("the shape over another window", |_| {
        to.run_for(Duration::from_millis(5));
        shape(&mut other) != refused
    });
    assert!(shape(&mut other) != held);
    other.move_to(testing::ON_THE_FILES);
    from.run_until("the shape over the page", |_| shape(&mut other) == held);
    other.fake(PRESS + 1, 1, (0, 0));
    from.run_until("the end of the drag", |from| !from.is_dragging());
}

/// What gives the picture of the pointer.
fn shapes(other: &mut Other) -> impl Fn(&mut Other) -> Vec<u8> + use<> {
    const GET_CURSOR: u8 = 4;
    let fixes = other.wire.extension("XFIXES").unwrap().expect("a server that shows its pointer");
    other.wire.ask(Request::new(fixes.major, 0).u32(4).u32(0)).unwrap();
    move |other: &mut Other| {
        let shown = other.wire.ask(Request::new(fixes.major, GET_CURSOR)).unwrap().expect("a pointer");
        // Its size and what follows, without its place.
        shown[12..].to_vec()
    }
}

#[test]
#[ignore = "needs an X server"]
fn the_pointer_has_the_shape_that_the_page_asks_for() {
    let (mut stage, _window, _) = stage(options());
    let mut other = Other::new();
    let shape = shapes(&mut other);
    other.move_to(testing::EMPTY);
    stage.run_for(Duration::from_millis(100));
    let plain = shape(&mut other);
    other.move_to(testing::ON_THE_INPUT);
    stage.run_until("the shape for texts", |_| shape(&mut other)[4..] != plain[4..]);
}

#[test]
#[ignore = "needs an X server"]
fn events_that_were_not_waited_for_keep_their_order() {
    let mut wire = Other::new().wire;
    wire.put_back(vec![vec![3]]);
    wire.put_back(vec![vec![1], vec![2]]);
    assert_eq!([(); 3].map(|()| wire.next().unwrap()), [[1], [2], [3]]);
}

#[test]
#[ignore = "needs an X server"]
fn two_windows_share_the_program() {
    testing::two_windows_share_the_program();
}
