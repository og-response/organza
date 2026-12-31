//! Overlays: nodes drawn above the page and hit before it. Each hangs from
//! the overlay host, a second root the size of the window. The page's root
//! style never reaches it, so padding, flex and gap do not move it.

use crate::style::Position;

use crate::anchor::{Anchor, AnchorState};
use crate::el::{El, Handler, div};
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
    /// Ties the overlay to a node: it sits under the node and follows it.
    /// See [`Anchor`]. With an anchor the overlay is absolutely positioned,
    /// and its own insets are replaced by the placement.
    pub anchor: Option<Anchor>,
}

/// The focus a modal remembers: the node, and whether it showed its focus paint.
#[derive(Clone, Copy)]
pub(crate) struct ReturnFocus {
    pub node: NodeId,
    pub keyboard: bool,
}

/// An open overlay. The list holds them bottom first.
pub(crate) struct OpenOverlay {
    pub id: NodeId,
    pub modal: bool,
    /// The focus when a modal opened. It gets the focus back on close.
    pub return_focus: Option<ReturnFocus>,
    pub owner: Option<NodeId>,
    /// The anchor the overlay follows, and where it is in placing itself.
    pub anchor: Option<AnchorState>,
    /// See [`Ui::dismiss_on_resize`].
    pub ends_on_resize: bool,
    /// See [`Ui::let_press_through`].
    pub press_goes_on: bool,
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
        // The first node of a view may be replaced, and an overlay is known by its node.
        let el = if el.is_view() { div().child(el) } else { el };
        let mut el = el.layer();
        if options.anchor.is_some() {
            el.0.style.position = Position::Absolute;
        }
        let id = self.insert(host, usize::MAX, el).expect("the overlay host is live");
        let modal = options.modal;
        let return_focus =
            self.focused().filter(|_| modal).map(|node| ReturnFocus { node, keyboard: self.focus_keyboard });
        if let (Some(handler), Some(n)) = (options.on_dismiss, self.resolve(id)) {
            self.nodes[n as usize].rare.handlers.get_or_insert_with(Default::default).on_dismiss = Some(handler);
        }
        let anchor = options.anchor.and_then(|anchor| {
            let style = self.style(id)?.clone();
            Some(AnchorState::new(anchor, self.own_limits(id)?, style))
        });
        self.open_overlays.push(OpenOverlay {
            id,
            modal,
            return_focus,
            owner: options.owner,
            anchor,
            ends_on_resize: false,
            press_goes_on: false,
        });
        if modal {
            self.set_focus(NONE, false);
        }
        self.close_orphans();
        id
    }

    /// Has the dismiss handler of the overlay `id` called when the window
    /// changes its size, as a press outside does: for an overlay at a point,
    /// such as a context menu, which would be out of place then. One with an
    /// [`Anchor`] follows its node and does not need it.
    pub fn dismiss_on_resize(&mut self, id: NodeId) {
        if let Some(open) = self.open_overlays.iter_mut().find(|o| o.id == id) {
            open.ends_on_resize = true;
        }
    }

    /// Has a press outside the overlay `id` go on to what it lands on, once the dismiss handler has run. Without it, and
    /// with false, that press only dismisses. For a panel that comes by itself where the pointer rests: it closes by a
    /// press elsewhere and by Escape, and keeps no press from what it is for. Does nothing for one that is not open.
    pub fn let_press_through(&mut self, id: NodeId, goes_on: bool) {
        if let Some(open) = self.open_overlays.iter_mut().find(|o| o.id == id) {
            open.press_goes_on = goes_on;
        }
    }

    /// The node that the open overlay `id` belongs to, see [`Overlay::owner`]: for one that asks which of the others
    /// were opened from what is in it.
    pub fn overlay_owner(&self, id: NodeId) -> Option<NodeId> {
        self.open_overlays.iter().find(|o| o.id == id)?.owner
    }

    /// Dismisses the overlays that end with the size of the window, the topmost first.
    pub(crate) fn dismiss_resized(&mut self) {
        let ending: Vec<NodeId> = self.open_overlays.iter().filter(|o| o.ends_on_resize).map(|o| o.id).collect();
        for id in ending.into_iter().rev() {
            if let Some(n) = self.resolve(id) {
                self.call_handler(n, |h| &mut h.on_dismiss, |ui, id, h| h(ui, id));
            }
        }
    }

    /// Closes the overlays whose owner is no longer live, the first one at a
    /// time: each close may orphan more.
    pub(crate) fn close_orphans(&mut self) {
        while let Some(id) = self.open_overlays.iter().find(|o| o.owner.is_some_and(|w| !self.is_live(w))).map(|o| o.id)
        {
            self.close_overlay(id);
        }
    }

    /// Removes an overlay. The node it remembered goes to the modal above it,
    /// unless that one remembers a live node. With no modal above, it goes to
    /// the overlay above that holds the focus, and otherwise the focus goes
    /// back to the remembered node, unless another overlay holds the focus.
    pub fn close_overlay(&mut self, id: NodeId) {
        let Some(i) = self.open_overlays.iter().position(|o| o.id == id) else { return };
        let closed = self.open_overlays.remove(i);
        self.free_node(id);
        self.hand_back_focus(i, closed.return_focus);
        self.close_orphans();
    }

    /// Gives the focus a closed overlay remembered to the modal above it, or
    /// else to the overlay above that holds the focus, or else to the page
    /// when none of those is open. `i` is where the closed overlay was.
    fn hand_back_focus(&mut self, i: usize, return_focus: Option<ReturnFocus>) {
        let above = i..self.open_overlays.len();
        let target = match self.open_overlays[above.clone()].iter().position(|o| o.modal) {
            Some(j) => Some(i + j),
            None => self.holder_above(above),
        };
        match target {
            Some(t) => {
                let kept = self.open_overlays[t].return_focus.filter(|r| self.is_live(r.node));
                self.open_overlays[t].return_focus = kept.or(return_focus);
            }
            None => self.restore_focus(return_focus),
        }
    }

    /// The first overlay in `range` that holds the focus, if any.
    fn holder_above(&self, range: std::ops::Range<usize>) -> Option<usize> {
        if self.focused == NONE {
            return None;
        }
        range
            .into_iter()
            .find(|&j| self.resolve(self.open_overlays[j].id).is_some_and(|n| self.is_under(self.focused, n)))
    }

    /// Sets the focus back to the remembered node, with its look. Does nothing
    /// when the focus is on a live node, which then lies in another overlay.
    fn restore_focus(&mut self, remembered: Option<ReturnFocus>) {
        if self.focused != NONE {
            return;
        }
        let Some(r) = remembered else { return };
        if let Some(n) = self.resolve(r.node).filter(|&n| self.takes_focus(n)) {
            self.set_focus(n, r.keyboard);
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
        // A handler may close others too.
        for id in self.overlays().into_iter().rev() {
            let Some(&OpenOverlay { modal, press_goes_on, .. }) = self.open_overlays.iter().find(|o| o.id == id) else {
                continue;
            };
            let Some(n) = self.resolve(id) else { continue };
            let origin = self.origin_of(n);
            if self.hit(n, origin, viewport, p).is_some() {
                return None;
            }
            if self.call_handler(n, |h| &mut h.on_dismiss, |ui, id, h| h(ui, id)).is_some() && !press_goes_on {
                return Some(true);
            }
            if modal {
                return Some(false);
            }
        }
        None
    }

    /// Calls the dismiss handler of the topmost overlay that has one, looking
    /// no further down than the topmost modal. Returns whether one was called.
    pub(crate) fn dismiss_topmost(&mut self) -> bool {
        for i in (0..self.open_overlays.len()).rev() {
            let OpenOverlay { id, modal, .. } = self.open_overlays[i];
            let Some(n) = self.resolve(id) else { continue };
            if self.call_handler(n, |h| &mut h.on_dismiss, |ui, id, h| h(ui, id)).is_some() {
                return true;
            }
            if modal {
                return false;
            }
        }
        false
    }

    /// The roots that keyboard focus moves within, in Tab order: the topmost
    /// modal, or the page when no modal is open, then the overlays above that
    /// root, bottom first.
    pub(crate) fn focus_roots(&self) -> Vec<u32> {
        let (mut roots, from) = match self.open_overlays.iter().rposition(|o| o.modal) {
            Some(i) => (Vec::new(), i),
            None => (vec![self.root], 0),
        };
        roots.extend(self.open_overlays[from..].iter().filter_map(|o| self.resolve(o.id)));
        roots
    }

    /// Whether keyboard focus may go to `n`: it lies under one of the focus roots.
    pub(crate) fn in_focus_scope(&self, n: u32) -> bool {
        self.focus_roots().into_iter().any(|r| self.is_under(n, r))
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
