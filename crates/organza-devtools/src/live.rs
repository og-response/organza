//! An app with the tools on: it runs as before, in its window or without one, and can be looked into and driven.

use std::env;
use std::io::{self, BufRead, Write};
use std::process;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use organza::{App, FrameInfo, Key, Menu, Ui, WindowCommand, WindowOptions, menu};
use organza_desktop::{Headless, Turn, dark_appearance, on_main};
use organza_shell::queue;
use organza_widgets::Theme;

use crate::drive::{Driven, Driver};
use crate::inspector::{Inspector, is_key};
use crate::json::{Json, object};
use crate::wire;

/// How long a headless app waits after a frame, as a display of 60 Hz does.
const FRAME: Duration = Duration::from_micros(16_667);
/// How long an app may take to close once nobody listens to it any more.
const LAST: Duration = Duration::from_secs(2);

pub fn run(mut options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let mode = env::var(wire::DRIVE).unwrap_or_default();
    let menus = options.menus.clone();
    let is_headless = mode == "headless";
    let drives = is_headless || mode == "window";
    let build = move |ui: &mut Ui| -> Box<dyn App> {
        let driver = drives.then(|| Driver::new(requests(), answer, is_headless));
        let inspector = (!is_headless).then(|| Inspector::new(ui));
        Box::new(Tools { app: build(ui), menus, driver, inspector })
    };
    if !is_headless {
        organza_desktop::run(options, build);
    }
    let (size, scale) = env::var(wire::SIZE).ok().and_then(|text| wire::size(&text)).unwrap_or((None, 1.));
    if let Some((width, height)) = size {
        (options.width, options.height) = (width, height);
    }
    if let Err(err) = run_headless(&options, scale, build) {
        eprintln!("organza: {err}");
        process::exit(1);
    }
    process::exit(0)
}

/// The requests that come by the standard input. At its end the app closes.
fn requests() -> Receiver<String> {
    answer(&object([(wire::STARTS, Json::Bool(true))]));
    let (send, receive) = channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
            on_main(|ui| ui.wake_at(Instant::now()));
        }
        on_main(|ui| ui.close_window());
        thread::sleep(LAST);
        process::exit(0);
    });
    receive
}

/// Prints an answer.
fn answer(answer: &Json) {
    let mut out = io::stdout().lock();
    // A server that is gone reads nothing, and the end of the input tells the app so.
    let _ = writeln!(out, "{}{answer}", wire::MARK).and_then(|()| out.flush());
}

/// Runs the app without a window until it closes, at the pace of the clock.
fn run_headless(options: &WindowOptions, scale: f64, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> io::Result<()> {
    let mut app = Headless::new(options, scale, build)?;
    let window = app.ui().window_id();
    let bell = Arc::new((Mutex::new(false), Condvar::new()));
    let ring = bell.clone();
    queue::attach(move || {
        *ring.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
        ring.1.notify_one();
    });
    queue::open(window);
    loop {
        for job in queue::take(window) {
            job(app.ui());
        }
        let now = Instant::now();
        let turn = app.step(now)?;
        for (of, task) in app.ui().take_window_tasks() {
            if of == window {
                task(app.ui());
            }
        }
        if app.ui().take_window_commands().contains(&WindowCommand::Close) {
            app.close();
            queue::close(window);
            return Ok(());
        }
        let until = match turn {
            Turn::Draw => Some(now + FRAME),
            Turn::Wait => None,
            Turn::WaitUntil(at) => Some(at),
        };
        let mut rung = bell.0.lock().unwrap_or_else(PoisonError::into_inner);
        while !*rung {
            let left = until.map(|at| at.saturating_duration_since(Instant::now()));
            if left.is_some_and(|left| left.is_zero()) {
                break;
            }
            // Without a time an hour is as good as no end.
            let left = left.unwrap_or(Duration::from_secs(3600));
            rung = bell.1.wait_timeout(rung, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        *rung = false;
    }
}

/// The app between its window and the tools.
struct Tools {
    app: Box<dyn App>,
    menus: Vec<Menu>,
    driver: Option<Driver>,
    inspector: Option<Inspector>,
}

impl App for Tools {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        if let Some(driver) = &mut self.driver {
            driver.step(ui, &mut Driven { app: self.app.as_mut(), menus: &self.menus }, info.time);
        }
        if let Some(inspector) = &mut self.inspector {
            inspector.step(ui, info.time);
        }
        self.app.frame(ui, info);
    }

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        if self.app.key(ui, key) {
            return true;
        }
        match &mut self.inspector {
            Some(inspector) if is_key(key) && !menu::has_shortcut(&self.menus, key) => {
                inspector.toggle(ui, if dark_appearance() { Theme::dark() } else { Theme::light() });
                true
            }
            _ => false,
        }
    }

    fn may_close(&mut self, ui: &mut Ui) -> bool {
        self.app.may_close(ui)
    }

    fn closing(&mut self, ui: &mut Ui) {
        self.app.closing(ui);
        if let Some(driver) = &mut self.driver {
            driver.close();
        }
        if let Some(inspector) = &self.inspector {
            inspector.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::text::FakeText;
    use organza::{MenuItem, div, size};

    use super::*;

    struct Uses(Rc<RefCell<Vec<String>>>, bool);

    impl App for Uses {
        fn key(&mut self, _: &mut Ui, key: &Key) -> bool {
            self.0.borrow_mut().push(key.to_string());
            self.1
        }
    }

    #[test]
    fn the_app_decides_whether_its_window_closes() {
        struct Unsaved(bool);
        impl App for Unsaved {
            fn may_close(&mut self, _: &mut Ui) -> bool {
                !self.0
            }
        }
        for unsaved in [true, false] {
            let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
            let mut tools = Tools { app: Box::new(Unsaved(unsaved)), menus: vec![], driver: None, inspector: None };
            assert_eq!(tools.may_close(&mut ui), !unsaved);
        }
    }

    #[test]
    fn the_inspector_opens_by_a_key_that_the_app_and_its_menus_leave() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let open = |uses, menus: Vec<Menu>, key: &str| {
            let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
            let inspector = Some(Inspector::new(&ui));
            let mut tools = Tools { app: Box::new(Uses(seen.clone(), uses)), menus, driver: None, inspector };
            let used = tools.key(&mut ui, &key.parse().expect("a key"));
            (used, ui.take_new_windows().len())
        };
        assert_eq!(open(false, vec![], "f12"), (true, 1));
        assert_eq!(open(false, vec![], "cmd-shift-i"), (true, 1));
        assert_eq!(open(false, vec![], "cmd-i"), (false, 0));
        assert_eq!(open(true, vec![], "f12"), (true, 0));
        let own = MenuItem::new("Full screen", |_: &mut Ui| {}).shortcut("f12".parse().expect("a key"));
        assert_eq!(open(false, vec![Menu::new("View").item(own)], "f12"), (false, 0));
        assert_eq!(seen.borrow().len(), 5, "the app gets each key first");
    }
}
