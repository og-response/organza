use crate::geom::{Point, Rect};
use crate::tree::{LayerKind, NONE, Node, NodeId, Ui};

/// Most rounds of scroll clamping, handler calls and layout in one frame.
const SETTLE_ROUNDS: usize = 4;

/// The pointer shape over a node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    MouseMove { pos: Point },
    MouseDown { pos: Point },
    MouseUp { pos: Point },
    /// `delta` follows the content: positive y scrolls further down.
    Scroll { pos: Point, delta: Point },
    MouseExit,
}

impl Ui {
    /// Where the pointer is in window coordinates, or None outside the window.
    /// Inside an `on_click` handler it is the point of the click.
    pub fn pointer(&self) -> Option<Point> {
        let viewport = Rect::new(0., 0., self.viewport.w, self.viewport.h);
        self.pointer.filter(|&p| viewport.contains(p))
    }

    /// The topmost node under `p`, in window coordinates.
    pub fn hit_test(&self, p: Point) -> Option<NodeId> {
        let viewport = Rect::new(0., 0., self.viewport.w, self.viewport.h);
        self.hit(self.root, Point::default(), viewport, p).map(|n| self.id(n))
    }

    fn hit(&self, n: u32, origin: Point, clip: Rect, p: Point) -> Option<u32> {
        let node = &self.nodes[n as usize];
        if node.style.display == taffy::Display::None {
            return None;
        }
        let size = node.layout.size;
        let rect = Rect::new(origin.x, origin.y, size.width, size.height);
        let inside = rect.contains(p) && clip.contains(p);
        let mut child_clip = clip;
        let mut scroll = Point::default();
        if node.clips() && n != self.root {
            let b = node.layout.border;
            let padding_box = Rect::new(
                origin.x + b.left,
                origin.y + b.top,
                size.width - b.left - b.right,
                size.height - b.top - b.bottom,
            );
            child_clip = clip.intersect(&padding_box);
            if !child_clip.contains(p) {
                return inside.then_some(n);
            }
        }
        if node.own_layer != NONE && n != self.root {
            scroll = self.layers[node.own_layer as usize].scroll;
        }
        for &c in node.children.iter().rev() {
            let loc = self.nodes[c as usize].layout.location;
            let o = Point { x: origin.x + loc.x - scroll.x, y: origin.y + loc.y - scroll.y };
            if let Some(h) = self.hit(c, o, child_clip, p) {
                return Some(h);
            }
        }
        inside.then_some(n)
    }

    /// Routes an input event. Returns whether anything reacted.
    pub fn dispatch(&mut self, event: Event) -> bool {
        match event {
            Event::MouseMove { pos } => {
                self.pointer = Some(pos);
                let dragged = self.drag_to(pos);
                self.update_hover() || dragged
            }
            Event::MouseExit => {
                self.pointer = None;
                self.release_drag();
                let released = self.set_active_node(NONE);
                let hovered = self.update_hover();
                released || hovered
            }
            Event::MouseDown { pos } => {
                self.pointer = Some(pos);
                let moved = self.update_hover();
                let hit = self.hit_test(pos).map_or(NONE, |id| id.idx);
                let count = self.count_press(pos);
                let focused = self.press_text(hit, pos, count);
                self.pressed = self.clickable(hit);
                let pressing = self.set_active_node(self.nearest(hit, |n| n.active.is_some()));
                self.pressed != NONE || pressing || focused || moved
            }
            Event::MouseUp { pos } => {
                self.pointer = Some(pos);
                let hovered = self.update_hover();
                self.release_drag();
                let released = self.set_active_node(NONE);
                let target = self.hit_test(pos).map_or(NONE, |id| self.clickable(id.idx));
                let pressed = std::mem::replace(&mut self.pressed, NONE);
                if target != NONE && target == pressed {
                    self.fire_click(target);
                    return true;
                }
                released || hovered
            }
            Event::Scroll { pos, delta } => {
                self.pointer = Some(pos);
                self.update_hover();
                let Some(hit) = self.hit_test(pos) else { return false };
                let mut n = hit.idx;
                while n != NONE {
                    if self.wheel_input(n, delta.y) {
                        self.update_hover();
                        return true;
                    }
                    let (own, parent) = (self.nodes[n as usize].own_layer, self.nodes[n as usize].parent);
                    if own != NONE && self.layers[own as usize].kind == LayerKind::Scroll && self.max_scroll_of(n) > 0. {
                        let id = self.id(n);
                        let before = self.scroll_y(id).unwrap_or(0.);
                        self.scroll_to(id, before + delta.y);
                        if self.scroll_y(id) != Some(before) {
                            self.update_hover();
                            return true;
                        }
                    }
                    n = parent;
                }
                false
            }
        }
    }

    /// The nearest of `n` and its ancestors that `has` accepts, or NONE.
    pub(crate) fn nearest(&self, mut n: u32, has: impl Fn(&Node) -> bool) -> u32 {
        while n != NONE {
            if has(&self.nodes[n as usize]) {
                return n;
            }
            n = self.nodes[n as usize].parent;
        }
        NONE
    }

    fn clickable(&self, n: u32) -> u32 {
        self.nearest(n, |node| node.handlers.as_ref().is_some_and(|h| h.on_click.is_some()))
    }

    /// The pointer shape under the pointer: the nearest node that sets one.
    pub fn cursor(&self) -> Cursor {
        let Some(hit) = self.pointer.and_then(|p| self.hit_test(p)) else { return Cursor::Default };
        let n = self.nearest(hit.idx, |node| node.cursor().is_some());
        self.nodes.get(n as usize).and_then(Node::cursor).unwrap_or_default()
    }

    /// Makes `target` the node whose pressed paint is shown. Returns whether
    /// it changed.
    fn set_active_node(&mut self, target: u32) -> bool {
        if target == self.active_node {
            return false;
        }
        let old = std::mem::replace(&mut self.active_node, target);
        self.move_flag(old, target, |n| &mut n.pressed);
        true
    }

    /// Moves a per-node flag (hovered or pressed) from `old` to `new`, easing
    /// the paint of both.
    fn move_flag(&mut self, old: u32, new: u32, flag: fn(&mut Node) -> &mut bool) {
        let old = if old != NONE && self.nodes[old as usize].live { old } else { NONE };
        let old_from = if old != NONE { self.transition_from(old) } else { None };
        let new_from = if new != NONE { self.transition_from(new) } else { None };
        if old != NONE {
            *flag(&mut self.nodes[old as usize]) = false;
            self.transition_to(old, old_from);
            self.queue_paint(old);
        }
        if new != NONE {
            *flag(&mut self.nodes[new as usize]) = true;
            self.transition_to(new, new_from);
            self.queue_paint(new);
        }
    }

    fn fire_click(&mut self, n: u32) {
        let Some(mut handler) = self.nodes[n as usize].handlers.as_mut().and_then(|h| h.on_click.take()) else {
            return;
        };
        let id = self.id(n);
        handler(self, id);
        if self.is_live(id)
            && let Some(h) = self.nodes[n as usize].handlers.as_mut() {
                h.on_click.get_or_insert(handler);
            }
    }

    pub(crate) fn update_hover(&mut self) -> bool {
        let hit = self.pointer.and_then(|p| self.hit_test(p));
        let target = hit.map_or(NONE, |hit| self.nearest(hit.idx, |n| n.hover.is_some()));
        if target == self.hovered {
            return false;
        }
        let old = std::mem::replace(&mut self.hovered, target);
        self.move_flag(old, target, |n| &mut n.hovered);
        true
    }

    pub fn hovered(&self) -> Option<NodeId> {
        (self.hovered != NONE).then(|| self.id(self.hovered))
    }

    pub(crate) fn max_scroll_of(&self, n: u32) -> f32 {
        let l = &self.nodes[n as usize].layout;
        let viewport = l.size.height - l.border.top - l.border.bottom - l.scrollbar_size.height;
        (l.scrollable_overflow_rect.bottom - viewport).max(0.)
    }

    pub fn max_scroll(&self, id: NodeId) -> Option<f32> {
        self.resolve(id).map(|n| self.max_scroll_of(n))
    }

    pub fn scroll_y(&self, id: NodeId) -> Option<f32> {
        let n = self.resolve(id)?;
        let own = self.nodes[n as usize].own_layer;
        (own != NONE).then(|| self.layers[own as usize].scroll.y)
    }

    /// Scrolls a scroll container, clamped to its content. Costs no layout
    /// and no encoding: the layer moves at draw time.
    pub fn scroll_to(&mut self, id: NodeId, y: f32) {
        let Some(n) = self.resolve(id) else { return };
        let own = self.nodes[n as usize].own_layer;
        if own == NONE {
            return;
        }
        let y = y.clamp(0., self.max_scroll_of(n));
        if self.layers[own as usize].scroll.y == y {
            return;
        }
        self.layers[own as usize].scroll.y = y;
        self.wants_frame = true;
        self.hover_stale = true;
        self.fire_scroll(n);
    }

    /// Calls the `on_scroll` handler of node `n`, if it has one.
    fn fire_scroll(&mut self, n: u32) {
        let handler = self.nodes[n as usize].handlers.as_mut().and_then(|h| h.on_scroll.take());
        if let Some(mut handler) = handler {
            let id = self.id(n);
            handler(self, id);
            if self.is_live(id)
                && let Some(h) = self.nodes[n as usize].handlers.as_mut() {
                    h.on_scroll.get_or_insert(handler);
                }
        }
    }

    /// Clamps every scroll container's offset to its content, and records the
    /// containers that moved for [`Ui::settle_scrolls`]. Runs after each layout.
    pub(crate) fn clamp_scrolls(&mut self) {
        for l in 0..self.layers.len() {
            let layer = &self.layers[l];
            if !layer.live || layer.kind != LayerKind::Scroll {
                continue;
            }
            let (n, y) = (layer.root, layer.scroll.y);
            let clamped = y.clamp(0., self.max_scroll_of(n));
            if clamped != y {
                self.layers[l].scroll.y = clamped;
                self.hover_stale = true;
                let id = self.id(n);
                if !self.scroll_moved.contains(&id) {
                    self.scroll_moved.push(id);
                }
            }
        }
    }

    /// Calls the `on_scroll` handlers of the containers that moved, each once,
    /// then lays out again, so what a handler changes is laid out in this
    /// frame. A container that was removed in the meantime is skipped, and a
    /// node that takes its slot is not called. After [`SETTLE_ROUNDS`] the
    /// pending moves are dropped: their offsets are already clamped.
    pub(crate) fn settle_scrolls(&mut self) {
        for _ in 0..SETTLE_ROUNDS {
            let moved = std::mem::take(&mut self.scroll_moved);
            if moved.is_empty() {
                return;
            }
            for id in moved {
                if let Some(n) = self.resolve(id) {
                    self.fire_scroll(n);
                }
            }
            self.layout();
        }
        self.scroll_moved.clear();
    }

    /// Where the node's border box is in the window, after scrolling.
    pub fn bounds(&self, id: NodeId) -> Option<Rect> {
        let n = self.resolve(id)?;
        let size = self.nodes[n as usize].layout.size;
        let mut p = Point::default();
        let mut cur = n;
        while cur != NONE {
            let node = &self.nodes[cur as usize];
            let parent = node.parent;
            if cur != self.root {
                p.x += node.layout.location.x;
                p.y += node.layout.location.y;
            }
            if parent != NONE {
                let own = self.nodes[parent as usize].own_layer;
                if own != NONE && parent != self.root {
                    let s = self.layers[own as usize].scroll;
                    p.x -= s.x;
                    p.y -= s.y;
                }
            }
            cur = parent;
        }
        Some(Rect::new(p.x, p.y, size.width, size.height))
    }
}
