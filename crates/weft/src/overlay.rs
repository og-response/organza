//! Overlays: nodes drawn above the page and hit before it. Each hangs from
//! the overlay host, a second root the size of the window. The page's root
//! style never reaches it, so padding, flex and gap do not move it.

use crate::el::{El, Handler};
use crate::geom::{Point, Rect};
use crate::tree::{NONE, NodeId, Ui};

/// How an overlay behaves. The default is not modal and has no dismiss handler.
#[derive(Default)]
pub struct Overlay {
    /// A modal overlay takes the pointer and the keyboard.
    pub modal: bool,
    /// Called when a press lands outside the overlay. The handler decides whether to close it.
    pub on_dismiss: Option<Handler>,
    /// The node the overlay belongs to. The overlay closes by itself when the
    /// owner is removed, with its subtree or with an ancestor.
    pub owner: Option<NodeId>,
}

/// An open overlay. The list holds them bottom first.
pub(crate) struct OpenOverlay {
    pub id: NodeId,
    pub modal: bool,
    /// The focused node when a modal opened. It gets the focus back on close.
    pub return_focus: Option<NodeId>,
    pub owner: Option<NodeId>,
}

/// What lies under a point when the overlays are looked at first.
pub(crate) enum Reach {
    /// The topmost node under the point, in an overlay.
    Hit(u32),
    /// A modal overlay covers the point: nothing under it is reached.
    Blocked,
    /// No overlay is under the point: the page decides.
    Page,
}

impl Ui {
    /// Adds `el` above the whole page and returns its id. The overlay gets a
    /// layer of its own, so opening it encodes only that layer.
    pub fn open_overlay(&mut self, el: El, options: Overlay) -> NodeId {
        let host = self.id(self.overlay_host);
        let id = self.insert(host, usize::MAX, el.layer()).expect("the overlay host is live");
        let modal = options.modal;
        let return_focus = self.focused().filter(|_| modal);
        if let (Some(handler), Some(n)) = (options.on_dismiss, self.resolve(id)) {
            self.nodes[n as usize].handlers.get_or_insert_with(Default::default).on_dismiss = Some(handler);
        }
        self.open_overlays.push(OpenOverlay { id, modal, return_focus, owner: options.owner });
        if modal {
            self.set_focus(NONE, false);
        }
        self.close_orphans();
        id
    }

    /// Closes the overlays whose owner is no longer live, the first one at a
    /// time: each close may orphan more.
    pub(crate) fn close_orphans(&mut self) {
        while let Some(id) = self.open_overlays.iter().find(|o| o.owner.is_some_and(|w| !self.is_live(w))).map(|o| o.id) {
            self.close_overlay(id);
        }
    }

    /// Removes an overlay. A closed modal hands the node it remembered to the
    /// modal above it, unless that one remembers a live node. With no modal
    /// above, the focus goes back to the remembered node.
    pub fn close_overlay(&mut self, id: NodeId) {
        let Some(i) = self.open_overlays.iter().position(|o| o.id == id) else { return };
        let closed = self.open_overlays.remove(i);
        self.free_node(id);
        if closed.modal {
            self.hand_back_focus(i, closed.return_focus);
        }
        self.close_orphans();
    }

    /// Gives the focus a closed modal remembered to the modal above it, or to
    /// the page when none is open. `i` is where the closed overlay was.
    fn hand_back_focus(&mut self, i: usize, return_focus: Option<NodeId>) {
        match self.open_overlays[i..].iter().position(|o| o.modal).map(|j| i + j) {
            Some(above) => {
                let kept = self.open_overlays[above].return_focus.filter(|&r| self.is_live(r));
                self.open_overlays[above].return_focus = kept.or(return_focus);
            }
            None => {
                let back = return_focus.and_then(|b| self.resolve(b)).filter(|&n| self.nodes[n as usize].focusable);
                if let Some(n) = back {
                    self.set_focus(n, false);
                }
            }
        }
    }

    /// The open overlays, bottom first.
    pub fn overlays(&self) -> Vec<NodeId> {
        self.open_overlays.iter().map(|o| o.id).collect()
    }

    /// What lies under `p`, looking down through the overlays from the top.
    pub(crate) fn reach(&self, p: Point) -> Reach {
        let viewport = Rect::new(0., 0., self.viewport.w, self.viewport.h);
        for o in self.open_overlays.iter().rev() {
            let Some(n) = self.resolve(o.id) else { continue };
            let origin = self.origin_of(n);
            if let Some(hit) = self.hit(n, origin, viewport, p) {
                return Reach::Hit(hit);
            }
            if o.modal {
                return Reach::Blocked;
            }
        }
        Reach::Page
    }

    /// A press handled by the overlays before the page sees it. Returns None
    /// when the press goes on to what it lands on. Some(true) when a dismiss
    /// handler took it, Some(false) when a modal overlay swallowed it.
    pub(crate) fn press_overlays(&mut self, p: Point) -> Option<bool> {
        let viewport = Rect::new(0., 0., self.viewport.w, self.viewport.h);
        for i in (0..self.open_overlays.len()).rev() {
            let OpenOverlay { id, modal, .. } = self.open_overlays[i];
            let Some(n) = self.resolve(id) else { continue };
            let origin = self.origin_of(n);
            if self.hit(n, origin, viewport, p).is_some() {
                return None;
            }
            if self.call_handler(n, |h| &mut h.on_dismiss, |ui, id, h| h(ui, id)).is_some() {
                return Some(true);
            }
            if modal {
                return Some(false);
            }
        }
        None
    }

    /// Calls the dismiss handler of the topmost overlay that has one.
    /// Returns whether one was called.
    pub(crate) fn dismiss_topmost(&mut self) -> bool {
        for i in (0..self.open_overlays.len()).rev() {
            let Some(n) = self.resolve(self.open_overlays[i].id) else { continue };
            if self.call_handler(n, |h| &mut h.on_dismiss, |ui, id, h| h(ui, id)).is_some() {
                return true;
            }
        }
        false
    }

    /// The node of the topmost modal overlay, if one is open.
    pub(crate) fn top_modal(&self) -> Option<u32> {
        self.open_overlays.iter().rev().find(|o| o.modal).and_then(|o| self.resolve(o.id))
    }

    /// The node that keyboard focus moves within: the topmost modal overlay, or the page.
    pub(crate) fn focus_root(&self) -> u32 {
        self.top_modal().unwrap_or(self.root)
    }

    /// Whether keyboard focus may go to `n`: always, unless a modal is open
    /// and `n` is outside it.
    pub(crate) fn in_focus_scope(&self, n: u32) -> bool {
        self.top_modal().is_none_or(|m| self.is_under(n, m))
    }

    /// Where an overlay's border box starts. The host is at the window's origin, so this is the location.
    fn origin_of(&self, n: u32) -> Point {
        let loc = self.nodes[n as usize].layout.location;
        Point { x: loc.x, y: loc.y }
    }

    /// Whether `n` is `ancestor` or one of its descendants.
    pub(crate) fn is_under(&self, mut n: u32, ancestor: u32) -> bool {
        while n != NONE {
            if n == ancestor {
                return true;
            }
            n = self.nodes[n as usize].parent;
        }
        false
    }
}
