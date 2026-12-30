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
    /// Whether a view made it while it drew.
    made_in_draw: bool,
    /// How often a view drew it. A handler may show it too, as in a dialog.
    draws: Cell<usize>,
    /// The widget that took over what the app gave to this one.
    became: OnceCell<Rc<Kept<S, W>>>,
}

impl<S, W> Kept<S, W> {
    /// Whether this widget goes on as `next`, which a view drew in its place: when `next` is the same one, or when the view
    /// makes the widget anew each time that it draws. Those that the app keeps have nodes of their own.
    pub fn fits(&self, next: &Kept<S, W>) -> bool {
        std::ptr::eq(self, next) || self.is_of_one_draw() && next.is_of_one_draw()
    }

    /// Whether a view made it and drew it in the same go, and never again.
    fn is_of_one_draw(&self) -> bool {
        self.made_in_draw && self.draws.get() == 1
    }

    /// Goes on in `page` after a view drew it again as `next`. Returns whether that is another one, and what the app gave
    /// to it is to be taken over. Handles to `next` are handles to this one from now on.
    pub fn go_on(self: &Rc<Self>, page: &Rc<W>, next: &Rc<Self>) -> bool {
        self.shown_by.replace(Rc::downgrade(page));
        let is_other = !Rc::ptr_eq(self, next);
        if is_other {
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
pub(crate) struct Handle<S, W>(Rc<Kept<S, W>>);

impl<S, W> Handle<S, W> {
    /// The first handle to a new widget.
    pub fn new(data: S) -> Handle<S, W> {
        Handle(Rc::new(Kept {
            data,
            shown_by: RefCell::default(),
            made_in_draw: organza::is_drawing(),
            draws: Cell::new(0),
            became: OnceCell::new(),
        }))
    }

    /// Another handle to `kept`.
    pub fn to(kept: &Rc<Kept<S, W>>) -> Handle<S, W> {
        Handle(kept.clone())
    }

    /// The widget.
    pub fn get(&self) -> &Rc<Kept<S, W>> {
        self.0.became.get().unwrap_or(&self.0)
    }

    /// The state for new nodes, which `make` makes. They show the widget from now on.
    pub fn draw(&self, make: impl FnOnce(Rc<Kept<S, W>>) -> W) -> Rc<W> {
        let kept = self.get();
        if organza::is_drawing() {
            kept.draws.set(kept.draws.get().saturating_add(1));
        }
        let page = Rc::new(make(kept.clone()));
        kept.shown_by.replace(Rc::downgrade(&page));
        page
    }

    /// The state of the nodes that show the widget, for a change by the app. When it is on no page, `make` makes one
    /// without nodes.
    pub fn page(&self, make: impl FnOnce(Rc<Kept<S, W>>) -> W) -> Rc<W> {
        let page = self.get().shown_by.borrow().upgrade();
        page.unwrap_or_else(|| Rc::new(make(self.get().clone())))
    }
}

impl<S, W> Clone for Handle<S, W> {
    fn clone(&self) -> Handle<S, W> {
        Handle::to(&self.0)
    }
}
