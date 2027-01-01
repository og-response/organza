//! A field for a shortcut: it waits for the keys and keeps them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::style::Display;
use organza::{
    AccessValue, Canvas, Color, Cursor, El, KEY_NAMES, Key, Lasting, Local, Role, Slot, Ui, canvas, div, point, text,
};

use crate::callback::Callback;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The size of the field.
const FIELD: f32 = 180.;
/// The side of the cross, and of the box around it that takes the press.
const CROSS: f32 = 8.;
const CROSS_BOX: f32 = 20.;

/// The words of a shortcut field. The default is in English.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutOptions {
    /// What the field says while there is no shortcut.
    pub empty: String,
    /// What it says while it waits for the keys.
    pub waiting: String,
}

impl Default for ShortcutOptions {
    fn default() -> ShortcutOptions {
        ShortcutOptions { empty: "No shortcut".to_string(), waiting: "Press the keys".to_string() }
    }
}

struct Recorder {
    theme: Given<Theme>,
    options: Given<ShortcutOptions>,
    keys: Value<Option<Key>>,
    /// Whether the next keys are the shortcut.
    waits: Cell<bool>,
    root: Slot,
    label: Slot,
    cross: Slot,
    on_change: Callback<Option<Key>>,
}

/// Whether the keys can be a shortcut: with a modifier other than Shift, as a letter alone is typed, or a function key.
fn is_shortcut(key: &Key) -> bool {
    let is_function = key.name.len() > 1 && key.name.starts_with('f') && KEY_NAMES.contains(&key.name.as_str());
    key.command || key.control || key.option || is_function
}

impl Recorder {
    /// What the field says, and whether that is a shortcut.
    fn words(&self) -> (String, bool) {
        match self.keys.get() {
            _ if self.waits.get() => (self.options.get().waiting.clone(), false),
            Some(keys) => (keys.label(), true),
            None => (self.options.get().empty.clone(), false),
        }
    }

    fn draw(&self, ui: &mut Ui) {
        let ((words, is_set), theme) = (self.words(), self.theme.get());
        if let Some(label) = self.label.get() {
            ui.set_text(label, &words);
            ui.set_text_color(label, if is_set { theme.text } else { theme.muted });
        }
        if let Some(cross) = self.cross.get() {
            ui.set_style(cross, |s| s.display = if is_set { Display::Flex } else { Display::None });
        }
        if let Some(root) = self.root.get() {
            ui.set_access(root, |a| a.value = AccessValue::Text(words));
        }
    }

    fn wait(self: &Rc<Self>, ui: &mut Ui, waits: bool) {
        if self.waits.replace(waits) != waits {
            self.draw(ui);
        }
        if let Some((root, label)) = self.root.get().zip(self.label.get()).filter(|_| waits) {
            // Keys with Control or Command are for the field, and not for text that is selected on the page.
            ui.clear_text_selection();
            ui.focus_visible(root);
            // Nobody tells of a focus that has gone again before the next frame.
            let field = self.clone();
            ui.after(label, Duration::ZERO, move |ui, _| {
                if ui.focused() != Some(root) {
                    field.wait(ui, false);
                }
            });
        }
    }

    /// Takes the shortcut for the user.
    fn take(&self, ui: &mut Ui, keys: Option<Key>) {
        self.waits.set(false);
        let other = self.keys.put(keys.clone());
        self.draw(ui);
        if other {
            self.keys.tell(ui, &self.on_change, keys);
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        let is_plain = key.modifiers() == Default::default();
        match key.name.as_str() {
            "backspace" | "delete" if is_plain => self.take(ui, None),
            _ if !self.waits.get() => return false,
            "escape" if is_plain => self.wait(ui, false),
            // Tab leaves the field.
            "tab" if !is_shortcut(key) => return false,
            _ if is_shortcut(key) => {
                // The case of a letter follows Shift, which the shortcut has already.
                self.take(ui, Some(Key { name: key.name.to_lowercase(), ..key.clone() }));
            }
            _ => {}
        }
        true
    }
}

impl Lasting for Recorder {
    fn fits(&self, next: &Self) -> bool {
        self.keys.fits(&next.keys)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.keys.go_on(ui, self, &next.keys, false);
        self.draw(ui);
    }
}

impl Show<Option<Key>> for Recorder {
    fn show(&self, ui: &mut Ui, _: Option<Key>) {
        self.draw(ui);
    }
}

/// The mark of what takes something away.
pub(crate) fn cross(ink: Color) -> El {
    let mark = canvas(move |c: &mut Canvas| {
        let (w, h) = (c.size.w, c.size.h);
        c.line(point(0., 0.), point(w, h), 1.5, ink);
        c.line(point(w, 0.), point(0., h), 1.5, ink);
    });
    mark.size(CROSS)
}

impl Theme {
    /// A field that shows a shortcut and takes another one from the keyboard.
    /// A press, Enter or Space has it wait for the keys. The next ones with
    /// Command, Control or Option (Alt) in them are the shortcut, and so is a
    /// function key alone; the field keeps them, though the app has a menu item
    /// with that key, and calls `on_change`. Escape leaves the shortcut as it
    /// was, and so does going away. Backspace, Delete or a press on the cross
    /// takes it away: `on_change` gets `None` then. The words are in
    /// [`ShortcutOptions`]. Whether two commands have one shortcut is for the
    /// app to say, with [`Field::error`](crate::Field::error). Give it a
    /// [`Value`] to read and set the shortcut from outside.
    ///
    /// ```
    /// use organza::Key;
    /// use organza_widgets::{ShortcutOptions, Theme};
    ///
    /// let theme = Theme::light();
    /// let keys: Key = "cmd-shift-p".parse().expect("a key");
    /// let field = theme.shortcut_field(Some(keys), &ShortcutOptions::default(), |_, keys| println!("{keys:?}"));
    /// let _ = theme.field("Show the commands", field);
    /// ```
    pub fn shortcut_field(
        &self,
        shortcut: impl Into<Value<Option<Key>>>,
        options: &ShortcutOptions,
        on_change: impl FnMut(&mut Ui, Option<Key>) + 'static,
    ) -> El {
        let recorder = Rc::new(Recorder {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            keys: shortcut.into(),
            waits: Cell::new(false),
            root: Slot::default(),
            label: Slot::default(),
            cross: Slot::default(),
            on_change: Callback::new(on_change),
        });
        recorder.keys.shown_by(&recorder);
        let ((words, is_set), ink) = (recorder.words(), self.muted);
        let recorder = Local::of(&recorder);
        let now = recorder.get();
        let (press, keys, left, clear) = (recorder.clone(), recorder.clone(), recorder.clone(), recorder.clone());
        let cross = div()
            .slot(&now.cross)
            // Backspace does it for a screen reader.
            .access_hidden()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(CROSS_BOX)
            .rounded(4.)
            .hover_bg(self.hover)
            .active_bg(self.pressed)
            .when(!is_set, El::hidden)
            .child(cross(ink))
            .on_click(move |ui, _| clear.get().take(ui, None));
        let label = text(&*words)
            .slot(&now.label)
            .truncate()
            .flex_1()
            .min_w_0()
            .text_size(self.text_size)
            .text_color(if is_set { self.text } else { self.muted });
        div()
            .local(&recorder)
            .slot(&now.root)
            .role(Role::Button)
            .access_value(AccessValue::Text(words))
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .gap(8.)
            .min_w_0()
            .w(FIELD)
            .h(self.control_height())
            .min_h(self.control_height())
            .px(self.field_room())
            .rounded(self.round())
            .bg(self.resting()[0])
            .border(1.)
            .border_color(self.edge())
            .hover_border_color(self.edge_over())
            .invalid_border_color(self.danger)
            .focus_ring(self.focus, 2., 0.)
            .disabled_opacity(DISABLED)
            .child(label)
            .child(cross)
            .on_click(move |ui, _| press.get().wait(ui, true))
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .on_focus_visible(move |ui, _, shows| {
                if !shows {
                    left.get().wait(ui, false);
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use organza::{AccessValue, El, Key, Menu, MenuItem, NodeId, Role, Ui, div};

    use super::ShortcutOptions;
    use crate::test_support::*;
    use crate::{Theme, Value};

    fn keys(words: &str) -> Option<Key> {
        Some(words.parse().expect("a key"))
    }

    fn field(shortcut: impl Into<Value<Option<Key>>>, log: &Log<Option<Key>>) -> El {
        Theme::light().shortcut_field(shortcut, &ShortcutOptions::default(), logging(log))
    }

    fn label(ui: &Ui) -> String {
        ui.text(child(ui, widget(ui), 0)).unwrap_or_default().to_string()
    }

    fn give(ui: &mut Ui, words: &str) -> bool {
        let used = ui.key(&words.parse().expect("a key"));
        ui.prepare();
        used
    }

    #[test]
    fn a_press_waits_for_the_keys_and_takes_the_first_with_a_modifier() {
        let log = Log::default();
        let mut ui = ui_with(field(None, &log));
        assert_eq!(label(&ui), "No shortcut");
        let node = widget(&ui);
        click_on(&mut ui, node);
        assert_eq!(label(&ui), "Press the keys");
        assert!(ring_is(&ui, node, Theme::light().focus), "it shows that it has the keyboard");
        for plain in ["a", "shift-A", "enter", "space", "down"] {
            assert!(give(&mut ui, plain), "{plain} does nothing else meanwhile");
        }
        assert!(log.borrow().is_empty());
        give(&mut ui, "cmd-shift-P");
        assert_eq!(*log.borrow(), [keys("cmd-shift-p")]);
        assert_eq!(label(&ui), keys("cmd-shift-p").unwrap().label());
        assert!(!give(&mut ui, "cmd-k"), "it waits no more");
    }

    #[test]
    fn a_function_key_alone_is_a_shortcut() {
        let log = Log::default();
        let mut ui = ui_with(field(None, &log));
        tab(&mut ui);
        key(&mut ui, "enter");
        key(&mut ui, "f");
        assert!(log.borrow().is_empty(), "the letter is none");
        key(&mut ui, "f5");
        assert_eq!(*log.borrow(), [keys("f5")]);
    }

    #[test]
    fn escape_and_going_away_leave_the_shortcut_as_it_was() {
        let log = Log::default();
        let button = Theme::light().button("Save");
        let mut ui = ui_with(div().flex_col().child(field(keys("cmd-s"), &log)).child(button));
        let (node, next) = (child(&ui, widget(&ui), 0), child(&ui, widget(&ui), 1));
        let said = |ui: &Ui| ui.text(child(ui, node, 0)).unwrap_or_default().to_string();
        let was = said(&ui);
        click_on(&mut ui, node);
        key(&mut ui, "escape");
        assert_eq!((said(&ui), ui.focused()), (was.clone(), Some(node)));
        key(&mut ui, "enter");
        assert_eq!(said(&ui), "Press the keys");
        key(&mut ui, "tab");
        assert_eq!((said(&ui), ui.focused()), (was.clone(), Some(next)));
        click_on(&mut ui, node);
        click_on(&mut ui, next);
        assert_eq!(said(&ui), was);
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_focus_that_goes_again_before_the_next_frame_ends_the_wait() {
        let mut ui = ui_with(field(None, &Log::default()));
        let at = centre(&ui, widget(&ui));
        click(&mut ui, at);
        ui.blur();
        settle(&mut ui);
        assert_eq!(label(&ui), "No shortcut");
        assert_eq!((ui.wants_frame(), ui.next_wake()), (false, None));
    }

    #[test]
    fn backspace_and_the_cross_take_the_shortcut_away() {
        let log = Log::default();
        let shortcut = Value::new(keys("cmd-s"));
        let mut ui = ui_with(field(&shortcut, &log));
        let cross = child(&ui, widget(&ui), 1);
        click_on(&mut ui, cross);
        assert_eq!((label(&ui).as_str(), shortcut.get()), ("No shortcut", None));
        assert_eq!(ui.layout_size(cross).map(|s| s.w), Some(0.), "there is nothing to take away");
        shortcut.set(&mut ui, keys("cmd-d"));
        ui.focus(widget(&ui));
        key(&mut ui, "backspace");
        assert_eq!(*log.borrow(), [None, None]);
    }

    #[test]
    fn the_field_gets_a_key_before_the_menu_item_that_has_it() {
        let log = Log::default();
        let mut ui = ui_with(field(None, &log));
        let saved = Log::default();
        let save = saved.clone();
        let item = MenuItem::new("Save", move |_| save.borrow_mut().push(())).shortcut("cmd-s".parse().unwrap());
        let menus = [Menu::new("File").item(item)];
        let node: NodeId = widget(&ui);
        click_on(&mut ui, node);
        for _ in 0..2 {
            organza::press(&mut ui, &mut (), &menus, &"cmd-s".parse().unwrap());
        }
        assert_eq!((log.borrow().len(), saved.borrow().len()), (1, 1), "the second press is for the menu");
    }

    #[test]
    fn a_screen_reader_hears_the_shortcut_and_that_the_field_waits() {
        let mut ui = ui_with(field(keys("f5"), &Log::default()).access_label("Build"));
        let heard = |ui: &Ui| {
            let node = ui.access_tree().remove(0);
            (node.role, node.label, node.value)
        };
        assert_eq!(heard(&ui), (Role::Button, "Build".into(), AccessValue::Text("F5".into())));
        assert!(ui.access_press(widget(&ui)));
        assert_eq!(heard(&ui).2, AccessValue::Text("Press the keys".into()));
    }
}
