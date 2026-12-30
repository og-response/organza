//! How far a scroll container is scrolled, and the handlers that hear of
//! changes to it. The handlers run in the layout rounds of a frame.

use crate::geom::{Point, Size};
use crate::tree::{LayerKind, NONE, NodeId, Ui};

/// How far a scroll container is scrolled, on each axis. `content` is never
/// less than `view` on an axis, and is equal to it where nothing can scroll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollMetrics {
    /// How far the content is scrolled, in logical pixels: x sideways, y down.
    pub offset: Point,
    /// The size the container shows.
    pub view: Size,
    /// The size of the content.
    pub content: Size,
}

impl Ui {
    /// The metrics of a scroll container, or None for a node that is not one.
    pub fn scroll_metrics(&self, id: NodeId) -> Option<ScrollMetrics> {
        self.resolve(id).and_then(|n| self.metrics_of(n))
    }

    /// The metrics of node `n`, if it is a scroll container.
    pub(crate) fn metrics_of(&self, n: u32) -> Option<ScrollMetrics> {
        let own = self.nodes[n as usize].own_layer;
        if own == NONE {
            return None;
        }
        let layer = &self.layers[own as usize];
        if layer.kind != LayerKind::Scroll {
            return None;
        }
        let view = self.scroll_view(n);
        let max = self.max_scroll_of(n);
        Some(ScrollMetrics { offset: layer.scroll, view, content: Size { w: view.w + max.x, h: view.h + max.y } })
    }

    /// Whether a node with an `on_scroll_metrics` handler has metrics other
    /// than the last ones it was called with.
    pub(crate) fn metrics_pending(&self) -> bool {
        self.metric_nodes.iter().any(|&id| {
            let Some(n) = self.resolve(id) else { return false };
            let Some(m) = self.metrics_of(n) else { return false };
            let last =
                self.nodes[n as usize].rare.handlers.as_ref().and_then(|h| h.on_metrics.as_ref()).and_then(|h| h.last);
            last != Some(m)
        })
    }

    /// Calls the `on_scroll_metrics` handlers whose metrics changed since
    /// their last call. Returns whether one was called.
    pub(crate) fn fire_metrics(&mut self) -> bool {
        let mut called = false;
        for id in self.metric_nodes.clone() {
            let Some(n) = self.resolve(id) else { continue };
            let Some(m) = self.metrics_of(n) else { continue };
            called |= self
                .call_handler(
                    n,
                    |h| &mut h.on_metrics,
                    |ui, id, h| {
                        if h.last == Some(m) {
                            return false;
                        }
                        h.last = Some(m);
                        (h.call)(ui, id, m);
                        true
                    },
                )
                .unwrap_or(false);
            // The handler was out while it ran, so `free_subtree` did not see its entry when the handler freed the node.
            if !self.is_live(id) {
                self.metric_nodes.retain(|&x| x != id);
            }
        }
        called
    }
}
