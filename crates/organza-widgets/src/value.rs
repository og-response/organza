//! The value of a widget, held outside it so that the app can read it and set it.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use organza::Ui;

use crate::callback::Callback;

/// A widget that shows a value of type `T`.
pub(crate) trait Show<T> {
    /// Shows `value`, on the screen and to screen readers. It calls no `on_change`.
    fn show(&self, ui: &mut Ui, value: T);
}

/// The value of a widget, such as a checkbox, a slider or a select, which the app reads and sets from outside it.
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
    now: RefCell<T>,
    /// The value that the widget was last described with.
    described: RefCell<T>,
    /// Whether the app changed its state when it heard of the user's change. What the view draws next is its answer.
    heard: Cell<bool>,
    /// Whether a widget made it, from a plain value. One that the app made belongs to one widget and not to a place.
    plain: bool,
    /// Makes a value one that the widget can show.
    clean: Cell<fn(T) -> T>,
    /// The widget. Its handlers keep it alive, so it goes with its nodes.
    shown_by: RefCell<Option<Weak<dyn Show<T>>>>,
}

impl<T: Clone + PartialEq + 'static> Value<T> {
    /// A value that starts at `initial`.
    pub fn new(initial: T) -> Value<T> {
        Value::made(initial, false)
    }

    fn made(initial: T, plain: bool) -> Value<T> {
        Value(Rc::new(Held {
            now: RefCell::new(initial.clone()),
            described: RefCell::new(initial),
            heard: Cell::new(false),
            plain,
            clean: Cell::new(|v| v),
            shown_by: RefCell::new(None),
        }))
    }

    /// The value now, also after the user changed it.
    pub fn get(&self) -> T {
        self.0.now.borrow().clone()
    }

    /// Changes the value and shows it in the widget. It does not call the widget's `on_change`, which tells of
    /// changes by the user. Set it when the widget is on the page: an element made but not yet appended keeps
    /// showing the value it was made with.
    pub fn set(&self, ui: &mut Ui, value: T) {
        let value = (self.0.clean.get())(value);
        if !self.put(value.clone()) {
            return;
        }
        let widget = self.0.shown_by.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(widget) = widget {
            widget.show(ui, value);
        }
    }

    /// Keeps `value` and shows it nowhere. Returns whether it is another one.
    pub(crate) fn put(&self, value: T) -> bool {
        let other = *self.0.now.borrow() != value;
        self.0.now.replace(value);
        other
    }

    /// Makes what it holds, now and later, a value that `clean` gives.
    pub(crate) fn cleaned(self, clean: fn(T) -> T) -> Value<T> {
        self.0.clean.set(clean);
        self.0.now.replace(clean(self.get()));
        self
    }

    /// Shows the value in `widget`, just made with it, from now on.
    pub(crate) fn shown_by<W: Show<T> + 'static>(&self, widget: &Rc<W>) {
        self.0.described.replace(self.get());
        self.show_in(widget);
    }

    fn show_in<W: Show<T> + 'static>(&self, widget: &Rc<W>) {
        let widget: Rc<dyn Show<T>> = widget.clone();
        *self.0.shown_by.borrow_mut() = Some(Rc::downgrade(&widget));
    }

    /// Tells the app of the user's change to `now`, which the widget shows already.
    pub(crate) fn tell<A>(&self, ui: &mut Ui, on_change: &Callback<A>, now: A) {
        if on_change.call(ui, now) {
            self.0.heard.set(true);
        }
    }

    /// Whether the widget of this value can go on as the one with `next`.
    pub(crate) fn fits(&self, next: &Value<T>) -> bool {
        Rc::ptr_eq(&self.0, &next.0) || self.0.plain && next.0.plain
    }

    /// Goes on as `next`, with which a view has drawn `widget` again. The value is that of `next` when the last
    /// description had another one, or when the app has answered to the user, and else it stays what the user made of it. With `anew` the description says other
    /// things than the last one of what shows the value, so it is shown again.
    pub(crate) fn go_on<W: Show<T> + 'static>(&self, ui: &mut Ui, widget: &Rc<W>, next: &Value<T>, anew: bool) {
        self.show_in(widget);
        let described = next.0.described.borrow().clone();
        let other = self.0.described.replace(described.clone()) != described;
        let changed = (self.0.heard.take() || other) && self.put(described.clone());
        if changed || anew && self.get() != described {
            widget.show(ui, self.get());
        }
    }
}

/// What the app gave to a widget apart from its value, such as the theme. A view may give it other ones.
pub(crate) struct Given<T>(RefCell<Rc<T>>);

impl<T> Given<T> {
    pub(crate) fn new(given: T) -> Given<T> {
        Given(RefCell::new(Rc::new(given)))
    }

    pub(crate) fn get(&self) -> Rc<T> {
        self.0.borrow().clone()
    }

    /// Takes what `next` has.
    pub(crate) fn take(&self, next: &Given<T>) {
        self.0.replace(next.get());
    }

    /// Takes what `next` has, and returns whether that is another one.
    pub(crate) fn go_on(&self, next: &Given<T>) -> bool
    where
        T: PartialEq,
    {
        let next = next.get();
        *next != *self.0.replace(next.clone())
    }
}

impl<T> Clone for Value<T> {
    fn clone(&self) -> Value<T> {
        Value(self.0.clone())
    }
}

impl<T: Clone + PartialEq + 'static> From<T> for Value<T> {
    fn from(initial: T) -> Value<T> {
        Value::made(initial, true)
    }
}

impl<T> From<&Value<T>> for Value<T> {
    fn from(value: &Value<T>) -> Value<T> {
        value.clone()
    }
}

impl From<&str> for Value<String> {
    fn from(initial: &str) -> Value<String> {
        Value::from(initial.to_string())
    }
}

impl From<Option<&str>> for Value<Option<String>> {
    fn from(initial: Option<&str>) -> Value<Option<String>> {
        Value::from(initial.map(str::to_string))
    }
}

impl From<&Option<String>> for Value<Option<String>> {
    fn from(initial: &Option<String>) -> Value<Option<String>> {
        Value::from(initial.clone())
    }
}

impl From<&String> for Value<String> {
    fn from(initial: &String) -> Value<String> {
        Value::from(initial.clone())
    }
}

impl<T: Clone + PartialEq + 'static> From<&[T]> for Value<Vec<T>> {
    fn from(initial: &[T]) -> Value<Vec<T>> {
        Value::from(initial.to_vec())
    }
}

impl<T: Clone + PartialEq + 'static> From<&Vec<T>> for Value<Vec<T>> {
    fn from(initial: &Vec<T>) -> Value<Vec<T>> {
        Value::from(initial.clone())
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Value<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Value").field(&self.0.now.borrow()).finish()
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
