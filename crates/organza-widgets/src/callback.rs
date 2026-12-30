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

    /// Calls the callback with `arg`, unless it is running already. Returns whether that changed the state of a view.
    pub(crate) fn call(&self, ui: &mut Ui, arg: A) -> bool {
        let Some(mut f) = self.0.borrow_mut().take() else { return false };
        let heard = ui.changes_view(|ui| f(ui, arg));
        // It may have been given another one meanwhile.
        self.0.borrow_mut().get_or_insert(f);
        heard
    }

    /// The same for callbacks that the app may leave out.
    pub(crate) fn go_on_any(this: &RefCell<Option<Self>>, next: &RefCell<Option<Self>>) {
        let next = next.take();
        if let (Some(this), Some(next)) = (&*this.borrow(), &next) {
            return this.go_on(next);
        }
        // Only one that runs now is borrowed.
        if let Ok(mut this) = this.try_borrow_mut() {
            *this = next;
        }
    }

    /// Runs what `next` was made with from now on.
    pub(crate) fn go_on(&self, next: &Callback<A>) {
        if let Some(f) = next.0.take() {
            self.0.replace(Some(f));
        }
    }
}
