//! What hit testing skips. A node holds nothing under a point that is outside
//! its extent: its own box and the boxes of what it holds, as drawn. The
//! extent is worked out from the layout boxes and the transforms, kept in the
//! node, and worked out again when something it was made from changes. A node
//! with many children is also searched for the children a point can be in.

use std::cell::Cell;
use std::ops::Range;

use crate::geom::Point;
use crate::tree::{NONE, Ui};

/// A start and an end along one axis.
type Span = (f32, f32);

/// A box relative to the layout origin of a node.
#[derive(Clone, Copy, Default)]
pub(crate) struct Extent {
    x: Span,
    y: Span,
}

const EVERYWHERE: Span = (f32::NEG_INFINITY, f32::INFINITY);

/// A node with this many children is searched for the children the point can be in, instead of asked about each.
pub(crate) const SEARCH_MIN: usize = 16;

/// What a node knows of its extent.
#[derive(Clone, Copy, Default, PartialEq)]
enum Known {
    /// Out of date: something it is made of changed.
    #[default]
    Stale,
    /// The pointer skips the node: it is hidden, ignores the pointer, or cannot be drawn.
    Skipped,
    /// The extent is right.
    Drawn,
}

/// How the children of a node are ordered, as far as a search can use.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Order {
    /// No search finds a run of them.
    Neither,
    /// Along the x axis.
    X,
    /// Along the y axis.
    Y,
}

/// What a node keeps for hit testing.
#[derive(Default)]
pub(crate) struct HitMemo {
    /// The box of the node and what it holds, as drawn: moved by the node's own transform. Right while `known` is `Drawn`.
    extent: Cell<Extent>,
    known: Cell<Known>,
    /// Found when first asked for, and out of date with the extent.
    order: Cell<Option<Order>>,
}

/// The room the arithmetic of a walk may take from a box: a pixel, and a share of the largest coordinate in play, which
/// is where a float loses its last digits. A transform maps a point through the centre of a box, so a large box counts.
#[inline(always)]
fn slack(p: Point, origin: Point, e: &Extent) -> f32 {
    let big = [p.x, p.y, origin.x, origin.y, e.x.0, e.x.1, e.y.0, e.y.1].into_iter().fold(0f32, |m, v| m.max(v.abs()));
    1. + 1e-5 * big
}

impl Ui {
    /// Tells that something the extent of `n` is made of changed: its size, its clipping, its transform, whether the
    /// pointer skips it, its children, or how one of them is placed. The extents of its ancestors change with it, up to
    /// one that is out of date already.
    pub(crate) fn hit_stale(&self, mut n: u32) {
        while n != NONE {
            let memo = &self.nodes[n as usize].memo;
            if memo.known.replace(Known::Stale) == Known::Stale {
                break;
            }
            memo.order.set(None);
            n = self.nodes[n as usize].parent;
        }
    }

    /// Whether `n` moves its children by a scroll without clipping them, as a node does that stopped clipping before layout
    /// clamped its scroll. Its extent is everywhere, and stays so until something makes it out of date: too large is safe.
    fn scrolls_children(&self, n: u32) -> bool {
        let node = &self.nodes[n as usize];
        n != self.root && node.own_layer != NONE && !node.clips() && self.layers[node.own_layer as usize].scroll != Point::default()
    }

    /// The box of node `c` and what it holds, as drawn, relative to its layout origin. None when the pointer skips the node.
    #[inline(always)]
    fn drawn(&self, c: u32) -> Option<Extent> {
        let memo = &self.nodes[c as usize].memo;
        match memo.known.get() {
            Known::Drawn => Some(memo.extent.get()),
            Known::Skipped => None,
            Known::Stale if self.nodes[c as usize].children.is_empty() => {
                let size = self.nodes[c as usize].layout.size;
                self.keep(c, Extent { x: (0., size.width), y: (0., size.height) })
            }
            Known::Stale => self.work_out(c),
        }
    }

    /// Works the extent of `c` out from its children and its transform, and keeps it. A clipping node holds nothing
    /// outside its box, so its children are not asked: one that is out of date is worked out when something asks for it.
    #[inline(never)]
    fn work_out(&self, c: u32) -> Option<Extent> {
        let node = &self.nodes[c as usize];
        let size = node.layout.size;
        let mut e = Extent { x: (0., size.width), y: (0., size.height) };
        if c == self.root || !node.clips() {
            for &k in &node.children {
                if let Some(k) = self.placed(k) {
                    e = Extent { x: (e.x.0.min(k.x.0), e.x.1.max(k.x.1)), y: (e.y.0.min(k.y.0), e.y.1.max(k.y.1)) };
                }
            }
            if self.scrolls_children(c) {
                e = Extent { x: EVERYWHERE, y: EVERYWHERE };
            }
        }
        self.keep(c, e)
    }

    /// Keeps the extent `e` of `c` and its children, moved by the transform of `c`.
    #[inline(always)]
    fn keep(&self, c: u32, mut e: Extent) -> Option<Extent> {
        let node = &self.nodes[c as usize];
        let t = node.paint.transform;
        let skipped = node.style.display == taffy::Display::None || node.ignores_pointer || !(t.is_identity() || t.is_drawable());
        if !t.is_identity() {
            let (cx, cy) = (node.layout.size.width / 2., node.layout.size.height / 2.);
            let x = |v: f32| cx + (v - cx) * t.scale + t.translate.x;
            let y = |v: f32| cy + (v - cy) * t.scale + t.translate.y;
            e = Extent { x: (x(e.x.0), x(e.x.1)), y: (y(e.y.0), y(e.y.1)) };
        }
        node.memo.extent.set(e);
        node.memo.known.set(if skipped { Known::Skipped } else { Known::Drawn });
        (!skipped).then_some(e)
    }

    /// The same, relative to the layout origin of the parent of `c`.
    #[inline(always)]
    fn placed(&self, c: u32) -> Option<Extent> {
        let at = self.nodes[c as usize].layout.location;
        self.drawn(c).map(|e| Extent { x: (at.x + e.x.0, at.x + e.x.1), y: (at.y + e.y.0, at.y + e.y.1) })
    }

    /// Whether a point `p` may be over node `n` or what it holds, when the layout origin of `n` is `origin` in the frame of `p`.
    #[inline(always)]
    pub(crate) fn may_hold(&self, n: u32, origin: Point, p: Point) -> bool {
        let Some(e) = self.drawn(n) else { return true };
        let s = slack(p, origin, &e);
        // Written so that a NaN keeps the node.
        !(p.x < origin.x + e.x.0 - s || p.x > origin.x + e.x.1 + s || p.y < origin.y + e.y.0 - s || p.y > origin.y + e.y.1 + s)
    }

    /// Whether the children of `n` can be searched along an axis: their spans never go back from one child to the
    /// next, and the last starts past the end of the first. Without that last condition a search would give every
    /// child, as it does for the cells of a row along the other axis. A child the pointer skips has no span and is left out.
    fn ordered(&self, n: u32, span: impl Fn(Extent) -> Span) -> bool {
        let (mut first_end, mut before) = (f32::NAN, None::<Span>);
        for span in self.nodes[n as usize].children.iter().filter_map(|&c| self.placed(c)).map(span) {
            match before {
                None => first_end = span.1,
                Some(b) if !(span.0 >= b.0 && span.1 >= b.1) => return false,
                Some(_) => {}
            }
            before = Some(span);
        }
        before.is_some_and(|last| last.0 > first_end)
    }

    /// The axis along which the children of `n` can be searched.
    pub(crate) fn order_of_children(&self, n: u32) -> Order {
        let memo = &self.nodes[n as usize].memo;
        if let Some(found) = memo.order.get() {
            return found;
        }
        // The order is kept with the extent: whatever makes one stale makes the other stale.
        self.drawn(n);
        let order = if self.ordered(n, |e| e.y) {
            Order::Y
        } else if self.ordered(n, |e| e.x) {
            Order::X
        } else {
            Order::Neither
        };
        memo.order.set(Some(order));
        order
    }

    /// The first index of `kids` whose span along an axis does not satisfy `before`, when the spans are ordered so
    /// that it holds for a run of children and then for none. A child the pointer skips counts as the child before
    /// it, or as satisfying `before` when it comes first.
    fn partition(&self, kids: &[u32], span: impl Fn(Extent) -> Span, before: impl Fn(Span) -> bool) -> usize {
        let holds = |i: usize| kids[..=i].iter().rev().find_map(|&c| self.placed(c)).is_none_or(|e| before(span(e)));
        let (mut lo, mut hi) = (0, kids.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if holds(mid) { lo = mid + 1 } else { hi = mid }
        }
        lo
    }

    /// The run of children of `n` that a point `q` can be over or in, as a range of indices. `origin` is the layout
    /// origin of `n` in the frame of `q`, and `scroll` how far its children are scrolled.
    #[inline(always)]
    pub(crate) fn children_near(&self, n: u32, origin: Point, scroll: Point, q: Point) -> Range<usize> {
        if self.nodes[n as usize].memo.order.get() == Some(Order::Neither) {
            return 0..self.nodes[n as usize].children.len();
        }
        self.search_children(n, origin, scroll, q)
    }

    #[inline(never)]
    fn search_children(&self, n: u32, origin: Point, scroll: Point, q: Point) -> Range<usize> {
        let kids = &self.nodes[n as usize].children;
        let down = match self.order_of_children(n) {
            Order::Y => true,
            Order::X => false,
            Order::Neither => return 0..kids.len(),
        };
        let axis = |e: Extent| if down { e.y } else { e.x };
        let s = self.drawn(n).map_or(f32::INFINITY, |e| slack(q, origin, &e));
        let at = if down { q.y - origin.y + scroll.y } else { q.x - origin.x + scroll.x };
        let lo = self.partition(kids, axis, |e| e.1 < at - s);
        let hi = self.partition(kids, axis, |e| e.0 <= at + s);
        lo..hi.max(lo)
    }
}

#[cfg(test)]
impl HitMemo {
    /// Nothing when the extent is out of date. Otherwise whether the pointer skips the node, or the bits of the
    /// extent, so that a NaN equals itself.
    pub(crate) fn kept(&self) -> Option<Option<[u32; 4]>> {
        let e = self.extent.get();
        match self.known.get() {
            Known::Stale => None,
            Known::Skipped => Some(None),
            Known::Drawn => Some(Some([e.x.0, e.x.1, e.y.0, e.y.1].map(f32::to_bits))),
        }
    }
}
