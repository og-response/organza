//! Ready-made widgets for Organza: buttons, text fields, checkboxes, switches,
//! sliders, select menus, dialogs, tooltips and scroll areas, all drawn from a
//! [`Theme`]. Each widget is a method of `Theme` that returns a [`organza::El`],
//! so the app can chain more builders on it, such as `on_click`.
//!
//! ```
//! use organza::{Ui, div, size, text::FakeText};
//! use organza_widgets::Theme;
//!
//! let theme = Theme::light();
//! let page = div()
//!     .size_full()
//!     .flex_col()
//!     .gap(8.)
//!     .child(theme.button("Save").on_click(|_, _| {}))
//!     .child(theme.checkbox("Notify me", true, |_, _| {}));
//! let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
//! ui.prepare();
//! ```
#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod button;
mod callback;
mod dialog;
mod menu;
mod outline;
mod scroll_area;
mod select;
mod slider;
mod text_field;
mod theme;
mod toggle;
mod tooltip;
mod value;

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod props;
#[cfg(test)]
mod test_support;

pub use theme::Theme;
pub use value::Value;

#[cfg(test)]
mod keyboard_tests {
    use organza::{Slot, div};

    use crate::Theme;
    use crate::test_support::*;

    #[test]
    fn tab_reaches_every_widget_in_order_and_each_shows_the_focus_colour() {
        let theme = Theme::light();
        let slots: Vec<Slot> = (0..6).map(|_| Slot::default()).collect();
        let page = div()
            .flex_col()
            .gap(8.)
            .child(theme.button("Cancel").slot(&slots[0]))
            .child(theme.text_field("").slot(&slots[1]))
            .child(theme.checkbox("Notify", false, |_, _| {}).slot(&slots[2]))
            .child(theme.switch(false, |_, _| {}).slot(&slots[3]))
            .child(theme.slider(0.5, |_, _| {}).slot(&slots[4]))
            .child(theme.select(&["A", "B"], 0, |_, _| {}).slot(&slots[5]));
        let mut ui = ui_with(page);
        for slot in &slots {
            tab(&mut ui);
            let id = slot.get().expect("mounted");
            assert_eq!(ui.focused(), Some(id));
            assert!(focus_drawn(&ui, theme.focus), "the focus colour is drawn for the focused widget");
        }
        tab(&mut ui);
        assert_eq!(ui.focused(), slots[0].get(), "Tab wraps to the first widget");
    }
}
