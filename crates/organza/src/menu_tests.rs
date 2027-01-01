//! App menus: which enabled item a key runs, and what a menu holds.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::menu::{has_shortcut, item_at, shortcut};
use crate::text::FakeText;
use crate::*;
use crate::{KEY_NAMES, is_key_name};

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

fn command(name: &str) -> Key {
    Key { name: name.into(), command: true, ..Default::default() }
}

/// A menu with one item "Save" that counts its runs, with the shortcut Command-S.
fn save_menu(runs: &Rc<Cell<u32>>) -> Vec<Menu> {
    let runs = runs.clone();
    vec![
        Menu::new("File")
            .item(MenuItem::new("Save", move |_: &mut Ui| runs.set(runs.get() + 1)).shortcut(command("s"))),
    ]
}

#[test]
fn a_shortcut_gives_the_handler_of_its_item_and_running_it_calls_it_once() {
    let runs = Rc::new(Cell::new(0));
    let menus = save_menu(&runs);
    let mut ui = ui_of(div().size_full());
    let run = shortcut(&menus, &ui, &command("s")).expect("the item");
    run(&mut ui);
    assert_eq!(runs.get(), 1);
}

#[test]
fn a_handler_gets_the_ui_and_its_changes_are_kept() {
    let label = Slot::default();
    let menus = vec![
        Menu::new("File").item(
            MenuItem::new("Rename", {
                let label = label.clone();
                move |ui: &mut Ui| ui.set_text(label.get().unwrap(), "renamed")
            })
            .shortcut(command("r")),
        ),
    ];
    let mut ui = ui_of(div().size_full().child(crate::text("old").slot(&label)));
    let run = shortcut(&menus, &ui, &command("r")).expect("the item");
    run(&mut ui);
    assert_eq!(ui.text(label.get().unwrap()), Some("renamed"));
}

#[test]
fn a_disabled_item_does_not_match_so_its_key_is_left_to_the_page() {
    let runs = Rc::new(Cell::new(0));
    let enabled = Rc::new(Cell::new(false));
    let menus = vec![Menu::new("File").item({
        let runs = runs.clone();
        let enabled = enabled.clone();
        MenuItem::new("Save", move |_: &mut Ui| runs.set(runs.get() + 1))
            .shortcut(command("s"))
            .enabled_when(move |_: &Ui| enabled.get())
    })];
    let ui = ui_of(div().size_full());
    assert!(shortcut(&menus, &ui, &command("s")).is_none());
    enabled.set(true);
    assert!(shortcut(&menus, &ui, &command("s")).is_some(), "enabled again when asked");
}

#[test]
fn the_first_enabled_item_with_the_key_wins_in_menu_order() {
    let hits = Rc::new(RefCell::new(Vec::new()));
    let item = |name: &'static str, enabled: bool| {
        let hits = hits.clone();
        MenuItem::new(name, move |_: &mut Ui| hits.borrow_mut().push(name))
            .shortcut(command("k"))
            .enabled_when(move |_: &Ui| enabled)
    };
    let menus = vec![
        Menu::new("A").item(item("first", false)).item(item("second", true)),
        Menu::new("B").item(item("third", true)),
    ];
    let mut ui = ui_of(div().size_full());
    shortcut(&menus, &ui, &command("k")).expect("an item")(&mut ui);
    assert_eq!(*hits.borrow(), ["second"]);
}

#[test]
fn a_key_matches_only_with_the_same_modifiers_and_ignores_letter_case() {
    let runs = Rc::new(Cell::new(0));
    let menus = vec![
        Menu::new("File").item(
            MenuItem::new("Save As", {
                let runs = runs.clone();
                move |_: &mut Ui| runs.set(runs.get() + 1)
            })
            .shortcut(Key { name: "s".into(), command: true, shift: true, ..Default::default() }),
        ),
    ];
    let ui = ui_of(div().size_full());
    assert!(shortcut(&menus, &ui, &command("s")).is_none(), "Command-S lacks Shift");
    assert!(
        shortcut(&menus, &ui, &Key { name: "S".into(), command: true, shift: true, ..Default::default() }).is_some()
    );
    assert!(
        shortcut(
            &menus,
            &ui,
            &Key { name: "s".into(), command: true, shift: true, option: true, ..Default::default() }
        )
        .is_none()
    );
}

#[test]
fn a_focused_text_input_keeps_its_edit_shortcuts() {
    let field = Slot::default();
    let menus = vec![
        Menu::new("App")
            .item(MenuItem::new("Copy Link", |_: &mut Ui| {}).shortcut(command("c")))
            .item(MenuItem::new("Undo All", |_: &mut Ui| {}).shortcut(command("z")))
            .item(MenuItem::new("Redo All", |_: &mut Ui| {}).shortcut(Key {
                name: "z".into(),
                command: true,
                shift: true,
                ..Default::default()
            }))
            .item(MenuItem::new("Paste Here", |_: &mut Ui| {}).shortcut(command("v")))
            .item(MenuItem::new("Find", |_: &mut Ui| {}).shortcut(command("f"))),
    ];
    let mut ui = ui_of(div().size_full().child(crate::text_input("").slot(&field)));
    ui.focus(field.get().unwrap_or_else(|| panic!("the field")));
    assert!(ui.focused_input().is_some());
    assert!(shortcut(&menus, &ui, &command("c")).is_none());
    assert!(shortcut(&menus, &ui, &command("z")).is_none());
    assert!(
        shortcut(&menus, &ui, &Key { name: "z".into(), command: true, shift: true, ..Default::default() }).is_none()
    );
    assert!(shortcut(&menus, &ui, &command("v")).is_none());
    assert!(shortcut(&menus, &ui, &command("f")).is_some(), "other shortcuts still run");
}

#[test]
fn an_item_without_a_handler_is_a_separator_and_matches_nothing() {
    let menu = Menu::new("Edit")
        .item(MenuItem::new("Cut", |_: &mut Ui| {}))
        .separator()
        .item(MenuItem::new("Paste", |_: &mut Ui| {}));
    assert_eq!(menu.items.len(), 3);
    assert!(!menu.items[0].is_separator());
    assert!(menu.items[1].is_separator());
    assert!(menu.items[1].key().is_none());
    assert_eq!(menu.items[1].title(), "");
    let ui = ui_of(div().size_full());
    assert!(shortcut(&[menu], &ui, &command("")).is_none());
}

#[test]
fn an_empty_title_still_gives_an_item() {
    let item = MenuItem::new("", |_: &mut Ui| {});
    assert!(!item.is_separator());
    assert_eq!(item.title(), "");
}

#[test]
fn a_window_has_no_menus_unless_it_asks_for_them() {
    assert!(WindowOptions::default().menus.is_empty());
}

#[test]
fn an_unknown_key_name_gives_the_item_no_shortcut_so_nothing_runs() {
    let runs = Rc::new(Cell::new(0));
    let counter = runs.clone();
    let unknown = Key { name: "notarealkey".into(), command: true, ..Default::default() };
    let item = MenuItem::new("Nope", move |_: &mut Ui| counter.set(counter.get() + 1)).shortcut(unknown.clone());
    assert!(item.key().is_none());
    let menus = vec![Menu::new("File").item(item)];
    let mut ui = ui_of(div().size_full());
    assert!(shortcut(&menus, &ui, &unknown).is_none());
    assert!(!has_shortcut(&menus, &unknown));
    assert!(shortcut(&menus, &ui, &command("s")).is_none());
    ui.prepare();
    assert_eq!(runs.get(), 0);
}

#[test]
fn a_focused_text_input_takes_plain_keys_for_typing_and_runs_no_item_for_them() {
    let field = Slot::default();
    let menus = vec![
        Menu::new("App")
            .item(MenuItem::new("Plain K", |_: &mut Ui| {}).shortcut(Key { name: "k".into(), ..Default::default() }))
            .item(MenuItem::new("Option K", |_: &mut Ui| {}).shortcut(Key {
                name: "k".into(),
                option: true,
                ..Default::default()
            }))
            .item(MenuItem::new("Control K", |_: &mut Ui| {}).shortcut(Key {
                name: "k".into(),
                control: true,
                ..Default::default()
            })),
    ];
    let mut ui = ui_of(div().size_full().child(crate::text_input("").slot(&field)));
    ui.focus(field.get().unwrap_or_else(|| panic!("the field")));
    assert!(shortcut(&menus, &ui, &Key { name: "k".into(), ..Default::default() }).is_none(), "the key types");
    assert!(shortcut(&menus, &ui, &Key { name: "k".into(), option: true, ..Default::default() }).is_none());
    assert!(shortcut(&menus, &ui, &Key { name: "k".into(), control: true, ..Default::default() }).is_some());
}

#[test]
fn has_shortcut_asks_about_the_item_whether_or_not_it_is_enabled() {
    let menus = vec![
        Menu::new("File")
            .item(MenuItem::new("Save", |_: &mut Ui| {}).shortcut(command("s")).enabled_when(|_: &Ui| false)),
    ];
    assert!(has_shortcut(&menus, &command("s")));
    assert!(!has_shortcut(&menus, &command("t")));
}

#[test]
fn the_key_names_are_single_characters_and_the_listed_names() {
    for name in [
        "tab",
        "enter",
        "space",
        "escape",
        "left",
        "right",
        "up",
        "down",
        "backspace",
        "delete",
        "insert",
        "home",
        "end",
        "pageup",
        "pagedown",
        "f1",
        "f12",
    ] {
        assert!(KEY_NAMES.contains(&name), "{name}");
    }
    assert_eq!(KEY_NAMES.len(), 27);
    assert!(!is_key_name("f0") && !is_key_name("f13"));
    assert!(is_key_name("s"));
    assert!(is_key_name("é"));
    assert!(!is_key_name("notarealkey"));
    assert!(!is_key_name(""));
}

#[test]
fn a_key_is_shown_as_the_system_shows_it() {
    let shown = |key: &Key| (key.label_on(true), key.label_on(false));
    let new = Key { name: "n".into(), shift: true, command: true, ..Default::default() };
    assert_eq!(shown(&new), ("⇧⌘N".into(), "Ctrl+Shift+N".into()));
    let all = Key { name: "pageup".into(), shift: true, control: true, option: true, command: true };
    assert_eq!(shown(&all), ("⌃⌥⇧⌘⇞".into(), "Ctrl+Alt+Shift+Page Up".into()));
    let five = Key { name: "f5".into(), shift: true, ..Default::default() };
    assert_eq!(shown(&five), ("⇧F5".into(), "Shift+F5".into()));
    let insert = Key { name: "insert".into(), shift: true, ..Default::default() };
    assert_eq!(shown(&insert), ("⇧Insert".into(), "Shift+Insert".into()));
    for &name in KEY_NAMES {
        let (mac, other) = shown(&Key { name: name.into(), ..Default::default() });
        assert!(mac != name && other != name, "{name} has a sign and a word");
    }
}

#[test]
fn an_item_that_takes_something_away_says_so() {
    assert!(!MenuItem::new("Open", |_: &mut Ui| {}).is_danger());
    assert!(MenuItem::new("Delete", |_: &mut Ui| {}).danger().is_danger());
}

/// "File" with New, and Export, which holds PDF with Command-P and Pictures with PNG in it, and then Close.
fn nested(exports: &Rc<Cell<bool>>) -> Menu {
    let exports = exports.clone();
    let item = |title: &str| MenuItem::new(title, |_: &mut Ui| {});
    let pictures = Menu::new("Pictures").item(item("PNG").shortcut(command("g")));
    let export = Menu::new("Export").item(item("PDF").shortcut(command("p"))).separator().submenu(pictures);
    Menu::new("File")
        .item(item("New"))
        .item(MenuItem::submenu(export).enabled_when(move |_| exports.get()))
        .item(item("Close"))
}

#[test]
fn the_keys_of_a_submenu_run_while_what_holds_it_is_enabled() {
    let exports = Rc::new(Cell::new(true));
    let menus = [nested(&exports)];
    let ui = ui_of(div().size_full());
    for key in ["p", "g"] {
        assert!(shortcut(&menus, &ui, &command(key)).is_some(), "{key}");
    }
    exports.set(false);
    for key in ["p", "g"] {
        assert!(shortcut(&menus, &ui, &command(key)).is_none(), "{key} is off with its menu");
        assert!(has_shortcut(&menus, &command(key)), "{key} is still a key of the menu");
    }
}

#[test]
fn items_are_numbered_with_those_of_a_submenu_after_the_one_that_opens_it() {
    let menus = [nested(&Rc::default()), Menu::new("Help").item(MenuItem::new("About", |_: &mut Ui| {}))];
    let path = |index| item_at(&menus, index).map(|path| path.iter().map(|i| i.title()).collect::<Vec<_>>().join("/"));
    let all: Vec<_> = (0..).map_while(path).collect();
    let expected =
        ["New", "Export", "Export/PDF", "Export/", "Export/Pictures", "Export/Pictures/PNG", "Close", "About"];
    assert_eq!(all, expected);
}

#[test]
fn an_item_that_opens_a_menu_is_no_separator_and_runs_nothing() {
    let menu = nested(&Rc::default());
    let export = &menu.items[1];
    assert!(!export.is_separator());
    assert_eq!((export.title(), export.menu().map(|m| m.items.len())), ("Export", Some(3)));
    assert!(menu.items[0].menu().is_none());
    export.run(&mut ui_of(div().size_full()));
}

#[test]
fn an_item_has_a_check_mark_while_its_rule_says_so() {
    let on = Rc::new(Cell::new(false));
    let is_on = on.clone();
    let item = MenuItem::new("Wrap lines", |_: &mut Ui| {}).checked_when(move |_| is_on.get());
    let ui = ui_of(div().size_full());
    assert_eq!(item.is_checked(&ui), Some(false));
    on.set(true);
    assert_eq!(item.is_checked(&ui), Some(true));
    assert_eq!(MenuItem::new("Save", |_: &mut Ui| {}).is_checked(&ui), None);
}
