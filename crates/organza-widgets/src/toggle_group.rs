//! A group of buttons side by side, of which any can be on.

use std::cell::Cell;
use std::rc::Rc;

use organza::{AccessValue, Color, Cursor, El, Key, Lasting, Local, Role, Slot, Ui, div, text};

use crate::callback::Callback;
use crate::segmented::INSET;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// An option of the group: its box and its words.
#[derive(Clone, Default)]
struct Item {
    button: Slot,
    words: Slot,
}

struct Group {
    theme: Given<Theme>,
    items: Given<Vec<Item>>,
    on: Value<Vec<usize>>,
    /// The option that Tab stops at: the one that had the focus last.
    stop: Cell<usize>,
    on_change: Callback<Vec<usize>>,
}

/// The indices from the lowest, each once.
fn in_order(mut on: Vec<usize>) -> Vec<usize> {
    on.sort_unstable();
    on.dedup();
    on
}

/// The fill and the ink of an option.
fn look(theme: &Theme, on: bool) -> (Color, Color) {
    (if on { theme.on_fill() } else { Color::TRANSPARENT }, theme.text)
}

impl Group {
    /// Turns the option `index` over for the user.
    fn turn(&self, ui: &mut Ui, index: usize) {
        self.stop_at(ui, index);
        let mut on = self.on.get();
        match on.binary_search(&index) {
            Ok(at) => _ = on.remove(at),
            Err(at) => on.insert(at, index),
        }
        // What the app gave past the end is no option that the user has chosen.
        on.retain(|&index| index < self.items.get().len());
        self.on.put(on.clone());
        self.show(ui, on.clone());
        self.on.tell(ui, &self.on_change, on);
    }

    fn stop_at(&self, ui: &mut Ui, index: usize) {
        self.stop.set(index);
        for (at, item) in self.items.get().iter().enumerate() {
            if let Some(button) = item.button.get() {
                ui.set_tab_index(button, if at == index { 0 } else { -1 });
            }
        }
    }

    /// Moves the focus to another option, past an end to the other one.
    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let (items, focused) = (self.items.get(), ui.focused());
        let Some(at) = items.iter().position(|i| focused.is_some() && i.button.get() == focused) else { return false };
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
        self.stop_at(ui, to);
        if let Some(button) = items[to].button.get() {
            ui.focus_visible(button);
        }
        true
    }
}

impl Lasting for Group {
    fn fits(&self, next: &Self) -> bool {
        self.on.fits(&next.on)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let more = self.items.get().len() != next.items.get().len();
        self.items.take(&next.items);
        let anew = self.theme.go_on(&next.theme) || more;
        self.on.go_on(ui, self, &next.on, anew);
        if anew {
            let last = self.items.get().len().saturating_sub(1);
            self.stop_at(ui, self.stop.get().min(last));
        }
    }
}

impl Show<Vec<usize>> for Group {
    fn show(&self, ui: &mut Ui, on: Vec<usize>) {
        let theme = self.theme.get();
        for (index, item) in self.items.get().iter().enumerate() {
            let is_on = on.contains(&index);
            let (fill, ink) = look(&theme, is_on);
            if let (Some(button), Some(words)) = (item.button.get(), item.words.get()) {
                ui.set_bg(button, fill);
                ui.set_text_color(words, ink);
                ui.set_access(button, |a| a.value = AccessValue::Toggled(is_on));
            }
        }
    }
}

impl Theme {
    /// Short `options` side by side, of which any can be `on`, such as Bold,
    /// Italic and Underline, or the days of an alarm. `on` are their indices. A
    /// press, Enter or Space turns one over and calls `on_change` with the
    /// indices of all that are on, from the lowest. Tab stops at the option that
    /// had the focus last, and the arrow keys, Home and End move it. A screen
    /// reader says them as checkboxes. For one of several use
    /// [`Theme::segmented`]. Give it a [`Value`] to read and set them from outside.
    pub fn toggle_group(
        &self,
        options: &[&str],
        on: impl Into<Value<Vec<usize>>>,
        on_change: impl FnMut(&mut Ui, Vec<usize>) + 'static,
    ) -> El {
        let on = on.into().cleaned(in_order);
        let now = on.get();
        let group = Rc::new(Group {
            theme: Given::new(self.clone()),
            items: Given::new(options.iter().map(|_| Item::default()).collect()),
            on,
            stop: Cell::new(0),
            on_change: Callback::new(on_change),
        });
        group.on.shown_by(&group);
        let (items, group) = (group.items.get(), Local::of(&group));
        let buttons = options.iter().zip(items.iter()).enumerate().map(|(index, (option, item))| {
            let is_on = now.contains(&index);
            let (fill, ink) = look(self, is_on);
            let group = group.clone();
            div()
                .slot(&item.button)
                .role(Role::CheckBox)
                .access_value(AccessValue::Toggled(is_on))
                .focusable()
                .tab_index(if index == 0 { 0 } else { -1 })
                .cursor(Cursor::Pointer)
                .min_w_0()
                .h(self.control_height() - 2. * INSET)
                .px(12.)
                .flex_row()
                .items_center()
                .justify_center()
                .rounded(self.round() - INSET)
                .bg(fill)
                .focus_ring(self.focus, 2., INSET)
                .child(text(*option).slot(&item.words).truncate().min_w_0().text_size(self.text_size).text_color(ink))
                .on_click(move |ui, _| group.get().turn(ui, index))
        });
        let keys = group.clone();
        div()
            .local(&group)
            .role(Role::Group)
            .flex_row()
            .flex_shrink_0()
            .gap(INSET)
            .p(INSET)
            .rounded(self.round())
            .bg(self.hover)
            .disabled_opacity(DISABLED)
            .children(buttons)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, NodeId, Role, Ui};

    use crate::test_support::*;
    use crate::{Theme, Value};

    const OPTIONS: [&str; 3] = ["Bold", "Italic", "Underline"];

    fn option(ui: &Ui, index: usize) -> NodeId {
        child(ui, widget(ui), index)
    }

    fn heard(ui: &Ui) -> Vec<AccessValue> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::CheckBox).map(|n| n.value).collect()
    }

    #[test]
    fn a_press_turns_one_over_and_the_app_hears_of_all_that_are_on_in_order() {
        let (theme, log) = (Theme::light(), Log::default());
        let mut ui = ui_with(theme.toggle_group(&OPTIONS, vec![2], logging(&log)));
        for index in [0, 1, 0] {
            let button = option(&ui, index);
            click_on(&mut ui, button);
        }
        assert_eq!(*log.borrow(), [vec![0, 2], vec![0, 1, 2], vec![1, 2]]);
        assert_eq!(heard(&ui), [false, true, true].map(AccessValue::Toggled));
        assert!(filled_with(&ui, option(&ui, 1), theme.on_fill()));
        assert!(!filled_with(&ui, option(&ui, 0), theme.on_fill()));
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn the_arrow_keys_move_the_focus_round_and_change_nothing() {
        let log = Log::default();
        let mut ui = ui_with(Theme::light().toggle_group(&OPTIONS, vec![], logging(&log)));
        tab(&mut ui);
        for (press, at) in [("right", 1), ("left", 0), ("left", 2), ("home", 0), ("end", 2), ("right", 0), ("down", 1)]
        {
            assert!(key(&mut ui, press));
            assert_eq!(ui.focused(), Some(option(&ui, at)), "{press}");
        }
        assert!(log.borrow().is_empty());
        key(&mut ui, "space");
        assert_eq!(*log.borrow(), [vec![1]]);
        ui.blur();
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(option(&ui, 1)), "Tab comes back to the one that had the focus");
    }

    #[test]
    fn a_value_is_set_from_outside_and_what_is_past_the_end_goes_with_the_first_press() {
        let (on, log) = (Value::new(vec![9, 1, 1]), Log::default());
        let mut ui = ui_with(Theme::light().toggle_group(&OPTIONS, &on, logging(&log)));
        assert_eq!(heard(&ui), [false, true, false].map(AccessValue::Toggled));
        on.set(&mut ui, vec![2, 0]);
        assert_eq!((heard(&ui), on.get()), ([true, false, true].map(AccessValue::Toggled).to_vec(), vec![0, 2]));
        assert!(log.borrow().is_empty(), "the app knows what it has set");
        on.set(&mut ui, vec![9]);
        let first = option(&ui, 0);
        click_on(&mut ui, first);
        assert_eq!(*log.borrow(), [vec![0]]);
    }
}
