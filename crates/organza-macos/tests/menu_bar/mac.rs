//! The menu bar as AppKit builds it, checked on the main thread without a
//! window: the bar is built, never shown, activated or run, and no pasteboard
//! is used. Each named key is sent to the bar as AppKit sends a key press.

use std::cell::Cell;

use organza::{Key, Menu, MenuItem, Ui};
use organza_macos::build_bar;
use organza_macos::sys::appkit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType,
    NSMenu, NSMenuItem, NSWindow, NSWindowStyleMask,
};
use organza_macos::sys::foundation::{NSObject, NSString};
use organza_macos::sys::geometry::{CGPoint, CGRect};
use organza_macos::sys::runtime::ObjectType;
use organza_macos::sys::{MainThreadMarker, Retained, Weak, autoreleasepool, messages, subclass};

thread_local! {
    /// The tag of the last item the bar chose.
    static CHOSEN: Cell<Option<isize>> = const { Cell::new(None) };
}

subclass! {
    /// Takes the actions of the bar's items.
    struct OrganzaMenuBarTestTarget: NSObject, state: (), protocols: [];
    const METHODS;

    own "organzaMenuItem:" fn chosen(&self, item: &NSMenuItem) {
        CHOSEN.with(|chosen| chosen.set(Some(item.tag())));
    }
}

messages! {
    const SENT;

    impl OrganzaMenuBarTestTarget {
        super_init with_state() -> Retained<OrganzaMenuBarTestTarget> = "init";
    }
}

/// A named key, the characters AppKit sends for it and its key code.
struct NamedKey {
    name: &'static str,
    characters: &'static str,
    code: u16,
}

const NAMED_KEYS: &[NamedKey] = &[
    NamedKey { name: "tab", characters: "\t", code: 48 },
    NamedKey { name: "enter", characters: "\r", code: 36 },
    NamedKey { name: "space", characters: " ", code: 49 },
    NamedKey { name: "escape", characters: "\u{1b}", code: 53 },
    NamedKey { name: "left", characters: "\u{f702}", code: 123 },
    NamedKey { name: "right", characters: "\u{f703}", code: 124 },
    NamedKey { name: "up", characters: "\u{f700}", code: 126 },
    NamedKey { name: "down", characters: "\u{f701}", code: 125 },
    NamedKey { name: "backspace", characters: "\u{7f}", code: 51 },
    NamedKey { name: "delete", characters: "\u{f728}", code: 117 },
    NamedKey { name: "home", characters: "\u{f729}", code: 115 },
    NamedKey { name: "end", characters: "\u{f72b}", code: 119 },
    NamedKey { name: "pageup", characters: "\u{f72c}", code: 116 },
    NamedKey { name: "pagedown", characters: "\u{f72d}", code: 121 },
    NamedKey { name: "f1", characters: "\u{f704}", code: 122 },
    NamedKey { name: "f2", characters: "\u{f705}", code: 120 },
    NamedKey { name: "f3", characters: "\u{f706}", code: 99 },
    NamedKey { name: "f4", characters: "\u{f707}", code: 118 },
    NamedKey { name: "f5", characters: "\u{f708}", code: 96 },
    NamedKey { name: "f6", characters: "\u{f709}", code: 97 },
    NamedKey { name: "f7", characters: "\u{f70a}", code: 98 },
    NamedKey { name: "f8", characters: "\u{f70b}", code: 100 },
    NamedKey { name: "f9", characters: "\u{f70c}", code: 101 },
    NamedKey { name: "f10", characters: "\u{f70d}", code: 109 },
    NamedKey { name: "f11", characters: "\u{f70e}", code: 103 },
    NamedKey { name: "f12", characters: "\u{f70f}", code: 111 },
];

fn check(condition: bool, what: &str) {
    assert!(condition, "menu bar: {what}");
}

/// A key-down event as AppKit makes one, with `flags` held.
fn key_down(characters: &str, code: u16, flags: NSEventModifierFlags) -> Retained<NSEvent> {
    let text = NSString::from_text(characters);
    NSEvent::key_event(NSEventType::KeyDown, CGPoint { x: 0., y: 0. }, flags, 0., 0, None, &text, &text, false, code)
        .expect("a key event")
}

fn title_of(item: &NSMenuItem) -> String {
    item.title().to_string()
}

fn menus() -> Vec<Menu> {
    let mut keys = Menu::new("Keys");
    for named in NAMED_KEYS {
        keys = keys.item(MenuItem::new(named.name, |_: &mut Ui| {}).shortcut(Key {
            name: named.name.into(),
            command: true,
            ..Default::default()
        }));
    }
    let keys = keys
        .separator()
        .item(MenuItem::new("", |_: &mut Ui| {}))
        .item(MenuItem::new("Save Copy", |_: &mut Ui| {}).shortcut(Key {
            name: "s".into(),
            command: true,
            option: true,
            ..Default::default()
        }))
        .item(MenuItem::new("Unknown", |_: &mut Ui| {}).shortcut(Key {
            name: "f13".into(),
            command: true,
            ..Default::default()
        }));
    let more = Menu::new("More").item(MenuItem::new("Deep", |_: &mut Ui| {}));
    let tools = Menu::new("Tools").item(MenuItem::new("Run", |_: &mut Ui| {})).submenu(more);
    vec![keys, tools.item(MenuItem::new("Last", |_: &mut Ui| {}))]
}

/// Checks the bar's order, titles, separators, tags and key equivalents.
fn check_structure(bar: &NSMenu) {
    let titles: Vec<String> = (0..bar.count()).map(|i| title_of(&bar.item_at(i).expect("a bar item"))).collect();
    check(titles == ["Organza", "Edit", "Keys", "Tools", "Window"], &format!("bar order {titles:?}"));
    let app = bar.item_at(0).and_then(|item| item.submenu()).expect("the app menu");
    check(title_of(&app.item_at(0).expect("hide")) == "Hide Organza", "app menu title is filled in");
    let edit = bar.item_at(1).and_then(|item| item.submenu()).expect("the Edit menu");
    check(title_of(&edit.item_at(0).expect("undo")) == "Undo", "Edit starts with Undo");

    let keys = bar.item_at(2).and_then(|item| item.submenu()).expect("the Keys menu");
    let after = NAMED_KEYS.len() as isize;
    check(keys.count() == after + 4, "Keys has its items and one separator");
    for (i, named) in NAMED_KEYS.iter().enumerate() {
        let item = keys.item_at(i as isize).expect("a key item");
        check(title_of(&item) == named.name, &format!("title of {}", named.name));
        check(item.tag() == i as isize, &format!("tag of {}", named.name));
        check(item.key_equivalent().to_string() == named.characters, &format!("key equivalent of {}", named.name));
    }
    let separator = keys.item_at(after).expect("the separator");
    check(separator.is_separator(), "a separator between the groups");
    let empty = keys.item_at(after + 1).expect("the empty-title item");
    check(!empty.is_separator() && title_of(&empty).is_empty(), "an empty title still gives an item");
    let save = keys.item_at(after + 2).expect("Save Copy");
    check(save.tag() == after + 2, "tags count the separator and the empty item");
    check(save.key_equivalent().to_string() == "s", "a letter key equivalent is lower case");
    check(save.modifiers() == NSEventModifierFlags::Command | NSEventModifierFlags::Option, "modifier mask");
    let unknown = keys.item_at(after + 3).expect("Unknown");
    check(unknown.key_equivalent().to_string().is_empty(), "an unknown key name gives no shortcut");

    let tools = bar.item_at(3).and_then(|item| item.submenu()).expect("the Tools menu");
    check(tools.item_at(0).is_some_and(|item| item.tag() == after + 4), "tags continue into the next menu");
    let more = tools.item_at(1).expect("More");
    check(title_of(&more) == "More", "an item that opens a menu has the title of that");
    let deep = more.submenu().and_then(|more| more.item_at(0)).expect("Deep");
    check(title_of(&deep) == "Deep" && deep.tag() == after + 6, "the items of a submenu follow the one that opens it");
    check(tools.item_at(2).is_some_and(|item| item.tag() == after + 7), "tags go on after a submenu");
}

/// Sends each key press to the bar as AppKit does, and checks that the item with its tag runs.
fn check_keys(bar: &NSMenu, target: &OrganzaMenuBarTestTarget) {
    for (i, named) in NAMED_KEYS.iter().enumerate() {
        CHOSEN.with(|chosen| chosen.set(None));
        let event = key_down(named.characters, named.code, NSEventModifierFlags::Command);
        let handled = bar.perform_key_equivalent(&event);
        check(handled, &format!("{} is matched by the bar", named.name));
        check(CHOSEN.with(Cell::get) == Some(i as isize), &format!("{} runs its own item", named.name));
    }
    CHOSEN.with(|chosen| chosen.set(None));
    let save = key_down("s", 1, NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    check(bar.perform_key_equivalent(&save), "Option-Command-S is matched");
    check(CHOSEN.with(Cell::get) == Some(NAMED_KEYS.len() as isize + 2), "Option-Command-S runs Save Copy");
    CHOSEN.with(|chosen| chosen.set(None));
    let unmatched = key_down("\u{f718}", 105, NSEventModifierFlags::Command);
    check(!bar.perform_key_equivalent(&unmatched), "F13 has no item here");
    check(CHOSEN.with(Cell::get).is_none(), "nothing ran for F13");
    let _ = target;
}

/// The bar takes the key of an item that is off, as Copy is here with nothing to copy, so no key press follows.
fn check_a_key_of_an_item_that_is_off(mtm: MainThreadMarker) {
    let bar = build_bar(mtm, "Organza", &[]);
    check(bar.perform_key_equivalent(&key_down("c", 8, NSEventModifierFlags::Command)), "Command-C stays in the bar");
}

/// Closing a window must not release what Rust still owns. The window is never shown.
fn check_window(mtm: MainThreadMarker) {
    let content = CGRect::new(0., 0., 80., 60.);
    let window = NSWindow::with_content(mtm, content, NSWindowStyleMask::Titled, NSBackingStoreType::Buffered, true);
    check(!window.is_released_when_closed(), "a window is not released by closing it");
    let weak = Weak::new(&*window);
    autoreleasepool(|| window.close());
    check(weak.load().is_some_and(|same| same.content_view().is_some()), "a closed window is still there");
}

pub fn main() {
    let mtm = MainThreadMarker::new().expect("the test runs on the main thread");
    // Creates the shared application, which key equivalents send their
    // actions through. It is never run, shown or activated.
    let app = NSApplication::shared(mtm);
    app.set_activation_policy(NSApplicationActivationPolicy::Prohibited);
    let target = OrganzaMenuBarTestTarget::with_state(());
    let menus = menus();
    let bar = build_bar(mtm, "Organza", &menus);
    bar.set_autoenables_items(false);
    for i in 0..bar.count() {
        if let Some(submenu) = bar.item_at(i).and_then(|item| item.submenu()) {
            submenu.set_autoenables_items(false);
            for j in 0..submenu.count() {
                if let Some(item) = submenu.item_at(j) {
                    // SAFETY: the target lives until the test ends.
                    unsafe { item.set_target(Some(target.as_object())) };
                }
            }
        }
    }
    check_structure(&bar);
    check_keys(&bar, &target);
    check_a_key_of_an_item_that_is_off(mtm);
    check_window(mtm);
    println!("menu bar: 1 test passed");
}
