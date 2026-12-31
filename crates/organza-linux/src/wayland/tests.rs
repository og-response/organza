//! A real window in a real compositor, Sway without a screen, gets what a user and other programs do:
//!
//! ```sh
//! sh .github/linux-windows.sh
//! ```

mod user;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use organza::WindowOptions;

use self::user::{A, C, CONTROL, SHIFT, User, V, copy, paste, pixel, sway};
use super::data::Own;
use super::*;
use crate::copied::Copied;
use crate::window::testing::{self, Stage, options};

/// A page in a window at the corner of the desktop.
fn stage(options: WindowOptions) -> (Stage, Rc<Window>) {
    let window = Window::open(connect().expect("a compositor"), &options).expect("a window");
    let mut stage = Stage::new(window.clone(), options);
    sway("move position 0 0");
    stage.run_until("the page on the screen", |_| pixel(testing::EMPTY) == testing::PAGE);
    (stage, window)
}

/// A page in a window that draws its title bar itself, as if the compositor drew none. The bar is at (100, 100).
fn framed() -> (Stage, Rc<Window>) {
    let connection = connect().expect("a compositor");
    let mut globals = Globals::of(connection).unwrap();
    globals.list.retain(|global| global.1.as_bytes() != p::DECORATION_MANAGER.name().to_bytes());
    let window = Window::with(connection, globals, &options()).expect("a window");
    let mut stage = Stage::new(window.clone(), options());
    sway("move position 100 100");
    stage.run_until("the page on the screen", |_| pixel((400., 337.)) == testing::PAGE);
    (stage, window)
}

/// The same, with a focused input.
fn focused(user: &mut User) -> (Stage, Rc<Window>) {
    let (mut stage, window) = stage(options());
    user.click(testing::ON_THE_INPUT);
    stage.run_until("a focused input", |stage| stage.ui().focused_input().is_some());
    (stage, window)
}

const TEXT: &str = "text/plain;charset=utf-8";

/// What another program pastes while the window goes on.
fn pasted(stage: &mut Stage, form: &str) -> String {
    let path = std::env::temp_dir().join(format!("organza-paste-{}", std::process::id()));
    let mut child = paste(fs::File::create(&path).unwrap(), form);
    stage.run_until("a paste", |_| child.try_wait().unwrap().is_some());
    fs::read_to_string(path).unwrap()
}

#[test]
#[ignore = "needs Sway"]
fn a_window_shows_its_page_and_says_what_it_is() {
    let (mut stage, window) = stage(options());
    assert_eq!((pixel(testing::ON_THE_BAR), pixel(testing::ON_THE_BUTTON)), (testing::BAR, testing::BUTTON));
    assert_eq!(pixel((399., 299.)), testing::PAGE);
    assert_ne!(pixel((400., 299.)), testing::PAGE);
    assert_eq!(stage.size(), (400., 300.));
    let tree = sway("-t get_tree");
    assert!(tree.contains("A page"), "{tree}");
    assert!(tree.contains("\"app_id\": \"organza_linux"), "{tree}");
    assert!(window.name().starts_with("wayland:"), "{}", window.name());
}

#[test]
#[ignore = "needs Sway"]
fn a_window_draws_only_when_something_changes_and_in_the_pace_of_its_display() {
    let (mut stage, _window) = stage(options());
    stage.run_for(Duration::from_millis(300));
    let frames = stage.frames();
    stage.run_for(Duration::from_millis(300));
    assert_eq!(stage.frames(), frames, "a page that stands still costs nothing");
    stage.animate();
    let start = Instant::now();
    stage.run_for(Duration::from_secs(1));
    let (drawn, seconds) = (f64::from(stage.frames() - frames), start.elapsed().as_secs_f64());
    println!("{:.1} frames a second", drawn / seconds);
    assert!(drawn / seconds > 10. && drawn / seconds < 70., "{drawn} in {seconds}");
}

#[test]
#[ignore = "needs Sway"]
fn the_pointer_clicks_scrolls_and_leaves() {
    let mut user = User::new();
    let (mut stage, _window) = stage(options());
    user.click(testing::ON_THE_BUTTON);
    stage.run_until("a click", |stage| stage.clicks() == 1);
    user.move_to(testing::ON_THE_LIST);
    user.turn_wheel(2);
    stage.run_until("a turn of the wheel", |stage| stage.scrolled() > 0.);
    let is_over = |stage: &mut Stage| stage.ui().pointer().is_some();
    assert!(is_over(&mut stage));
    user.move_to((900., 700.));
    stage.run_until("a pointer elsewhere", |stage| !is_over(stage));
}

#[test]
#[ignore = "needs Sway"]
fn keys_type_in_every_layout_and_shortcuts_copy_and_paste() {
    let mut user = User::new();
    let (mut stage, window) = focused(&mut user);
    user.press(&[], A, 0);
    user.press(&[SHIFT], C, 0);
    user.press(&[], C, 1);
    stage.run_until("three letters", |stage| stage.typed() == "aC\u{441}");
    user.press(&[CONTROL], A, 1);
    user.press(&[CONTROL], C, 1);
    stage.run_until("a copy", |_| window.state.borrow().data.own.is_some());
    assert_eq!(pasted(&mut stage, TEXT), "aC\u{441}");
    let long: String = (0..30_000).map(|number| format!("{number}\u{44f} ")).collect();
    copy(&long, TEXT);
    stage.run_until("the text of another program", |_| window.state.borrow().data.own.is_none());
    user.press(&[CONTROL], V, 0);
    stage.run_until("a long text", |stage| stage.typed() == long);
    user.press(&[CONTROL], A, 0);
    user.press(&[CONTROL], C, 0);
    stage.run_until("another copy", |_| window.state.borrow().data.own.is_some());
    assert!(pasted(&mut stage, TEXT) == long);
}

#[test]
#[ignore = "needs Sway"]
fn files_are_copied_and_pasted() {
    const LIST: &str = "text/uri-list";
    let mut user = User::new();
    let (mut stage, window) = focused(&mut user);
    user.press(&[], A, 0);
    stage.run_until("a letter", |stage| stage.typed() == "a");
    let files = ["/tmp/a b.txt", "/tmp/Ё"].map(PathBuf::from);
    stage.ui().copy_files(&files);
    assert_eq!(pasted(&mut stage, LIST), "file:///tmp/a%20b.txt\r\nfile:///tmp/%D0%81\r\n");
    assert_eq!(stage.ui().copied_files(), files);
    copy("file:///tmp/other%20file\r\n", LIST);
    stage.run_until("the files of another program", |_| window.state.borrow().data.own.is_none());
    assert_eq!(stage.ui().copied_files(), [PathBuf::from("/tmp/other file")]);
}

#[test]
#[ignore = "needs Sway"]
fn a_picture_is_copied_and_pasted() {
    let mut user = User::new();
    let (mut stage, window) = focused(&mut user);
    user.press(&[], A, 0);
    stage.run_until("a letter", |stage| stage.typed() == "a");
    stage.ui().copy_picture(b"PNG one");
    assert_eq!(pasted(&mut stage, "image/png"), "PNG one");
    assert_eq!(stage.ui().copied_picture().as_deref(), Some(&b"PNG one"[..]));
    let long = "BMP\0".repeat(50_000);
    copy(&long, "image/bmp");
    stage.run_until("the picture of another program", |_| window.state.borrow().data.own.is_none());
    assert!(stage.ui().copied_picture().is_some_and(|picture| picture == long.as_bytes()));
    assert_eq!(stage.ui().copied_text(), None);
}

#[test]
#[ignore = "needs Sway"]
fn an_input_method_composes_and_types() {
    let mut user = User::new();
    let mut method = user.method();
    let (mut stage, _window) = focused(&mut user);
    stage.run_until("an input method that is asked", |_| {
        user.hear(&mut method);
        method.is_active
    });
    user.compose(&method, "ni");
    stage.run_until("a text that is composed", |stage| stage.typed() == "ni" && stage.is_composing());
    // The window answers with the new place of the caret. What an input method says before it heard that is void.
    stage.run_for(Duration::from_millis(100));
    user.hear(&mut method);
    user.commit(&method, "\u{4f60}");
    stage.run_until("the text that was meant", |stage| stage.typed() == "\u{4f60}" && !stage.is_composing());
    stage.run_for(Duration::from_millis(100));
    user.hear(&mut method);
    user.compose(&method, "hao");
    stage.run_until("another one", |stage| stage.is_composing());
    // A click beside the input ends it, and the input method has to know that.
    user.click(testing::EMPTY);
    stage.run_until("no composition", |stage| !stage.is_composing());
    stage.run_until("an input method that rests", |_| {
        user.hear(&mut method);
        !method.is_active
    });
}

#[test]
#[ignore = "needs Sway"]
fn an_input_method_is_told_of_a_password() {
    let user = User::new();
    let mut method = user.method();
    let (mut stage, _window) = stage(options());
    let ui = stage.ui();
    let [password, open] = [true, false].map(|is| {
        let input = organza::text_input("").w(100.);
        ui.append(ui.root(), if is { input.password() } else { input }).unwrap()
    });
    // The hints are for a hidden text and for one that is not kept.
    for (input, content) in [(password, (0xc0, 8)), (open, (0, 0)), (password, (0xc0, 8))] {
        stage.ui().focus(input);
        stage.run_until("the kind of the text", |_| {
            user.hear(&mut method);
            method.is_active && method.content == content
        });
    }
}

#[test]
#[ignore = "needs Sway"]
fn a_window_follows_its_size_its_scale_and_whether_it_is_shown() {
    let (mut stage, _window) = stage(options());
    sway("resize set 500 350");
    stage.run_until("a larger page", |stage| stage.size() == (500., 350.));
    // It grew to every side.
    sway("move position 0 0");
    stage.run_until("its pixels", |_| pixel((499., 349.)) == testing::PAGE);
    sway("output HEADLESS-1 scale 1.5");
    stage.run_until("a page of another scale", |stage| stage.ui().scale() == 1.5);
    assert_eq!(stage.size(), (500., 350.));
    stage.run_until("its pixels", |_| pixel((10., 28.)) == testing::BAR && pixel((10., 32.)) != testing::BAR);
    sway("output HEADLESS-1 scale 1");
    sway("fullscreen enable");
    stage.run_until("the whole screen", |stage| stage.size() == (1280., 800.) && stage.ui().window_maximized());
    sway("fullscreen disable");
    stage.run_until("a window again", |stage| stage.size() == (500., 350.) && !stage.ui().window_maximized());
    sway("workspace other");
    stage.animate();
    stage.run_until("a window that nobody sees", |stage| !stage.is_seen());
    let frames = stage.frames();
    stage.run_for(Duration::from_millis(300));
    assert_eq!(stage.frames(), frames, "nobody sees them");
    sway("workspace 1");
    stage.run_until("a window that is seen again", |stage| stage.is_seen() && stage.frames() > frames + 2);
}

#[test]
#[ignore = "needs Sway"]
fn a_page_moves_and_resizes_its_window_and_the_user_closes_it() {
    let mut user = User::new();
    let (mut stage, _window) = stage(WindowOptions { decorations: false, ..options() });
    user.move_to(testing::ON_THE_BAR);
    stage.run_for(Duration::from_millis(50));
    user.button(true);
    stage.run_for(Duration::from_millis(50));
    // The window is moved from where the pointer is once the page says that this is no click.
    for step in 1..=11 {
        let (x, y) = testing::ON_THE_BAR;
        user.move_to((x + 20. * step as f32, y + 10. * step as f32));
        stage.run_for(Duration::from_millis(50));
    }
    user.button(false);
    stage.run_until("a window elsewhere", |_| pixel((580., 110.)) == testing::BUTTON);
    sway("move position 0 0");
    stage.run_until("a window at the corner", |_| pixel(testing::ON_THE_BUTTON) == testing::BUTTON);
    user.move_to((398., 298.));
    stage.run_for(Duration::from_millis(50));
    user.button(true);
    stage.run_for(Duration::from_millis(50));
    user.move_to((498., 348.));
    stage.run_until("a larger window", |stage| {
        let (width, height) = stage.size();
        (width - 500.).abs() < 3. && (height - 350.).abs() < 3.
    });
    user.button(false);
    sway("kill");
    stage.run_until("the end", |stage| stage.is_closed());
    assert_eq!(stage.log.borrow().closings, 1);
}

#[test]
#[ignore = "needs Sway"]
fn files_are_dropped_on_the_page() {
    let mut user = User::new();
    let (mut from, other) = stage(options());
    let (mut stage, _window) = stage(options());
    sway("move position 500 0");
    let place = |(x, y): (f32, f32)| (x + 500., y);
    stage.run_until("both windows", |_| pixel(place(testing::EMPTY)) == testing::PAGE);
    let is_waited_for = |stage: &Stage| stage.log.borrow().is_waited_for;
    for lets_go in [false, true] {
        user.move_to(testing::EMPTY);
        from.run_for(Duration::from_millis(50));
        user.button(true);
        from.run_for(Duration::from_millis(50));
        {
            let state = &mut *other.state.borrow_mut();
            let (manager, device) = (state.data.manager.as_ref().unwrap(), state.data.device.as_ref().unwrap());
            let source = manager.make(p::data_device_manager::CREATE_DATA_SOURCE, &[Arg::New]);
            source.send(p::data_source::OFFER, &[Arg::Text("text/uri-list")]);
            source.send(p::data_source::SET_ACTIONS, &[Arg::Uint(1)]);
            let pressed = Arg::Uint(state.seat.as_ref().unwrap().pressed());
            let args = [Arg::Object(&source), Arg::Object(&state.surface), Arg::None, pressed];
            device.send(p::data_device::START_DRAG, &args);
            let copied = Copied::Files(["/tmp/a file", "/tmp/other"].map(PathBuf::from).as_slice().into());
            state.data.own = Some(Own { source, copied: crate::copied::keep(copied) });
        }
        from.run_for(Duration::from_millis(50));
        for step in 0..=10 {
            user.move_to(place((testing::ON_THE_TARGET.0 + step as f32, testing::ON_THE_TARGET.1)));
            from.run_for(Duration::from_millis(5));
            stage.run_for(Duration::from_millis(5));
        }
        stage.run_until("files over the page", |stage| {
            from.run_for(Duration::from_millis(5));
            is_waited_for(stage)
        });
        if !lets_go {
            user.move_to((900., 700.));
            stage.run_until("files elsewhere", |stage| !is_waited_for(stage));
        }
        user.button(false);
        stage.run_until("no files over it", |stage| {
            from.run_for(Duration::from_millis(5));
            !is_waited_for(stage)
        });
        assert_eq!(stage.log.borrow().dropped.len(), if lets_go { 2 } else { 0 });
    }
    assert_eq!(stage.log.borrow().dropped, ["/tmp/a file", "/tmp/other"].map(PathBuf::from));
}

#[test]
#[ignore = "needs Sway"]
fn a_window_draws_its_title_bar_where_the_compositor_draws_none() {
    /// The desktop, a bar, and a bar whose window has not the keyboard.
    const DESKTOP: u32 = 0x808080;
    const BAR: u32 = 0xffffff;
    let mut user = User::new();
    let (mut stage, window) = framed();
    assert_eq!(stage.size(), (400., 300.), "the page has the size that was asked for");
    assert_eq!((pixel((101., 138.)), pixel((499., 436.))), (testing::BAR, testing::PAGE), "it starts below the bar");
    stage.run_until("a bar", |_| pixel((150., 110.)) == BAR);
    let shade = pixel((96., 300.)) & 0xff;
    assert!(shade < 0x7c, "{shade:x} is no shadow");
    assert_eq!((pixel((50., 300.)), pixel((100., 100.)) != BAR), (DESKTOP, true), "a corner is round");

    // The close button lights up under the pointer.
    const CLOSE: (f32, f32) = (482., 109.);
    let plain = pixel(CLOSE);
    user.move_to((482., 118.));
    stage.run_until("a button that lights up", |_| pixel(CLOSE) != plain);
    user.move_to((200., 118.));
    stage.run_until("a button that does not", |_| pixel(CLOSE) == plain);

    // The bar moves the window.
    user.button(true);
    for step in 1..=11 {
        user.move_to((200. + 5. * step as f32, 118. + 2. * step as f32));
        stage.run_for(Duration::from_millis(50));
    }
    user.button(false);
    stage.run_until("a window elsewhere", |_| pixel((549., 456.)) == testing::PAGE);
    assert_eq!(pixel((120., 300.)), DESKTOP);

    // The shadow resizes it. Sway 1.9 tells no window of a pointer beside its own box, so the button goes down over
    // the page, and the window hears of a pointer at the corner of its shadow.
    user.move_to((500., 400.));
    stage.run_for(Duration::from_millis(50));
    user.button(true);
    stage.run_for(Duration::from_millis(50));
    {
        let state = &mut *window.state.borrow_mut();
        let corner = state.frame.as_ref().and_then(|frame| frame.shadow_at((403, 339)));
        assert!(corner.is_some());
        state.point_at_frame(corner);
        state.press_on_frame(true, true, 0);
        state.point_at_frame(None);
    }
    stage.run_for(Duration::from_millis(50));
    user.move_to((550., 430.));
    stage.run_until("a larger window", |stage| {
        let (width, height) = stage.size();
        (width - 450.).abs() < 6. && (height - 330.).abs() < 6.
    });
    user.button(false);
    stage.run_until("its new bar", |_| pixel((590., 125.)) == BAR);

    sway("fullscreen enable");
    stage.run_until("a page without a bar", |stage| stage.size() == (1280., 800.));
    stage.run_until("its pixels", |_| pixel((10., 10.)) == testing::BAR && pixel((640., 700.)) == testing::PAGE);
    sway("fullscreen disable");
    stage.run_until("a bar again", |_| pixel((590., 125.)) == BAR);

    // A press on the close button ends the window when it is let go there, and not before.
    let (width, _) = stage.size();
    let close = (150. + width - 18., 138.);
    user.move_to(close);
    stage.run_for(Duration::from_millis(50));
    user.button(true);
    stage.run_for(Duration::from_millis(50));
    user.move_to((300., 138.));
    stage.run_for(Duration::from_millis(50));
    user.button(false);
    stage.run_for(Duration::from_millis(50));
    assert!(!stage.is_closed());
    user.click(close);
    stage.run_until("the end", |stage| stage.is_closed());
    drop((stage, window));
}

#[test]
#[ignore = "needs Sway"]
fn two_windows_share_the_program() {
    testing::two_windows_share_the_program();
}

#[test]
#[ignore = "needs Sway"]
fn files_are_dragged_out_and_back() {
    let short = Duration::from_millis(5);
    let mut user = User::new();
    let (mut from, _window) = stage(options());
    let (mut to, _other) = stage(options());
    sway("move position 500 0");
    let place = |(x, y): (f32, f32)| (x + 500., y);
    to.run_until("both windows", |_| pixel(place(testing::EMPTY)) == testing::PAGE);
    enum End {
        There,
        Nowhere,
        Back,
    }
    for (time, end) in [(1, End::There), (2, End::Nowhere), (3, End::Back), (4, End::Back)] {
        user.move_to(testing::ON_THE_FILES);
        from.run_for(short * 10);
        user.button(true);
        user.move_to((360., 280.));
        from.run_until("a drag", Stage::is_dragging);
        user.move_to((450., 280.));
        from.run_until("files outside", |from| from.log.borrow().went_out == time);
        from.run_for(short * 10);
        let mut over = |target: &mut Stage, other: &mut Stage, (x, y): (f32, f32)| {
            for step in 0..=5 {
                user.move_to((x + step as f32, y));
                target.run_for(short);
                other.run_for(short);
            }
            target.run_until("files over a page", |target| {
                other.run_for(short);
                target.is_waited_for()
            });
        };
        over(&mut to, &mut from, place(testing::ON_THE_TARGET));
        assert!(from.is_dragging());
        match end {
            End::There => {}
            End::Nowhere => user.move_to((450., 700.)),
            End::Back => over(&mut from, &mut to, testing::ON_THE_TARGET),
        }
        user.button(false);
        from.run_until("the end of the drag", |from| {
            to.run_for(short);
            !from.is_dragging()
        });
        to.run_until("no files over the other page", |to| {
            from.run_for(short);
            !to.is_waited_for()
        });
        assert!(!from.is_waited_for());
        assert_eq!(from.log.borrow().came_back, time.max(2) - 2);
        assert_eq!(to.log.borrow().dropped, testing::FILES_OUT.map(PathBuf::from));
    }
    assert!(from.log.borrow().dropped.is_empty(), "they are no files of another program");
    user.click(testing::ON_THE_BUTTON);
    from.run_until("a click", |from| from.clicks() == 1);
}
