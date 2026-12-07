//! The application shell that organza-macos and organza-desktop share: how a window
//! is made, the frame the app is run for, and the App trait.

use std::time::Instant;

use crate::{Color, Key, Menu, Ui};

/// How a window is made.
pub struct WindowOptions {
    /// The title of the window.
    pub title: String,
    /// The width of the window, in points.
    pub width: f64,
    /// The height of the window, in points.
    pub height: f64,
    /// The colour the frame is cleared to before it is drawn.
    pub clear: Color,
    /// Caps the frame rate below the display's, e.g. 60 on a 120 Hz display.
    pub max_fps: Option<f32>,
    /// Whether the window takes the keyboard and brings the app forward. False
    /// shows it without either, for a test window that must not steal typing.
    pub activate: bool,
    /// The app's own menus, shown between Edit and Window on macOS. Their
    /// shortcuts run them on every platform. Empty by default.
    pub menus: Vec<Menu>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: "Organza".into(),
            width: 1280.,
            height: 820.,
            clear: Color::WHITE,
            max_fps: None,
            activate: true,
            menus: Vec::new(),
        }
    }
}

/// The frame that is being run.
#[derive(Clone, Copy, Debug)]
pub struct FrameInfo {
    /// The number of the frame, from 1.
    pub frame: u64,
    /// The time the frame is for.
    pub time: Instant,
}

/// The application: state and callbacks around the [`Ui`].
pub trait App: 'static {
    /// Runs at the start of every display refresh while frames are wanted.
    /// Call [`Ui::request_frame`] to keep ticking without a change, or
    /// [`Ui::wake_at`] to sleep until a timer is due.
    fn frame(&mut self, _ui: &mut Ui, _info: &FrameInfo) {}

    /// Runs for a key press that [`Ui::key`] did not use. `key.name` is the
    /// key's name, as [`Key`] gives it. While a text input has focus, the keys
    /// it takes as text or edits with do not come here. A Command shortcut
    /// that the input does not edit with does. Returns whether the app used
    /// the key.
    fn key(&mut self, _ui: &mut Ui, _key: &Key) -> bool {
        false
    }

    /// Runs once before the process ends: on Quit, or when the window closes.
    fn closing(&mut self, _ui: &mut Ui) {}
}

/// An app that only builds a page.
impl App for () {}

/// Gives `key` to the Ui, then to the app, and when neither uses it, runs the
/// enabled menu item whose shortcut it is. Returns whether one of them used
/// it. This is the one home of that order: every platform's window and
/// headless app call it.
pub fn press(ui: &mut Ui, app: &mut dyn App, menus: &[Menu], key: &Key) -> bool {
    if ui.key(key) || app.key(ui, key) {
        return true;
    }
    let Some(run) = crate::menu::shortcut(menus, ui, key) else { return false };
    run(ui);
    true
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use crate::text::FakeText;
    use crate::{MenuItem, NodeId, div, size};

    use super::*;

    fn ui_with(root: crate::El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        ui
    }

    /// Records each key it is given, and uses none.
    struct Recorder {
        seen: Rc<RefCell<Vec<String>>>,
    }

    impl App for Recorder {
        fn key(&mut self, _ui: &mut Ui, key: &Key) -> bool {
            self.seen.borrow_mut().push(key.name.clone());
            false
        }
    }

    /// Uses the key "x" and no other.
    struct Taker;

    impl App for Taker {
        fn key(&mut self, _ui: &mut Ui, key: &Key) -> bool {
            key.name == "x"
        }
    }

    fn save_menu(runs: &Rc<Cell<u32>>, key: Key) -> Vec<Menu> {
        let counter = runs.clone();
        vec![
            Menu::new("File")
                .item(MenuItem::new("Save", move |_: &mut Ui| counter.set(counter.get() + 1)).shortcut(key)),
        ]
    }

    #[test]
    fn a_key_the_ui_uses_never_reaches_the_app_or_a_menu() {
        let runs = Rc::new(Cell::new(0));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut ui = ui_with(div().size_full());
        let root = ui.root();
        let node =
            ui.append(root, div().focusable().on_key(|_: &mut Ui, _: NodeId, key: &Key| key.name == "s")).unwrap();
        ui.focus(node);
        let menus = save_menu(&runs, Key { name: "s".into(), command: true, ..Default::default() });
        let mut app = Recorder { seen: seen.clone() };
        assert!(press(&mut ui, &mut app, &menus, &Key { name: "s".into(), command: true, ..Default::default() }));
        assert!(seen.borrow().is_empty());
        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn a_key_the_app_uses_never_reaches_a_menu() {
        let runs = Rc::new(Cell::new(0));
        let x = Key { name: "x".into(), command: true, ..Default::default() };
        let menus = save_menu(&runs, x.clone());
        let mut ui = ui_with(div().size_full());
        assert!(press(&mut ui, &mut Taker, &menus, &x));
        assert_eq!(runs.get(), 0);
    }

    #[test]
    fn a_key_nobody_uses_runs_the_menu_item_with_that_shortcut() {
        let runs = Rc::new(Cell::new(0));
        let save = Key { name: "s".into(), command: true, ..Default::default() };
        let menus = save_menu(&runs, save.clone());
        let mut ui = ui_with(div().size_full());
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut app = Recorder { seen: seen.clone() };
        assert!(press(&mut ui, &mut app, &menus, &save));
        assert_eq!(runs.get(), 1);
        assert_eq!(*seen.borrow(), vec!["s".to_string()], "the app sees the key before the menu");
    }

    #[test]
    fn a_key_without_a_matching_item_is_not_used() {
        let runs = Rc::new(Cell::new(0));
        let menus = save_menu(&runs, Key { name: "s".into(), command: true, ..Default::default() });
        let mut ui = ui_with(div().size_full());
        assert!(!press(&mut ui, &mut (), &menus, &Key { name: "s".into(), ..Default::default() }));
        assert_eq!(runs.get(), 0);
    }
}
