//! What outlives the nodes of a widget that the app has a handle to, such as a table: its data. So the app can take the
//! widget off the page and put it back, or show another one in its place.

use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Deref;
use std::rc::{Rc, Weak};

use organza::{DrawRun, draw_run};

/// The data `S` of a widget: what the app gave to it, and what the user did with it. `W` is the state of the nodes that
/// show it, which are made anew for each page that the widget comes to.
pub(crate) struct Kept<S, W> {
    data: S,
    shown_by: RefCell<Weak<W>>,
    /// The run of the view that made it while it drew.
    made_in: Option<DrawRun>,
    /// The last run of that view that drew it. A handler or another view may show it too, as in a dialog.
    drawn_in: Cell<Option<DrawRun>>,
    /// The widget that took over what the app gave to this one.
    became: OnceCell<Rc<Kept<S, W>>>,
}

impl<S, W> Kept<S, W> {
    /// Whether this widget goes on as `next`, which a view drew in its place: when `next` is the same one, or when the view
    /// makes the widget anew each time that it draws. Those that the app keeps have nodes of their own.
    pub fn fits(&self, next: &Kept<S, W>) -> bool {
        std::ptr::eq(self, next) || self.is_of_one_run() && next.is_of_one_run()
    }

    /// Whether a view made it and drew it in the same run, and never drew it again.
    fn is_of_one_run(&self) -> bool {
        self.made_in.is_some() && self.drawn_in.get() == self.made_in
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
            made_in: draw_run(),
            drawn_in: Cell::new(None),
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
        let run = draw_run().filter(|run| kept.made_in.is_some_and(|made| run.is_same_view(made)));
        if run.is_some() {
            kept.drawn_in.set(run);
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
