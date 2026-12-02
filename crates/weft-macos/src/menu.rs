//! The menu bar: one table of items as plain data, and the function that
//! builds the AppKit menus from it. The table is tested without a window.

use std::ffi::CString;

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

/// The modifier keys of an item's key equivalent. Command is always held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifiers {
    Command,
    CommandOption,
    CommandShift,
}

/// One menu item: its title, its AppKit action, its key and modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub title: &'static str,
    /// The action selector, such as `copy:`.
    pub action: &'static str,
    /// The key equivalent, lowercase. Empty for an item with no key.
    pub key: &'static str,
    pub modifiers: Modifiers,
}

/// A separator line between items.
pub const SEPARATOR: Item = Item { title: "", action: "", key: "", modifiers: Modifiers::Command };

/// The items of the menu named after the window. `{app}` in a title stands
/// for the window title, as macOS writes "Quit Weft".
pub const APP: &[Item] = &[
    Item { title: "Hide {app}", action: "hide:", key: "h", modifiers: Modifiers::Command },
    Item { title: "Hide Others", action: "hideOtherApplications:", key: "h", modifiers: Modifiers::CommandOption },
    Item { title: "Show All", action: "unhideAllApplications:", key: "", modifiers: Modifiers::Command },
    SEPARATOR,
    Item { title: "Quit {app}", action: "terminate:", key: "q", modifiers: Modifiers::Command },
];

/// The Edit menu. Its actions go to the focused text input. Redo has the
/// Shift modifier on the same lower-case key as Undo.
pub const EDIT: &[Item] = &[
    Item { title: "Undo", action: "undo:", key: "z", modifiers: Modifiers::Command },
    Item { title: "Redo", action: "redo:", key: "z", modifiers: Modifiers::CommandShift },
    SEPARATOR,
    Item { title: "Cut", action: "cut:", key: "x", modifiers: Modifiers::Command },
    Item { title: "Copy", action: "copy:", key: "c", modifiers: Modifiers::Command },
    Item { title: "Paste", action: "paste:", key: "v", modifiers: Modifiers::Command },
    Item { title: "Select All", action: "selectAll:", key: "a", modifiers: Modifiers::Command },
];

/// The Window menu.
pub const WINDOW: &[Item] = &[
    Item { title: "Minimize", action: "performMiniaturize:", key: "m", modifiers: Modifiers::Command },
    Item { title: "Zoom", action: "performZoom:", key: "", modifiers: Modifiers::Command },
    Item { title: "Close", action: "performClose:", key: "w", modifiers: Modifiers::Command },
];

/// Shows the menu bar: the app menu, named `title`, then Edit and Window.
pub fn install(mtm: MainThreadMarker, app: &NSApplication, title: &str) {
    let bar = NSMenu::new(mtm);
    bar.addItem(&submenu(mtm, title, title, APP));
    bar.addItem(&submenu(mtm, "Edit", title, EDIT));
    bar.addItem(&submenu(mtm, "Window", title, WINDOW));
    app.setMainMenu(Some(&bar));
}

/// A menu bar entry that opens a menu with `items`.
fn submenu(mtm: MainThreadMarker, title: &str, app: &str, items: &[Item]) -> Retained<NSMenuItem> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    for item in items {
        menu.addItem(&entry(mtm, item, app));
    }
    let holder = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(title), None, &NSString::new())
    };
    holder.setSubmenu(Some(&menu));
    holder
}

/// The AppKit item for `item`: an action with its key, or a separator.
fn entry(mtm: MainThreadMarker, item: &Item, app: &str) -> Retained<NSMenuItem> {
    if item.title.is_empty() {
        return NSMenuItem::separatorItem(mtm);
    }
    let action = CString::new(item.action).expect("menu actions have no NUL");
    let menu_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(&item_title(item.title, app)),
            Some(Sel::register(&action)),
            &NSString::from_str(item.key),
        )
    };
    menu_item.setKeyEquivalentModifierMask(item.modifiers.flags());
    menu_item
}

/// The title an item shows: its template with `{app}` replaced by the window title.
fn item_title(template: &str, app: &str) -> String {
    template.replace("{app}", app)
}

impl Modifiers {
    fn flags(self) -> NSEventModifierFlags {
        match self {
            Modifiers::Command => NSEventModifierFlags::Command,
            Modifiers::CommandOption => NSEventModifierFlags::Command | NSEventModifierFlags::Option,
            Modifiers::CommandShift => NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
        }
    }
}

/// Whether the item with `action` is enabled. The Edit items need a focused
/// text input. Undo and Redo need one that can undo or redo.
pub fn item_enabled(action: &str, editing: bool, can_undo: bool, can_redo: bool) -> bool {
    match action {
        "undo:" => editing && can_undo,
        "redo:" => editing && can_redo,
        _ => editing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_name_goes_into_the_hide_and_quit_titles() {
        assert_eq!(item_title("Quit {app}", "Weft"), "Quit Weft");
        assert_eq!(item_title("Hide {app}", "Weft"), "Hide Weft");
        assert_eq!(item_title("Hide Others", "Weft"), "Hide Others");
    }

    fn titles(items: &[Item]) -> Vec<&'static str> {
        items.iter().map(|item| item.title).collect()
    }

    fn find(items: &[Item], action: &str) -> Item {
        items.iter().copied().find(|item| item.action == action).unwrap_or_else(|| panic!("no item for {action}"))
    }

    #[test]
    fn the_app_menu_lists_hide_show_and_quit_in_order() {
        assert_eq!(titles(APP), ["Hide {app}", "Hide Others", "Show All", "", "Quit {app}"]);
    }

    #[test]
    fn hide_and_quit_use_the_standard_actions_and_keys() {
        assert_eq!(find(APP, "hide:"), Item { title: "Hide {app}", action: "hide:", key: "h", modifiers: Modifiers::Command });
        assert_eq!(
            find(APP, "hideOtherApplications:"),
            Item { title: "Hide Others", action: "hideOtherApplications:", key: "h", modifiers: Modifiers::CommandOption }
        );
        assert_eq!(find(APP, "unhideAllApplications:").key, "");
        assert_eq!(find(APP, "terminate:"), Item { title: "Quit {app}", action: "terminate:", key: "q", modifiers: Modifiers::Command });
    }

    #[test]
    fn the_edit_menu_starts_with_undo_and_redo_then_cut_copy_paste_and_select_all() {
        assert_eq!(titles(EDIT), ["Undo", "Redo", "", "Cut", "Copy", "Paste", "Select All"]);
        assert_eq!(find(EDIT, "undo:"), Item { title: "Undo", action: "undo:", key: "z", modifiers: Modifiers::Command });
        assert_eq!(find(EDIT, "redo:"), Item { title: "Redo", action: "redo:", key: "z", modifiers: Modifiers::CommandShift });
        assert_eq!(find(EDIT, "cut:").key, "x");
        assert_eq!(find(EDIT, "copy:").key, "c");
        assert_eq!(find(EDIT, "paste:").key, "v");
        assert_eq!(find(EDIT, "selectAll:").key, "a");
        assert!(EDIT.iter().all(|item| item.modifiers == Modifiers::Command || item.action == "redo:"));
    }

    #[test]
    fn undo_and_redo_are_enabled_only_when_the_focused_input_can_do_them() {
        assert!(item_enabled("undo:", true, true, false));
        assert!(!item_enabled("undo:", true, false, true));
        assert!(!item_enabled("undo:", false, true, true));
        assert!(item_enabled("redo:", true, false, true));
        assert!(!item_enabled("redo:", true, true, false));
        assert!(!item_enabled("redo:", false, true, true));
    }

    #[test]
    fn the_other_edit_items_are_enabled_while_a_text_input_has_focus() {
        assert!(item_enabled("cut:", true, false, false));
        assert!(!item_enabled("copy:", false, true, true));
    }

    #[test]
    fn the_window_menu_has_minimize_zoom_and_close() {
        assert_eq!(titles(WINDOW), ["Minimize", "Zoom", "Close"]);
        assert_eq!(find(WINDOW, "performMiniaturize:").key, "m");
        assert_eq!(find(WINDOW, "performZoom:").key, "");
        assert_eq!(find(WINDOW, "performClose:").key, "w");
    }

    #[test]
    fn a_separator_is_an_item_with_no_title() {
        assert!(SEPARATOR.title.is_empty());
        assert!(APP.contains(&SEPARATOR));
    }
}
