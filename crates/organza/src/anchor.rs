//! Anchored overlays: an overlay that sits beside a node and follows it. Each
//! overlay goes through three phases. It is measured with no place of its own,
//! then placed from that size, then watched: a change of the anchor's box, the
//! window or the overlay's size sends it back to the measure. A round writes
//! a style only when a value differs, so a still frame runs no layout.

use crate::style::{self, LengthPercentageAuto, Position};

use crate::geom::{Rect, Size};
use crate::tree::{NodeId, Ui};

/// The distance kept from the window's edges, in logical pixels.
const EDGE: f32 = 8.;
/// The least room that is worth cutting an overlay to, in logical pixels: about one row of a menu.
const USEFUL: f32 = 32.;

/// Where an anchored overlay sits across its anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnchorAlign {
    /// The overlay's left edge is the anchor's left edge.
    #[default]
    Start,
    /// The overlay's centre is the anchor's centre.
    Center,
    /// The overlay's right edge is the anchor's right edge.
    End,
    /// The overlay is at the right of the anchor and not under it, with its top
    /// where the anchor's is, as a submenu beside its item. It goes to the left
    /// when it fits only there, and up as far as it needs to be in the window.
    Beside,
}

/// Ties an overlay to a node: it sits under the node, or beside it with
/// [`AnchorAlign::Beside`], and follows it.
///
/// It goes below the node, or above it when it fits only there. When it fits on
/// neither side, its height is cut to the side with more room. An overlay that
/// ignores the pointer (see [`crate::El::ignore_pointer`]) lies over the node
/// instead, since it takes no press from it. So does any overlay when the node
/// leaves less than 32 px on either side. Either way it lies 8 px inside the window.
///
/// The node is measured where it is drawn, with its base transforms applied.
/// Each edge of the anchor is held to the window, so only the part inside it
/// counts. The overlay keeps 8 px from every window edge, also when its least
/// width asks for more, and it is never smaller than its own padding and border,
/// even where the 8 px edge and the width limit would ask for less.
///
/// A hidden anchor (display none, or a hidden ancestor) leaves a placed overlay
/// where it is, at its size. The overlay is placed again when the anchor is shown.
///
/// An overlay anchored inside another is in place after one [`Ui::layout`], and
/// a third level is in place after [`Ui::prepare`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// The node the overlay follows. When it is gone, or hidden, a placed overlay
    /// keeps its place and size. One that is not placed yet goes back to the style
    /// it had at its last place, or as it was opened.
    pub node: NodeId,
    /// The space between the anchor and the overlay, in logical pixels.
    pub gap: f32,
    /// Where the overlay sits across the anchor.
    pub align: AnchorAlign,
    /// Whether the overlay is at least as wide as the anchor.
    pub match_width: bool,
}

/// The element's own width and height limits, as it was opened.
#[derive(Clone, Copy)]
pub(crate) struct Own {
    max_w: Option<f32>,
    max_h: Option<f32>,
    min_w: LengthPercentageAuto,
}

/// The anchor box and the window a placement was worked out from.
#[derive(Clone, Copy, PartialEq)]
struct Inputs {
    anchor: Rect,
    window: Size,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Opened, and not yet measured.
    Fresh,
    /// Given no place, so that its own size shows. The next round places it.
    Measuring,
    /// Placed from `from`, which is None once the anchor is gone. `size` is
    /// the overlay's size at the first check after the placement, or None
    /// before that check.
    Placed { from: Option<Inputs>, size: Option<Size> },
}

/// The anchor of an open overlay, and where it is in its phases.
#[derive(Clone)]
pub(crate) struct AnchorState {
    anchor: Anchor,
    own: Own,
    phase: Phase,
    /// The overlay's style as it was last left by a placement, or as it was
    /// opened. An anchor that dies before a placement leaves it this way.
    keep: style::Style,
}

impl AnchorState {
    /// The state of an overlay that has not been measured yet.
    pub(crate) fn new(anchor: Anchor, own: Own, style: style::Style) -> Self {
        Self { anchor, own, phase: Phase::Fresh, keep: style }
    }
}

/// Where the overlay goes: its left and top, and the room its height may take.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    left: f32,
    top: f32,
    room: f32,
}

/// `r` with each edge held to the window. The part outside does not count, so
/// a box fully outside becomes a line on the window's nearest edge.
fn clamp_edges(r: Rect, window: Size) -> Rect {
    let (w, h) = (window.w.max(0.), window.h.max(0.));
    let (x0, x1) = (r.x.clamp(0., w), r.right().clamp(0., w));
    let (y0, y1) = (r.y.clamp(0., h), r.bottom().clamp(0., h));
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Works out where an overlay of `w` by `h` goes under or over `a`. It goes below
/// when it fits there, else above when it fits there. Else it lies over the
/// anchor, 8 px inside the window and at most the window less 16 px tall, when it
/// may cover (it ignores the pointer) or when neither side has [`USEFUL`] room.
/// Otherwise it goes to the side with more room, cut to that room.
fn place(a: Rect, size: Size, window: Size, anchor: &Anchor, may_cover: bool) -> Place {
    let Size { w, h } = size;
    let gap = anchor.gap;
    if anchor.align == AnchorAlign::Beside {
        return place_beside(a, size, window, gap);
    }
    let across = match anchor.align {
        AnchorAlign::Start | AnchorAlign::Beside => a.x,
        AnchorAlign::Center => a.x + (a.w - w) / 2.,
        AnchorAlign::End => a.x + a.w - w,
    };
    let left = across.min(window.w - EDGE - w).max(EDGE);
    // Each side starts or ends at least EDGE inside the window, even when the anchor lies at or past an edge.
    let below_top = (a.bottom() + gap).max(EDGE);
    let below_room = window.h - EDGE - below_top;
    let above_bottom = (a.y - gap).min(window.h - EDGE);
    let above_room = above_bottom - EDGE;
    if h <= below_room {
        Place { left, top: below_top, room: below_room }
    } else if h <= above_room {
        Place { left, top: above_bottom - h, room: above_room }
    } else if may_cover || below_room.max(above_room) < USEFUL {
        Place { left, top: below_top.min(window.h - EDGE - h).max(EDGE), room: (window.h - 2. * EDGE).max(0.) }
    } else if below_room >= above_room {
        Place { left, top: below_top, room: below_room }
    } else {
        Place { left, top: EDGE, room: above_room }
    }
}

/// Works out where an overlay goes at a side of `a`: at the right when it fits there or when it fits at neither
/// side and there is as much room as at the left, and else at the left. It may lie over the anchor then.
fn place_beside(a: Rect, Size { w, h }: Size, window: Size, gap: f32) -> Place {
    let (right, left) = (a.right() + gap, a.x - gap - w);
    let fits_right = right + w <= window.w - EDGE;
    let at = if fits_right || left < EDGE && window.w - a.right() >= a.x { right } else { left };
    let inside = |at: f32, size: f32, room: f32| at.min(room - EDGE - size).max(EDGE);
    Place { left: inside(at, w, window.w), top: inside(a.y, h, window.h), room: (window.h - 2. * EDGE).max(0.) }
}

impl Ui {
    /// The own limits of the node `id`, read from its style before any placement.
    pub(crate) fn own_limits(&self, id: NodeId) -> Option<Own> {
        let style = &self.style(id)?;
        Some(Own {
            max_w: length_of(style.max_size.width),
            max_h: length_of(style.max_size.height),
            min_w: style.min_size.width,
        })
    }

    /// Takes one step for every anchored overlay. Returns whether another pass is due.
    pub(crate) fn place_anchored(&mut self) -> bool {
        let mut changed = false;
        for i in 0..self.open_overlays.len() {
            if self.open_overlays[i].anchor.is_some() {
                changed |= self.place_one(i);
            }
        }
        changed
    }

    /// One step of an overlay's phases. Returns whether another pass is due:
    /// every step that changes the phase asks for one, so the next pass checks
    /// the result even when the style did not change.
    fn place_one(&mut self, i: usize) -> bool {
        let Some(state) = self.open_overlays[i].anchor.clone() else { return false };
        let Some(n) = self.resolve(self.open_overlays[i].id) else { return false };
        let window = Size { w: self.viewport.w, h: self.viewport.h };
        let Some(a) = self.anchor_box(state.anchor.node, window) else {
            return self.release(i, n, &state);
        };
        let now = Inputs { anchor: a, window };
        match state.phase {
            Phase::Fresh => self.remeasure(i, n, &state, a, window),
            Phase::Measuring => {
                let may_cover = self.nodes[n as usize].ignores_pointer;
                let p = place(a, self.laid_out_size(n), window, &state.anchor, may_cover);
                self.set_phase(i, Phase::Placed { from: Some(now), size: None });
                self.restyle_placed(n, &state, a, p, window);
                self.keep_style(i, n);
                true
            }
            Phase::Placed { from, size } => {
                if from != Some(now) {
                    return self.remeasure(i, n, &state, a, window);
                }
                let laid = self.laid_out_size(n);
                match size {
                    None => {
                        self.set_phase(i, Phase::Placed { from, size: Some(laid) });
                        false
                    }
                    Some(prev) if prev == laid => false,
                    Some(_) => self.remeasure(i, n, &state, a, window),
                }
            }
        }
    }

    /// Sends a placed overlay back to the measure. Returns that a pass is due.
    fn remeasure(&mut self, i: usize, n: u32, state: &AnchorState, a: Rect, window: Size) -> bool {
        self.set_phase(i, Phase::Measuring);
        self.restyle_measure(n, state, a, window);
        true
    }

    /// The anchor is gone or hidden. A placed overlay stays as it is, and is
    /// placed again once its anchor is back. An overlay not yet placed goes back
    /// to the style it had with its last place, or as it was opened. Returns
    /// whether a pass is due.
    fn release(&mut self, i: usize, n: u32, state: &AnchorState) -> bool {
        let placed = matches!(state.phase, Phase::Placed { .. });
        self.set_phase(i, Phase::Placed { from: None, size: None });
        if placed {
            return false;
        }
        let keep = state.keep.clone();
        self.restyle(n, |s| *s = keep);
        true
    }

    /// Where the anchor is drawn, with each edge held to the window. None when
    /// it is gone, or hidden with an ancestor.
    fn anchor_box(&self, id: NodeId, window: Size) -> Option<Rect> {
        let n = self.resolve(id)?;
        if !self.is_shown(n) {
            return None;
        }
        Some(clamp_edges(self.drawn_bounds(id)?, window))
    }

    fn set_phase(&mut self, i: usize, phase: Phase) {
        if let Some(state) = self.open_overlays[i].anchor.as_mut() {
            state.phase = phase;
        }
    }

    /// Keeps the style of the placed overlay in node `n`, for when its anchor goes.
    fn keep_style(&mut self, i: usize, n: u32) {
        let style = (*self.nodes[n as usize].style).clone();
        if let Some(state) = self.open_overlays[i].anchor.as_mut() {
            state.keep = style;
        }
    }

    /// Gives the overlay no place: its insets are cleared, and its limits are
    /// those of the window, so that its own size shows.
    fn restyle_measure(&mut self, n: u32, state: &AnchorState, a: Rect, window: Size) {
        let limits = limits(state, a, window, None);
        self.restyle(n, |s| {
            s.inset.left = LengthPercentageAuto::Auto;
            s.inset.top = LengthPercentageAuto::Auto;
            set_limits(s, limits);
        });
    }

    /// Puts the overlay at its place, with the height its room allows.
    fn restyle_placed(&mut self, n: u32, state: &AnchorState, a: Rect, p: Place, window: Size) {
        let limits = limits(state, a, window, Some(p.room));
        self.restyle(n, |s| {
            s.position = Position::Absolute;
            s.inset.left = LengthPercentageAuto::Length(p.left);
            s.inset.top = LengthPercentageAuto::Length(p.top);
            set_limits(s, limits);
        });
    }

    /// The border-box size node `n` was laid out at, in logical pixels.
    fn laid_out_size(&self, n: u32) -> Size {
        let s = self.nodes[n as usize].layout.size;
        Size { w: s.width, h: s.height }
    }

    /// Changes the layout style of node `n`.
    fn restyle(&mut self, n: u32, f: impl FnOnce(&mut style::Style)) {
        self.set_style(self.id(n), f);
    }
}

/// The width and height limits of an overlay, and its minimum width.
#[derive(Clone, Copy)]
struct Limits {
    max_w: f32,
    max_h: f32,
    min_w: LengthPercentageAuto,
}

/// The limits for an overlay under `state`, with the window and the room its height may take (the window's height when None).
fn limits(state: &AnchorState, a: Rect, window: Size, room: Option<f32>) -> Limits {
    let cap_w = (window.w - 2. * EDGE).max(0.);
    let max_w = state.own.max_w.map_or(cap_w, |m| m.min(cap_w));
    let cap_h = room.unwrap_or(window.h).max(0.);
    let max_h = state.own.max_h.map_or(cap_h, |m| m.min(cap_h));
    let min_w = match state.own.min_w {
        _ if state.anchor.match_width => LengthPercentageAuto::Length(a.w.min(max_w)),
        LengthPercentageAuto::Length(own) => LengthPercentageAuto::Length(own.min(cap_w)),
        own => own,
    };
    Limits { max_w, max_h, min_w }
}

fn set_limits(s: &mut style::Style, l: Limits) {
    s.max_size.width = LengthPercentageAuto::Length(l.max_w);
    s.max_size.height = LengthPercentageAuto::Length(l.max_h);
    s.min_size.width = l.min_w;
}

/// The length a style value holds in pixels, or None when it is auto or a percentage.
fn length_of(d: LengthPercentageAuto) -> Option<f32> {
    if let LengthPercentageAuto::Length(v) = d { Some(v) } else { None }
}
