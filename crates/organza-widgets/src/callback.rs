//! A change callback that a widget can call while it is already running.

use std::cell::RefCell;

use organza::Ui;

/// The closure a [`Callback`] holds.
type Handler<A> = Box<dyn FnMut(&mut Ui, A)>;

/// A callback with an argument, held by a widget's state. A call takes it
/// out while it runs, so a call made from inside it does nothing: the change
/// is still shown by the widget, but the callback is not told about it twice.
pub(crate) struct Callback<A>(RefCell<Option<Handler<A>>>);

impl<A> Callback<A> {
    /// A callback that runs `f`.
    pub(crate) fn new(f: impl FnMut(&mut Ui, A) + 'static) -> Callback<A> {
        Callback(RefCell::new(Some(Box::new(f))))
    }

    /// Calls the callback with `arg`, unless it is running already.
    pub(crate) fn call(&self, ui: &mut Ui, arg: A) {
        let Some(mut f) = self.0.borrow_mut().take() else { return };
        f(ui, arg);
        *self.0.borrow_mut() = Some(f);
    }
}
