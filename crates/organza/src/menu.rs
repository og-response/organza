//! App menus: the items an app adds to its menu bar, and the rule that picks
//! the item a key press runs. Both platforms use [`shortcut`].

use std::rc::Rc;

use crate::focus::{Key, is_key_name};
use crate::tree::Ui;

/// The handler of a menu item. It runs once with the window's Ui.
pub type Action = Rc<dyn Fn(&mut Ui)>;

/// Whether an item is enabled, asked with the window's Ui.
type Enabled = Rc<dyn Fn(&Ui) -> bool>;

/// A menu: a title and its items, in order.
#[derive(Clone, Default)]
pub struct Menu {
    /// The title shown in the menu bar.
    pub title: String,
    /// The items and separators, in order.
    pub items: Vec<MenuItem>,
}

impl Menu {
    /// An empty menu with `title`.
    pub fn new(title: impl Into<String>) -> Menu {
        Menu { title: title.into(), items: Vec::new() }
    }

    /// Adds `item` at the end.
    pub fn item(mut self, item: MenuItem) -> Menu {
        self.items.push(item);
        self
    }

    /// Adds a separator line at the end.
    pub fn separator(self) -> Menu {
        self.item(MenuItem::separator())
    }

    /// Adds an item at the end that opens `menu` beside it, titled as that is.
    /// For one that can be disabled see [`MenuItem::submenu`].
    pub fn submenu(self, menu: Menu) -> Menu {
        self.item(MenuItem::submenu(menu))
    }
}

/// One entry of a menu: an item that runs a handler, one that opens another menu, or a separator.
#[derive(Clone)]
pub struct MenuItem {
    title: String,
    key: Option<Key>,
    action: Option<Action>,
    enabled: Option<Enabled>,
    /// Whether the item has a check mark.
    checked: Option<Enabled>,
    danger: bool,
    /// The menu that the item opens.
    submenu: Option<Menu>,
}

impl MenuItem {
    /// An item titled `title` that runs `action` when chosen. It is always
    /// enabled until [`MenuItem::enabled_when`] says otherwise.
    pub fn new(title: impl Into<String>, action: impl Fn(&mut Ui) + 'static) -> MenuItem {
        MenuItem { title: title.into(), action: Some(Rc::new(action)), ..MenuItem::separator() }
    }

    /// An item that opens `menu` beside it, titled as that is. It runs nothing
    /// itself. While [`MenuItem::enabled_when`] says no to it, no item of
    /// `menu` runs, also not by its shortcut.
    pub fn submenu(menu: Menu) -> MenuItem {
        MenuItem { title: menu.title.clone(), submenu: Some(menu), ..MenuItem::separator() }
    }

    /// The key that runs the item. Its letters are matched without regard to
    /// case, and the modifiers must match exactly. A key name that Organza does
    /// not have (see [`KEY_NAMES`](crate::KEY_NAMES)) gives the item no shortcut.
    pub fn shortcut(mut self, key: Key) -> MenuItem {
        self.key = Some(key).filter(|key| is_key_name(&key.name));
        self
    }

    /// Decides whether the item is enabled, each time its menu is shown or
    /// its shortcut is pressed. A disabled item's shortcut does nothing.
    pub fn enabled_when(mut self, enabled: impl Fn(&Ui) -> bool + 'static) -> MenuItem {
        self.enabled = Some(Rc::new(enabled));
        self
    }

    /// Gives the item a check mark while `checked` says so: for what is on or
    /// off, or for the chosen one of several. It is asked each time the menu is
    /// shown. A screen reader says whether the item is on.
    pub fn checked_when(mut self, checked: impl Fn(&Ui) -> bool + 'static) -> MenuItem {
        self.checked = Some(Rc::new(checked));
        self
    }

    /// Marks an item that takes something away, such as Delete. A menu that the
    /// app draws shows it in a colour that warns. The menu bar does not.
    pub fn danger(mut self) -> MenuItem {
        self.danger = true;
        self
    }

    /// A separator: no title, no key, and nothing to run.
    pub(crate) fn separator() -> MenuItem {
        MenuItem {
            title: String::new(),
            key: None,
            action: None,
            enabled: None,
            checked: None,
            danger: false,
            submenu: None,
        }
    }

    /// The title the item shows. Empty for a separator.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The key that runs the item, if it has one.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    /// Whether the entry is a separator line rather than an item.
    pub fn is_separator(&self) -> bool {
        self.action.is_none() && self.submenu.is_none()
    }

    /// The menu that the item opens, if it is one made with [`MenuItem::submenu`].
    pub fn menu(&self) -> Option<&Menu> {
        self.submenu.as_ref()
    }

    /// Whether the item has its check mark now. None for an item without [`MenuItem::checked_when`].
    pub fn is_checked(&self, ui: &Ui) -> Option<bool> {
        self.checked.as_ref().map(|checked| checked(ui))
    }

    /// Whether the item takes something away. See [`MenuItem::danger`].
    pub fn is_danger(&self) -> bool {
        self.danger
    }

    /// Whether the item can run now.
    pub fn is_enabled(&self, ui: &Ui) -> bool {
        self.enabled.as_ref().is_none_or(|enabled| enabled(ui))
    }

    /// Runs the item's handler once with `ui`. Does nothing for a separator
    /// and for an item that opens a menu.
    pub fn run(&self, ui: &mut Ui) {
        if let Some(action) = &self.action {
            action(ui);
        }
    }
}

/// The handler of the enabled item that `key` runs: the first enabled item in
/// menu order whose shortcut is `key`, those of an enabled submenu included. None when no enabled item has it. While
/// a text input has focus, a key without Command or Control is typed, so no
/// item runs for it, and the Command shortcuts that edit the input
/// (Command-C, -V, -X, -A, -Z and -Shift-Z, and Control-Insert on Windows and Linux)
/// run no item either.
pub fn shortcut(menus: &[Menu], ui: &Ui, key: &Key) -> Option<Action> {
    if input_takes(ui, key) {
        return None;
    }
    menus.iter().find_map(|menu| action_of(menu, ui, key))
}

/// The handler of the first enabled item of `menu`, or of a menu in it, that has `key`.
fn action_of(menu: &Menu, ui: &Ui, key: &Key) -> Option<Action> {
    menu.items.iter().find_map(|item| {
        let has_key = item.key().is_some_and(|k| k.is_press_of(key));
        if !(has_key || item.submenu.is_some()) || !item.is_enabled(ui) {
            return None;
        }
        match &item.submenu {
            Some(menu) => action_of(menu, ui, key),
            None => item.action.clone(),
        }
    })
}

/// The item with the number `index`, after the items that hold it, outermost
/// first. The items of all `menus` are numbered in order from 0, separators
/// included, and those of a submenu follow the item that opens it. A menu bar
/// knows its items by these numbers. None when there are not as many.
pub fn item_at(menus: &[Menu], index: usize) -> Option<Vec<&MenuItem>> {
    fn find<'a>(items: &'a [MenuItem], left: &mut usize, path: &mut Vec<&'a MenuItem>) -> bool {
        for item in items {
            path.push(item);
            if *left == 0 {
                return true;
            }
            *left -= 1;
            if item.submenu.as_ref().is_some_and(|menu| find(&menu.items, left, path)) {
                return true;
            }
            path.pop();
        }
        false
    }
    let (mut left, mut path) = (index, Vec::new());
    menus.iter().any(|menu| find(&menu.items, &mut left, &mut path)).then_some(path)
}

/// Whether a focused text input takes `key` for itself: a key without Command
/// or Control is typed, and the Command shortcuts that edit are edits.
pub(crate) fn input_takes(ui: &Ui, key: &Key) -> bool {
    ui.focused_input().is_some() && (!(key.command || key.control) || is_edit_shortcut(key))
}

/// Whether some item of `menus` has `key` as its shortcut, enabled or not.
/// The menu bar asks this before it lets a key reach a menu.
pub fn has_shortcut(menus: &[Menu], key: &Key) -> bool {
    menus.iter().flat_map(|menu| &menu.items).any(|item| {
        item.key().is_some_and(|k| k.is_press_of(key))
            || item.menu().is_some_and(|menu| has_shortcut(std::slice::from_ref(menu), key))
    })
}

/// The Command shortcuts that a text input takes as edits.
fn is_edit_shortcut(key: &Key) -> bool {
    if !key.command || key.control || key.option {
        return false;
    }
    match key.name.to_ascii_lowercase().as_str() {
        "z" => true,
        "c" | "v" | "x" | "a" => !key.shift,
        "insert" => !key.shift && !cfg!(target_vendor = "apple"),
        _ => false,
    }
}
