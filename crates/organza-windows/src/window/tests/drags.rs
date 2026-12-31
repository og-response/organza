//! Files of the page that are dragged out of the window.

use std::thread;

use super::*;

#[allow(non_snake_case)]
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    safe fn SetCursorPos(x: i32, y: i32) -> i32;
    safe fn mouse_event(what: u32, x: i32, y: i32, data: u32, extra: usize);
    safe fn keybd_event(key: u8, scan: u8, flags: u32, extra: usize);
}

const BUTTON_DOWN: u32 = 2;
const BUTTON_UP: u32 = 4;
const KEY_UP: u32 = 2;
const TOPMOST: isize = -1;

/// Takes hold of the files, and moves so far that they are dragged.
fn take_hold(stage: &Stage) {
    stage.move_to(HAS_FILES, 0);
    stage.send(WM_LBUTTONDOWN, MK_LBUTTON, stage.at(HAS_FILES));
    stage.settle();
    stage.move_to((HAS_FILES.0 - 10., HAS_FILES.1), MK_LBUTTON);
    stage.settle();
    assert!(stage.ask(|ui| ui.dragged()).is_some());
}

/// Steps without the messages that wait, such as the one that starts the drag of the system.
fn step(stage: &Stage) {
    while stage.window().step() == Rest::Not {}
}

#[test]
fn files_go_out_over_a_window_that_covers_the_page() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let page = stage.page();
        let cover = plain_window(RECT { right: page.left + 200, bottom: page.top + 150, ..page });
        take_hold(&stage);
        stage.move_to((300., 250.), MK_LBUTTON);
        step(&stage);
        assert_eq!(stage.log.borrow().went_out, 0, "nothing covers that place");
        stage.move_to((50., 50.), MK_LBUTTON);
        stage.move_to((60., 50.), MK_LBUTTON);
        step(&stage);
        assert_eq!(stage.log.borrow().went_out, 1);
        assert_eq!(stage.ask(|ui| ui.pointer()), None, "that is no place of the page");
        assert_eq!(*stage.window().files_out.borrow(), FILES_OUT.map(PathBuf::from));
        DestroyWindow(cover);
    });
}

#[test]
fn files_that_were_let_go_before_the_system_has_them_go_nowhere() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        take_hold(&stage);
        stage.move_to((-50., 250.), MK_LBUTTON);
        step(&stage);
        assert_eq!(stage.log.borrow().went_out, 1);
        stage.send(WM_LBUTTONUP, 0, stage.at((-50., 250.)));
        stage.settle();
        assert_eq!(stage.ask(|ui| ui.dragged()), None);
        assert!(GetCapture().is_null());
        assert_eq!((stage.log.borrow().came_back, stage.log.borrow().dropped.len()), (0, 0));
        stage.click(BUTTON);
        assert_eq!(stage.log.borrow().clicks, 1, "the next press is one of its own");
    });
}

/// The middle of a place of the page, on the screen.
fn on_screen(stage: &Stage, place: (f32, f32)) -> POINT {
    let mut at = point_in(stage.at(place));
    ClientToScreen(stage.handle(), &mut at);
    at
}

/// Moves the pointer as a hand does.
fn go(from: POINT, to: POINT) {
    for step in 0..=20 {
        SetCursorPos(from.x + (to.x - from.x) * step / 20, from.y + (to.y - from.y) * step / 20);
        thread::sleep(Duration::from_millis(15));
    }
}

/// Has a hand on another thread do `work`, and runs the loop until it is done and nothing is dragged.
fn while_a_hand_works(stage: &Stage, work: impl FnOnce() + Send + 'static) {
    let hand = thread::spawn(work);
    let end = Instant::now() + Duration::from_secs(20);
    while !hand.is_finished() || stage.ask(|ui| ui.dragged()).is_some() {
        assert!(Instant::now() < end, "the drag never ends");
        program::dispatch();
        program::step_every();
        thread::sleep(Duration::from_millis(2));
    }
    hand.join().expect("the hand");
    stage.settle();
}

#[test]
#[ignore = "moves the pointer of the user"]
fn the_system_drags_files_to_another_window_and_back() {
    on_the_users_desktop(|| {
        let (from, to) = (Stage::new(options()), Stage::new(options()));
        for (stage, left) in [(&from, 50), (&to, 550)] {
            SetWindowPos(stage.handle(), TOPMOST as Hwnd, left, 50, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let (source, home) = (on_screen(&from, HAS_FILES), on_screen(&from, TAKES_FILES));
        let there = on_screen(&to, TAKES_FILES);
        let hold = move || {
            go(source, source);
            mouse_event(BUTTON_DOWN, 0, 0, 0, 0);
            thread::sleep(Duration::from_millis(100));
            go(source, there);
            thread::sleep(Duration::from_millis(300));
        };
        // Escape first: nobody gets them.
        while_a_hand_works(&from, move || {
            hold();
            keybd_event(VK_ESCAPE as u8, 1, 0, 0);
            keybd_event(VK_ESCAPE as u8, 1, KEY_UP, 0);
            thread::sleep(Duration::from_millis(300));
            mouse_event(BUTTON_UP, 0, 0, 0, 0);
        });
        assert_eq!((from.log.borrow().went_out, to.log.borrow().dropped.len()), (1, 0));

        while_a_hand_works(&from, move || {
            hold();
            mouse_event(BUTTON_UP, 0, 0, 0, 0);
        });
        to.settle();
        assert_eq!(from.log.borrow().went_out, 2);
        assert_eq!(to.log.borrow().dropped, FILES_OUT.map(PathBuf::from));

        while_a_hand_works(&from, move || {
            hold();
            go(there, home);
            mouse_event(BUTTON_UP, 0, 0, 0, 0);
        });
        let log = from.log.borrow();
        assert_eq!((log.went_out, log.came_back, log.dropped.len(), log.clicks), (3, 1, 0, 0));
        assert_eq!(to.log.borrow().dropped.len(), 2, "they only passed over it");
    });
}
