//! The menu bar: one table of items as plain data, and the function that
//! builds the AppKit menus from it. The table is tested without a window.

use std::ffi::CString;

use organza::{Key, Menu, MenuItem};

use crate::sys::appkit::{NSEventModifierFlags, NSMenu, NSMenuItem};
use crate::sys::foundation::NSString;
use crate::sys::{MainThreadMarker, Retained, Sel, selector};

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

/// The action of the Quit item in a program that is Organza's alone.
const QUIT: &str = "terminate:";

/// The action of the Quit item in a program that Organza is a guest of: the
/// program decides what it does.
pub const ASK_TO_QUIT: &str = "organzaQuit:";

/// The items of the menu named after the window. `{app}` in a title stands
/// for the window title, as macOS writes "Quit Organza".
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

/// Whether an item of the bar's own, in one of the tables above, has `key`.
pub fn is_own_key(key: &Key) -> bool {
    let has = |(text, flags): (String, NSEventModifierFlags)| {
        [APP, EDIT, WINDOW].into_iter().flatten().any(|item| item.key == text && item.modifiers.flags() == flags)
    };
    equivalent(key).is_some_and(has)
}

/// The menu bar, without showing it: the app menu, named `title`, then Edit,
/// the app's `menus` in order, and Window. An item of the app's menus is
/// tagged with its number across the menus, separators included, and its
/// action is `organzaMenuItem:`.
#[doc(hidden)]
pub fn build_bar(mtm: MainThreadMarker, title: &str, menus: &[Menu]) -> Retained<NSMenu> {
    bar_with(mtm, title, menus, QUIT)
}

/// The menu bar of a window in a program that has a menu bar of its own.
pub fn guest_bar(mtm: MainThreadMarker, title: &str, menus: &[Menu]) -> Retained<NSMenu> {
    bar_with(mtm, title, menus, ASK_TO_QUIT)
}

fn bar_with(mtm: MainThreadMarker, title: &str, menus: &[Menu], quit: &'static str) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    bar.add_item(&submenu(mtm, title, title, &app_items(quit)));
    bar.add_item(&submenu(mtm, "Edit", title, EDIT));
    let mut tag = 0;
    for menu in menus {
        bar.add_item(&holder(mtm, &menu.title, &app_menu(mtm, menu, &mut tag)));
    }
    bar.add_item(&submenu(mtm, "Window", title, WINDOW));
    bar
}

/// The items of the app menu, whose Quit item has the action `quit`.
fn app_items(quit: &'static str) -> Vec<Item> {
    let with_quit = |item: &Item| Item { action: if item.action == QUIT { quit } else { item.action }, ..*item };
    APP.iter().map(with_quit).collect()
}

/// A menu bar entry that opens a menu with `items`.
fn submenu(mtm: MainThreadMarker, title: &str, app: &str, items: &[Item]) -> Retained<NSMenuItem> {
    let menu = NSMenu::with_title(mtm, &NSString::from_text(title));
    for item in items {
        menu.add_item(&entry(mtm, item, app));
    }
    holder(mtm, title, &menu)
}

/// One of the app's menus, with those in it. Its items are numbered from
/// `tag` on, as [`organza::menu::item_at`] reads them, and `tag` is then the next number.
fn app_menu(mtm: MainThreadMarker, menu: &Menu, tag: &mut usize) -> Retained<NSMenu> {
    let ns_menu = NSMenu::with_title(mtm, &NSString::from_text(&menu.title));
    for item in &menu.items {
        let own = std::mem::replace(tag, *tag + 1);
        let entry = match item.menu() {
            Some(menu) => holder(mtm, item.title(), &app_menu(mtm, menu, tag)),
            None => app_entry(mtm, item, own),
        };
        ns_menu.add_item(&entry);
    }
    ns_menu
}

/// The entry that opens `menu`.
fn holder(mtm: MainThreadMarker, title: &str, menu: &NSMenu) -> Retained<NSMenuItem> {
    // SAFETY: the item has no action.
    let holder = unsafe { NSMenuItem::new(mtm, &NSString::from_text(title), None, &NSString::new()) };
    holder.set_submenu(Some(menu));
    holder
}

/// The AppKit item for an app's menu item: it runs the view's `organzaMenuItem:`
/// with its `tag`, and shows its shortcut.
fn app_entry(mtm: MainThreadMarker, item: &MenuItem, tag: usize) -> Retained<NSMenuItem> {
    if item.is_separator() {
        return NSMenuItem::separator(mtm);
    }
    let (key, flags) = item.key().and_then(equivalent).unwrap_or_else(|| (String::new(), NSEventModifierFlags::EMPTY));
    let (title, action) = (NSString::from_text(item.title()), selector!("organzaMenuItem:"));
    // SAFETY: the view's method takes the item and answers nothing.
    let menu_item = unsafe { NSMenuItem::new(mtm, &title, Some(action), &NSString::from_text(&key)) };
    menu_item.set_modifiers(flags);
    menu_item.set_tag(tag as isize);
    menu_item
}

/// The key equivalent text and modifier mask that show and match `key`. Letters
/// are lower case, and the modifiers are in the mask. None for a name that
/// is not a key organza names.
pub fn equivalent(key: &Key) -> Option<(String, NSEventModifierFlags)> {
    let mut flags = NSEventModifierFlags::EMPTY;
    for (held, flag) in [
        (key.control, NSEventModifierFlags::Control),
        (key.option, NSEventModifierFlags::Option),
        (key.shift, NSEventModifierFlags::Shift),
        (key.command, NSEventModifierFlags::Command),
    ] {
        if held {
            flags = flags | flag;
        }
    }
    Some((key_text(&key.name)?, flags))
}

/// The character AppKit matches for a key name: a letter in lower case, or
/// the AppKit character of a named key.
fn key_text(name: &str) -> Option<String> {
    let mut chars = name.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        return Some(only.to_lowercase().collect());
    }
    let named = match name {
        "enter" => '\r',
        "escape" => '\u{1b}',
        "tab" => '\t',
        "space" => ' ',
        "backspace" => '\u{7f}',
        "delete" => '\u{f728}',
        "insert" => '\u{f727}',
        "up" => '\u{f700}',
        "down" => '\u{f701}',
        "left" => '\u{f702}',
        "right" => '\u{f703}',
        "home" => '\u{f729}',
        "end" => '\u{f72b}',
        "pageup" => '\u{f72c}',
        "pagedown" => '\u{f72d}',
        "f1" => '\u{f704}',
        "f2" => '\u{f705}',
        "f3" => '\u{f706}',
        "f4" => '\u{f707}',
        "f5" => '\u{f708}',
        "f6" => '\u{f709}',
        "f7" => '\u{f70a}',
        "f8" => '\u{f70b}',
        "f9" => '\u{f70c}',
        "f10" => '\u{f70d}',
        "f11" => '\u{f70e}',
        "f12" => '\u{f70f}',
        _ => return None,
    };
    Some(named.to_string())
}

/// The item of the app's `menus` with `tag`, after those that hold it. Items are numbered across the
/// menus in order, separators included, as the menu bar tags them.
pub fn app_item(menus: &[Menu], tag: isize) -> Option<Vec<&MenuItem>> {
    organza::menu::item_at(menus, usize::try_from(tag).ok()?)
}

/// The AppKit item for `item`: an action with its key, or a separator.
fn entry(mtm: MainThreadMarker, item: &Item, app: &str) -> Retained<NSMenuItem> {
    if item.title.is_empty() {
        return NSMenuItem::separator(mtm);
    }
    let action = CString::new(item.action).expect("menu actions have no NUL");
    let title = NSString::from_text(&item_title(item.title, app));
    // SAFETY: every action in the tables takes its sender and answers nothing.
    let menu_item =
        unsafe { NSMenuItem::new(mtm, &title, Some(Sel::register(&action)), &NSString::from_text(item.key)) };
    menu_item.set_modifiers(item.modifiers.flags());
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
/// text input. Undo and Redo need one that can undo or redo. Quit always is.
pub fn item_enabled(action: &str, editing: bool, can_undo: bool, can_redo: bool) -> bool {
    match action {
        "undo:" => editing && can_undo,
        "redo:" => editing && can_redo,
        ASK_TO_QUIT => true,
        _ => editing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_name_goes_into_the_hide_and_quit_titles() {
        assert_eq!(item_title("Quit {app}", "Organza"), "Quit Organza");
        assert_eq!(item_title("Hide {app}", "Organza"), "Hide Organza");
        assert_eq!(item_title("Hide Others", "Organza"), "Hide Others");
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
        assert_eq!(
            find(APP, "hide:"),
            Item { title: "Hide {app}", action: "hide:", key: "h", modifiers: Modifiers::Command }
        );
        assert_eq!(
            find(APP, "hideOtherApplications:"),
            Item {
                title: "Hide Others",
                action: "hideOtherApplications:",
                key: "h",
                modifiers: Modifiers::CommandOption
            }
        );
        assert_eq!(find(APP, "unhideAllApplications:").key, "");
        assert_eq!(
            find(APP, "terminate:"),
            Item { title: "Quit {app}", action: "terminate:", key: "q", modifiers: Modifiers::Command }
        );
    }

    #[test]
    fn only_the_quit_item_of_a_guest_has_another_action_and_it_is_always_on() {
        let guest = app_items(ASK_TO_QUIT);
        for (own, guest) in APP.iter().zip(&guest) {
            let action = if own.action == "terminate:" { "organzaQuit:" } else { own.action };
            assert_eq!(*guest, Item { action, ..*own });
        }
        assert_eq!(app_items(QUIT), APP);
        assert!(item_enabled(ASK_TO_QUIT, false, false, false));
    }

    #[test]
    fn the_edit_menu_starts_with_undo_and_redo_then_cut_copy_paste_and_select_all() {
        assert_eq!(titles(EDIT), ["Undo", "Redo", "", "Cut", "Copy", "Paste", "Select All"]);
        assert_eq!(
            find(EDIT, "undo:"),
            Item { title: "Undo", action: "undo:", key: "z", modifiers: Modifiers::Command }
        );
        assert_eq!(
            find(EDIT, "redo:"),
            Item { title: "Redo", action: "redo:", key: "z", modifiers: Modifiers::CommandShift }
        );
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
    fn the_bars_own_keys_are_those_of_its_tables_with_their_modifiers() {
        let key = |name: &str, shift, option| Key { name: name.into(), command: true, shift, option, ..Key::default() };
        for own in [key("w", false, false), key("q", false, false), key("Z", true, false), key("h", false, true)] {
            assert!(is_own_key(&own), "{own:?}");
        }
        for other in [key("t", false, false), key("w", false, true), key("c", true, false), shortcut("w")] {
            assert!(!is_own_key(&other), "{other:?}");
        }
    }

    #[test]
    fn a_separator_is_an_item_with_no_title() {
        assert!(SEPARATOR.title.is_empty());
        assert!(APP.contains(&SEPARATOR));
    }

    fn shortcut(name: &str) -> Key {
        Key { name: name.into(), ..Default::default() }
    }

    #[test]
    fn a_letter_shortcut_is_lower_case_with_its_modifiers_in_the_mask() {
        let key = Key { name: "S".into(), shift: true, command: true, ..Default::default() };
        assert_eq!(equivalent(&key), Some(("s".into(), NSEventModifierFlags::Shift | NSEventModifierFlags::Command)));
        assert_eq!(equivalent(&shortcut("k")).map(|(text, _)| text), Some("k".into()));
    }

    #[test]
    fn every_modifier_reaches_the_mask() {
        let key = Key { name: "a".into(), shift: true, control: true, option: true, command: true };
        let all = NSEventModifierFlags::Shift
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Command;
        assert_eq!(equivalent(&key).map(|(_, flags)| flags), Some(all));
        assert_eq!(equivalent(&shortcut("a")).map(|(_, flags)| flags), Some(NSEventModifierFlags::EMPTY));
    }

    #[test]
    fn named_keys_give_their_appkit_equivalents() {
        let expected = [
            ("enter", "\r"),
            ("escape", "\u{1b}"),
            ("tab", "\t"),
            ("space", " "),
            ("backspace", "\u{7f}"),
            ("delete", "\u{f728}"),
            ("insert", "\u{f727}"),
            ("up", "\u{f700}"),
            ("down", "\u{f701}"),
            ("left", "\u{f702}"),
            ("right", "\u{f703}"),
            ("home", "\u{f729}"),
            ("end", "\u{f72b}"),
            ("pageup", "\u{f72c}"),
            ("pagedown", "\u{f72d}"),
            ("f1", "\u{f704}"),
            ("f12", "\u{f70f}"),
        ];
        for (name, text) in expected {
            assert_eq!(equivalent(&shortcut(name)).map(|(t, _)| t), Some(text.to_string()), "{name}");
        }
    }

    #[test]
    fn every_key_name_organza_has_gives_an_appkit_character() {
        for name in organza::KEY_NAMES {
            assert!(equivalent(&shortcut(name)).is_some(), "{name}");
        }
        assert_eq!(organza::KEY_NAMES.len(), 27);
    }

    #[test]
    fn an_unknown_key_name_gives_no_shortcut() {
        assert_eq!(equivalent(&shortcut("f13")), None);
        assert_eq!(equivalent(&shortcut("")), None);
    }

    #[test]
    fn an_item_is_found_by_its_tag_across_the_menus_with_separators_counted() {
        let menus = vec![
            Menu::new("One").item(MenuItem::new("a", |_: &mut organza::Ui| {})).separator(),
            Menu::new("Two").item(MenuItem::new("b", |_: &mut organza::Ui| {})),
        ];
        let item = |tag| app_item(&menus, tag).and_then(|path| path.last().copied());
        assert_eq!(item(0).map(MenuItem::title), Some("a"));
        assert!(item(1).is_some_and(MenuItem::is_separator));
        assert_eq!(item(2).map(MenuItem::title), Some("b"));
        assert!(app_item(&menus, 3).is_none());
        assert!(app_item(&menus, -1).is_none());
    }
}
