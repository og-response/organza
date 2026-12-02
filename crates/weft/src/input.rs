use crate::geom::{Point, Rect};
use crate::tree::{LayerKind, NONE, NodeId, Ui};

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
                self.update_hover()
            }
            Event::MouseExit => {
                self.pointer = None;
                self.update_hover()
            }
            Event::MouseDown { pos } => {
                self.pointer = Some(pos);
                self.pressed = self.hit_test(pos).map_or(NONE, |id| self.clickable(id.idx));
                self.pressed != NONE
            }
            Event::MouseUp { pos } => {
                let target = self.hit_test(pos).map_or(NONE, |id| self.clickable(id.idx));
                let pressed = std::mem::replace(&mut self.pressed, NONE);
                if target != NONE && target == pressed {
                    self.fire_click(target);
                    return true;
                }
                false
            }
            Event::Scroll { pos, delta } => {
                self.pointer = Some(pos);
                let Some(hit) = self.hit_test(pos) else { return false };
                let mut n = hit.idx;
                while n != NONE {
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

    fn clickable(&self, mut n: u32) -> u32 {
        while n != NONE {
            let node = &self.nodes[n as usize];
            if node.handlers.as_ref().is_some_and(|h| h.on_click.is_some()) {
                return n;
            }
            n = node.parent;
        }
        NONE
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

    fn update_hover(&mut self) -> bool {
        let mut target = NONE;
        if let Some(p) = self.pointer
            && let Some(hit) = self.hit_test(p) {
                let mut n = hit.idx;
                while n != NONE {
                    if self.nodes[n as usize].hover.is_some() {
                        target = n;
                        break;
                    }
                    n = self.nodes[n as usize].parent;
                }
            }
        if target == self.hovered {
            return false;
        }
        let old = self.hovered;
        let old_from = if old != NONE && self.nodes[old as usize].live { self.transition_from(old) } else { None };
        let target_from = if target != NONE { self.transition_from(target) } else { None };
        self.hovered = target;
        if old != NONE && self.nodes[old as usize].live {
            self.nodes[old as usize].hovered = false;
            self.transition_to(old, old_from);
            self.queue_paint(old);
        }
        if target != NONE {
            self.nodes[target as usize].hovered = true;
            self.transition_to(target, target_from);
            self.queue_paint(target);
        }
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
        let handler = self.nodes[n as usize].handlers.as_mut().and_then(|h| h.on_scroll.take());
        if let Some(mut handler) = handler {
            handler(self, id);
            if self.is_live(id)
                && let Some(h) = self.nodes[n as usize].handlers.as_mut() {
                    h.on_scroll.get_or_insert(handler);
                }
        }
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
