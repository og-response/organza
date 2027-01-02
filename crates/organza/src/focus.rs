//! Keyboard focus: which node has it, moving it with Tab, scrolling it into
//! view, and the keys that the focused node and its ancestors are given.

use crate::geom::Point;
use crate::input::KeyModifiers;
use crate::order::sort_by_key;
use crate::style;
use crate::tree::{Handlers, LayerKind, NONE, NodeId, Ui};

/// The names of the keys that are not characters. A [`Key`] names any other
/// key by its character.
pub const KEY_NAMES: &[&str] = &[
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
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
];

/// Whether `name` is a key name that [`Key`] has: one character, or one of [`KEY_NAMES`].
pub fn is_key_name(name: &str) -> bool {
    name.chars().count() == 1 || KEY_NAMES.contains(&name)
}

/// A key press, as the focused node sees it. `name` is "tab", "enter",
/// "space", "escape", "left", "right", "up", "down", "backspace", "delete",
/// "insert", "home", "end", "pageup", "pagedown", or "f1" to "f12". Any other key
/// is named by its character. On macOS "insert" is the key at the
/// place of Help on a keyboard that Apple did not make, whatever it says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Key {
    /// The key's name, as listed on [`Key`], or the character it types.
    pub name: String,
    /// Whether Shift is held.
    pub shift: bool,
    /// Whether Control is held.
    pub control: bool,
    /// Whether Option (Alt) is held.
    pub option: bool,
    /// Whether Command is held.
    pub command: bool,
}

impl Key {
    /// The modifier keys held during the press.
    pub fn modifiers(&self) -> KeyModifiers {
        KeyModifiers { shift: self.shift, control: self.control, option: self.option, command: self.command }
    }

    /// Whether `other` is the same press: the same modifiers and the same
    /// name, whatever the case of a letter.
    pub fn is_press_of(&self, other: &Key) -> bool {
        self.name.eq_ignore_ascii_case(&other.name) && self.modifiers() == other.modifiers()
    }

    /// The key as a menu shows it: `⇧⌘N` on macOS, and `Ctrl+Shift+N`
    /// elsewhere, where Control is the command key.
    pub fn label(&self) -> String {
        self.label_on(cfg!(target_os = "macos"))
    }

    pub(crate) fn label_on(&self, mac: bool) -> String {
        let modifiers = if mac {
            [(self.control, "⌃"), (self.option, "⌥"), (self.shift, "⇧"), (self.command, "⌘")]
        } else {
            [(self.control || self.command, "Ctrl+"), (self.option, "Alt+"), (self.shift, "Shift+"), (false, "")]
        };
        let mut label: String = modifiers.iter().filter(|(held, _)| *held).map(|(_, sign)| *sign).collect();
        let (sign, word) = match self.name.as_str() {
            "tab" => ("⇥", "Tab"),
            "enter" => ("↩", "Enter"),
            "space" => ("Space", "Space"),
            "escape" => ("⎋", "Esc"),
            "left" => ("←", "Left"),
            "right" => ("→", "Right"),
            "up" => ("↑", "Up"),
            "down" => ("↓", "Down"),
            "backspace" => ("⌫", "Backspace"),
            "delete" => ("⌦", "Delete"),
            "insert" => ("Insert", "Insert"),
            "home" => ("↖", "Home"),
            "end" => ("↘", "End"),
            "pageup" => ("⇞", "Page Up"),
            "pagedown" => ("⇟", "Page Down"),
            // A character, or a function key.
            name => {
                label.extend(name.chars().flat_map(char::to_uppercase));
                return label;
            }
        };
        label.push_str(if mac { sign } else { word });
        label
    }
}

impl Ui {
    /// Gives the focus to `id`, if it can take it. A focus from code does not
    /// show the focus paint, except on a text input. A node that is hidden or
    /// disabled, or outside the focus roots (the topmost modal and the overlays
    /// above it), cannot take it.
    pub fn focus(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id).filter(|&n| self.takes_focus(n) && self.in_focus_scope(n)) else {
            return;
        };
        self.set_focus(n, false);
    }

    /// Gives the focus to `id` as Tab does: it shows the focus paint and is
    /// scrolled into view. Does nothing when [`Ui::focus`] would do nothing.
    pub fn focus_visible(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id).filter(|&n| self.takes_focus(n) && self.in_focus_scope(n)) else {
            return;
        };
        self.focus_by_keyboard(n);
    }

    /// Whether the user last pressed a key, and not a button of the pointer. Code
    /// that moves the focus asks it whether to show where the focus is: with
    /// [`Ui::focus_visible`] after a key, and with [`Ui::focus`] after a click.
    pub fn used_keyboard(&self) -> bool {
        self.key_last
    }

    /// Scrolls each scroll container around `id` on both axes until the node
    /// is inside it, with the room its focus ring needs. Does nothing for a stale id.
    pub fn reveal(&mut self, id: NodeId) {
        if let Some(n) = self.resolve(id) {
            self.scroll_into_view(n);
        }
    }

    /// Removes the focus.
    pub fn blur(&mut self) {
        self.set_focus(NONE, false);
    }

    /// The focused node, if any.
    pub fn focused(&self) -> Option<NodeId> {
        (self.focused != NONE).then(|| self.id(self.focused))
    }

    /// The focused node, if it is a text input.
    pub fn focused_input(&self) -> Option<NodeId> {
        let host = self.focused_host();
        (host != NONE).then(|| self.id(host))
    }

    /// Moves the focus to the next node in Tab order, wrapping around, and
    /// scrolls it into view.
    pub fn focus_next(&mut self) {
        self.step_focus(true);
    }

    /// Moves the focus to the previous node in Tab order, wrapping around, and
    /// scrolls it into view.
    pub fn focus_previous(&mut self) {
        self.step_focus(false);
    }

    /// Gives `key` to the focused node, then to its ancestors, until a handler
    /// returns true. When none does, Tab and Shift-Tab move the focus (Tab
    /// stays in a multi-line input), Enter and Space click the focused node,
    /// and Escape calls the dismiss handler of the topmost overlay that has
    /// one, not reaching under a modal, or else blurs. Escape while a value is
    /// dragged cancels the drag first, and nothing else sees that Escape. While
    /// the handlers run, [`Ui::modifiers`] gives the modifiers of `key`. Returns
    /// whether anything reacted.
    pub fn key(&mut self, key: &Key) -> bool {
        self.catch_up();
        self.key_last = true;
        self.with_modifiers(key.modifiers(), |ui| ui.route_key(key))
    }

    /// Gives a key press to the key handlers of the focused input and of the nodes around it, when the input has
    /// [`El::keys_first`](crate::El::keys_first) and composes no text. A window calls it before it lets a key type.
    /// Returns whether a handler used the key.
    pub fn key_first(&mut self, key: &Key) -> bool {
        self.catch_up();
        let host = self.focused_host();
        let input = if host == NONE { None } else { self.nodes[host as usize].rare.input.as_deref() };
        if !input.is_some_and(|i| i.keys_first && i.edit.marked.is_none()) {
            return false;
        }
        self.key_last = true;
        self.with_modifiers(key.modifiers(), |ui| ui.handle_key(key))
    }

    /// Runs `act` with [`Ui::modifiers`] at `modifiers`, and then puts back the ones that are held.
    pub(crate) fn with_modifiers(&mut self, modifiers: KeyModifiers, act: impl FnOnce(&mut Ui) -> bool) -> bool {
        let held = std::mem::replace(&mut self.modifiers, modifiers);
        let done = act(self);
        self.modifiers = held;
        done
    }

    fn route_key(&mut self, key: &Key) -> bool {
        if key.name == "escape" && self.cancel_drag() {
            return true;
        }
        self.handle_key(key) || self.default_key(key)
    }

    /// Gives the key to the handlers of the focused node and of its ancestors. Returns whether one used it.
    fn handle_key(&mut self, key: &Key) -> bool {
        // The walk holds ids, not slots: a handler may remove nodes, and a
        // freed slot can be reused by a new node that must not get the key.
        let mut at = self.focused();
        while let Some(id) = at {
            let Some(n) = self.resolve(id) else { break };
            at = self.parent(id);
            if self.call_handler(n, |h| &mut h.on_key, |ui, id, h| h(ui, id, key)) == Some(true) {
                return true;
            }
        }
        false
    }

    fn default_key(&mut self, key: &Key) -> bool {
        match key.name.as_str() {
            "tab" if !key.shift && self.focused_multiline() => false,
            "tab" => self.step_focus(!key.shift),
            "enter" | "space" => self.focused != NONE && self.click(self.focused),
            "escape" if self.dismiss_topmost() => true,
            "escape" if self.focused != NONE => {
                self.blur();
                true
            }
            _ => false,
        }
    }

    /// Moves the focus one step forward or back in Tab order, through the
    /// focus roots. A focused node that Tab skips moves it to the nearest node
    /// that Tab visits in tree order, wrapping around. With nothing focused it
    /// goes on from the node that had the focus last, so Escape and then Tab
    /// leaves an input that uses Tab itself. Returns whether there was one to
    /// go to.
    fn step_focus(&mut self, forward: bool) -> bool {
        let order = self.tab_order();
        let len = order.len();
        if len == 0 {
            return false;
        }
        let from = match self.focused {
            NONE => self.focus_left.and_then(|id| self.resolve(id)).unwrap_or(NONE),
            n => n,
        };
        let next = match order.iter().position(|&n| n == from) {
            Some(i) => order[if forward { (i + 1) % len } else { (i + len - 1) % len }],
            None => self.tab_from_skipped(from, &order, forward),
        };
        self.focus_by_keyboard(next);
        true
    }

    /// Changes the place of the node in Tab order, as [`crate::El::tab_index`]
    /// sets it: in a row of choices, Tab stops at the chosen one alone. Does
    /// nothing for a stale id.
    pub fn set_tab_index(&mut self, id: NodeId, index: i16) {
        if let Some(n) = self.resolve(id) {
            self.nodes[n as usize].tab_index = index;
        }
    }

    /// The place of the node in Tab order. Tab passes over one below zero. None for a stale id.
    pub fn tab_index(&self, id: NodeId) -> Option<i16> {
        self.resolve(id).map(|n| self.nodes[n as usize].tab_index)
    }

    /// The node Tab goes to from the node `from` that Tab does not visit, or
    /// from NONE: the nearest visited node after it in tree order (before
    /// it for Shift-Tab), else the first or last in `order`.
    fn tab_from_skipped(&self, from: u32, order: &[u32], forward: bool) -> u32 {
        let tree = self.focus_nodes_in_tree_order();
        if let Some(at) = tree.iter().position(|&n| n == from) {
            let visited = |n: &&u32| self.nodes[**n as usize].tab_index >= 0;
            let found =
                if forward { tree[at + 1..].iter().find(visited) } else { tree[..at].iter().rev().find(visited) };
            if let Some(&n) = found {
                return n;
            }
        }
        if forward { order[0] } else { order[order.len() - 1] }
    }

    /// The focusable nodes of the focus roots in tree order, including the
    /// ones Tab skips.
    fn focus_nodes_in_tree_order(&self) -> Vec<u32> {
        let mut out = Vec::new();
        for root in self.focus_roots() {
            self.collect_focusable(root, &mut out);
        }
        out
    }

    /// The nodes Tab visits, in Tab order: within each focus root, the nodes
    /// with a tab index of zero or more, sorted by index, and in tree order
    /// among equal indexes. The roots keep their order.
    fn tab_order(&self) -> Vec<u32> {
        let mut order = Vec::new();
        for root in self.focus_roots() {
            let mut nodes = Vec::new();
            self.collect_focusable(root, &mut nodes);
            nodes.retain(|&n| self.nodes[n as usize].tab_index >= 0);
            // None of them is below zero.
            sort_by_key(&mut nodes, |&n| self.nodes[n as usize].tab_index as u64);
            order.extend(nodes);
        }
        order
    }

    /// Gives the focus to `n` with its focus paint, and scrolls it into view.
    fn focus_by_keyboard(&mut self, n: u32) {
        self.set_focus(n, true);
        self.scroll_into_view(n);
    }

    /// The focusable nodes under `n` in tree order, skipping hidden and disabled subtrees.
    fn collect_focusable(&self, n: u32, out: &mut Vec<u32>) {
        let node = &self.nodes[n as usize];
        if node.style.display == style::Display::None || node.disabled() {
            return;
        }
        if node.focusable {
            out.push(n);
        }
        for &c in &node.children {
            self.collect_focusable(c, out);
        }
    }

    /// A press on the node `hit` focuses the nearest focusable node above it,
    /// or blurs when there is none. Returns whether the focus changed.
    pub(crate) fn press_focus(&mut self, hit: u32) -> bool {
        let before = (self.focused, self.focus_keyboard);
        let target = self.nearest(hit, |n| n.focusable);
        self.set_focus(target, false);
        before != (self.focused, self.focus_keyboard)
    }

    /// Moves the focus to `target`, or removes it for NONE. `keyboard` says
    /// the focus came from the keyboard, so the node shows its focus paint. A
    /// text input shows it whatever the source.
    pub(crate) fn set_focus(&mut self, target: u32, keyboard: bool) {
        let old = self.focused;
        if old != NONE {
            self.focus_left = Some(self.id(old));
        }
        let old_shown = if self.focus_keyboard { old } else { NONE };
        self.focused = target;
        let input = target != NONE && self.nodes[target as usize].rare.input.is_some();
        self.focus_keyboard = (keyboard || input) && target != NONE;
        let shown = if self.focus_keyboard { target } else { NONE };
        self.drag_input = NONE;
        if old != target {
            self.input_focus_moved(old, target);
        }
        if old_shown != shown {
            // This asks for the frame in which the `on_focus_visible` handlers run.
            self.move_flag(old_shown, shown, |n| &mut n.focused);
        }
    }

    /// The focused node, if it shows that it has the focus.
    fn shown_focus(&self) -> Option<NodeId> {
        self.focused().filter(|_| self.focus_keyboard)
    }

    /// Whether the focus that shows is on another node than the `on_focus_visible` handlers were told.
    pub(crate) fn focus_untold(&self) -> bool {
        self.shown_focus() != self.focus_told
    }

    /// Calls the `on_focus_visible` handlers of the nodes that the shown focus entered or left since the last call.
    pub(crate) fn tell_focus(&mut self) {
        if self.focus_untold() {
            self.focus_told = self.shown_focus();
            let old = std::mem::take(&mut self.focus_in);
            let has = |h: &Handlers| h.on_focus_visible.is_some();
            self.focus_in = self.tell_inside(self.focus_told, old, has, |h| &mut h.on_focus_visible);
        }
    }

    /// Whether the focus may go to `n`: it is focusable, shown and not disabled.
    pub(crate) fn takes_focus(&self, n: u32) -> bool {
        self.nodes[n as usize].focusable && self.is_shown(n) && !self.is_disabled(n)
    }

    /// Whether `n` and its ancestors are all shown: none is display none.
    pub(crate) fn is_shown(&self, mut n: u32) -> bool {
        while n != NONE {
            if self.nodes[n as usize].style.display == style::Display::None {
                return false;
            }
            n = self.nodes[n as usize].parent;
        }
        true
    }

    /// The room kept free around a node: its focus ring's width and gap. A
    /// negative or not finite value counts as 0, and a node without a ring has none.
    fn ring_room(&self, n: u32) -> f32 {
        let Some(ring) = self.nodes[n as usize].rare.focus.as_ref().and_then(|f| f.paint.ring) else { return 0. };
        let clean = |v: f32| if v.is_finite() { v.max(0.) } else { 0. };
        clean(ring.width) + clean(ring.gap)
    }

    /// Scrolls each scroll container around `n` on both axes until `n` is
    /// inside it, with the room its focus ring needs.
    pub(crate) fn scroll_into_view(&mut self, n: u32) {
        let node = self.id(n);
        let room = self.ring_room(n);
        let mut a = self.nodes[n as usize].parent;
        while a != NONE {
            let own = self.nodes[a as usize].own_layer;
            if own != NONE && a != self.root && self.layers[own as usize].kind == LayerKind::Scroll {
                let container = self.id(a);
                if let (Some(b), Some(ab)) = (self.bounds(node), self.bounds(container)) {
                    let view = self.scroll_view(a);
                    let border = self.nodes[a as usize].layout.border;
                    let (left, top) = (ab.x + border.left, ab.y + border.top);
                    let delta = Point {
                        x: reveal_delta(b.x - room - left, b.x + b.w + room - left - view.w),
                        y: reveal_delta(b.y - room - top, b.y + b.h + room - top - view.h),
                    };
                    if delta != Point::default() {
                        let at = self.layers[own as usize].scroll;
                        self.set_scroll(container, Point { x: at.x + delta.x, y: at.y + delta.y });
                    }
                }
            }
            a = self.nodes[a as usize].parent;
        }
    }
}

/// How far a view moves to show a span. `above` is the gap from the view's
/// start edge to the span's start less the room, negative when the span starts
/// before the view. `below` is the gap from the span's end plus the room to the
/// view's end, positive when it ends past the view. The view moves the shorter
/// way to an edge. A span that covers the view stays where it is.
fn reveal_delta(above: f32, below: f32) -> f32 {
    if above < 0. { above.max(below).min(0.) } else { above.min(below).max(0.) }
}
