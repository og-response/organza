//! What the system does for the page of a window: it lends it to a screen
//! reader, shows dialogs for it, and says how fast the display is.

use organza::{FileDialog, Notification};

use super::*;
use crate::display;
use crate::messages::WM_NOTICE;
use crate::notifications::tests::{Told, told};
use crate::sys::uia::ROOT_OBJECT;

const WM_COMMAND: u32 = 0x0111;
const OK: usize = 1;

#[allow(non_snake_case)]
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    safe fn IsWindowEnabled(window: Hwnd) -> i32;
}

#[test]
fn a_screen_reader_that_asks_the_window_gets_the_page_and_can_change_it() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        assert_ne!(stage.send(WM_GETOBJECT, 0, ROOT_OBJECT as isize), 0, "the page");
        let page = stage.window().lent().upgrade().expect("the window is open");

        let names = Rc::new(RefCell::new(Vec::new()));
        let (seen, input) = (names.clone(), stage.input);
        assert!(page.read(&mut |ui| seen.borrow_mut().push(ui.access_tree().len())));
        assert!(names.borrow()[0] > 1);

        let drawn = stage.frames();
        assert!(!stage.window().woken.load(Ordering::Acquire));
        assert!(page.act(&mut |ui| ui.set_input_text(input, "said")));
        assert!(stage.window().woken.load(Ordering::Acquire), "a window that sleeps draws the change");
        stage.settle();
        assert_eq!((stage.typed().as_str(), stage.frames()), ("said", drawn + 1));

        // It asks while the page runs a frame.
        let answers = Rc::new(RefCell::new(Vec::new()));
        let (told, asked) = (answers.clone(), page.clone());
        stage.on_frame.replace(Some(Box::new(move |_| {
            told.borrow_mut().push((asked.read(&mut |_| ()), asked.act(&mut |_| ())));
        })));
        stage.ask(Ui::request_frame);
        stage.settle();
        assert!(!answers.borrow().is_empty());
        assert!(answers.borrow().iter().all(|answer| *answer == (false, false)), "the page is in use");

        let lent = stage.window().lent();
        stage.on_frame.take();
        drop((stage, page));
        assert!(lent.upgrade().is_none(), "nothing keeps a window that closed");
    });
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

#[test]
fn a_notification_has_an_icon_until_it_is_clicked_or_gone() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let clicks = Rc::new(RefCell::new(Vec::new()));
        let show = |notification: Notification| {
            let (clicks, name) = (clicks.clone(), notification.title.clone());
            stage.ask(|ui| ui.notify_with(notification, move |_| clicks.borrow_mut().push(name)));
            stage.settle();
        };
        let say = |number: usize, what: u32| {
            stage.post(WM_NOTICE, number, what as isize);
            stage.settle();
        };
        let told_of =
            |how, number, title: &str, text: &str| Told { how, number, title: title.into(), text: text.into() };
        told();
        show(Notification::new("Ada").text("Lunch?").tag("ada"));
        show(Notification::new("Ready"));
        assert_eq!(told(), [told_of(NIM_ADD, 1, "Ada", "Lunch?"), told_of(NIM_ADD, 2, "", "Ready")]);
        show(Notification::new("Ada again").text("Now?").tag("ada"));
        assert_eq!(told(), [told_of(NIM_MODIFY, 1, "Ada again", "Now?")], "in the place of the last one");

        // The second one times out, and a click on the first one brings the window back.
        say(2, NIN_BALLOONTIMEOUT);
        assert_eq!(told(), [told_of(NIM_DELETE, 2, "", "")]);
        ShowWindow(stage.handle(), SW_MINIMIZE);
        say(1, NIN_BALLOONUSERCLICK);
        assert_eq!(told(), [told_of(NIM_DELETE, 1, "", "")]);
        assert_eq!(clicks.take(), ["Ada again"]);
        assert_eq!(IsIconic(stage.handle()), 0);
        say(1, NIN_BALLOONUSERCLICK);
        say(2, NIN_BALLOONUSERCLICK);
        assert_eq!((told(), clicks.take()), (Vec::new(), Vec::new()), "both are gone");

        for name in ["a", "b", "c", "d", "e", "f"] {
            show(Notification::new(name));
        }
        assert!(told().contains(&told_of(NIM_DELETE, 3, "", "")), "the oldest ends for one more");
        stage.post(WM_CLOSE, 0, 0);
        stage.settle();
        assert_eq!(told().len(), 5, "no icon stays when the window is closed");
    });
}
