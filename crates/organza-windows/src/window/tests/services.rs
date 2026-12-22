//! What the system does for the page of a window: it shows dialogs for it, and
//! says how fast the display is.

use organza::FileDialog;

use super::*;
use crate::display;

const WM_COMMAND: u32 = 0x0111;
const OK: usize = 1;

#[allow(non_snake_case)]
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    safe fn IsWindowEnabled(window: Hwnd) -> i32;
}

#[test]
fn the_page_goes_on_under_a_dialog_and_gets_the_file_that_was_chosen() {
    let name = "window::tests::services::the_page_goes_on_under_a_dialog_and_gets_the_file_that_was_chosen";
    passes_in_own_program(name, Place::Desktop, || {
        let stage = Stage::new(options());
        let folder = std::env::temp_dir().canonicalize().expect("a folder");
        let folder = PathBuf::from(folder.to_str().expect("a name").trim_start_matches(r"\\?\"));
        let title = format!("Organza {}", process::id());
        let dialog = FileDialog::save("chosen").title(&title).start_in(&folder).filter("Text", &["organza-test"]);
        let chosen = Rc::new(RefCell::new(None));
        let told = chosen.clone();
        stage.ask(|ui| ui.choose_files(dialog, move |_, files| drop(told.replace(Some(files)))));

        let (class, title) = (wide("#32770"), wide(&title));
        // SAFETY: both names end with a zero.
        let shown = || unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
        stage.run_until(|| !shown().is_null() && IsWindowVisible(shown()) != 0);
        assert_eq!(IsWindowEnabled(stage.handle()), 0, "the window takes no input under its dialog");
        let drawn = stage.frames();
        stage.animate();
        stage.run_until(|| stage.frames() >= drawn + 5);
        assert!(chosen.borrow().is_none());

        stage.on_frame.take();
        stage.run_until(|| {
            // SAFETY: the message presses a button of the dialog, or goes to no window.
            unsafe { PostMessageW(shown(), WM_COMMAND, OK, 0) };
            chosen.borrow().is_some()
        });
        assert_eq!(*chosen.borrow(), Some(vec![folder.join("chosen.organza-test")]));
        assert_ne!(IsWindowEnabled(stage.handle()), 0);
    });
}

#[test]
fn a_page_that_asks_for_ticks_gets_them_as_often_as_the_display_shows_a_frame() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let frame = |rate: Option<f32>| Duration::from_secs_f32(1. / rate.unwrap_or(60.));
        let rate = display::refresh_rate(display::of(stage.handle()));
        stage.on_frame.replace(Some(Box::new(Ui::request_tick)));
        let next = |stage: &Stage| {
            stage.ask(Ui::request_frame);
            let start = Instant::now();
            match stage.settle() {
                Rest::Until(at) => at - start,
                rest => panic!("{rest:?}"),
            }
        };
        let near = |time: Duration, rate| time.abs_diff(frame(rate)) < Duration::from_millis(2);
        assert!(near(next(&stage), rate), "{:?} for {rate:?}", next(&stage));

        // Another program set the display, or the window went to another one.
        stage.window().live.borrow_mut().as_mut().expect("a page").shell.set_refresh_rate(Some(10.));
        assert!(near(next(&stage), Some(10.)));
        stage.send(WM_SIZE, 0, 0);
        assert!(near(next(&stage), Some(10.)), "it is on the same display");
        stage.send(WM_DISPLAYCHANGE, 0, 0);
        assert!(near(next(&stage), rate));
    });
}
