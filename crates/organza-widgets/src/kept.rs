//! What outlives the nodes of a widget that the app has a handle to, such as a table: its data. So the app can take the
//! widget off the page and put it back, or show another one in its place.

use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Deref;
use std::rc::{Rc, Weak};

/// The data `S` of a widget: what the app gave to it, and what the user did with it. `W` is the state of the nodes that
/// show it, which are made anew for each page that the widget comes to.
pub(crate) struct Kept<S, W> {
    data: S,
    shown_by: RefCell<Weak<W>>,
    /// Lives as long as the app has a handle.
    held: RefCell<Weak<()>>,
    /// How often it was drawn, or changed by the app.
    uses: Cell<usize>,
    /// The widget that took over what the app gave to this one.
    became: OnceCell<Rc<Kept<S, W>>>,
}

impl<S, W> Kept<S, W> {
    /// Whether this widget can take over what the app gave to `next`, which a view drew in its place: when `next` is the
    /// same one, or when it is new and the app has no handle to this one. Two that the app keeps have nodes of their own.
    pub fn fits(&self, next: &Kept<S, W>) -> bool {
        std::ptr::eq(self, next) || self.held.borrow().strong_count() == 0 && next.uses.get() == 1
    }

    /// Goes on in `page` after a view drew it again as `next`. Returns whether that is another one, and what the app gave
    /// to it is to be taken over. Handles to `next` are handles to this one from now on.
    pub fn go_on(self: &Rc<Self>, page: &Rc<W>, next: &Rc<Self>) -> bool {
        self.shown_by.replace(Rc::downgrade(page));
        let is_other = !Rc::ptr_eq(self, next);
        if is_other {
            self.held.replace(next.held.borrow().clone());
            next.became.get_or_init(|| self.clone());
        }
        is_other
    }
}

impl<S, W> Deref for Kept<S, W> {
    type Target = S;

    fn deref(&self) -> &S {
        &self.data
    }
}

/// A handle of the app to a widget. A clone is one to the same widget.
pub(crate) struct Handle<S, W> {
    kept: Rc<Kept<S, W>>,
    _held: Rc<()>,
}

impl<S, W> Handle<S, W> {
    /// The first handle to a new widget.
    pub fn new(data: S) -> Handle<S, W> {
        let held = Rc::new(());
        let kept = Kept {
            data,
            shown_by: RefCell::default(),
            held: RefCell::new(Rc::downgrade(&held)),
            uses: Cell::new(0),
            became: OnceCell::new(),
        };
        Handle { kept: Rc::new(kept), _held: held }
    }

    /// A handle for a call of the app. It does not count as one that the app has: a view that makes the widget anew may
    /// draw while the call runs.
    pub fn lent(kept: &Rc<Kept<S, W>>) -> Handle<S, W> {
        Handle { kept: kept.clone(), _held: Rc::default() }
    }

    /// The widget.
    pub fn get(&self) -> &Rc<Kept<S, W>> {
        self.kept.became.get().unwrap_or(&self.kept)
    }

    /// The state for new nodes, which `make` makes. They show the widget from now on.
    pub fn draw(&self, make: impl FnOnce(Rc<Kept<S, W>>) -> W) -> Rc<W> {
        let kept = self.count_use();
        let page = Rc::new(make(kept.clone()));
        kept.shown_by.replace(Rc::downgrade(&page));
        page
    }

    /// The state of the nodes that show the widget, for a change by the app. When it is on no page, `make` makes one
    /// without nodes.
    pub fn page(&self, make: impl FnOnce(Rc<Kept<S, W>>) -> W) -> Rc<W> {
        let kept = self.count_use();
        let page = kept.shown_by.borrow().upgrade();
        page.unwrap_or_else(|| Rc::new(make(kept.clone())))
    }

    fn count_use(&self) -> &Rc<Kept<S, W>> {
        let kept = self.get();
        kept.uses.set(kept.uses.get().saturating_add(1));
        kept
    }
}

impl<S, W> Clone for Handle<S, W> {
    fn clone(&self) -> Handle<S, W> {
        Handle { kept: self.kept.clone(), _held: self._held.clone() }
    }
}
