//! The windows: each is opened as its options ask, and one thread runs the pages of all of them.
//!
//! The parts, each in its own module:
//!
//! - `wayland` and `x11`: the two systems that show windows, each a [`Host`].
//! - `keyboard`: the keys of the user, which both give as numbers.
//! - `access`: the page for a screen reader.
//!
//! [`Live`] is the page and what draws it. One step of the loop gives it what the
//! host heard, the closures that other threads queued, and then a turn, which
//! runs the app and draws when something changed. Then the thread sleeps until
//! the system says something, until a time that the page asked for, or, after a
//! frame, until the window can take the next one. So a frame starts with the
//! newest input, and a page that stands still costs nothing.
//!
//! [`Program`] is the loop: a step of every window, what their pages asked for about
//! other windows, and the sleep until one of them has something to do.

use std::io::{self, Read, Write};
use std::ops::ControlFlow;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{process, thread};

use organza::{
    App, Clipboard, Cursor, FileDialog, FileDialogId, NewWindow, Notification, NotificationId, Point, PointerButton,
    Rect, Size, Ui, WindowCommand, WindowId, WindowOptions, div,
};
use organza_shell::{Edge, KeyPress, Modifiers, Shell, Turn, Wheel, queue};

use crate::access::{self, Place, link::Link};
use crate::copied::{self, Copied};
use crate::notifications::{Center, Told};
use crate::renderer::Renderer;
use crate::sys::poll::Wait;
use crate::text::Text;
use crate::{wayland, x11};

/// How long a frame that the window could not take waits before it is asked
/// again. Each refusal in a row doubles it, up to [`LONGEST_RETRY`].
const RETRY: Duration = Duration::from_millis(16);

/// The longest wait between two tries.
const LONGEST_RETRY: Duration = Duration::from_millis(512);

/// How long the window may take to show a frame. Longer, and nobody sees it: the system does
/// not say so of a window that is covered or on another desktop.
const LONGEST_FRAME: Duration = Duration::from_millis(500);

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
    let mut program = Program::new().unwrap_or_else(|err| fail(err));
    if let Err(err) = program.open(options, build).and_then(|()| program.run()) {
        fail(err);
    }
    process::exit(0)
}

/// Opens the window in the session that this is: of Wayland, or else of X11.
fn open(options: &WindowOptions) -> io::Result<Rc<dyn Host>> {
    if let Some(connection) = wayland::connect() {
        return Ok(wayland::Window::open(connection, options)?);
    }
    Ok(x11::Window::open(options)?)
}

/// Prints `error` to stderr and exits with status 1.
fn fail(error: impl std::fmt::Display) -> ! {
    eprintln!("organza: {error}");
    process::exit(1)
}

/// The points a window that fits leaves free on its screen, for the panels of the desktop and the title bar.
const SPARE: f64 = 40.;

/// Whether the window that `options` ask for fits on a screen of this size in points.
pub fn has_room(options: &WindowOptions, (width, height): (f64, f64)) -> bool {
    options.width + SPARE <= width && options.height + SPARE <= height
}

/// Something that happened to the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// It has another size, scale or state: see [`Host::page`].
    Resized,
    /// Its pixels are gone, or never were there.
    Redraw,
    /// It can take the next frame.
    Ready,
    /// The user closes it.
    Close,
    /// Nobody can see it, or somebody can again.
    Visible(bool),
    /// It is on another display, which may show more or fewer frames a second.
    Display,
    /// The pointer is at this place of the page.
    Moved(Point),
    /// The pointer left the page.
    Left,
    /// The main button went down or up.
    Button(bool),
    /// Another button went down.
    Other(PointerButton),
    Wheel(Wheel),
    /// The modifier keys that are held now.
    Held(Modifiers),
    Key(KeyPress),
    /// The input method shows this text, with a part of it chosen. Empty: it shows none.
    Compose(String, Option<(usize, usize)>),
    /// The input method types this text.
    Commit(String),
    /// The keyboard came to the window or left it.
    Focus(bool),
    /// Files are held over this place, let go there, or left the window. Those of [`Host::drag_out`] need no names.
    FilesOver(Point, Rc<[PathBuf]>),
    FilesDropped(Point, Vec<PathBuf>),
    FilesLeft,
    /// The drag of [`Host::drag_out`] is over.
    DragEnded,
}

/// Where text is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    /// The caret in the window, in points.
    pub rect: Rect,
    pub is_password: bool,
}

/// The window's page: its size in device pixels, how many of them a point has, and whether the window is maximized.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub maximized: bool,
}

/// The shape of the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Of(Cursor),
    /// On an edge that resizes the window.
    At(Edge),
}

/// A window of the system, which the page runs in. Everything is asked on the window's thread.
pub trait Host {
    /// What draws into the window. It is asked for once.
    fn renderer(&self) -> io::Result<Renderer>;

    fn page(&self) -> Page;

    /// Where the page is on the screen.
    fn place(&self) -> Place;

    /// Sends what was asked, and hears what the system says. It sleeps until then, or until one of
    /// `others` has something to read, or as long as `until` says. It does not when an event waits already.
    fn wait(&self, others: &[RawFd], until: Wait) -> io::Result<()>;

    /// What it hears the system through, and how long it has nothing to do while nothing comes there. It is asked
    /// after a [`Host::wait`] that did not sleep, by a loop that sleeps for other windows too.
    fn hears(&self) -> (Vec<RawFd>, Wait);

    /// The next thing that happened.
    fn next(&self) -> Option<Event>;

    /// A frame follows: the system is asked to say when the window can take the one after it.
    fn frame(&self);

    /// A frame was given to the system.
    fn drawn(&self);

    /// The frames that the display of the window shows in a second.
    fn refresh_rate(&self) -> Option<f32>;

    /// Whether the edges of the page resize the window.
    fn has_edges(&self) -> bool;

    /// Moves or resizes the window with the pointer, whose button is down.
    fn move_by_pointer(&self);
    fn resize_by_pointer(&self, edge: Edge);

    fn minimize(&self);
    fn toggle_maximize(&self);

    /// Shows the window before all others. `token` is what the desktop gave for a click outside of the window.
    fn to_front(&self, token: Option<String>);

    fn show_shape(&self, shape: Shape);

    /// The input method types here. `None`: nothing takes text.
    fn show_caret(&self, caret: Option<Caret>);

    /// The page ended the composition itself: what the input method still has of it is dropped.
    fn stop_composing(&self);

    /// The window as a portal names it, for the dialogs that belong to it.
    fn name(&self) -> String;

    /// Drags files out of the window with the pointer, whose button is down. From now on the page hears of the
    /// pointer only by the events of files, until [`Event::DragEnded`].
    fn drag_out(&self, files: Vec<PathBuf>);

    fn clipboard(&self) -> Box<dyn Clipboard>;
}

/// The size of a page in points.
fn size_in_points(page: &Page) -> Size {
    Size { w: (f64::from(page.width) / page.scale) as f32, h: (f64::from(page.height) / page.scale) as f32 }
}

/// What wakes the thread of the windows, from any other.
struct Alarm {
    end: UnixStream,
    /// Whether it rings already.
    rings: Arc<AtomicBool>,
}

impl Alarm {
    /// Rings for every closure that another thread queues.
    fn new() -> io::Result<Alarm> {
        let (end, other) = UnixStream::pair()?;
        end.set_nonblocking(true)?;
        other.set_nonblocking(true)?;
        let rings = Arc::new(AtomicBool::new(false));
        let wake = rings.clone();
        queue::attach(move || {
            if !wake.swap(true, Ordering::AcqRel) {
                // It has room for a byte, as there is one at a time. When the window is gone nobody hears it.
                let _ = (&other).write(&[0]);
            }
        });
        Ok(Alarm { end, rings })
    }

    /// Silent until it rings for something new.
    fn stop(&self) {
        if self.rings.swap(false, Ordering::AcqRel) {
            let _ = (&self.end).read(&mut [0; 8]);
        }
    }
}

/// The windows of the program. They share its thread.
pub struct Program {
    windows: Vec<Live>,
    alarm: Alarm,
}

impl Program {
    pub fn new() -> io::Result<Program> {
        Ok(Program { windows: Vec::new(), alarm: Alarm::new()? })
    }

    /// Opens a window with the page that `build` makes.
    pub fn open(&mut self, options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> io::Result<()> {
        self.windows.push(Live::new(open(&options)?, options, build)?);
        Ok(())
    }

    /// Runs the pages until the last window closes.
    fn run(&mut self) -> io::Result<()> {
        while !self.windows.is_empty() {
            let rest = self.step()?;
            self.sleep(rest)?;
        }
        Ok(())
    }

    /// One step of every window. Says how long to sleep then.
    pub fn step(&mut self) -> io::Result<Wait> {
        self.alarm.stop();
        let mut rest = Wait::Forever;
        for window in &mut self.windows {
            rest = rest.sooner(window.step()?);
            // It costs the first frame nothing.
            window.listen_to_readers();
        }
        Ok(if self.follow_pages() { Wait::Not } else { rest })
    }

    /// Opens the windows that pages asked for, lets go of those that closed, and does what a page wants done on another
    /// one. True when that gives a window something to do.
    fn follow_pages(&mut self) -> bool {
        let (mut new, mut tasks) = (Vec::new(), Vec::new());
        for window in &mut self.windows {
            let ui = window.shell.ui();
            new.append(&mut ui.take_new_windows());
            tasks.append(&mut ui.take_window_tasks());
        }
        let has_more = !new.is_empty() || !tasks.is_empty();
        // Before the closed ones go: an X server may start over when its last client leaves, and drops who comes then.
        for NewWindow { id, options, build } in new {
            let opened = self.open(options, |ui| {
                ui.set_window_id(id);
                build(ui)
            });
            if let Err(err) = opened {
                eprintln!("organza: another window: {err}");
                queue::close(id);
            }
        }
        if self.windows.iter().any(|window| window.closed) {
            self.let_go();
        }
        for (id, task) in tasks {
            if let Some(window) = self.windows.iter_mut().find(|window| window.shell.page().window_id() == id) {
                window.do_job(task);
            }
        }
        has_more
    }

    /// Drops the windows that closed. What one of them copied is still there to be pasted: another one has it then.
    fn let_go(&mut self) {
        let copied = copied::ours();
        self.windows.retain(|window| !window.closed);
        if let Some((copied, window)) = copied.zip(self.windows.first())
            && Rc::strong_count(&copied) == 1
        {
            let mut clipboard = window.host.clipboard();
            match &*copied {
                Copied::Text(text) => clipboard.write(text),
                Copied::Files(files) => clipboard.write_files(files),
                Copied::Picture(png) => clipboard.write_picture(png),
            }
        }
    }

    /// Sleeps until a window hears something or another thread rings, or as long as `rest` says.
    pub fn sleep(&self, mut rest: Wait) -> io::Result<()> {
        let Some((last, others)) = self.windows.split_last() else { return Ok(()) };
        let mut files = vec![self.alarm.end.as_raw_fd()];
        for window in others {
            // What it asked is sent, and what waits is taken in.
            window.host.wait(&[], Wait::Not)?;
            let (hears, until) = window.host.hears();
            files.extend(hears);
            rest = rest.sooner(until);
        }
        last.host.wait(&files, rest)
    }
}

/// The page of a window, the app and what draws them.
pub struct Live {
    /// It goes before the window that it draws into.
    renderer: Renderer,
    shell: Shell,
    host: Rc<dyn Host>,
    closed: bool,
    /// Whether the window can take a frame, and when it took the last one.
    ready: bool,
    drawn: Instant,
    /// Whether the system says that somebody can see the window, and whether the page takes it for seen.
    visible: bool,
    seen: bool,
    /// The wait before a refused frame is tried again.
    retry: Duration,
    /// Whether the page showed text that the input method composes.
    composing: bool,
    shape: Shape,
    caret: Option<Caret>,
    readers: Readers,
    notices: Notices,
}

/// What screen readers are told of the window.
struct Readers {
    /// The thread that tells them, once the window is there. An error: there is none.
    link: Option<io::Result<Link>>,
    title: String,
    /// Whether the window has the keyboard.
    has_keyboard: bool,
    /// The place that they were told last, when somebody listens, and whether something may have changed since.
    shown_at: Option<Place>,
    is_new: bool,
}

impl Live {
    /// The page that `build` makes, in the window `host`.
    pub fn new(
        host: Rc<dyn Host>,
        options: WindowOptions,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
    ) -> io::Result<Live> {
        let mut renderer = host.renderer()?;
        renderer.set_clear(options.clear);
        let page = host.page();
        renderer.resize(page.width, page.height);
        let text = Text::with_app_fonts(&renderer, options.fonts);
        let title = options.title;
        let mut ui = Ui::new(Box::new(text), size_in_points(&page), page.scale as f32, div().size_full());
        ui.set_clipboard(host.clipboard());
        ui.set_window_maximized(page.maximized);
        ui.set_drags_out(true);
        let app = build(&mut ui);
        let id = ui.window_id();
        queue::open(id);
        let mut shell = Shell::new(ui, app, options.menus);
        shell.set_max_fps(options.max_fps);
        shell.set_edges(host.has_edges());
        shell.set_refresh_rate(host.refresh_rate());
        shell.ui().request_frame();
        Ok(Live {
            host,
            renderer,
            shell,
            closed: false,
            ready: true,
            drawn: Instant::now(),
            visible: true,
            seen: true,
            retry: RETRY,
            composing: false,
            shape: Shape::Of(Cursor::Default),
            caret: None,
            readers: Readers { link: None, title, has_keyboard: false, shown_at: None, is_new: false },
            notices: Notices { window: id, center: None, token: Arc::default() },
        })
    }

    /// From now on a screen reader is told of the window, when there is one.
    pub fn listen_to_readers(&mut self) {
        if !self.closed {
            let window = self.shell.page().window_id();
            self.readers.link.get_or_insert_with(|| Link::start(window));
        }
    }

    /// Shows screen readers the page, when something may have changed.
    fn tell_readers(&mut self) {
        let Some(Ok(link)) = &self.readers.link else { return };
        if !link.is_wanted() {
            self.readers.shown_at = None;
            return;
        }
        let place = Some(self.host.place());
        if std::mem::replace(&mut self.readers.shown_at, place) != place || self.readers.is_new {
            self.readers.is_new = false;
            let (title, has_keyboard) = (&self.readers.title, self.readers.has_keyboard);
            link.show(access::Page::new(self.shell.ui(), title, has_keyboard, self.host.place()));
        }
    }

    /// One step of the loop: the page hears what happened, and draws if it has to. Says how long to sleep then.
    pub fn step(&mut self) -> io::Result<Wait> {
        self.hear();
        if self.closed {
            return Ok(Wait::Not);
        }
        let window = self.shell.page().window_id();
        for job in queue::take(window) {
            self.do_job(job);
        }
        self.follow_composition();
        if self.obey().is_break() {
            return Ok(Wait::Not);
        }
        self.show_shape_and_caret();
        let now = Instant::now();
        let late = self.drawn + LONGEST_FRAME;
        self.see(self.visible && (self.ready || now < late));
        let rest = if self.ready || !self.seen { self.turn(now)? } else { Wait::Until(late) };
        self.tell_readers();
        Ok(if queue::pending(window) { Wait::Not } else { rest })
    }

    /// Runs what something else than the user has to do on the page.
    fn do_job(&mut self, job: impl FnOnce(&mut Ui)) {
        self.readers.is_new = true;
        self.shell.run_job(job);
    }

    /// Whether the page is taken for seen. One that is not gives memory back and stops its animations.
    fn see(&mut self, seen: bool) {
        if std::mem::replace(&mut self.seen, seen) != seen {
            self.shell.set_visible(seen);
        }
    }

    /// Gives the page what happened since the last step.
    fn hear(&mut self) {
        while !self.closed
            && let Some(event) = self.host.next()
        {
            self.take(event);
        }
    }

    fn take(&mut self, event: Event) {
        self.readers.is_new |= !matches!(event, Event::Ready | Event::Moved(_));
        match event {
            Event::Resized => return self.resize(),
            Event::Redraw => return self.shell.request_frame(),
            Event::Ready => {
                self.ready = true;
                return;
            }
            Event::Close => return self.close_if_allowed(),
            Event::Visible(visible) => {
                self.visible = visible;
                return;
            }
            Event::Display => return self.shell.set_refresh_rate(self.host.refresh_rate()),
            Event::Moved(at) => return self.shell.pointer_moved(at),
            Event::Left => return self.shell.pointer_left(),
            Event::Wheel(wheel) => return self.shell.wheel(wheel),
            Event::Held(modifiers) => return self.shell.modifiers(modifiers),
            Event::Compose(text, chosen) => {
                self.shell.preedit(&text, chosen);
                self.composing = self.is_composing();
                return;
            }
            Event::Commit(text) => {
                self.shell.commit(&text);
                self.composing = self.is_composing();
                return;
            }
            Event::Button(pressed) => {
                if let Some(edge) = self.shell.button(pressed) {
                    self.host.resize_by_pointer(edge);
                }
            }
            Event::Other(button) => _ = self.shell.other_button(button),
            Event::Key(press) => {
                self.shell.key(&press);
            }
            Event::Focus(focused) => {
                self.readers.has_keyboard = focused;
                self.shell.focus_changed(focused);
            }
            Event::FilesOver(at, files) => {
                let ui = self.shell.ui();
                ui.files_over(ui.window_to_page(at), &files);
            }
            Event::FilesDropped(at, files) => {
                let ui = self.shell.ui();
                ui.files_drop(ui.window_to_page(at), files);
            }
            Event::FilesLeft => self.shell.ui().files_exit(),
            Event::DragEnded => self.shell.files_out_ended(),
        }
        self.follow_composition();
    }

    /// Whether the focused input shows text that is being composed.
    fn is_composing(&mut self) -> bool {
        let ui = self.shell.ui();
        ui.focused_input().and_then(|id| ui.input_marked(id)).is_some()
    }

    /// Tells the input method when the page ended the composition, as a click beside the input does.
    fn follow_composition(&mut self) {
        let composing = self.is_composing();
        if std::mem::replace(&mut self.composing, composing) && !composing {
            self.host.stop_composing();
        }
    }

    fn close_if_allowed(&mut self) {
        if self.shell.may_close() {
            self.close();
        }
    }

    /// Runs the app's closing callback and ends the loop.
    fn close(&mut self) {
        self.shell.close();
        queue::close(self.shell.page().window_id());
        self.closed = true;
    }

    /// Does what the page asked of the window. Breaks once the window closed.
    fn obey(&mut self) -> ControlFlow<()> {
        for command in self.shell.take_commands() {
            match command {
                WindowCommand::Minimize => self.host.minimize(),
                WindowCommand::ToggleMaximize => self.host.toggle_maximize(),
                WindowCommand::Close => self.close_if_allowed(),
                WindowCommand::Move => self.host.move_by_pointer(),
                WindowCommand::ToFront => self.host.to_front(self.notices.token()),
            }
        }
        if let Some(mut files) = self.shell.ui().take_files_out() {
            files.retain(|file| file.symlink_metadata().is_ok());
            if files.is_empty() {
                self.shell.files_out_ended();
            } else {
                self.host.drag_out(files);
            }
        }
        if let Some((id, dialog)) = self.shell.take_file_dialog() {
            show_file_dialog(self.shell.page().window_id(), self.host.name(), id, dialog);
        }
        while let Some((id, notification)) = self.shell.ui().take_notification() {
            self.notices.show(id, notification);
        }
        if self.closed { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    }

    /// The window has another size, scale or state: layout runs again and the renderer follows.
    fn resize(&mut self) {
        let page = self.host.page();
        self.shell.set_maximized(page.maximized);
        self.shell.resized(size_in_points(&page), page.scale);
        // The system waits for a frame of the new size, whatever became of the last one.
        self.ready |= self.renderer.resize(page.width, page.height);
    }

    /// Shows the pointer shape of the page, and tells the input method where the caret is, when either changed.
    fn show_shape_and_caret(&mut self) {
        let edge = self.shell.edge();
        let ui = self.shell.ui();
        let shape = edge.map_or_else(|| Shape::Of(ui.cursor()), Shape::At);
        let caret = ui.focused_input().and_then(|id| {
            Some(Caret { rect: ui.page_to_window(ui.caret_rect(id)?), is_password: ui.is_password(id) })
        });
        if std::mem::replace(&mut self.shape, shape) != shape {
            self.host.show_shape(shape);
        }
        if std::mem::replace(&mut self.caret, caret) != caret {
            self.host.show_caret(caret);
        }
    }

    /// Runs the app when something is due, and draws or gives memory back.
    fn turn(&mut self, now: Instant) -> io::Result<Wait> {
        let turn = self.shell.turn(now);
        if self.obey().is_break() {
            return Ok(Wait::Not);
        }
        if turn == Turn::Draw {
            return self.draw();
        }
        if let Some(how) = self.shell.trim(now) {
            self.renderer.trim(how);
        }
        let due = if let Turn::WaitUntil(at) = turn { Some(at) } else { None };
        let next = [due, self.shell.trim_at()].into_iter().flatten().min();
        Ok(next.map_or(Wait::Forever, Wait::Until))
    }

    /// Presents the page. A frame the window could not take is asked for again.
    fn draw(&mut self) -> io::Result<Wait> {
        self.host.frame();
        if self.renderer.present(self.shell.ui())? {
            self.host.drawn();
            self.answer_pictures();
            self.readers.is_new = true;
            (self.retry, self.ready, self.drawn) = (RETRY, false, Instant::now());
            return Ok(Wait::Until(self.drawn + LONGEST_FRAME));
        }
        self.shell.request_frame();
        let rest = Wait::Until(Instant::now() + self.retry);
        self.retry = (self.retry * 2).min(LONGEST_RETRY);
        Ok(rest)
    }

    /// Gives the page the pictures that it asked for. They have the pixels of the frame that was just drawn.
    fn answer_pictures(&mut self) {
        if self.shell.page().wants_picture() {
            let page = self.host.page();
            let size = (page.width as usize, page.height as usize);
            let pixels = self.renderer.capture(self.shell.ui(), size.0, size.1);
            self.shell.ui().answer_pictures(size, pixels);
        }
    }
}

/// The notifications of the window.
struct Notices {
    window: WindowId,
    /// The thread that shows them, from the first one on.
    center: Option<Center>,
    /// What came with the last click on one. With it the desktop lets the window come to the front.
    token: Arc<Mutex<Option<String>>>,
}

impl Notices {
    fn show(&mut self, id: NotificationId, notification: Notification) {
        // The bus may have gone since the last one, and be there again.
        if self.center.as_ref().is_none_or(|center| center.show(id, notification.clone()).is_err()) {
            let started = self.start().and_then(|center| center.show(id, notification).map(|()| center));
            self.center = started.map_err(|err| eprintln!("organza: notifications: {err}")).ok();
        }
    }

    fn start(&self) -> io::Result<Center> {
        let (window, kept) = (self.window, self.token.clone());
        Center::start(program(), move |told| {
            let kept = kept.clone();
            let tell = move |ui: &mut Ui| match told {
                Told::Clicked(id, token) => {
                    *kept.lock().unwrap_or_else(PoisonError::into_inner) = token;
                    ui.bring_window_to_front();
                    ui.click_notification(id);
                }
                Told::Gone(id) => ui.end_notification(id),
            };
            queue::push_to(window, Box::new(tell));
        })
    }

    fn token(&self) -> Option<String> {
        self.token.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The name of the program, by which a desktop finds its icon.
pub fn program() -> String {
    let path = std::env::current_exe().unwrap_or_default();
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Shows `dialog` over the window that portals call `parent`, on a thread of its own, so the page
/// goes on under it. The page of `window` gets the answer as a job of its loop.
fn show_file_dialog(window: WindowId, parent: String, id: FileDialogId, dialog: FileDialog) {
    let report = |err: io::Error| {
        eprintln!("organza: the file dialog: {err}");
        Vec::new()
    };
    let answer = move |files| queue::push_to(window, Box::new(move |ui: &mut Ui| ui.answer_file_dialog(id, files)));
    let shown = thread::Builder::new()
        .name("file dialog".into())
        .spawn(move || answer(crate::show_file_dialog(&parent, &dialog).unwrap_or_else(report)));
    if let Err(err) = shown {
        answer(report(err));
    }
}

#[cfg(test)]
pub mod testing;
