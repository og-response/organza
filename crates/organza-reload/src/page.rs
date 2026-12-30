//! The pages that are drawn anew, and the two sides of a change: the program asks, and the loaded library, which has a
//! copy of all this code, answers.

use std::any::{Any, TypeId, type_name};
use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use organza::{El, Ui, View, WeakView, WindowId, div, rgb, text};
use organza_shell::queue;

use crate::watch;

/// A page that [`view!`](crate::view) made.
pub struct Page {
    /// The name of the function that the library exports for it, with a zero at the end.
    pub name: String,
    window: WindowId,
    /// What [`number_of`] says of the state.
    state: u64,
    /// The `WeakView`, whose type only the code of the page knows.
    view: Box<dyn Any>,
}

/// The pages of the program. A library that was loaded adds its own to the same list.
type Pages = RefCell<Vec<Rc<Page>>>;

/// Whether this code was loaded by a program that has the same code. That one looks at the files.
static IS_LOADED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static PAGES: Cell<Option<&'static Pages>> = const { Cell::new(None) };
}

/// The list of this thread, which is the one with the windows. It lives as long as the program.
pub fn pages() -> &'static Pages {
    PAGES.get().unwrap_or_else(|| {
        let made: &'static Pages = Box::leak(Box::default());
        PAGES.set(Some(made));
        made
    })
}

/// What the program tells the library. The first two fields say whether the library may read the rest.
#[repr(C)]
#[doc(hidden)]
pub struct Ask {
    size: usize,
    /// Tells one build of Organza from another.
    organza: u64,
    state: u64,
    /// The `WeakView` of the page, and the `Ui` it is in.
    view: *const (),
    ui: *mut Ui,
    pages: &'static Pages,
    queue: queue::Shared,
    /// Where the names of the windows start that the library opens.
    windows: u64,
}

/// A number that two copies of this code have in common when they were built from the same version of Organza by the same
/// compiler, with the same features: only then are the values of one the values of the other.
fn organza_type() -> u64 {
    let mut hasher = DefaultHasher::new();
    (TypeId::of::<Ui>(), TypeId::of::<queue::Shared>(), TypeId::of::<Page>()).hash(&mut hasher);
    hasher.finish()
}

/// The name, the size and the alignment of a type in one number. Those of the app's types are not the same `TypeId` in a
/// program and in a library.
fn number_of<S>() -> u64 {
    let mut hasher = DefaultHasher::new();
    (type_name::<S>(), size_of::<S>(), align_of::<S>()).hash(&mut hasher);
    hasher.finish()
}

/// How a library answers: whether the page has the new `draw` now.
pub type Answer = extern "C" fn(&Ask) -> bool;

impl Page {
    /// Asks the library to draw the page from now on. `library` counts the libraries.
    pub fn renew(&self, ui: &mut Ui, answer: Answer, library: u64) -> bool {
        answer(&Ask {
            size: size_of::<Ask>(),
            organza: organza_type(),
            state: self.state,
            view: std::ptr::from_ref(&*self.view).cast(),
            ui,
            pages: pages(),
            queue: queue::shared(),
            windows: library << 32,
        })
    }

    /// The window that the page is in.
    pub fn window(&self) -> WindowId {
        self.window
    }
}

/// The library's side of a change: gives the page of `ask` the `draw` of the new code.
#[doc(hidden)]
pub fn answer<S: 'static>(ask: &Ask, draw: impl Fn(&S, &View<S>) -> El + 'static) -> bool {
    if ask.size != size_of::<Ask>() || ask.organza != organza_type() || ask.state != number_of::<S>() {
        return false;
    }
    IS_LOADED.store(true, Ordering::Relaxed);
    PAGES.set(Some(ask.pages));
    queue::share(ask.queue);
    WindowId::start_at(ask.windows);
    // SAFETY: the program made `ask` in `Page::renew` for this call, from the page's own `Ui`, which it holds alone, and
    // from the `WeakView` that `start` boxed. Both sides were built by one compiler from one version of Organza, as the
    // number says, so `Ui` and `WeakView` are the same to both. `S` is the state of the function with this name in both,
    // and the program loads no library in which the text of a type is another one: see `shape`.
    let (ui, view) = unsafe { (&mut *ask.ui, &*ask.view.cast::<WeakView<S>>()) };
    if let Some(view) = view.upgrade() {
        view.set_draw(ui, guarded(draw));
    }
    true
}

/// Makes the view of a page. The first one starts the thread that looks at the source files.
#[doc(hidden)]
pub fn start<S: 'static>(
    ui: &mut Ui,
    state: S,
    draw: impl Fn(&S, &View<S>) -> El + 'static,
    name: &str,
    (cargo, package, module): (&'static str, &'static str, &'static str),
) -> View<S> {
    let view = View::new(state, guarded(draw));
    if IS_LOADED.load(Ordering::Relaxed) || watch::begin(cargo, package, module) {
        let (window, state) = (ui.window_id(), number_of::<S>());
        view.stay(ui);
        let page = Page { name: name.into(), window, state, view: Box::new(view.downgrade()) };
        pages().borrow_mut().push(Rc::new(page));
    }
    view
}

/// `draw`, but for a panic in it, which is shown in the place of the page while a window is open. It is caught in the copy
/// of the code where it happened, as Rust cannot catch one that comes from another library.
fn guarded<S: 'static>(draw: impl Fn(&S, &View<S>) -> El + 'static) -> impl Fn(&S, &View<S>) -> El + 'static {
    move |state, view| {
        catch_unwind(AssertUnwindSafe(|| draw(state, view))).unwrap_or_else(|panic| {
            if !queue::has_window() {
                resume_unwind(panic);
            }
            let said = panic.downcast_ref::<String>().map(String::as_str);
            broken(said.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("no message"))
        })
    }
}

/// What is shown in the place of a page that could not be drawn.
fn broken(said: &str) -> El {
    let line = |line: &str, size| text(line).text_size(size).text_color(rgb(0x8A1C1C));
    div()
        .size_full()
        .flex_col()
        .gap(8.)
        .p(24.)
        .bg(rgb(0xFFF3F1))
        .child(line("The page panicked", 17.))
        .child(line(said, 13.))
        .child(line("The terminal says where. The page comes back when the code is repaired and saved.", 13.))
}
