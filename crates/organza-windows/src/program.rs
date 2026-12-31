//! The windows of the program. All of them share its thread, and so do the pages.
//!
//! [`run`] is the loop: it gives the messages that wait to their windows, does a step of every window, and sleeps until
//! one of them has something to do. While the user drags a window or has a menu of the system open, the system runs a
//! loop of its own, from inside a message of that window. The steps go on in it, for all windows alike.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use std::{process, ptr};

use organza::{App, NewWindow, PageTask, Ui, WindowId, WindowOptions};
use organza_shell::queue;

use crate::clock::Clock;
use crate::cover;
use crate::messages::{self, Event};
use crate::renderer::Renderer;
use crate::sys::Hwnd;
use crate::sys::win32::*;
use crate::text::Text;
use crate::window::{Opened, Rest, Window, fail, wake};

/// The system waits for 64 things at once: a message and the timer are two of them.
const MOST_SIGNALS: usize = 60;

/// How often the loop goes round when there are more.
const ROUND: Duration = Duration::from_millis(16);

thread_local! {
    /// How many calls of window procedures are under way. Each one after the first came from inside the system's
    /// handling of another.
    pub(crate) static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// The window whose menu the system shows, or null.
    pub(crate) static MENU: Cell<Hwnd> = const { Cell::new(ptr::null_mut()) };
    /// The windows that have a page, the oldest first.
    static WINDOWS: RefCell<Vec<Weak<Window>>> = const { RefCell::new(Vec::new()) };
    /// What the system keeps for those that the loop opened. They are not dropped when the program ends: the system
    /// would do that in the middle of its own end, where a window or a device can no longer be let go of.
    static OPENED: RefCell<ManuallyDrop<Vec<Opened>>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) };
    /// What pages want done on other pages.
    static TASKS: RefCell<VecDeque<(WindowId, PageTask)>> = const { RefCell::new(VecDeque::new()) };
}

/// Opens the first window and runs the program until its last one closes.
pub(crate) fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    if let Err(err) = open(options, build) {
        fail(err);
    }
    let (_watch, clock) = (cover::Watch::new(), Clock::new());
    loop {
        dispatch();
        let rests = step_every();
        if OPENED.with_borrow(|all| all.iter().all(|opened| opened.window.is_closed())) {
            process::exit(0);
        }
        let_go();
        rests.sleep(&clock);
    }
}

/// Opens a window with the page that `build` makes.
fn open(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> Result<(), Box<dyn std::error::Error>> {
    let opened = Opened::new(&options)?;
    let renderer = Renderer::for_window(opened.window.handle())?;
    let text = Text::with_app_fonts(&renderer, options.fonts.clone());
    opened.start(options, Box::new(renderer), Box::new(text), build);
    OPENED.with_borrow_mut(|all| all.push(opened));
    Ok(())
}

/// The windows that have a page, the oldest first.
pub(crate) fn windows() -> Vec<Rc<Window>> {
    WINDOWS.with_borrow(|all| all.iter().filter_map(Weak::upgrade).collect())
}

/// `window` has a page from now on.
pub(crate) fn join(window: &Rc<Window>, id: WindowId) {
    WINDOWS.with_borrow_mut(|all| all.push(Rc::downgrade(window)));
    queue::open(id);
    lead();
}

/// `window` has none any more.
pub(crate) fn leave(window: &Rc<Window>) {
    WINDOWS.with_borrow_mut(|all| all.retain(|one| !ptr::eq(one.as_ptr(), Rc::as_ptr(window))));
    hush(window);
}

/// `window` closed: nothing is queued for it any more, and another one leads.
fn hush(window: &Window) {
    if let Some(id) = window.id() {
        queue::close(id);
    }
    lead();
}

/// The oldest window hears what is said to all of them: that another thread queued something, and that windows changed
/// their places.
fn lead() {
    if let Some(first) = windows().iter().find(|window| !window.is_closed()) {
        queue::attach(wake(first));
        cover::tell(first.handle(), messages::WM_LOOK);
    }
}

/// Windows changed their places: each looks at its next step whether it can be seen.
pub(crate) fn stir() {
    windows().iter().for_each(|window| window.stirred.set(true));
}

/// Gives every message that waits to its window.
pub(crate) fn dispatch() {
    let mut message = MSG::default();
    while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&message);
        // SAFETY: the message came from the system's queue, and goes on as it is.
        unsafe { DispatchMessageW(&message) };
    }
}

/// What each window waits for after a step.
pub(crate) struct Rests(Vec<(Rc<Window>, Rest)>);

/// One step of every window, and then what their pages asked for about other windows.
pub(crate) fn step_every() -> Rests {
    let windows = windows();
    // One that closed takes no step, and may be the one that other threads wake.
    windows.iter().for_each(|window| window.woken.store(false, Ordering::Release));
    let mut rests: Vec<_> = windows.into_iter().map(|window| (window.clone(), window.step())).collect();
    for (window, _) in rests.iter().filter(|(window, _)| window.is_closed()) {
        hush(window);
        if DEPTH.get() > 0 {
            // It is let go of when the loop of the system ends, and nobody should see it until then.
            ShowWindow(window.handle(), SW_HIDE);
        }
    }
    if follow_pages(rests.iter().map(|(window, _)| &**window))
        && let Some((_, rest)) = rests.first_mut()
    {
        *rest = Rest::Not;
    }
    Rests(rests)
}

/// Opens the windows that pages asked for, and does what a page wants done on another one. True when that gives a
/// window something to do.
fn follow_pages<'a>(windows: impl Iterator<Item = &'a Window>) -> bool {
    let mut new = Vec::new();
    for window in windows {
        window.with_ui(|ui| {
            new.append(&mut ui.take_new_windows());
            TASKS.with_borrow_mut(|tasks| tasks.extend(ui.take_window_tasks()));
        });
    }
    let mut has_more = !new.is_empty();
    for NewWindow { id, options, build } in new {
        let opened = open(options, |ui| {
            ui.set_window_id(id);
            build(ui)
        });
        if let Err(err) = opened {
            eprintln!("organza: another window: {err}");
            queue::close(id);
        }
    }
    let waiting = TASKS.with_borrow(VecDeque::len);
    for _ in 0..waiting {
        let Some((id, task)) = TASKS.with_borrow_mut(VecDeque::pop_front) else { break };
        let Some(window) = self::windows().into_iter().find(|window| window.id() == Some(id)) else { continue };
        if let Some(task) = window.do_task(task) {
            // This runs from inside a step of that window. The loop comes here again after it.
            TASKS.with_borrow_mut(|tasks| tasks.push_back((id, task)));
        } else {
            has_more = true;
        }
    }
    has_more
}

/// Drops the windows that closed.
fn let_go() {
    let is_closed = |opened: &Opened| opened.window.is_closed();
    if !OPENED.with_borrow(|all| all.iter().any(is_closed)) {
        return;
    }
    // The system calls the window's procedure while it goes, so nothing is borrowed then.
    let gone: Vec<_> = OPENED.with_borrow_mut(|all| all.extract_if(.., |opened| is_closed(opened)).collect());
    drop(gone);
}

impl Rests {
    /// Whether no window has anything to do until a message comes.
    pub(crate) fn are_forever(&self) -> bool {
        self.0.iter().all(|(_, rest)| *rest == Rest::Forever)
    }

    /// Sleeps until the first of the windows has something to do.
    pub(crate) fn sleep(&self, clock: &Clock) {
        sleep(clock, self.0.iter().map(|(window, rest)| (&**window, *rest)));
    }
}

/// Sleeps as the steps of the windows said, or until what draws one of them lost its device.
pub(crate) fn sleep<'a>(clock: &Clock, rests: impl Iterator<Item = (&'a Window, Rest)> + Clone) {
    let (mut frames, mut lost, mut until) = (Vec::new(), Vec::new(), None::<Instant>);
    for (window, rest) in rests.clone() {
        let at = match rest {
            Rest::Not => return,
            Rest::Signal(signal, longest) => {
                frames.push(signal);
                Some(longest)
            }
            Rest::Until(at) => Some(at),
            Rest::Forever => None,
        };
        until = until.into_iter().chain(at).min();
        lost.extend(window.lost());
    }
    let mut signals = frames;
    signals.append(&mut lost);
    if signals.len() > MOST_SIGNALS {
        signals.truncate(MOST_SIGNALS);
        until = until.into_iter().chain([Instant::now() + ROUND]).min();
    }
    let Some(given) = clock.sleep(&signals, until) else { return };
    for (window, rest) in rests {
        if window.lost() == Some(given) {
            window.tell(Event::DeviceLost);
        } else if matches!(rest, Rest::Signal(signal, _) if signal == given) {
            window.ready.set(true);
        }
    }
}
