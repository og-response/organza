//! A window: it is made as the options ask, and the thread of the program runs its page.
//!
//! The parts, each in its own module:
//!
//! - `program`: the loop, which all windows share.
//! - `messages`: the window procedure. It turns messages into events.
//! - `keys`, `ime`, `pointer`, `files` and `files_out`: what the user does.
//! - `border`: sizes, scales, and a window without decorations.
//! - `cover`: whether anybody can see the window.
//! - `clock`: how the thread sleeps.
//! - `access`: the page as a screen reader sees it.
//! - `display`: how often the display shows a frame.
//! - `file_dialog`: the system's dialogs that choose files.
//!
//! [`Live`] is the page and what draws it. One step of the loop ([`Window::step`])
//! gives it the events, the closures that other threads queued, and then a turn,
//! which runs the app and draws when something changed. Then the thread sleeps
//! until a message, a time that the page asked for, or, after a frame, until the
//! system can take the next one. So a frame starts with the newest input, and a
//! page that stands still costs nothing.
//!
//! Nothing here holds the page while it calls the system, except in a step. What
//! the system says in the middle of a step is kept as an event for the next one.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{io, process, ptr};

use organza::{App, PageTask, Point, Trim, Ui, WindowCommand, WindowId, WindowOptions, div};
use organza_shell::{Modifiers, Shell, Turn, queue};

use crate::access;
use crate::border::{self, Border};
use crate::clipboard::SystemClipboard;
use crate::clock::{self, Clock};
use crate::cover;
use crate::display;
use crate::file_dialog;
use crate::files;
use crate::glass::{self, Material};
use crate::icon::Icon;
use crate::ime::{self, InputMethod};
use crate::keys::Keyboard;
use crate::messages::{self, Event, Part};
use crate::notifications::{Heard, Notices};
use crate::pointer;
use crate::program;
use crate::renderer::Renderer;
use crate::sys::win32::*;
use crate::sys::{Com, Handle, Hwnd};
use crate::theme;
pub use crate::theme::dark_appearance;

/// How long a frame that the window could not take waits before it is asked
/// again. Each refusal in a row doubles it, up to [`LONGEST_RETRY`].
const RETRY: Duration = Duration::from_millis(16);

/// The longest wait between two tries.
const LONGEST_RETRY: Duration = Duration::from_millis(512);

/// The longest wait for the system to take another frame. It does not say so
/// while the screen is off.
const LONGEST_FRAME: Duration = Duration::from_secs(1);

/// How long a new size waits for the last frame, so that it is drawn before the system shows it.
const PATIENCE: Duration = Duration::from_millis(100);

/// How often a window that draws looks whether it can be seen.
const LOOK: Duration = Duration::from_millis(500);

/// How often a covered window with something new to show looks whether it can be seen again.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// When to look once more after another window came to the front: it may still grow.
const LOOK_LATER: Duration = Duration::from_secs(2);

/// Runs `f` on the window's thread with the window's Ui, and wakes the window
/// so the change is drawn. Callable from any thread. Calls from one thread run
/// in order. A call made before the window exists runs once it does, and a call
/// made after the window closed is dropped. Of several windows it is the oldest
/// one that is open: [`on_window`] names one.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push(Box::new(f));
}

/// Runs `f` on the page of `window`, as [`on_main`] does on that of the first
/// one. [`Ui::window_id`] names the window of a page.
pub fn on_window(window: WindowId, f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push_to(window, Box::new(f));
}

/// Opens the window and runs the application until it closes. `build`
/// receives the empty root (full window size) and returns the application.
/// Without a usable GPU, or when the window cannot be made, it prints the
/// error to stderr and exits with status 1. `App::closing` runs once when the
/// window closes, and the process then exits with status 0, or once the last of
/// the windows that [`Ui::open_window`] opened closes.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    program::run(options, build)
}

/// Prints `error` to stderr and exits with status 1.
pub(crate) fn fail(error: impl std::fmt::Display) -> ! {
    eprintln!("organza: {error}");
    process::exit(1)
}

/// Prints what the system refused to stderr. The window goes on without it.
fn report<T>(asked: Result<T, impl std::fmt::Display>) -> Option<T> {
    asked.map_err(|err| eprintln!("organza: {err}")).ok()
}

/// What draws the page into the window: the [`Renderer`], or a test's stand-in.
pub(crate) trait Canvas {
    fn set_clear(&mut self, colour: organza::Color);
    fn resize(&mut self, width: u32, height: u32) -> io::Result<()>;
    fn frame_ready(&self) -> Option<Handle>;
    fn lost(&self) -> Option<Handle>;
    fn replace_lost(&mut self) -> io::Result<()>;
    fn present(&mut self, ui: &Ui) -> io::Result<bool>;
    /// See [`Renderer::is_software`].
    fn is_software(&mut self) -> bool;
    fn capture(&mut self, ui: &Ui, size: (usize, usize)) -> io::Result<Vec<u8>>;
    fn trim(&mut self, how: Trim);
}

impl Canvas for Renderer {
    fn set_clear(&mut self, colour: organza::Color) {
        self.set_clear(colour);
    }

    fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
        self.resize(width, height)
    }

    fn frame_ready(&self) -> Option<Handle> {
        self.frame_ready()
    }

    fn lost(&self) -> Option<Handle> {
        self.lost()
    }

    fn replace_lost(&mut self) -> io::Result<()> {
        self.replace_lost()
    }

    fn present(&mut self, ui: &Ui) -> io::Result<bool> {
        self.present(ui)
    }

    fn is_software(&mut self) -> bool {
        self.is_software()
    }

    fn capture(&mut self, ui: &Ui, (width, height): (usize, usize)) -> io::Result<Vec<u8>> {
        self.capture(ui, width, height)
    }

    fn trim(&mut self, how: Trim) {
        self.trim(how);
    }
}

/// What the loop does after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    /// Nothing: there is more to do.
    Not,
    /// Sleeps until this signal says that the system can take a frame, or until the time.
    Signal(Handle, Instant),
    /// Sleeps until this time.
    Until(Instant),
    /// Sleeps until a message.
    Forever,
}

/// A window of the system and what its procedure needs to know. The page is in [`Live`].
pub(crate) struct Window {
    /// The window itself, for what may live longer.
    itself: Weak<Window>,
    handle: Cell<Hwnd>,
    /// The name of the window, from when it has a page.
    id: Cell<Option<WindowId>>,
    pub(crate) border: Border,
    /// What is behind it.
    pub(crate) material: Cell<Option<Material>>,
    pub(crate) keyboard: Keyboard,
    pub(crate) method: InputMethod,
    /// What the page was not told yet.
    pub(crate) events: RefCell<VecDeque<Event>>,
    /// The modifier keys the page knows of.
    pub(crate) modifiers: Cell<Modifiers>,
    /// The pointer's last place, in device pixels of the page.
    pub(crate) pointer: Cell<Option<POINT>>,
    pub(crate) inside: Cell<bool>,
    /// The part of the window that it was over last.
    pub(crate) part: Cell<Part>,
    /// Whether the last point that the system asked about was on the page's maximize button.
    on_maximize_button: Cell<bool>,
    /// The number of the pointer's shape.
    pub(crate) shape: Cell<u16>,
    /// Whether the main button went down on the page and did not come up yet.
    pub(crate) pressed: Cell<bool>,
    /// Whether that press was given to the system, to move or resize the window.
    pub(crate) handed: Cell<bool>,
    /// Whether the page drags something that can go on outside of the window, as of the last step.
    pub(crate) can_drag_out: Cell<bool>,
    /// Whether the pointer is over a window that covers this one, while such a drag runs.
    pub(crate) is_over_another: Cell<bool>,
    /// The files that the page wants dragged out, until the message for that comes.
    pub(crate) files_out: RefCell<Vec<PathBuf>>,
    /// Whether the system drags them now.
    pub(crate) is_dragging_out: Cell<bool>,
    /// Whether windows changed their places since the last look.
    pub(crate) stirred: Cell<bool>,
    /// Whether the window is taken for covered.
    covered: Cell<bool>,
    /// Whether the system can take a frame.
    pub(crate) ready: Cell<bool>,
    /// Whether a message that wakes the loop is under way.
    pub(crate) woken: Arc<AtomicBool>,
    closed: Cell<bool>,
    pub(crate) clock: Clock,
    live: RefCell<Option<Live>>,
}

impl Window {
    fn new(border: Border) -> Rc<Window> {
        Rc::new_cyclic(|itself| Window {
            itself: itself.clone(),
            handle: Cell::new(ptr::null_mut()),
            id: Cell::new(None),
            border,
            material: Cell::new(None),
            keyboard: Keyboard::default(),
            method: InputMethod::default(),
            events: RefCell::default(),
            modifiers: Cell::default(),
            pointer: Cell::new(None),
            inside: Cell::new(false),
            part: Cell::default(),
            on_maximize_button: Cell::new(false),
            shape: Cell::new(IDC_ARROW),
            pressed: Cell::new(false),
            handed: Cell::new(false),
            can_drag_out: Cell::new(false),
            is_over_another: Cell::new(false),
            files_out: RefCell::default(),
            is_dragging_out: Cell::new(false),
            stirred: Cell::new(false),
            covered: Cell::new(false),
            ready: Cell::new(true),
            woken: Arc::default(),
            closed: Cell::new(false),
            clock: Clock::new(),
            live: RefCell::new(None),
        })
    }

    pub(crate) fn handle(&self) -> Hwnd {
        self.handle.get()
    }

    /// Its name, when it has a page.
    pub(crate) fn id(&self) -> Option<WindowId> {
        self.id.get()
    }

    /// Whether it closed. The system may still have it.
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.get()
    }

    /// The system made the window.
    pub(crate) fn created(&self, handle: Hwnd) {
        self.handle.set(handle);
    }

    /// The page's size in device pixels and its scale. A minimized window has no page.
    fn page(&self) -> (i32, i32, f64) {
        let (window, mut page) = (self.handle(), RECT::default());
        if IsIconic(window) == 0 {
            GetClientRect(window, &mut page);
        }
        (page.right, page.bottom, border::scale(GetDpiForWindow(window)))
    }

    /// One step of the loop: the page hears what happened, and draws if it has
    /// to. Nothing happens when a step is under way already.
    pub(crate) fn step(&self) -> Rest {
        let rest = match self.live.try_borrow_mut() {
            Ok(mut live) => live.as_mut().map_or(Rest::Forever, |live| live.step(self)),
            Err(_) => return Rest::Forever,
        };
        // The page is free again, as a screen reader may ask about what it is told.
        access::changed(self.handle());
        rest
    }

    /// The page as the window lends it to a screen reader.
    pub(crate) fn lent(&self) -> Weak<dyn access::Page> {
        self.itself.clone()
    }

    /// A step for a new size, before the system shows the window with it.
    pub(crate) fn step_now(&self) {
        let signal = self.live.try_borrow().ok().and_then(|live| live.as_ref()?.canvas.frame_ready());
        if let Some(signal) = signal.filter(|_| !self.ready.get()) {
            self.ready.set(clock::wait_for(signal, PATIENCE));
        }
        self.step();
    }

    /// The signal that what draws the page lost its device, if it says so.
    pub(crate) fn lost(&self) -> Option<Handle> {
        self.live.try_borrow().ok()?.as_ref()?.canvas.lost()
    }

    /// Runs `f` on the page, when it is free.
    pub(crate) fn with_ui(&self, f: impl FnOnce(&mut Ui)) {
        if let Ok(mut live) = self.live.try_borrow_mut()
            && let Some(live) = live.as_mut()
        {
            f(live.shell.ui());
        }
    }

    /// Does what another page wants done on this one. Gives the task back when the page is in use.
    pub(crate) fn do_task(&self, task: PageTask) -> Option<PageTask> {
        let Ok(mut live) = self.live.try_borrow_mut() else { return Some(task) };
        if let Some(live) = live.as_mut().filter(|_| !self.closed.get()) {
            live.shell.run_job(task);
        }
        None
    }

    /// Something shows that the window may no longer be covered.
    pub(crate) fn may_be_seen(&self) {
        if self.covered.get() {
            self.stirred.set(true);
        }
    }

    /// The system moves the window, or resizes it by a part of its frame, for as
    /// long as the button is down. When it came up already the system would wait
    /// for a release that never comes.
    fn hand_over(&self, part: u16) {
        if self.pressed.take() {
            let mut at = POINT::default();
            GetCursorPos(&mut at);
            ReleaseCapture();
            self.handed.set(true);
            // SAFETY: the message has a place of the frame and a point, and no pointer.
            unsafe { PostMessageW(self.handle(), WM_NCLBUTTONDOWN, usize::from(part), argument_of(at)) };
        }
    }

    /// A point of the screen on the page, without the zoom.
    fn point_of_screen(&self, at: POINTL) -> Point {
        let mut at = POINT { x: at.x, y: at.y };
        ScreenToClient(self.handle(), &mut at);
        border::point_in_points(at, border::scale(GetDpiForWindow(self.handle())))
    }

    /// Whether a point of the screen is on the page's button that maximizes the
    /// window. While a step has the page, it is where it was before.
    pub(crate) fn is_maximize_button_at(&self, at: POINT) -> bool {
        if let Ok(live) = self.live.try_borrow() {
            let at = self.point_of_screen(POINTL { x: at.x, y: at.y });
            self.on_maximize_button.set(live.as_ref().is_some_and(|live| live.shell.is_maximize_button_at(at)));
        }
        self.on_maximize_button.get()
    }

    /// Asks for the menu of the system at the pointer. The page is in use until this step is over.
    fn ask_title_menu(&self) {
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        // SAFETY: the message has a point, and no pointer.
        unsafe { PostMessageW(self.handle(), messages::WM_TITLE_MENU, 0, argument_of(at)) };
    }

    /// Files are held over the window. Returns whether a node there takes them.
    pub(crate) fn files_over(&self, at: POINTL, files: &[PathBuf]) -> bool {
        if self.is_dragging_out.get() {
            // The keys say what the page does with files of its own.
            self.ask_modifiers();
        }
        self.with_page(|ui| ui.files_over(ui.window_to_page(self.point_of_screen(at)), files))
    }

    /// Files are let go over the window. Returns whether a node took them.
    pub(crate) fn files_dropped(&self, at: POINTL, files: Vec<PathBuf>) -> bool {
        self.with_page(|ui| ui.files_drop(ui.window_to_page(self.point_of_screen(at)), files))
    }

    /// The files that were held over the window left it.
    pub(crate) fn files_left(&self) {
        self.with_page(|ui| {
            ui.files_exit();
            true
        });
    }

    /// Asks the page something, after it heard what happened before. False while a step is under way.
    fn with_page(&self, ask: impl FnOnce(&mut Ui) -> bool) -> bool {
        let Ok(mut live) = self.live.try_borrow_mut() else { return false };
        live.as_mut().is_some_and(|live| {
            live.hear(self);
            live.shell.ui().advance_to(Instant::now());
            ask(live.shell.ui())
        })
    }
}

impl access::Page for Window {
    fn read(&self, read: &mut dyn FnMut(&Ui)) -> bool {
        let Ok(live) = self.live.try_borrow() else { return false };
        live.as_ref().map(|live| read(live.shell.page())).is_some()
    }

    fn act(&self, act: &mut dyn FnMut(&mut Ui)) -> bool {
        let done = self.with_page(|ui| {
            act(ui);
            true
        });
        if done {
            // No event of the window follows, and what changed is drawn by a step.
            wake(self)();
        }
        done
    }

    fn later(&self, job: queue::Job) {
        if let Some(id) = self.id() {
            queue::push_to(id, job);
        }
    }
}

/// The page, the app and what draws them.
struct Live {
    canvas: Box<dyn Canvas>,
    shell: Shell,
    /// Whether the colour below the page is dark, and so its glass when the page does not say.
    dark: bool,
    /// When the last frame was drawn. The system is asked for the next one after that.
    drawn: Instant,
    /// The wait before a refused frame is tried again.
    retry: Duration,
    /// Whether the page showed text that the input method composes.
    composing: bool,
    /// When the window last looked whether it can be seen, and when it looks again by itself.
    looked: Instant,
    look_at: Option<Instant>,
    /// The display that said how often it shows a frame.
    display: Handle,
    notices: Notices,
}

impl Live {
    fn step(&mut self, window: &Window) -> Rest {
        self.hear(window);
        if window.closed.get() {
            return Rest::Forever;
        }
        window.woken.store(false, Ordering::Release);
        let id = self.shell.page().window_id();
        for job in queue::take(id) {
            self.shell.run_job(job);
        }
        self.follow_composition(window);
        if self.obey(window).is_break() {
            return Rest::Forever;
        }
        self.look_when_due(window);
        self.show_cursor_and_caret(window);
        let longest = self.drawn + LONGEST_FRAME;
        let rest = match self.canvas.frame_ready() {
            Some(signal) if !window.ready.get() && Instant::now() < longest => Rest::Signal(signal, longest),
            _ => self.turn(window),
        };
        let more = !window.events.borrow().is_empty() || window.stirred.get() || queue::pending(id);
        if more && !window.closed.get() { Rest::Not } else { rest }
    }

    /// Gives the page what happened since the last step.
    fn hear(&mut self, window: &Window) {
        while !window.closed.get() {
            let next = window.events.borrow_mut().pop_front();
            let Some(event) = next else { return };
            self.take(window, event);
        }
    }

    fn take(&mut self, window: &Window, event: Event) {
        match event {
            Event::Resized => return self.resize(window),
            Event::Redraw => return self.shell.request_frame(),
            Event::Display => {
                self.display = ptr::null_mut();
                return self.follow_display(window);
            }
            Event::DeviceLost => {
                if let Err(err) = self.canvas.replace_lost() {
                    fail(err);
                }
                return self.shell.request_frame();
            }
            Event::AskToClose => return self.close_if_allowed(window),
            Event::Close => return self.close(window),
            Event::Notice(number, what) => {
                match self.notices.hear(window.handle(), number, what) {
                    Some(Heard::Clicked(id)) => {
                        self.shell.ui().bring_window_to_front();
                        self.shell.ui().click_notification(id);
                    }
                    Some(Heard::Gone(id)) => self.shell.ui().end_notification(id),
                    None => {}
                }
                return;
            }
            Event::Moved(at) => return self.shell.pointer_moved(at),
            Event::Left => return self.shell.pointer_left(),
            Event::Wheel(wheel) => return self.shell.wheel(wheel),
            Event::Held(modifiers) => return self.shell.modifiers(modifiers),
            Event::Method(step) => {
                match step {
                    ime::Step::Compose(text, selection) => self.shell.preedit(&text, selection),
                    ime::Step::Commit(text) => self.shell.commit(&text),
                }
                self.composing = self.is_composing();
                return;
            }
            Event::Button(pressed) => {
                if let Some(edge) = self.shell.button(pressed) {
                    window.hand_over(pointer::frame_part(edge));
                }
            }
            Event::Other(button) => {
                if self.shell.other_button(button) {
                    window.ask_title_menu();
                }
            }
            Event::ButtonLost => {
                // The pointer leaves first, and the release is outside of the page, so nothing is clicked.
                self.shell.pointer_left();
                self.shell.pointer_moved(Point { x: -1., y: -1. });
                self.shell.button(false);
            }
            Event::Key(press) => {
                self.shell.key(&press);
            }
            Event::Focus(focused) => self.shell.focus_changed(focused),
            Event::DragEnded => self.shell.files_out_ended(),
        }
        self.follow_composition(window);
    }

    /// Whether the focused input shows text that is being composed.
    fn is_composing(&mut self) -> bool {
        let ui = self.shell.ui();
        ui.focused_input().and_then(|id| ui.input_marked(id)).is_some()
    }

    /// Tells the input method when the page ended the composition, as a click
    /// beside the input does. Its text stays, so what the input method would
    /// still say about it is dropped.
    fn follow_composition(&mut self, window: &Window) {
        let composing = self.is_composing();
        if std::mem::replace(&mut self.composing, composing) && !composing {
            window.events.borrow_mut().retain(|event| !matches!(event, Event::Method(_)));
            window.method.cancel(window.handle());
        }
    }

    fn close_if_allowed(&mut self, window: &Window) {
        if self.shell.may_close() {
            self.close(window);
        }
    }

    /// Runs the app's closing callback and ends the loop.
    fn close(&mut self, window: &Window) {
        self.shell.close();
        self.notices.end(window.handle());
        window.closed.set(true);
        window.end_systems_loop();
    }

    /// Does what the page asked of the window. Breaks once the window closed.
    fn obey(&mut self, window: &Window) -> ControlFlow<()> {
        let handle = window.handle();
        for command in self.shell.take_commands() {
            match command {
                WindowCommand::Minimize => {
                    ShowWindow(handle, SW_MINIMIZE);
                }
                WindowCommand::ToggleMaximize => {
                    ShowWindow(handle, if IsZoomed(handle) != 0 { SW_RESTORE } else { SW_SHOWMAXIMIZED });
                }
                WindowCommand::Close => self.close_if_allowed(window),
                WindowCommand::Move => window.hand_over(HTCAPTION),
                WindowCommand::ToFront => {
                    if IsIconic(handle) != 0 {
                        ShowWindow(handle, SW_RESTORE);
                    }
                    SetForegroundWindow(handle);
                }
            }
        }
        if let Some(files) = self.shell.ui().take_files_out() {
            window.files_out.replace(files);
            // SAFETY: the message has no arguments.
            if unsafe { PostMessageW(handle, messages::WM_DRAG, 0, 0) } == 0 {
                self.shell.files_out_ended();
            }
        }
        window.can_drag_out.set(self.shell.ui().can_drag_out());
        if let Some((id, dialog)) = self.shell.take_file_dialog() {
            file_dialog::show(handle, self.shell.page().window_id(), id, dialog);
        }
        while let Some((id, notification)) = self.shell.ui().take_notification() {
            for ended in report(self.notices.show(handle, id, &notification)).unwrap_or_else(|| vec![id]) {
                self.shell.ui().end_notification(ended);
            }
        }
        if window.closed.get() { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    }

    /// The window may be on another display, which may show more or fewer frames a second.
    fn follow_display(&mut self, window: &Window) {
        let display = display::of(window.handle());
        if std::mem::replace(&mut self.display, display) != display {
            self.shell.set_refresh_rate(display::refresh_rate(display));
        }
    }

    /// The window has another size, scale or state: layout runs again and the canvas follows.
    fn resize(&mut self, window: &Window) {
        let (width, height, scale) = window.page();
        if width > 0 && height > 0 {
            // While it is minimized, the system does not say that it will be maximized again.
            self.shell.set_maximized(IsZoomed(window.handle()) != 0);
        }
        self.follow_display(window);
        self.shell.resized(border::size_in_points(width, height, scale), scale);
        if let Err(err) = self.canvas.resize(width as u32, height as u32) {
            fail(err);
        }
    }

    /// Looks whether the window can be seen, when other windows moved or it is time to.
    fn look_when_due(&mut self, window: &Window) {
        let now = Instant::now();
        let stirred = window.stirred.take();
        if stirred || self.look_at.is_some_and(|at| at <= now) {
            self.look(window, now);
            self.look_at = (stirred && !window.covered.get()).then_some(now + LOOK_LATER);
        }
    }

    fn look(&mut self, window: &Window, now: Instant) {
        self.looked = now;
        let handle = window.handle();
        // The window that the user works in is in front.
        window.covered.set(GetForegroundWindow() != handle && cover::covered(handle));
        self.follow_display(window);
        self.shell.set_visible(!window.covered.get());
    }

    /// Shows the pointer shape of the page, puts the candidates of the input
    /// method under the caret, and turns it off for a password, when any of
    /// these changed.
    fn show_cursor_and_caret(&mut self, window: &Window) {
        let edge = self.shell.edge();
        let ui = self.shell.ui();
        let shape = edge.map_or_else(|| pointer::shape(ui.cursor()), pointer::edge_shape);
        let caret = ui.focused_input().and_then(|id| ui.caret_rect(id)).map(|rect| ui.page_to_window(rect));
        window.method.turn_off(window.handle(), ui.focused_input().is_some_and(|id| ui.is_password(id)));
        if window.shape.replace(shape) != shape && window.inside.get() {
            SetCursor(pointer::load(shape));
        }
        if let Some(rect) = caret {
            let scale = border::scale(GetDpiForWindow(window.handle())) as f32;
            let place = |points: f32| (points * scale).round() as i32;
            let (left, top) = (place(rect.x), place(rect.y));
            let (right, bottom) = (left + place(rect.w), top + place(rect.h));
            window.method.caret_at(window.handle(), RECT { left, top, right, bottom });
        }
    }

    /// Runs the app when something is due, and draws or gives memory back.
    fn turn(&mut self, window: &Window) -> Rest {
        let now = Instant::now();
        let turn = self.shell.turn(now);
        if self.obey(window).is_break() {
            return Rest::Forever;
        }
        if turn == Turn::Draw {
            return self.draw(window, now);
        }
        if self.shell.trim_at().is_some_and(|at| at <= now) {
            let was = window.covered.get();
            self.look(window, now);
            if was != window.covered.get() {
                return Rest::Not;
            }
        }
        if let Some(how) = self.shell.trim(now) {
            self.canvas.trim(how);
        }
        if window.covered.get() && self.shell.ui().wants_frame() {
            self.look_at.get_or_insert(now + LOOK_AGAIN);
        }
        let due = if let Turn::WaitUntil(at) = turn { Some(at) } else { None };
        let next = [due, self.shell.trim_at(), self.look_at].into_iter().flatten().min();
        next.map_or(Rest::Forever, Rest::Until)
    }

    /// Gives the page the pictures that it asked for. They have the pixels of the frame that was just drawn.
    fn answer_pictures(&mut self, window: &Window) {
        if self.shell.page().wants_picture() {
            let (width, height, _) = window.page();
            let size = (width as usize, height as usize);
            let pixels = self.canvas.capture(self.shell.ui(), size);
            self.shell.ui().answer_pictures(size, pixels);
        }
    }

    /// Puts behind the window what the page of the next frame asks for.
    fn follow_glass(&mut self, window: &Window) {
        let ui = self.shell.ui();
        let shows = !ui.glass_panels().is_empty();
        let said = ui.dark_glass().filter(|_| ui.has_glass());
        let material = (shows || said.is_some()).then(|| Material { dark: said.unwrap_or(self.dark), shows });
        if window.material.replace(material) != material {
            glass::show(window.handle(), material, window.border.decorations);
        }
    }

    /// Presents the page. A frame the window could not take is asked for again.
    fn draw(&mut self, window: &Window, now: Instant) -> Rest {
        self.follow_glass(window);
        let taken = self.canvas.present(self.shell.ui());
        // The first frame waited for the device, and one that was lost may have another kind of it.
        let software = self.canvas.is_software();
        self.shell.ui().set_drawn_in_software(software);
        match taken {
            Ok(true) => {
                self.retry = RETRY;
                self.drawn = Instant::now();
                window.ready.set(false);
                self.answer_pictures(window);
                if now.duration_since(self.looked) >= LOOK {
                    self.look(window, now);
                }
                Rest::Not
            }
            Ok(false) => {
                self.shell.request_frame();
                let rest = Rest::Until(Instant::now() + self.retry);
                self.retry = (self.retry * 2).min(LONGEST_RETRY);
                rest
            }
            Err(err) => fail(err),
        }
    }
}

/// A window that was made, with what the system keeps for it. Dropping it closes the window.
pub(crate) struct Opened {
    pub(crate) window: Rc<Window>,
    maximized: bool,
    /// What files are dropped on, when the thread can take them.
    _target: Option<Com<IDropTarget>>,
    _icon: Option<Icon>,
}

impl Opened {
    /// Makes the window that `options` asks for. It is not shown yet.
    pub(crate) fn new(options: &WindowOptions) -> io::Result<Opened> {
        // It fails when the program chose another way in its manifest, which then holds.
        SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2);
        let (dpi, width, height) = border::main_screen();
        let scale = border::scale(dpi);
        let has_room = border::has_room(options, f64::from(width) / scale, f64::from(height) / scale);
        let maximized = options.maximized || options.fit_screen && !has_room;
        let border = Border { decorations: options.decorations, min_size: options.min_size };
        let window = Window::new(border);
        let size = border.outer(options.width, options.height, dpi);
        let handle = create(&window, &options.title, size, maximized)?;
        if GetDpiForWindow(handle) != dpi {
            // The system put it on another screen.
            let (width, height) = border.outer(options.width, options.height, GetDpiForWindow(handle));
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(handle, ptr::null_mut(), 0, 0, width, height, flags);
        }
        if !options.decorations {
            border::reach_in(handle, false, false);
        }
        theme::follow(handle, None);
        let icon = options.icon.as_ref().and_then(|icon| report(Icon::new(icon)));
        for size in [ICON_SMALL, ICON_BIG] {
            if let Some(icon) = &icon {
                // SAFETY: the message has the size and an icon, which lives as long as the window.
                unsafe { SendMessageW(handle, WM_SETICON, size, icon.handle() as isize) };
            }
        }
        let target = report(take_files(&window));
        Ok(Opened { window, maximized, _target: target, _icon: icon })
    }

    /// Builds the page, and shows the window with its first frame.
    pub(crate) fn start(
        &self,
        options: WindowOptions,
        mut canvas: Box<dyn Canvas>,
        text: Box<dyn organza::text::TextBackend>,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
    ) {
        let window = &*self.window;
        let handle = window.handle();
        let (width, height, scale) = window.page();
        canvas.set_clear(options.clear);
        if let Err(err) = canvas.resize(width as u32, height as u32) {
            fail(err);
        }
        let size = border::size_in_points(width, height, scale);
        let mut ui = Ui::new(text, size, scale as f32, div().size_full());
        ui.set_clipboard(Box::new(SystemClipboard::of(handle)));
        ui.set_window_maximized(IsZoomed(handle) != 0);
        ui.set_drags_out(true);
        ui.set_native_glass(glass::is_there(handle));
        // Asked for, it is known before the page is built.
        ui.set_drawn_in_software(canvas.is_software());
        let app = build(&mut ui);
        let id = ui.window_id();
        window.id.set(Some(id));
        let mut shell = Shell::new(ui, app, options.menus);
        shell.set_max_fps(options.max_fps);
        shell.set_edges(!options.decorations);
        shell.ui().request_frame();
        // The page was built for the window as it is now.
        window.events.take();
        let (now, retry) = (Instant::now(), RETRY);
        let display = ptr::null_mut();
        let notices = Notices::default();
        let dark = theme::is_dark(options.clear);
        let mut live = Live {
            canvas,
            shell,
            dark,
            drawn: now,
            retry,
            composing: false,
            looked: now,
            look_at: None,
            display,
            notices,
        };
        live.follow_display(window);
        window.live.replace(Some(live));
        program::join(&self.window, id);
        // The first frame is there before the window is, so nobody sees an empty one.
        window.step();
        if !window.closed.get() {
            self.show(options.activate);
        }
    }

    /// Shows the window, and gives it the keyboard when `activate` says so.
    fn show(&self, activate: bool) {
        // The first window of a program may be shown another way than it asks, by
        // whoever started the program. That is not so for the ways used here
        // for a maximized window and for one that takes no keyboard.
        let how = match (activate, self.maximized) {
            (false, _) => SW_SHOWNA,
            (true, true) => SW_SHOWMAXIMIZED,
            (true, false) => SW_SHOW,
        };
        ShowWindow(self.window.handle(), how);
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        program::leave(&self.window);
        // What draws goes before the window that it draws into.
        self.window.live.take();
        let _ = RevokeDragDrop(self.window.handle());
        DestroyWindow(self.window.handle());
    }
}

/// Makes the system's window for `window`, hidden.
fn create(window: &Rc<Window>, title: &str, size: (i32, i32), maximized: bool) -> io::Result<Hwnd> {
    let (class, title) = (wide("Organza"), wide(title));
    let style = border::STYLE | if maximized { WS_MAXIMIZE } else { 0 };
    let none = ptr::null_mut();
    // SAFETY: the class and the title end with a zero and outlive the calls. The
    // window procedure gets the pointer to `window`, which `Opened` keeps until
    // the window is destroyed. A class that is there already is the same one.
    let handle = unsafe {
        let instance = GetModuleHandleW(ptr::null());
        RegisterClassExW(&WNDCLASSEXW {
            size: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            procedure: messages::procedure,
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: none,
            cursor: none,
            background: none,
            menu: ptr::null(),
            name: class.as_ptr(),
            small_icon: none,
        });
        CreateWindowExW(
            border::EX_STYLE,
            class.as_ptr(),
            title.as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            size.0,
            size.1,
            none,
            none,
            instance,
            Rc::as_ptr(window).cast(),
        )
    };
    if handle.is_null() { Err(io::Error::last_os_error()) } else { Ok(handle) }
}

/// Lets files be dropped on the window.
fn take_files(window: &Rc<Window>) -> Result<Com<IDropTarget>, crate::sys::Failed> {
    let target = files::Target::make(Rc::downgrade(window));
    // SAFETY: the thread runs the window's messages, as this needs, and the
    // system keeps a reference to the target of its own.
    unsafe {
        OleInitialize(ptr::null_mut()).ok("OleInitialize")?;
        RegisterDragDrop(window.handle(), target.as_ptr()).ok("RegisterDragDrop")?;
    }
    Ok(target)
}

/// What wakes the loop with a message to `window`, from any thread.
pub(crate) fn wake(window: &Window) -> impl Fn() + Send + Sync + 'static {
    let (woken, handle) = (window.woken.clone(), window.handle() as usize);
    move || {
        if !woken.swap(true, Ordering::AcqRel) {
            // SAFETY: the message has no arguments. A window that closed takes none.
            let posted = unsafe { PostMessageW(handle as Hwnd, messages::WM_WAKE, 0, 0) };
            if posted == 0 {
                woken.store(false, Ordering::Release);
            }
        }
    }
}

#[cfg(test)]
mod tests;
