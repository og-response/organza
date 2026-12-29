//! The value of a widget, held outside it so that the app can read it and set it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use organza::Ui;

/// A widget that shows a value of type `T`.
pub(crate) trait Show<T> {
    /// Shows `value`, on the screen and to screen readers. It calls no `on_change`.
    fn show(&self, ui: &mut Ui, value: T);
}

/// The value of a checkbox, a switch, a slider or a select, which the app reads and sets from outside the widget.
///
/// These widgets take a plain value or a `Value`. With a plain one, only the user changes the widget. With a
/// `Value` the app can too, for a reset button say. Clones are the same value. It belongs to one widget at a time:
/// the last one made with it. A widget made with it later starts at what it holds then.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Theme, Value};
///
/// let theme = Theme::light();
/// let volume = Value::new(0.4);
/// let page = div().child(theme.slider(&volume, |_, _| {}));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// volume.set(&mut ui, 0.8);
/// assert_eq!(volume.get(), 0.8);
/// ```
pub struct Value<T>(Rc<Held<T>>);

struct Held<T> {
    now: Cell<T>,
    /// Makes a value one that the widget can show.
    clean: Cell<fn(T) -> T>,
    /// The widget. Its handlers keep it alive, so it goes with its nodes.
    shown_by: RefCell<Option<Weak<dyn Show<T>>>>,
}

impl<T: Copy + PartialEq + 'static> Value<T> {
    /// A value that starts at `initial`.
    pub fn new(initial: T) -> Value<T> {
        Value(Rc::new(Held { now: Cell::new(initial), clean: Cell::new(|v| v), shown_by: RefCell::new(None) }))
    }

    /// The value now, also after the user changed it.
    pub fn get(&self) -> T {
        self.0.now.get()
    }

    /// Changes the value and shows it in the widget. It does not call the widget's `on_change`, which tells of
    /// changes by the user. Set it when the widget is on the page: an element made but not yet appended keeps
    /// showing the value it was made with.
    pub fn set(&self, ui: &mut Ui, value: T) {
        let value = (self.0.clean.get())(value);
        if !self.put(value) {
            return;
        }
        let widget = self.0.shown_by.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(widget) = widget {
            widget.show(ui, value);
        }
    }

    /// Keeps `value` and shows it nowhere. Returns whether it is another one.
    pub(crate) fn put(&self, value: T) -> bool {
        self.0.now.replace(value) != value
    }

    /// Makes what it holds, now and later, a value that `clean` gives.
    pub(crate) fn cleaned(self, clean: fn(T) -> T) -> Value<T> {
        self.0.clean.set(clean);
        self.0.now.set(clean(self.0.now.get()));
        self
    }

    /// Shows the value in `widget` from now on.
    pub(crate) fn shown_by<W: Show<T> + 'static>(&self, widget: &Rc<W>) {
        let widget: Rc<dyn Show<T>> = widget.clone();
        *self.0.shown_by.borrow_mut() = Some(Rc::downgrade(&widget));
    }
}

impl<T> Clone for Value<T> {
    fn clone(&self) -> Value<T> {
        Value(self.0.clone())
    }
}

impl<T: Copy + PartialEq + 'static> From<T> for Value<T> {
    fn from(initial: T) -> Value<T> {
        Value::new(initial)
    }
}

impl<T> From<&Value<T>> for Value<T> {
    fn from(value: &Value<T>) -> Value<T> {
        value.clone()
    }
}

impl<T: Copy + std::fmt::Debug> std::fmt::Debug for Value<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Value").field(&self.0.now.get()).finish()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use organza::{AccessValue, Ui, div};

    use crate::test_support::*;
    use crate::{Theme, Value};

    /// How a page looks and what a screen reader hears of its widget.
    fn look(ui: &mut Ui) -> (Vec<String>, String) {
        ui.prepare();
        let drawn = (0..ui.layer_slots() as u32)
            .filter(|&l| ui.layer_live(l))
            // A text that became shorter leaves places with nothing in them.
            .flat_map(|l| ui.layer_instances(l).0.iter().filter(|i| i.rect != [0.; 4]).map(|i| format!("{i:?}")))
            .collect();
        (drawn, format!("{:?}", ui.access(widget(ui)).map(|a| a.value.clone())))
    }

    /// A widget set to `to` looks as one made with `to`, and nothing told the app of a change.
    fn set_is_as_made<T: Copy + PartialEq + std::fmt::Debug + 'static>(
        from: T,
        to: T,
        make: impl Fn(Value<T>, Rc<Cell<u32>>) -> organza::El,
    ) {
        let calls = Rc::new(Cell::new(0));
        let value = Value::new(from);
        let mut ui = ui_with(make(value.clone(), calls.clone()));
        ui.set_reduced_motion(true);
        let before = look(&mut ui);
        value.set(&mut ui, to);
        assert_eq!(value.get(), to);
        let mut made = ui_with(make(Value::new(to), calls.clone()));
        made.set_reduced_motion(true);
        let after = look(&mut ui);
        assert_ne!(before, after, "the change shows");
        assert_eq!(after, look(&mut made));
        assert_eq!(calls.get(), 0, "on_change is for the user's changes");
    }

    #[test]
    fn a_widget_set_from_outside_looks_as_one_made_with_the_value() {
        let count = |calls: Rc<Cell<u32>>| move || calls.set(calls.get() + 1);
        for (from, to) in [(false, true), (true, false)] {
            set_is_as_made(from, to, |v, calls| {
                let count = count(calls);
                Theme::light().checkbox("Mail", v, move |_, _| count())
            });
            set_is_as_made(from, to, |v, calls| {
                let count = count(calls);
                Theme::dark().switch(v, move |_, _| count())
            });
        }
        set_is_as_made(0.25, 0.75, |v, calls| {
            let count = count(calls);
            Theme::light().slider(v, move |_, _| count())
        });
        set_is_as_made(0, 1, |v, calls| {
            let count = count(calls);
            Theme::light().select(&["Small", "Medium", "Large"], v, move |_, _| count())
        });
    }

    #[test]
    fn the_user_goes_on_from_the_value_that_was_set() {
        let (on, volume) = (Value::new(false), Value::new(0.));
        let theme = Theme::light();
        let mut ui = ui_with(theme.switch(&on, |_, _| {}));
        on.set(&mut ui, true);
        tab(&mut ui);
        key(&mut ui, "space");
        assert!(!on.get(), "the press turned it off");
        let mut ui = ui_with(theme.slider(&volume, |_, _| {}));
        volume.set(&mut ui, 0.5);
        tab(&mut ui);
        key(&mut ui, "right");
        assert_eq!(volume.get(), 0.55);
    }

    #[test]
    fn a_slider_takes_only_values_it_can_show() {
        let volume = Value::new(7.);
        let mut ui = ui_with(Theme::light().slider(&volume, |_, _| {}));
        assert_eq!(volume.get(), 1.);
        volume.set(&mut ui, -3.);
        assert_eq!(volume.get(), 0.);
        volume.set(&mut ui, f32::NAN);
        assert_eq!(volume.get(), 0.);
    }

    #[test]
    fn setting_a_select_while_its_menu_is_open_marks_the_option_there() {
        let size = Value::new(0);
        let mut ui = ui_with(Theme::light().select(&["Small", "Medium", "Large"], &size, |_, _| {}));
        let field = widget(&ui);
        click_on(&mut ui, field);
        size.set(&mut ui, 2);
        let menu = ui.overlays()[0];
        let marked: Vec<bool> = ui
            .children(menu)
            .into_iter()
            .map(|row| matches!(ui.access(row).unwrap().value, AccessValue::Toggled(true)))
            .collect();
        assert_eq!(marked, [false, false, true]);
        assert_eq!(ui.text(child(&ui, field, 0)), Some("Large"));
        size.set(&mut ui, 9);
        assert_eq!(ui.text(child(&ui, field, 0)), Some(""), "past the end there is no label");
    }

    #[test]
    fn a_value_outlives_its_widget_and_starts_the_next_one() {
        let on = Value::new(false);
        let theme = Theme::light();
        let mut ui = ui_with(theme.checkbox("Mail", &on, |_, _| {}));
        let first = widget(&ui);
        ui.remove(first);
        on.set(&mut ui, true);
        ui.append(ui.root(), div().child(theme.checkbox("Mail", &on, |_, _| {})));
        let (again, now) = (widget(&ui), AccessValue::Toggled(true));
        assert_eq!(ui.access(child(&ui, again, 0)).unwrap().value, now);
    }
}
