//! One of several: what tabs, a segmented control and a radio group share.

use std::cell::Cell;
use std::rc::Rc;

use organza::{AccessValue, El, Key, Role, Slot, Ui};

use crate::Value;
use crate::callback::Callback;
use crate::value::Show;

/// Items of which one is chosen. Tab stops at the chosen one alone, or at the
/// first when none is, and the arrow keys choose the next one.
pub(crate) struct Choice<D> {
    items: Vec<Slot>,
    chosen: Value<usize>,
    /// The item that is drawn as the chosen one.
    drawn: Cell<usize>,
    /// Draws an item as the chosen one, or as one that is not.
    draw: D,
    on_change: Callback<usize>,
}

impl<D: Fn(&mut Ui, usize, bool) + 'static> Choice<D> {
    pub(crate) fn new(
        count: usize,
        chosen: Value<usize>,
        draw: D,
        on_change: impl FnMut(&mut Ui, usize) + 'static,
    ) -> Rc<Choice<D>> {
        let choice = Rc::new(Choice {
            items: (0..count).map(|_| Slot::default()).collect(),
            drawn: Cell::new(chosen.get()),
            chosen,
            draw,
            on_change: Callback::new(on_change),
        });
        choice.chosen.shown_by(&choice);
        choice
    }

    /// Makes `el` the item `index`: it takes the focus, and a press, Enter or Space chooses it.
    pub(crate) fn item(self: &Rc<Self>, index: usize, role: Role, el: El) -> El {
        let choice = self.clone();
        let chosen = self.chosen.get();
        el.slot(&self.items[index])
            .role(role)
            .access_value(AccessValue::Toggled(index == chosen))
            .focusable()
            .tab_index(self.tab_index(index, chosen))
            .on_click(move |ui, _| choice.choose(ui, index))
    }

    /// Makes `el`, which holds the items, move the choice with the arrow keys, Home and End.
    pub(crate) fn row(self: &Rc<Self>, el: El) -> El {
        let choice = self.clone();
        el.on_key(move |ui, _, key| choice.key(ui, key))
    }

    fn tab_index(&self, index: usize, chosen: usize) -> i16 {
        let stop = if chosen < self.items.len() { chosen } else { 0 };
        if index == stop { 0 } else { -1 }
    }

    /// Chooses `index` for the user.
    fn choose(&self, ui: &mut Ui, index: usize) {
        if self.chosen.put(index) {
            self.show(ui, index);
            self.on_change.call(ui, index);
        }
    }

    /// Goes on from the item with the focus, past an end to the other one.
    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let focused = ui.focused();
        let Some(at) = self.items.iter().position(|i| i.get().is_some() && i.get() == focused) else { return false };
        if key.modifiers() != Default::default() {
            return false;
        }
        let count = self.items.len();
        let to = match key.name.as_str() {
            "right" | "down" => (at + 1) % count,
            "left" | "up" => (at + count - 1) % count,
            "home" => 0,
            "end" => count - 1,
            _ => return false,
        };
        if let Some(item) = self.items[to].get() {
            ui.focus_visible(item);
        }
        self.choose(ui, to);
        true
    }
}

impl<D: Fn(&mut Ui, usize, bool)> Show<usize> for Choice<D> {
    fn show(&self, ui: &mut Ui, chosen: usize) {
        let before = self.drawn.replace(chosen);
        for (index, on) in [(before, false), (chosen, true)] {
            if let Some(item) = self.items.get(index).and_then(Slot::get) {
                ui.set_access(item, |a| a.value = AccessValue::Toggled(on));
                (self.draw)(ui, index, on);
            }
        }
        let stop = if chosen < self.items.len() { chosen } else { 0 };
        for (index, item) in self.items.iter().enumerate() {
            if let Some(item) = item.get() {
                ui.set_tab_index(item, if index == stop { 0 } else { -1 });
            }
        }
    }
}
