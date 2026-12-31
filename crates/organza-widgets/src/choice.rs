//! One of several: what tabs, a segmented control and a radio group share.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::{AccessValue, El, Key, Lasting, Local, Role, Slot, Ui};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// Items of which one is chosen. Tab stops at the chosen one alone, or at the
/// first when none is, and the arrow keys choose the next one.
pub(crate) struct Choice<D>(Local<Rc<State<D>>>);

impl<D> Clone for Choice<D> {
    fn clone(&self) -> Self {
        Choice(self.0.clone())
    }
}

struct State<D> {
    theme: Given<Theme>,
    items: Given<Vec<Slot>>,
    chosen: Value<usize>,
    /// Whether a number past the end stands for the last item, and not for none.
    has_one: Cell<bool>,
    /// The item that is drawn as the chosen one.
    drawn: Cell<usize>,
    /// Draws an item as the chosen one, or as one that is not.
    draw: RefCell<D>,
    on_change: Callback<usize>,
    /// Whether a click on an item is not one: the end of a drag that began on it.
    deaf: Cell<bool>,
}

impl<D: Fn(&mut Ui, usize, bool) + 'static> Choice<D> {
    pub(crate) fn new(
        theme: &Theme,
        count: usize,
        chosen: Value<usize>,
        draw: D,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> Choice<D> {
        let state = Rc::new(State {
            theme: Given::new(theme.clone()),
            items: Given::new((0..count).map(|_| Slot::default()).collect()),
            drawn: Cell::new(chosen.get()),
            chosen,
            has_one: Cell::new(false),
            draw: RefCell::new(draw),
            on_change: Callback::new(on_change),
            deaf: Cell::new(false),
        });
        state.chosen.shown_by(&state);
        Choice(Local::of(&state))
    }

    /// Has one item chosen all the time: for a number past the end the last one.
    pub(crate) fn always_one(self) -> Self {
        self.0.get().has_one.set(true);
        self
    }

    /// The item that is chosen now.
    pub(crate) fn now(&self) -> usize {
        let state = self.0.get();
        state.item(state.chosen.get())
    }

    /// Chooses `index` for the user, who did so by something else than an item.
    pub(crate) fn choose(&self, ui: &mut Ui, index: usize) {
        self.0.get().choose(ui, index);
    }

    /// Takes no click on an item for a choice while `deaf`: the pointer drags the items, and its release is no press.
    pub(crate) fn set_deaf(&self, deaf: bool) {
        self.0.get().deaf.set(deaf);
    }

    /// Makes `el` the item `index`: it takes the focus, and a press, Enter or Space chooses it.
    pub(crate) fn item(&self, index: usize, role: Role, el: El) -> El {
        let (state, choice) = (self.0.get(), self.0.clone());
        let chosen = state.item(state.chosen.get());
        el.slot(&state.items.get()[index])
            .role(role)
            .access_value(AccessValue::Toggled(index == chosen))
            .focusable()
            .tab_index(state.tab_index(index, chosen))
            .on_click(move |ui, _| {
                let state = choice.get();
                if !state.deaf.get() {
                    state.choose(ui, index);
                }
            })
    }

    /// Makes `el`, which holds the items, move the choice with the arrow keys, Home and End.
    pub(crate) fn row(&self, el: El) -> El {
        let choice = self.0.clone();
        el.on_key(move |ui, _, key| choice.get().key(ui, key))
    }

    /// Makes `el`, which holds all that shows the choice, keep it when a view draws the widget again.
    pub(crate) fn root(&self, el: El) -> El {
        el.local(&self.0).disabled_opacity(DISABLED)
    }
}

impl<D: Fn(&mut Ui, usize, bool) + 'static> State<D> {
    /// The item that the number `chosen` stands for.
    fn item(&self, chosen: usize) -> usize {
        if self.has_one.get() { chosen.min(self.items.get().len().saturating_sub(1)) } else { chosen }
    }

    fn tab_index(&self, index: usize, chosen: usize) -> i16 {
        let stop = if chosen < self.items.get().len() { chosen } else { 0 };
        if index == stop { 0 } else { -1 }
    }

    /// Chooses `index` for the user.
    fn choose(&self, ui: &mut Ui, index: usize) {
        if self.chosen.put(index) {
            self.show(ui, index);
            self.chosen.tell(ui, &self.on_change, index);
        }
    }

    /// Draws the item `index` as the chosen one, or as one that is not.
    fn mark(&self, ui: &mut Ui, index: usize, on: bool) {
        if let Some(item) = self.items.get().get(index).and_then(Slot::get) {
            ui.set_access(item, |a| a.value = AccessValue::Toggled(on));
            (self.draw.borrow())(ui, index, on);
        }
    }

    /// Goes on from the item with the focus, past an end to the other one.
    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let focused = ui.focused();
        let items = self.items.get();
        let Some(at) = items.iter().position(|i| i.get().is_some() && i.get() == focused) else { return false };
        if key.modifiers() != Default::default() {
            return false;
        }
        let count = items.len();
        let to = match key.name.as_str() {
            "right" | "down" => (at + 1) % count,
            "left" | "up" => (at + count - 1) % count,
            "home" => 0,
            "end" => count - 1,
            _ => return false,
        };
        if let Some(item) = items[to].get() {
            ui.focus_visible(item);
        }
        self.choose(ui, to);
        true
    }
}

impl<D: Fn(&mut Ui, usize, bool) + 'static> Lasting for State<D> {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.draw.swap(&next.draw);
        let more = self.items.get().len() != next.items.get().len();
        self.items.take(&next.items);
        let anew = self.theme.go_on(&next.theme) || more;
        if anew {
            // The one that was described as chosen looks so again, whatever the user has chosen since.
            (0..self.items.get().len()).for_each(|index| self.mark(ui, index, false));
        }
        self.chosen.go_on(ui, self, &next.chosen, false);
        if anew {
            self.show(ui, self.chosen.get());
        }
    }
}

impl<D: Fn(&mut Ui, usize, bool) + 'static> Show<usize> for State<D> {
    fn show(&self, ui: &mut Ui, chosen: usize) {
        let chosen = self.item(chosen);
        let (before, items) = (self.drawn.replace(chosen), self.items.get());
        self.mark(ui, before, false);
        self.mark(ui, chosen, true);
        let stop = if chosen < items.len() { chosen } else { 0 };
        for (index, item) in items.iter().enumerate() {
            if let Some(item) = item.get() {
                ui.set_tab_index(item, if index == stop { 0 } else { -1 });
            }
        }
    }
}
