//! Keyboard focus: which node has it, moving it with Tab, scrolling it into
//! view, and the keys that the focused node and its ancestors are given.

use crate::tree::{LayerKind, NONE, NodeId, Ui};

/// A key press, as the focused node sees it. `name` is "tab", "enter",
/// "space", "escape", "left", "right", "up", "down", "backspace", "delete",
/// "home", "end", "pageup" or "pagedown". Any other key is named by its character.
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

impl Ui {
    /// Gives the focus to `id`, if it can take it. A focus from code does not
    /// show the focus paint, except on a text input. A node that is hidden, or
    /// outside the focus roots (the topmost modal and the overlays above it),
    /// cannot take it.
    pub fn focus(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id).filter(|&n| self.nodes[n as usize].focusable && self.is_shown(n) && self.in_focus_scope(n)) else { return };
        self.set_focus(n, false);
    }

    /// Gives the focus to `id` as Tab does: it shows the focus paint and is
    /// scrolled into view. Does nothing when [`Ui::focus`] would do nothing.
    pub fn focus_visible(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id).filter(|&n| self.nodes[n as usize].focusable && self.is_shown(n) && self.in_focus_scope(n)) else { return };
        self.focus_by_keyboard(n);
    }

    /// Scrolls each vertical scroll container around `id` until the node is
    /// inside it, with the room its focus ring needs. Does nothing for a stale id.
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

    /// Moves the focus to the next focusable node in tree order, wrapping
    /// around, and scrolls it into view.
    pub fn focus_next(&mut self) {
        self.step_focus(true);
    }

    /// Moves the focus to the previous focusable node in tree order, wrapping
    /// around, and scrolls it into view.
    pub fn focus_previous(&mut self) {
        self.step_focus(false);
    }

    /// Gives `key` to the focused node, then to its ancestors, until a handler
    /// returns true. When none does, Tab and Shift-Tab move the focus (Tab
    /// stays in a multi-line input), Enter and Space click the focused node,
    /// and Escape calls the dismiss handler of the topmost overlay that has
    /// one, not reaching under a modal, or else blurs. Returns whether anything reacted.
    pub fn key(&mut self, key: &Key) -> bool {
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
        self.default_key(key)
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

    /// Moves the focus one focusable node forward or back, through the focus
    /// roots in Tab order. Returns whether there was one to go to.
    fn step_focus(&mut self, forward: bool) -> bool {
        let mut order = Vec::new();
        for root in self.focus_roots() {
            self.collect_focusable(root, &mut order);
        }
        let len = order.len();
        if len == 0 {
            return false;
        }
        let next = match (order.iter().position(|&n| n == self.focused), forward) {
            (Some(i), true) => order[(i + 1) % len],
            (Some(i), false) => order[(i + len - 1) % len],
            (None, true) => order[0],
            (None, false) => order[len - 1],
        };
        self.focus_by_keyboard(next);
        true
    }

    /// Gives the focus to `n` with its focus paint, and scrolls it into view.
    fn focus_by_keyboard(&mut self, n: u32) {
        self.set_focus(n, true);
        self.scroll_into_view(n);
    }

    /// The focusable nodes under `n` in tree order, skipping hidden subtrees.
    fn collect_focusable(&self, n: u32, out: &mut Vec<u32>) {
        let node = &self.nodes[n as usize];
        if node.style.display == taffy::Display::None {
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
        let old_shown = if self.focus_keyboard { old } else { NONE };
        self.focused = target;
        let input = target != NONE && self.nodes[target as usize].input.is_some();
        self.focus_keyboard = (keyboard || input) && target != NONE;
        let shown = if self.focus_keyboard { target } else { NONE };
        self.drag_input = NONE;
        if old != target {
            self.input_focus_moved(old, target);
        }
        if old_shown != shown {
            self.move_flag(old_shown, shown, |n| &mut n.focused);
        }
    }

    /// Whether `n` and its ancestors are all shown: none is display none.
    pub(crate) fn is_shown(&self, mut n: u32) -> bool {
        while n != NONE {
            if self.nodes[n as usize].style.display == taffy::Display::None {
                return false;
            }
            n = self.nodes[n as usize].parent;
        }
        true
    }

    /// The room kept free around a node: its focus ring's width and gap. A
    /// negative or not finite value counts as 0, and a node without a ring has none.
    fn ring_room(&self, n: u32) -> f32 {
        let Some(ring) = self.nodes[n as usize].focus.as_ref().and_then(|f| f.paint.ring) else { return 0. };
        let clean = |v: f32| if v.is_finite() { v.max(0.) } else { 0. };
        clean(ring.width) + clean(ring.gap)
    }

    /// Scrolls each vertical scroll container around `n` until `n` is inside
    /// it, with the room its focus ring needs.
    fn scroll_into_view(&mut self, n: u32) {
        let node = self.id(n);
        let room = self.ring_room(n);
        let mut a = self.nodes[n as usize].parent;
        while a != NONE {
            let own = self.nodes[a as usize].own_layer;
            if own != NONE && a != self.root && self.layers[own as usize].kind == LayerKind::Scroll {
                let container = self.id(a);
                if let (Some(b), Some(ab)) = (self.bounds(node), self.bounds(container)) {
                    let border = self.nodes[a as usize].layout.border.top;
                    let top = ab.y + border;
                    let bottom = top + self.viewport_height(a);
                    let (above, below) = (b.y - room - top, b.y + b.h + room - bottom);
                    // The shorter way to an edge. A node that covers the view stays where it is.
                    let delta = if above < 0. { above.max(below).min(0.) } else { above.min(below).max(0.) };
                    if delta != 0. {
                        let scroll = self.layers[own as usize].scroll.y;
                        self.scroll_to(container, scroll + delta);
                    }
                }
            }
            a = self.nodes[a as usize].parent;
        }
    }
}
