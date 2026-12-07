//! The menu bar as AppKit builds it, checked on the main thread without a
//! window: the bar is built, never shown, activated or run, and no pasteboard
//! is used. Each named key is sent to the bar as AppKit sends a key press.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{ClassType, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSString};
use organza::{Key, Menu, MenuItem, Ui};
use organza_macos::build_bar;

thread_local! {
    /// The tag of the last item the bar chose.
    static CHOSEN: Cell<Option<isize>> = const { Cell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "OrganzaMenuBarTestTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(organzaMenuItem:))]
        fn chosen(&self, item: &NSMenuItem) {
            CHOSEN.with(|chosen| chosen.set(Some(item.tag())));
        }
    }
);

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
];

fn check(condition: bool, what: &str) {
    assert!(condition, "menu bar: {what}");
}

/// A key-down event as AppKit makes one, with `flags` held.
fn key_down(characters: &str, code: u16, flags: NSEventModifierFlags) -> Retained<NSEvent> {
    let text = NSString::from_str(characters);
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint::new(0., 0.),
        flags,
        0.,
        0,
        None,
        &text,
        &text,
        false,
        code,
    )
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
    vec![keys, Menu::new("Tools").item(MenuItem::new("Run", |_: &mut Ui| {}))]
}

/// Checks the bar's order, titles, separators, tags and key equivalents.
fn check_structure(bar: &NSMenu) {
    let titles: Vec<String> =
        (0..bar.numberOfItems()).map(|i| title_of(&bar.itemAtIndex(i).expect("a bar item"))).collect();
    check(titles == ["Organza", "Edit", "Keys", "Tools", "Window"], &format!("bar order {titles:?}"));
    let app = bar.itemAtIndex(0).and_then(|item| item.submenu()).expect("the app menu");
    check(title_of(&app.itemAtIndex(0).expect("hide")) == "Hide Organza", "app menu title is filled in");
    let edit = bar.itemAtIndex(1).and_then(|item| item.submenu()).expect("the Edit menu");
    check(title_of(&edit.itemAtIndex(0).expect("undo")) == "Undo", "Edit starts with Undo");

    let keys = bar.itemAtIndex(2).and_then(|item| item.submenu()).expect("the Keys menu");
    check(keys.numberOfItems() == 14 + 1 + 1 + 1 + 1, "Keys has its items and one separator");
    for (i, named) in NAMED_KEYS.iter().enumerate() {
        let item = keys.itemAtIndex(i as isize).expect("a key item");
        check(title_of(&item) == named.name, &format!("title of {}", named.name));
        check(item.tag() == i as isize, &format!("tag of {}", named.name));
        check(item.keyEquivalent().to_string() == named.characters, &format!("key equivalent of {}", named.name));
    }
    let separator = keys.itemAtIndex(14).expect("the separator");
    check(separator.isSeparatorItem(), "a separator between the groups");
    let empty = keys.itemAtIndex(15).expect("the empty-title item");
    check(!empty.isSeparatorItem() && title_of(&empty).is_empty(), "an empty title still gives an item");
    let save = keys.itemAtIndex(16).expect("Save Copy");
    check(save.tag() == 16, "tags count the separator and the empty item");
    check(save.keyEquivalent().to_string() == "s", "a letter key equivalent is lower case");
    check(
        save.keyEquivalentModifierMask() == NSEventModifierFlags::Command | NSEventModifierFlags::Option,
        "modifier mask",
    );
    let unknown = keys.itemAtIndex(17).expect("Unknown");
    check(unknown.keyEquivalent().to_string().is_empty(), "an unknown key name gives no shortcut");

    let tools = bar.itemAtIndex(3).and_then(|item| item.submenu()).expect("the Tools menu");
    check(tools.itemAtIndex(0).is_some_and(|item| item.tag() == 18), "tags continue into the next menu");
}

/// Sends each key press to the bar as AppKit does, and checks that the item with its tag runs.
fn check_keys(bar: &NSMenu, target: &Target) {
    for (i, named) in NAMED_KEYS.iter().enumerate() {
        CHOSEN.with(|chosen| chosen.set(None));
        let event = key_down(named.characters, named.code, NSEventModifierFlags::Command);
        let handled = bar.performKeyEquivalent(&event);
        check(handled, &format!("{} is matched by the bar", named.name));
        check(CHOSEN.with(Cell::get) == Some(i as isize), &format!("{} runs its own item", named.name));
    }
    CHOSEN.with(|chosen| chosen.set(None));
    let save = key_down("s", 1, NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    check(bar.performKeyEquivalent(&save), "Option-Command-S is matched");
    check(CHOSEN.with(Cell::get) == Some(16), "Option-Command-S runs Save Copy");
    CHOSEN.with(|chosen| chosen.set(None));
    let unmatched = key_down("\u{f718}", 105, NSEventModifierFlags::Command);
    check(!bar.performKeyEquivalent(&unmatched), "F13 has no item here");
    check(CHOSEN.with(Cell::get).is_none(), "nothing ran for F13");
    let _ = target;
}

pub fn main() {
    let mtm = MainThreadMarker::new().expect("the test runs on the main thread");
    // Creates the shared application, which key equivalents send their
    // actions through. It is never run, shown or activated.
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let target: Retained<Target> = unsafe { msg_send![Target::class(), new] };
    let menus = menus();
    let bar = build_bar(mtm, "Organza", &menus);
    bar.setAutoenablesItems(false);
    for i in 0..bar.numberOfItems() {
        if let Some(submenu) = bar.itemAtIndex(i).and_then(|item| item.submenu()) {
            submenu.setAutoenablesItems(false);
            for j in 0..submenu.numberOfItems() {
                if let Some(item) = submenu.itemAtIndex(j) {
                    unsafe { item.setTarget(Some(&target)) };
                }
            }
        }
    }
    check_structure(&bar);
    check_keys(&bar, &target);
    println!("menu bar: 1 test passed");
}
