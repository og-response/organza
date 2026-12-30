//! Ready-made widgets for Organza, all drawn from a [`Theme`]: buttons, icon
//! buttons, text fields, text areas, checkboxes, switches, radio groups,
//! segmented controls, sliders, select menus, comboboxes, multi selects,
//! number fields, time fields, fields for one-time codes, calendars, date
//! pickers, colour pickers, tabs, accordions, split panes, cards, dividers,
//! progress bars, meters, rolling numbers, spinners and scroll areas. Badges, key caps, avatars,
//! callouts, skeletons and empty states only show something, and are not used.
//! Each is a method of `Theme` that returns a [`organza::El`], so the app can
//! chain more builders on it, such as `on_click`. A [`Table`] and a [`Tree`]
//! are handles with an `el` for the page. [`Theme::field`] puts a label over a
//! control, and a hint or an error under it. Questions, menus, command palettes, dialogs, popovers,
//! drawers and [`Toasts`] open over the page. A widget at rest asks for no frame.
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

mod badge;
mod button;
mod calendar;
mod callback;
mod callout;
mod card;
mod choice;
mod code;
mod code_field;
mod color;
mod combobox;
mod confirm;
mod date;
mod dialog;
mod drawer;
mod empty;
mod field;
mod find;
mod menu;
mod meter;
mod multi;
mod number;
mod outline;
mod palette;
mod popover;
mod progress;
mod radio;
mod rolling;
mod rows;
mod scroll_area;
mod section;
mod segmented;
mod select;
mod slider;
mod split;
mod steps;
mod table;
mod tabs;
mod text_field;
mod theme;
mod time;
mod toast;
mod toggle;
mod tooltip;
mod tree;
mod value;

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod cost_tests;
#[cfg(test)]
mod props;
#[cfg(test)]
mod redraw_tests;
#[cfg(test)]
mod test_support;

pub use calendar::CalendarOptions;
pub use callout::Tone;
pub use code::highlight::{CodeColors, highlight};
pub use code::{CODE_FONT, CodeEditor, CodeOptions, CodePlace};
pub use color::ColorOptions;
pub use confirm::Confirm;
pub use date::Date;
pub use drawer::DrawerSide;
pub use field::Field;
pub use table::{Column, Table};
pub use theme::Theme;
pub use time::{Time, TimeOptions};
pub use toast::Toasts;
pub use tree::{Tree, TreeItem};
pub use value::Value;

#[cfg(test)]
mod keyboard_tests {
    use organza::{Slot, div};

    use crate::test_support::*;
    use crate::{CalendarOptions, ColorOptions, Column, Theme, TimeOptions, TreeItem};

    #[test]
    fn tab_reaches_every_widget_in_order_and_each_shows_the_focus_colour() {
        let theme = Theme::light();
        let slots: Vec<Slot> = (0..7).map(|_| Slot::default()).collect();
        let page = div()
            .flex_col()
            .gap(8.)
            .child(theme.button("Cancel").slot(&slots[0]))
            .child(theme.text_field("").slot(&slots[1]))
            .child(theme.checkbox("Notify", false, |_, _| {}).slot(&slots[2]))
            .child(theme.switch(false, |_, _| {}).slot(&slots[3]))
            .child(theme.slider(0.5, |_, _| {}).slot(&slots[4]))
            .child(theme.select(&["A", "B"], 0, |_, _| {}).slot(&slots[5]))
            // These have their stop within them.
            .child(theme.tabs([("A", div()), ("B", div())], 1, |_, _| {}))
            .child(theme.segmented(&["A", "B"], 1, |_, _| {}))
            .child(theme.radio_group(&["A", "B"], 1, |_, _| {}))
            .child(theme.disclosure("More", div(), false, |_, _| {}))
            .child(theme.number_field(1., 0. ..=9., 1., |_, _| {}))
            .child(theme.combobox(&["A", "B"], 0, |_, _| {}))
            .child(theme.date_picker(None, &CalendarOptions::default(), |_, _| {}))
            .child(theme.color_picker(theme.accent, &ColorOptions::default(), |_, _| {}))
            .child(theme.split_row(div(), div(), 90., 50. ..=200., |_, _| {}).h(20.))
            .child(theme.table([Column::new("A", 90.)], 3, |_, _| String::new()).el().h(80.))
            .child(theme.tree([TreeItem::new(1, "A")]).el().h(40.))
            .child(theme.code_editor("rust", "a").el().h(40.))
            .child(theme.icon_button(an_icon(), "Close"))
            .child(theme.text_area("").min_h(30.))
            .child(theme.danger_button("Delete"))
            .child(theme.field("Name", theme.text_field("")).hint("In full"))
            .child(theme.code_field("00", "", |_, _| {}))
            .child(theme.time_field(None, &TimeOptions::default(), |_, _| {}))
            .child(theme.multi_select(&["A", "B"], vec![0], |_, _| {}))
            .child(theme.button("Last").slot(&slots[6]));
        let mut ui = ui_with(page);
        for (i, slot) in slots.iter().enumerate() {
            if i == 6 {
                for _ in 0..19 {
                    tab(&mut ui);
                    assert!(focus_drawn(&ui, theme.focus), "each of these has one stop, which shows the focus");
                }
            }
            tab(&mut ui);
            let id = slot.get().expect("mounted");
            assert_eq!(ui.focused(), Some(id));
            assert!(focus_drawn(&ui, theme.focus), "the focus colour is drawn for the focused widget");
        }
        tab(&mut ui);
        assert_eq!(ui.focused(), slots[0].get(), "Tab wraps to the first widget");
    }
}
