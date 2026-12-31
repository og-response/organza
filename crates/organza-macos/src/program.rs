//! The windows of the program. All of them share the main thread, and so do their pages.
//!
//! The system's event loop calls the view of each window by itself. Here is what they have in common: the closures that
//! other threads queue, what a page asks about another window, the menu bar, and what happens when a window closes.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::{mem, process};

use organza::{App, NewWindow, PageTask, Ui, WindowId, WindowOptions};
use organza_shell::queue;

use crate::mac::{make_window, show};
use crate::menu;
use crate::renderer::Renderer;
use crate::sys::appkit::{NSApplication, NSMenu, NSWindow};
use crate::sys::dispatch::on_main_queue;
use crate::sys::foundation::NSObject;
use crate::sys::geometry::CGPoint;
use crate::sys::runtime::ObjectType;
use crate::sys::{MainThreadMarker, Retained};
use crate::view::OrganzaView;
use crate::{messages, subclass};

/// What the windows have in common.
struct Program {
    /// Its name in the menu bar.
    title: String,
    /// Whether it has a menu bar.
    has_bar: bool,
    /// Asks a program that has an event loop of its own to quit. None for one that is Organza's.
    quit: Option<Rc<dyn Fn()>>,
}

subclass! {
    /// What the application asks before it ends.
    pub(crate) struct OrganzaProgram: NSObject, state: (), protocols: ["NSApplicationDelegate"];
    const PROGRAM_METHODS;

    /// Quit in the menu and in the Dock, and the end of the session, ask each window first.
    override "applicationShouldTerminate:" fn application_should_terminate(&self, _app: &NSApplication) -> usize {
        usize::from(may_end())
    }
}

messages! {
    /// What the tests ask the runtime about.
    const PROGRAM_SENT;

    impl OrganzaProgram {
        super_init with_state() -> Retained<OrganzaProgram> = "init";
    }
}

/// Whether all windows may close. The first that may not has the rest left alone, so that one question is asked at a time.
fn may_end() -> bool {
    VIEWS.with_borrow(Vec::clone).iter().all(|view| view.may_close())
}

/// What the pages asked about other windows.
#[derive(Default)]
struct Asked {
    windows: Vec<NewWindow>,
    tasks: Vec<(WindowId, PageTask)>,
}

thread_local! {
    static HEARS: OnceCell<Retained<OrganzaProgram>> = const { OnceCell::new() };
    static PROGRAM: RefCell<Program> =
        const { RefCell::new(Program { title: String::new(), has_bar: false, quit: None }) };
    /// The views of the windows, the oldest first. Only the main thread has any.
    static VIEWS: RefCell<Vec<Retained<OrganzaView>>> = const { RefCell::new(Vec::new()) };
    static ASKED: RefCell<Asked> = const { RefCell::new(Asked { windows: Vec::new(), tasks: Vec::new() }) };
}

/// Says what the windows that open from now on have in common.
pub(crate) fn begin(title: String, has_bar: bool, quit: Option<Rc<dyn Fn()>>) {
    PROGRAM.set(Program { title, has_bar, quit });
}

/// Asks a program that has an event loop of its own to quit.
pub(crate) fn ask_to_quit() {
    if let Some(quit) = PROGRAM.with_borrow(|program| program.quit.clone()) {
        quit();
    }
}

/// Whether the program is Organza's alone.
fn is_ours() -> bool {
    PROGRAM.with_borrow(|program| program.quit.is_none())
}

/// Opens a window with the page that `build` makes, and shows it.
pub(crate) fn open(
    mtm: MainThreadMarker,
    options: WindowOptions,
    renderer: Renderer,
    build: impl FnOnce(&mut Ui) -> Box<dyn App>,
) {
    let app = NSApplication::shared(mtm);
    let last = VIEWS.with_borrow(|views| views.last().and_then(|view| view.window()));
    let bar = PROGRAM.with_borrow(|program| match &program.quit {
        _ if !program.has_bar => None,
        None => Some(menu::build_bar(mtm, &program.title, &options.menus)),
        Some(_) => Some(menu::guest_bar(mtm, &program.title, &options.menus)),
    });
    if last.is_none() && is_ours() {
        app.set_main_menu(bar.as_deref());
        HEARS.with(|hears| {
            let hears = hears.get_or_init(|| OrganzaProgram::with_state(()));
            // SAFETY: the class has a method of the protocol, and the thread keeps the object for good.
            unsafe { app.set_delegate(Some(hears.as_object())) };
        });
    }
    let activate = options.activate;
    let (window, view) = make_window(mtm, options, renderer, build);
    if let Some(last) = last.filter(|_| !window.is_zoomed()) {
        // A little lower and to the right, so that both can be seen.
        window.cascade(last.cascade(CGPoint { x: 0., y: 0. }));
    }
    view.keep(Kept { window: window.clone(), bar, before: None });
    show(&app, &window, activate);
}

/// `view` has the page of the window `id` from now on.
pub(crate) fn join(view: &Retained<OrganzaView>, id: WindowId) {
    VIEWS.with_borrow_mut(|views| views.push(view.clone()));
    queue::open(id);
    queue::attach(schedule);
    // What was queued before there was a window.
    schedule();
}

/// The view of the oldest window that is open.
pub(crate) fn first() -> Option<Retained<OrganzaView>> {
    VIEWS.with_borrow(|views| views.iter().find(|view| view.is_open()).cloned())
}

/// Has the main thread run what is queued, after the current event.
fn schedule() {
    on_main_queue(run_queued);
}

/// Gives the closures that other threads queued to their pages, in order.
fn run_queued() {
    for view in VIEWS.with_borrow(Vec::clone) {
        let Some(id) = view.id().filter(|id| queue::pending(*id)) else { continue };
        if view.is_busy() {
            schedule();
            continue;
        }
        for job in queue::take(id) {
            view.act(job);
        }
    }
}

/// Opens the windows that a page asked for, and does what it wants done on others, after the current event.
pub(crate) fn ask(mut windows: Vec<NewWindow>, mut tasks: Vec<(WindowId, PageTask)>) {
    if windows.is_empty() && tasks.is_empty() {
        return;
    }
    ASKED.with_borrow_mut(|asked| {
        asked.windows.append(&mut windows);
        asked.tasks.append(&mut tasks);
    });
    on_main_queue(follow_pages);
}

fn follow_pages() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Asked { windows, tasks } = ASKED.take();
    for NewWindow { id, options, build } in windows {
        let build = |ui: &mut Ui| {
            ui.set_window_id(id);
            build(ui)
        };
        match Renderer::new() {
            Ok(renderer) => open(mtm, options, renderer, build),
            Err(err) => {
                eprintln!("organza: another window: {err}");
                queue::close(id);
            }
        }
    }
    for (id, task) in tasks {
        let view =
            VIEWS.with_borrow(|views| views.iter().find(|view| view.is_open() && view.id() == Some(id)).cloned());
        match view {
            Some(view) if view.is_busy() => ask(Vec::new(), vec![(id, task)]),
            Some(view) => view.act(task),
            None => {}
        }
    }
}

/// Lets go of the windows that closed, once AppKit is done with them. A program that is Organza's ends with its last
/// window.
pub(crate) fn end_closed() {
    let (gone, open): (Vec<_>, Vec<_>) = VIEWS.take().into_iter().partition(|view| view.is_gone());
    let was_last = !gone.is_empty() && open.is_empty();
    VIEWS.set(open);
    // It ran already, unless the page was in use when the window closed.
    gone.iter().for_each(|view| view.run_closing());
    if was_last && is_ours() {
        process::exit(0);
    }
    gone.iter().for_each(|view| view.leave());
}

/// What holds a window while it is open, since AppKit does not.
pub(crate) struct Kept {
    window: Retained<NSWindow>,
    /// Its menu bar, shown while it has the keyboard.
    bar: Option<Retained<NSMenu>>,
    /// The bar of the program that `bar` took the place of, while it does.
    before: Option<Option<Retained<NSMenu>>>,
}

impl Kept {
    /// The window got the keyboard, or lost it. Its bar takes the place of the one that a program of its own has, and
    /// gives it back. In a program that is Organza's the bar of the last window with the keyboard stays.
    pub(crate) fn show_bar(&mut self, app: &NSApplication, show: bool) {
        let Some(bar) = &self.bar else { return };
        if show && is_ours() {
            app.set_main_menu(Some(bar));
        } else if show && self.before.is_none() {
            self.before = Some(app.main_menu());
            app.set_main_menu(Some(bar));
        } else if !show && let Some(before) = mem::take(&mut self.before) {
            app.set_main_menu(before.as_deref());
        }
    }

    /// Gives the window up: it has no delegate and no content any more.
    pub(crate) fn let_go(self) {
        // SAFETY: the window has no delegate from here on.
        unsafe { self.window.set_delegate(None) };
        self.window.set_content_view(None);
    }
}
