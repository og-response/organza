//! For renderers. Encoding nodes into per-layer GPU instances, patching them
//! in place, and the per-frame draw plan: a platform renderer reads these to
//! draw a page. An app that only builds and updates a tree does not need them.

use std::ops::Range;

use crate::color::Color;
use crate::geom::{Corners, Edges, Point, Rect};
use crate::glyph_memo::small_alphabet;
use crate::hash::{FastMap, FastSet};
use crate::image::{Fit, ImageFill, ImageId, fit};
use crate::layout::{ellipsis_run, ensure_lines, ensure_run};
use crate::pose::{Pose, Warp};
use crate::rich::{Rule, StyledSpan, bg_pieces, for_each_part, rule_pieces};
use crate::selection::SelectedRow;
use crate::shader::{self, Shader};
use crate::shadow::{Shadow, Slots, inset_instance, snap_width};
use crate::style;
use crate::text::{
    FontMetrics, GlyphKey, LineSpan, SUBPIXEL_VARIANTS, ShapedGlyph, ShapedRun, TextAlign, TextStyle, line_shift,
    usable_size,
};
use crate::tree::{Gradient, LayerKind, NO_TURN, NONE, Paint, Ring, Transform, Ui, turned};

mod letters;

pub use letters::Letter;
pub(crate) use letters::LetterPaint;
use letters::Letters;

/// The instances a text's room is counted in.
const SPARE_STEP: usize = 8;

/// An instance that draws nothing: a glyph with no size. A text keeps some as room.
const SPARE: Instance =
    Instance { rect: [0.; 4], data: [0.; 4], clip: NO_CLIP, color: 0, border_color: 0, border: 0., kind: KIND_GLYPH };

/// How long the text atlas waits before it starts over again, after a start
/// over that did not make room for everything.
const ATLAS_HOLD: std::time::Duration = std::time::Duration::from_secs(1);
/// The largest side of a mask that fits in the atlas of organza-macos and organza-desktop: 4096 pixels, less the one of padding.
const MAX_MASK_SIDE: u32 = 4095;

/// Where the lines of a text sit in their box, and whether they get rules.
/// Text inputs use [`Placement::plain`]: their lines start at the left and have no rules.
#[derive(Clone, Copy)]
pub(crate) struct Placement {
    pub align: TextAlign,
    /// The width of the box the lines sit in, in logical pixels.
    pub width: f32,
    /// Whether the style's underline and line-through apply.
    pub rules: bool,
}

impl Placement {
    /// The placement of a text node's lines: its alignment in its content box.
    pub(crate) fn of(style: &TextStyle, width: f32) -> Self {
        Placement { align: style.align, width, rules: true }
    }

    /// Lines at the box's left, with no rules.
    pub(crate) fn plain() -> Self {
        Placement { align: TextAlign::Left, width: 0., rules: false }
    }
}

/// A rounded rectangle with a fill and a border.
pub const KIND_QUAD: u32 = 0;
/// A glyph from the text atlas, tinted by `color`.
pub const KIND_GLYPH: u32 = 1;
/// A soft shadow of a box, blurred by `border`.
pub const KIND_SHADOW: u32 = 2;
/// A round-ended stroke: `rect` holds both ends, `data[0]` half its width.
pub const KIND_SEGMENT: u32 = 3;
/// A convex quadrilateral: `rect` holds two corners, `data` the other two.
pub const KIND_POLY4: u32 = 4;
/// A ring segment: `rect` holds centre, radius and half width; `data` the
/// start angle and sweep, clockwise from 12 o'clock.
pub const KIND_ARC: u32 = 5;
/// A linear gradient fill: `color` at the start, `border_color` at the end,
/// `border` the angle in radians, clockwise from 12 o'clock.
pub const KIND_GRADIENT: u32 = 6;
/// An image: `rect` is where it is drawn, `data` the part of it shown as UV
/// (u0, v0, u1, v1), `border` the corner radius, `color` white at the shown
/// opacity. The shader multiplies the sample by `color`. A `border` below zero is
/// the radius of a round hole in the middle of `rect`, times -1.
pub const KIND_IMAGE: u32 = 7;
/// An emoji: like [`KIND_GLYPH`], but drawn from the colour atlas with its own
/// colours. `color` is white at the alpha the text is shown with.
pub const KIND_COLOR_GLYPH: u32 = 8;
/// A shadow inside a box, on the padding box `rect`: `data` holds the offset
/// (x, y), the spread and the blur radius, and `border` the largest corner
/// radius. `border_color` holds the share of it that each corner has, from 0 to
/// 255: tl, tr, br, bl from the low byte.
pub const KIND_INSET_SHADOW: u32 = 9;
/// A glyph from the text atlas, filled with a part of a linear gradient: `color` is that of
/// the gradient where it enters the glyph's box, `border_color` where it leaves it, and
/// `border` its angle in radians, as in a [`KIND_GRADIENT`].
pub const KIND_GRADIENT_GLYPH: u32 = 10;
/// The blurred picture of what is behind a box: `data` holds the corner radii, `border` the
/// blur radius, and `color` is white at the shown opacity. It is drawn by a call of its own:
/// see [`DrawItem::blur`].
pub const KIND_BLUR: u32 = 11;
/// The last kind that the renderers' own shaders draw.
pub const LAST_KIND: u32 = KIND_BLUR;
/// The first half of a box that a shader of its own fills: `rect` is the box, `border` its corner radius, and `color`
/// and `border_color` are the first two colours of the fill, with straight alpha. `data` holds the time in seconds,
/// the pointer (x, y) from the corner of the box, and one number for two: its whole part is how near the pointer is,
/// from 0 to 255, and twice the rest is the opacity. The radius and the pointer are in the pixels of the box before
/// `border` of the second half scales it. It is drawn by a call of its own: see [`DrawItem::shader`].
pub const KIND_SHADER: u32 = 14;
/// The second half of a [`KIND_SHADER`], right after it: `rect` and `clip` are the same, `data` holds the numbers of
/// the fill, `color` and `border_color` its last two colours, and `border` how much a transform scales the box.
pub const KIND_SHADER_MORE: u32 = 15;

/// For how many frames what is not used is kept, in case it is used again.
const SPARE_FRAMES: u64 = 120;

/// The size in bytes to give a GPU buffer for `bytes` bytes of a layer's
/// instances, so that a layer which grows a little does not need a new one.
/// Up to 64 KiB it is a power of two. A bigger buffer has at most an eighth
/// to spare, since the layer may never grow and its room is memory too.
pub fn buffer_room(bytes: usize) -> usize {
    let whole = bytes.next_power_of_two();
    if whole <= 64 << 10 { whole } else { bytes.next_multiple_of(whole / 16) }
}

/// One quad, glyph or shadow. The layout matches the Metal shader's.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Instance {
    /// x, y, width, height in layer coordinates, logical pixels.
    pub rect: [f32; 4],
    /// Quads, shadows and gradients: corner radii (tl, tr, br, bl). Glyphs:
    /// the atlas rectangle in device pixels. Images: the UV rectangle shown.
    /// Inset shadows: offset x and y, spread and blur.
    pub data: [f32; 4],
    /// x0, y0, x1, y1 in layer coordinates: the instance is cut to it.
    /// [`NO_CLIP`] when no ancestor in the layer clips.
    pub clip: [f32; 4],
    /// Premultiplied RGBA8.
    pub color: u32,
    /// The second colour, premultiplied RGBA8: a quad's border colour, or the end colour of a gradient
    /// or a gradient glyph.
    /// Inset shadows: the share of `border` each corner has.
    pub border_color: u32,
    /// Quads: border width. Shadows and blurs: blur radius. Gradients and gradient glyphs: the angle.
    /// Images: the corner radius. Inset shadows: the largest corner radius.
    pub border: f32,
    /// What the instance draws: one of the `KIND_*` constants.
    pub kind: u32,
}

/// The clip that cuts nothing, for an instance with no clipping ancestor.
pub const NO_CLIP: [f32; 4] = [-1e7, -1e7, 1e7, 1e7];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cmd {
    /// `len` instances from `start`. `image` is set for a draw call of one image instance.
    Draw { start: u32, len: u32, image: Option<ImageId> },
    /// What is drawn so far is blurred, for the instance `at`, a [`KIND_BLUR`]. It comes
    /// before the own paint of the node, as the shadows of a box are not behind it.
    Blur { at: u32 },
    /// The draw call of the blurred picture: the instance `at`.
    Blurred { at: u32 },
    /// The draw call of a box that `shader` fills: the instance `at`, a [`KIND_SHADER`], and the one after it.
    Shaded { at: u32, shader: &'static Shader },
    /// A child layer. `clip` is the cut of the ancestors, in the parent layer's
    /// coordinates, and `cut` is the node's own padding box, if it clips. The
    /// root's transform moves `cut` but not `clip`. `opacity` is the product of
    /// the ancestors' opacities that are not fade groups, the root's excluded.
    Child { layer: u32, origin: Point, clip: Rect, cut: Option<Rect>, opacity: f32 },
    /// The start of the fade group `node`: its own paint and its children.
    /// `opacity` is the product of the ancestors' opacities that are not fade
    /// groups, above the node.
    FadeStart { node: u32, opacity: f32 },
    /// The end of a fade group, after its children.
    FadeEnd,
    /// The start of the own paint of `node`, whose border box is at `origin`:
    /// the plan turns it. `clip` is the cut of the ancestors, which stays upright,
    /// so the instances do not have it.
    TurnStart { node: u32, origin: Point, clip: Rect },
    /// The end of the own paint of a node that turns, before its children.
    TurnEnd,
}

/// One draw call: `len` instances of `layer` from `start`, scaled by `zoom`,
/// turned by `turn`, translated by `offset`, clipped to `clip` and `cut` and multiplied by
/// `opacity`. `zoom` is 1 and there is no `turn` unless a transform above the
/// layer scales or turns it. `image` is the image bound for the call: an image is drawn by a call of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawItem {
    /// The layer the instances are in.
    pub layer: u32,
    /// The index of the call's first instance in its layer.
    pub start: u32,
    /// How many instances the call draws.
    pub len: u32,
    /// Where the layer's origin lands in window coordinates, in logical pixels.
    pub offset: Point,
    /// The scale the layer is drawn at: 1 unless a transform above it scales.
    pub zoom: f32,
    /// The cosine and sine of the angle the layer is turned by about its
    /// origin, clockwise: `[1., 0.]` unless a transform above it turns.
    pub turn: [f32; 2],
    /// Where the layer lands in the window when it, or what it is in, has a [`crate::Pose`]. It stands in place of `offset`
    /// and `turn`, which then say nothing, and `zoom` is the least that a pixel of the layer is drawn as.
    pub warp: Option<Warp>,
    /// The window rectangle the call is cut to, in logical pixels.
    pub clip: Rect,
    /// A rectangle in the layer's coordinates that the call is cut to as
    /// well: the cut of a clipping node that is turned, so it lies askew in the window.
    pub cut: Option<Rect>,
    /// What the colours of the call's instances are multiplied by, from 0 to
    /// 1: the opacities that are not in the colours already. A call with 0 is
    /// not in the plan.
    pub opacity: f32,
    /// The image the call binds. An image is drawn by a call of its own.
    pub image: Option<ImageId>,
    /// The blur radius of a backdrop, in logical pixels of the window: the standard deviation of
    /// the Gaussian. Such calls come in pairs, both with the box of the blur as their `clip`.
    /// The first has a `len` of 0: there the renderer keeps what it has drawn so far inside of
    /// the clip, and blurs it. The second draws one [`KIND_BLUR`] with that picture. Between
    /// the two may be the shadows of the box, and nothing else.
    pub blur: Option<f32>,
    /// The shader that fills the box of the call, whose two instances are a [`KIND_SHADER`] and a
    /// [`KIND_SHADER_MORE`]. Both make one box: the renderer draws it once.
    pub shader: Option<&'static Shader>,
}

impl DrawItem {
    /// Whether the call is turned or has a cut that is, so that its shapes and
    /// cuts do not lie along the pixels.
    pub fn is_turned(&self) -> bool {
        self.turn != NO_TURN || self.cut.is_some() || self.warp.is_some()
    }

    /// Where the point `p` of the layer lands in window coordinates. A point behind the eye of a [`crate::Pose`] lands far off.
    pub fn to_window(&self, p: Point) -> Point {
        match &self.warp {
            Some(warp) => warp.map_near(p),
            None => place(self.offset, self.zoom, self.turn, p),
        }
    }
}

/// Where the point `p` of a layer with this place lands in window coordinates.
fn place(offset: Point, zoom: f32, turn: [f32; 2], p: Point) -> Point {
    let p = Point { x: zoom * p.x, y: zoom * p.y };
    let p = if turn == NO_TURN { p } else { turned(turn, p) };
    Point { x: offset.x + p.x, y: offset.y + p.y }
}

/// Where a layer is drawn, as a [`DrawItem`] says.
#[derive(Clone, Copy)]
struct Place {
    offset: Point,
    zoom: f32,
    turn: [f32; 2],
    warp: Option<Warp>,
    clip: Rect,
    cut: Option<Rect>,
}

impl Place {
    fn upright(&self) -> bool {
        self.turn == NO_TURN && self.cut.is_none() && self.warp.is_none()
    }

    fn to_window(self, p: Point) -> Point {
        match &self.warp {
            Some(warp) => warp.map_near(p),
            None => place(self.offset, self.zoom, self.turn, p),
        }
    }

    /// The point of the layer that lands on the window point `p`. The zoom is not 0, as such a layer is not drawn.
    fn to_layer(self, p: Point) -> Point {
        let [cos, sin] = self.turn;
        let p = turned([cos, -sin], Point { x: p.x - self.offset.x, y: p.y - self.offset.y });
        Point { x: p.x / self.zoom, y: p.y / self.zoom }
    }
}

/// The overlap of two cuts, either of which may be missing. A `b` that cuts nothing counts as missing.
fn join_cuts(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    let b = b.filter(|b| b.w < 1e7 || b.h < 1e7);
    match (a, b) {
        (Some(a), Some(b)) => Some(a.intersect(&b)),
        (a, b) => a.or(b),
    }
}

impl Ui {
    /// Lays out, patches and encodes what changed, and plans the draw
    /// calls. Call once per frame before drawing.
    pub fn prepare(&mut self) -> &[DrawItem] {
        self.frame += 1;
        self.requested = false;
        self.redraw = None;
        self.run_timers();
        // Before the animations, so that one that a view adds is called before its node is shown.
        self.redraw_views();
        self.run_timed();
        self.scroll_for_selection();
        self.layout();
        self.reveal_resized_focus();
        self.settle();
        self.step_transitions();
        self.step_shaders();
        self.blink();
        let dirty = std::mem::take(&mut self.paint_dirty);
        for &n in &dirty {
            self.nodes[n as usize].paint_queued = false;
            if self.nodes[n as usize].live {
                self.patch(n);
            }
        }
        self.paint_dirty = dirty;
        self.paint_dirty.clear();
        self.encode_pending();
        self.freed_instances = Vec::new();
        self.build_plan();
        self.shapes.collect(self.frame, SPARE_FRAMES);
        self.drop_old_spares();
        self.wants_frame =
            self.requested || self.transition_running() || self.timed_running() || self.views.is_queued();
        self.last_stats = std::mem::take(&mut self.work);
        &self.plan
    }

    /// Asks for a drawn frame at `at`, for what no change of the app brings about.
    pub(crate) fn redraw_at(&mut self, at: std::time::Instant) {
        self.redraw = Some(self.redraw.map_or(at, |r| r.min(at)));
    }

    /// Encodes the layers that need it. When a glyph or an icon mask found no
    /// room, the text atlas starts over and every live layer is encoded
    /// again, so nothing is left with a stale place. A start over that leaves
    /// something out is held for `ATLAS_HOLD`, and the frame asked for at the
    /// end of the hold does it.
    fn encode_pending(&mut self) {
        self.encode_changed_layers();
        if !self.text.out_of_room() && !self.atlas_owed {
            return;
        }
        if let Some(until) = self.atlas_hold.filter(|&until| self.now < until) {
            self.atlas_owed = true;
            self.redraw_at(until);
            return;
        }
        self.atlas_owed = false;
        self.text.start_over();
        self.glyph_memo.clear();
        self.icon_masks.clear();
        self.mark_all_for_encode();
        self.encode_changed_layers();
        let still_out_of_room = self.text.out_of_room();
        self.atlas_hold = still_out_of_room.then(|| self.now + ATLAS_HOLD);
    }

    /// Frees the second buffers of each layer that no encode used for a
    /// while. A window that animates one thing never rests, so no trim comes
    /// for the layers around it. Looks only now and then, as it visits every layer.
    fn drop_old_spares(&mut self) {
        if !self.frame.is_multiple_of(SPARE_FRAMES / 2) {
            return;
        }
        for layer in &mut self.layers {
            if layer.live && self.frame - layer.spare_frame > SPARE_FRAMES {
                layer.spare = Vec::new();
                layer.spare_cmds = Vec::new();
            }
        }
    }

    /// Encodes every live layer that needs it.
    fn encode_changed_layers(&mut self) {
        for l in 0..self.layers.len() as u32 {
            let layer = &self.layers[l as usize];
            if layer.live && layer.needs_encode && layer.root != NONE {
                self.encode_layer(l);
            }
        }
    }

    /// Marks every live layer to be encoded again.
    pub(crate) fn mark_all_for_encode(&mut self) {
        for layer in self.layers.iter_mut().filter(|l| l.live) {
            layer.mark_whole();
        }
    }

    /// Moves the running transitions to the current time. Each one queues a
    /// patch, or an encode when its opacity moves over children in its layer.
    /// One that has ended drops its start paint. An enter waits, and wants no
    /// frame, until its node is drawn: then its clock starts.
    fn step_transitions(&mut self) {
        let running = std::mem::take(&mut self.animating);
        for n in running {
            let node = &self.nodes[n as usize];
            let Some(anim) = node.rare.anim.as_deref().filter(|_| node.live) else { continue };
            let done = self.reduced || anim.finished(self.now);
            if anim.start.is_none() && !done {
                if !self.is_drawn(n) {
                    self.animating.push(n);
                    continue;
                }
                let now = self.now;
                self.nodes[n as usize].rare.anim.as_deref_mut().unwrap().start = Some(now);
            }
            let node = &self.nodes[n as usize];
            let anim = node.rare.anim.as_deref().unwrap();
            // A spring that still carries opacity speed moves it, even where it starts and ends alike.
            let opacity_changed = anim.from.opacity != self.target_paint(n).opacity || anim.velocity.opacity != 0.;
            if done {
                self.nodes[n as usize].rare.anim = None;
            } else {
                self.animating.push(n);
            }
            self.queue_paint_change(n, opacity_changed);
        }
    }

    /// Whether a transition moves a node now. An enter that waits to be drawn does not.
    fn transition_running(&self) -> bool {
        self.animating.iter().any(|&n| self.nodes[n as usize].rare.anim.as_deref().is_some_and(|a| a.start.is_some()))
    }

    /// Whether the node is drawn: neither it nor an ancestor is `display: none`,
    /// and no ancestor shows opacity 0 or a scale that hides it. The node's own
    /// opacity and scale do not count, as an enter often starts from them. A
    /// node scrolled out of view is drawn.
    pub(crate) fn is_drawn(&self, n: u32) -> bool {
        let mut at = n;
        while at != NONE {
            let node = &self.nodes[at as usize];
            if node.style.display == style::Display::None {
                return false;
            }
            if at != n {
                let shown = self.shown_paint(at);
                if shown.opacity == 0. || !shown.transform.is_drawable() {
                    return false;
                }
            }
            at = node.parent;
        }
        true
    }

    /// The draw calls of the last [`Ui::prepare`], in drawing order.
    pub fn plan(&self) -> &[DrawItem] {
        &self.plan
    }

    /// The colour of the plan's backdrop, premultiplied RGBA8 as
    /// [`Instance::color`], when it has one for a target of `width` by
    /// `height` device pixels: the first instance of the first call is an
    /// opaque, square, borderless quad over every pixel, drawn as it is. A
    /// renderer may clear to that colour and start at the next instance; the
    /// pixels are the same, and none is shaded twice.
    pub fn backdrop(&self, width: usize, height: usize) -> Option<u32> {
        let item = self.plan.first()?;
        if item.image.is_some() || item.opacity != 1. || item.zoom != 1. || item.is_turned() || item.len == 0 {
            return None;
        }
        let instance = self.layer_instances(item.layer).0.get(item.start as usize)?;
        let (tw, th) = (width as f32 / self.scale(), height as f32 / self.scale());
        let (dx, dy) = (item.offset.x, item.offset.y);
        let covers = |[x0, y0, x1, y1]: [f32; 4]| x0 <= 0. && y0 <= 0. && x1 >= tw && y1 >= th;
        let [x, y, w, h] = instance.rect;
        let [cx0, cy0, cx1, cy1] = instance.clip;
        let clip = item.clip;
        let usable = instance.kind == KIND_QUAD
            && instance.color >> 24 == 0xff
            && instance.data == [0.; 4]
            && instance.border <= 0.
            && covers([x + dx, y + dy, x + w + dx, y + h + dy])
            && covers([cx0 + dx, cy0 + dy, cx1 + dx, cy1 + dy])
            && covers([clip.x, clip.y, clip.x + clip.w, clip.y + clip.h]);
        usable.then_some(instance.color)
    }

    /// A layer's instances and a version that changes whenever they do.
    /// Panics when `layer` is not below [`Ui::layer_slots`].
    pub fn layer_instances(&self, layer: u32) -> (&[Instance], u64) {
        let l = &self.layers[layer as usize];
        (&l.instances, l.version)
    }

    /// The ranges of instance indices of `layer` that may differ from what
    /// they were at version `since`. The ranges are sorted, disjoint, not
    /// empty and inside the current instances. An instance outside every
    /// range is what it was at `since`, at the same index. No ranges means
    /// nothing changed. `None` means unknown: copy every instance. That is
    /// the answer for a `since` newer than the current version, or older
    /// than what is kept, such as 0 for a buffer that was never written.
    /// Panics when `layer` is not below [`Ui::layer_slots`].
    pub fn layer_changes(&self, layer: u32, since: u64) -> Option<Vec<Range<u32>>> {
        let l = &self.layers[layer as usize];
        if since > l.version {
            return None;
        }
        l.changes.since(since, l.instances.len() as u32)
    }

    /// [`Ui::layer_changes`] into `ranges`, whose memory is used again, for a
    /// renderer that asks in every frame. What `ranges` held is gone. False,
    /// with no ranges, stands for `None`.
    /// Panics when `layer` is not below [`Ui::layer_slots`].
    pub fn layer_changes_into(&self, layer: u32, since: u64, ranges: &mut Vec<Range<u32>>) -> bool {
        let l = &self.layers[layer as usize];
        if since > l.version {
            ranges.clear();
            return false;
        }
        l.changes.since_into(since, l.instances.len() as u32, ranges)
    }

    /// The number of layer slots, live or freed. Every layer index is below it. See [`Ui::layer_live`].
    pub fn layer_slots(&self) -> usize {
        self.layers.len()
    }

    /// Whether `layer` is in use. A removed layer has no instances.
    /// Panics when `layer` is not below [`Ui::layer_slots`].
    pub fn layer_live(&self, layer: u32) -> bool {
        self.layers[layer as usize].live
    }

    pub(crate) fn queue_paint(&mut self, n: u32) {
        self.wants_frame = true;
        let node = &mut self.nodes[n as usize];
        if !node.paint_queued {
            node.paint_queued = true;
            let tints = node.tints;
            self.paint_dirty.push(n);
            if tints {
                self.queue_tinted(n);
            }
        }
    }

    /// Re-emits one node's own instances in place, or falls back to
    /// encoding its layer when their number changes.
    fn patch(&mut self, n: u32) {
        let l = self.nodes[n as usize].layer;
        let layer = &self.layers[l as usize];
        if layer.needs_encode || self.nodes[n as usize].inst_epoch != layer.epoch {
            // The paint is not written here, so the node is emitted again by the
            // encode that is due, and a copy of its subtree must not keep the old one.
            if layer.needs_encode {
                self.touch(n);
            }
            return;
        }
        if self.rotates(n) && !self.nodes[n as usize].turns {
            // Its own paint needs draw calls of its own. It keeps them at the angle 0, until
            // something else encodes it, so an angle that comes and goes encodes nothing.
            self.touch(n);
            self.mark_partial(l);
            return;
        }
        let origin = self.origin_in_layer(n);
        let opacity = self.inherited_opacity(n);
        // The clip comes from ancestors, so it is the one that the node was encoded with.
        let node = &self.nodes[n as usize];
        let clip = if node.turns { NO_CLIP } else { node.drawn_clip };
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        self.emit_own(n, origin, opacity, clip, &mut scratch);
        let node = &self.nodes[n as usize];
        let (start, len) = (node.inst_start as usize, node.inst_len as usize);
        // The draw calls of a layer are kept by position, and an image is a
        // draw call of its own. So the instances are copied in place only when
        // each one keeps its kind; otherwise the layer is encoded again.
        let same_kinds = scratch.len() == len
            && self.layers[l as usize].instances[start..start + len]
                .iter()
                .zip(&scratch)
                .all(|(a, b)| a.kind == b.kind);
        if same_kinds {
            let layer = &mut self.layers[l as usize];
            if layer.instances[start..start + len] != scratch[..] {
                layer.instances[start..start + len].copy_from_slice(&scratch);
                layer.version += 1;
                layer.changes.add(layer.version, start as u32..(start + len) as u32);
            }
            self.work.patches += 1;
        } else {
            self.touch(n);
            self.mark_partial(l);
        }
        self.scratch = scratch;
    }

    /// The node's border-box origin in its layer's coordinates.
    pub(crate) fn origin_in_layer(&self, n: u32) -> Point {
        self.origin_below(n, self.nodes[n as usize].layer)
    }

    /// The origin of `n` below the root of `layer`. The locations are added
    /// from the root down, as the encoder adds them, so both give the same
    /// bits: float addition is not associative.
    fn origin_below(&self, n: u32, layer: u32) -> Point {
        let node = &self.nodes[n as usize];
        if node.own_layer == layer || node.parent == NONE {
            return self.layers[layer as usize].origin();
        }
        let above = self.origin_below(node.parent, layer);
        Point { x: above.x + node.layout.location.x, y: above.y + node.layout.location.y }
    }

    /// The opacity the encoder gives node `n`: the product of the opacities
    /// of its ancestors in its layer that are not fade groups. A fade group's
    /// children start at 1, since the plan multiplies in the group's opacity.
    /// A fade group's own paint is encoded at 1 as well: see `paint_alpha`.
    /// The root of a layer that does not draw its root starts its children at
    /// 1 too, as the plan multiplies in its opacity. The product is taken from
    /// the root down, as the encoder takes it, so both give the same bits.
    fn inherited_opacity(&self, n: u32) -> f32 {
        let node = &self.nodes[n as usize];
        let parent = node.parent;
        if parent == NONE || self.nodes[parent as usize].layer != node.layer {
            return 1.;
        }
        let p = &self.nodes[parent as usize];
        if p.fades { 1. } else { self.inherited_opacity(parent) * self.shown_paint(parent).opacity }
    }

    /// Encodes layer `l`. A whole encode emits every node into the layer's own
    /// buffer. A partial one (asked for with [`Ui::mark_partial`]) keeps the
    /// layer's epoch and copies each subtree that no change reached, from the
    /// instances of the last encode: it writes into the layer's spare buffer,
    /// and the two swap.
    fn encode_layer(&mut self, l: u32) {
        let mut dirty = std::mem::take(&mut self.layers[l as usize].dirty);
        // Writing in place costs more an instance than walking the layer, so it pays only while the dirty subtrees hold a quarter or less of it. A tiny layer counts as 32.
        let room = self.layers[l as usize].instances.len().max(32);
        let in_place = self.layers[l as usize].partial && self.dirty_work(&dirty, room / 4) <= room / 4 && {
            // A removed node keeps its parent, and its slot may now hold a node of another layer.
            dirty.retain(|&d| {
                let node = &self.nodes[d as usize];
                node.live && (node.layer == l || node.own_layer == l)
            });
            self.write_in_place(l, &dirty)
        };
        dirty.clear();
        self.layers[l as usize].dirty = dirty;
        if in_place {
            return;
        }
        let partial = self.layers[l as usize].partial;
        if !partial {
            self.layers[l as usize].epoch = self.layers[l as usize].epoch.wrapping_add(1);
        }
        let epoch = self.layers[l as usize].epoch;
        // A new layer is encoded into the list a freed one left, which has grown already.
        let reused =
            !partial && self.layers[l as usize].instances.capacity() == 0 && self.freed_instances.capacity() > 0;
        let (out, old) = if partial {
            let mut spare = std::mem::take(&mut self.layers[l as usize].spare);
            spare.clear();
            (spare, std::mem::take(&mut self.layers[l as usize].instances))
        } else {
            let list = if reused { &mut self.freed_instances } else { &mut self.layers[l as usize].instances };
            let mut out = std::mem::take(list);
            out.clear();
            (out, Vec::new())
        };
        let old_cmds = std::mem::take(&mut self.layers[l as usize].cmds);
        let mut cmds = std::mem::take(&mut self.layers[l as usize].spare_cmds);
        cmds.clear();
        let root = self.layers[l as usize].root;
        let mut changed = std::mem::take(&mut self.encode_changed);
        changed.clear();
        let mut enc = Encoding { old: &old, partial, epoch, out, cmds, seg: 0, copied: 0, changed };
        if self.layers[l as usize].kind == LayerKind::Root {
            self.encode_node(root, Point::default(), 1., NO_CLIP, true, &mut enc);
        } else {
            // The plan multiplies in the root's opacity, so the children start at 1.
            let order = self.drawn_order(root);
            for k in 0..self.nodes[root as usize].children.len() {
                let c = order.as_ref().map_or_else(|| self.nodes[root as usize].children[k], |order| order[k]);
                let loc = self.nodes[c as usize].layout.location;
                let above = self.layers[l as usize].origin();
                let origin = Point { x: above.x + loc.x, y: above.y + loc.y };
                self.encode_node(c, origin, 1., NO_CLIP, false, &mut enc);
            }
        }
        let Encoding { mut out, mut cmds, mut seg, copied, changed, .. } = enc;
        if reused && out.len() < out.capacity() / 2 {
            let own = out.to_vec();
            self.freed_instances = std::mem::replace(&mut out, own);
        }
        flush(&mut cmds, &mut seg, out.len());
        self.work.layers_encoded += 1;
        self.work.instances_encoded += out.len() as u32 - copied;
        self.work.instances_copied += copied;
        // A partial encode that wrote the same instances in the same draw calls
        // keeps its version. It compares only what it wrote or moved.
        let same = partial
            && out.len() == old.len()
            && cmds == old_cmds
            && changed.iter().all(|r| out[r.start as usize..r.end as usize] == old[r.start as usize..r.end as usize]);
        let layer = &mut self.layers[l as usize];
        layer.instances = out;
        layer.cmds = cmds;
        layer.spare_cmds = old_cmds;
        if !same {
            layer.version += 1;
        }
        if partial {
            if !same {
                for range in &changed {
                    layer.changes.add(layer.version, range.clone());
                }
            }
            layer.spare = old;
            layer.spare.clear();
        } else {
            layer.changes.reset(layer.version);
        }
        if partial || layer.spare.capacity() == 0 {
            layer.spare_frame = self.frame;
        }
        layer.needs_encode = false;
        layer.partial = false;
        self.encode_changed = changed;
    }

    /// The instances to write for the dirty nodes, each counted once: the
    /// subtree of one that has no dirty child or has moved, and only the own
    /// instances of one that has a dirty child and changed its size. It stops
    /// counting once the work passes `limit`.
    fn dirty_work(&mut self, dirty: &[u32], limit: usize) -> usize {
        let job = &mut self.in_place_job;
        job.stamp += 2;
        let (dirty_mark, counted) = (job.stamp, job.stamp + 1);
        let mut marks = std::mem::take(&mut job.marks);
        marks.resize(self.nodes.len(), 0);
        for &d in dirty {
            marks[d as usize] = dirty_mark;
        }
        let mut work = 0;
        for &d in dirty {
            if std::mem::replace(&mut marks[d as usize], counted) == counted {
                continue;
            }
            let node = &self.nodes[d as usize];
            let mut len = node.sub_len;
            if node.children.iter().any(|&c| marks[c as usize] >= dirty_mark) {
                // It only changed its size when its drawn origin is where its parent's drawn origin and its location put it.
                let above = self
                    .nodes
                    .get(node.parent as usize)
                    .filter(|p| p.layer == node.layer)
                    .map_or_else(|| self.layers[node.layer as usize].origin(), |p| p.drawn_origin);
                if node.drawn_origin
                    == (Point { x: above.x + node.layout.location.x, y: above.y + node.layout.location.y })
                {
                    len = node.inst_len;
                }
            }
            work += len as usize;
            if work > limit {
                break;
            }
        }
        self.in_place_job.marks = marks;
        work
    }

    /// Writes the touched subtrees of layer `l` at their own places, when
    /// each keeps its number of instances and has no image, fade group or
    /// layer of its own. Nothing is written unless all of them can be. Returns
    /// whether it wrote them.
    fn write_in_place(&mut self, l: u32, dirty: &[u32]) -> bool {
        let layer = &self.layers[l as usize];
        let (epoch, root, emits_root) = (layer.epoch, layer.root, layer.kind == LayerKind::Root);
        // The cheap tests of every dirty node come first, so nothing is emitted for a layer that cannot be written in place.
        let fits = dirty
            .iter()
            .all(|&d| self.nodes[d as usize].layer == l && self.can_rewrite(d, epoch, d == root && emits_root));
        if !fits {
            return false;
        }
        let mut job = std::mem::take(&mut self.in_place_job);
        job.clear(epoch);
        let mut written = true;
        for &d in dirty {
            if job.covered.contains(&d) {
                continue;
            }
            let (origin, clip) = self.drawn_frame(d, l, &mut job.frames);
            let opacity = self.inherited_opacity(d);
            if !self.in_place(d, origin, opacity, clip, d == root, &mut job) {
                written = false;
                break;
            }
        }
        if written {
            self.commit_in_place(l, &job, dirty);
        }
        self.in_place_job = job;
        written
    }

    /// Stores the pieces and drawn places of a job, bumps the layer's version
    /// when an instance changed, and clears the marks the job covered.
    fn commit_in_place(&mut self, l: u32, job: &InPlace, dirty: &[u32]) {
        let mut written = 0;
        let layer = &mut self.layers[l as usize];
        let mut bumped = false;
        for (start, range) in &job.pieces {
            let piece = &job.buf[range.start as usize..range.end as usize];
            let at = *start as usize..*start as usize + piece.len();
            written += piece.len() as u32;
            if layer.instances[at.clone()] != *piece {
                if !bumped {
                    layer.version += 1;
                    bumped = true;
                }
                layer.instances[at.clone()].copy_from_slice(piece);
                layer.changes.add(layer.version, at.start as u32..at.end as u32);
            }
        }
        layer.needs_encode = false;
        layer.partial = false;
        self.work.layers_encoded += 1;
        self.work.instances_encoded += written;
        for &(n, origin, opacity, clip) in &job.updates {
            let node = &mut self.nodes[n as usize];
            node.drawn_origin = origin;
            node.drawn_opacity = opacity;
            node.drawn_clip = clip;
            node.touched = false;
        }
        for &d in dirty {
            self.clear_marks_above(d, l);
        }
    }

    /// Adds the subtree of `n` to `job`, emitted at `origin`, `opacity` and
    /// `clip` in the place it has. Returns false when its instances do not
    /// fit there. Children that can be copied are left where they are.
    fn in_place(
        &mut self,
        n: u32,
        origin: Point,
        opacity: f32,
        clip: [f32; 4],
        is_layer_root: bool,
        job: &mut InPlace,
    ) -> bool {
        let epoch = job.epoch;
        if !self.can_rewrite(n, epoch, is_layer_root) || !self.children_fit(n, epoch) {
            return false;
        }
        let node = &self.nodes[n as usize];
        let (start, inst_len) = (node.inst_start, node.inst_len);
        let from = job.buf.len();
        let apart = self.emit_own(n, origin, opacity, clip, &mut job.buf);
        if apart.any() || job.buf.len() - from != inst_len as usize {
            job.buf.truncate(from);
            return false;
        }
        job.pieces.push((start, from as u32..job.buf.len() as u32));
        let below = self.paint_alpha(n, opacity, self.shown_paint(n).opacity);
        let node = &self.nodes[n as usize];
        let cut = node.clips().then(|| node.padding_box(origin));
        let child_clip = cut.map_or(clip, |cut| intersect(clip, clip_of(cut)));
        for k in 0..self.nodes[n as usize].children.len() {
            let c = self.nodes[n as usize].children[k];
            let child = &self.nodes[c as usize];
            if child.style.display == style::Display::None || job.covered.contains(&c) {
                continue;
            }
            let loc = child.layout.location;
            let child_origin = Point { x: origin.x + loc.x, y: origin.y + loc.y };
            if !self.can_copy(c, child_origin, below, child_clip, epoch)
                && !self.in_place(c, child_origin, below, child_clip, false, job)
            {
                return false;
            }
        }
        job.covered.insert(n);
        job.updates.push((n, origin, opacity, clip));
        true
    }

    /// Whether `n` can be written in place: it is shown, it was emitted in
    /// `epoch`, and its subtree is plain. The layer's root may own its layer.
    fn can_rewrite(&self, n: u32, epoch: u32, is_layer_root: bool) -> bool {
        let node = &self.nodes[n as usize];
        node.style.display != style::Display::None
            && node.inst_epoch == epoch
            && node.copyable
            && !node.fades
            && !self.rotates(n)
            && (node.own_layer == NONE || is_layer_root)
    }

    /// Whether the shown children of `n` take exactly the instances `n` had.
    /// A child that was added or removed changes the length, so it has none.
    fn children_fit(&self, n: u32, epoch: u32) -> bool {
        let node = &self.nodes[n as usize];
        let mut len = 0;
        for &c in &node.children {
            let child = &self.nodes[c as usize];
            if child.style.display == style::Display::None {
                if child.inst_epoch != 0 {
                    return false;
                }
                continue;
            }
            if child.inst_epoch != epoch {
                return false;
            }
            len += child.sub_len;
        }
        len == node.sub_len - node.inst_len
    }

    /// The origin of `n` in layer `l`, and the clip its own instances get from
    /// its ancestors. The origins are added and the cuts taken from the root
    /// down, as the encoder does, so the bits agree. `frames` keeps the answers
    /// for the ancestors, so nodes that share them walk only once.
    fn drawn_frame(&self, n: u32, l: u32, frames: &mut FastMap<u32, (Point, [f32; 4])>) -> (Point, [f32; 4]) {
        let layer = &self.layers[l as usize];
        let parent = self.nodes[n as usize].parent;
        if n == layer.root || parent == NONE {
            return (layer.origin(), NO_CLIP);
        }
        if let Some(&frame) = frames.get(&n) {
            return frame;
        }
        let (above, clip) = self.drawn_frame(parent, l, frames);
        let loc = self.nodes[n as usize].layout.location;
        let origin = Point { x: above.x + loc.x, y: above.y + loc.y };
        // A layer that is not a root layer gives its children no cut of its own root.
        let frame = if parent == layer.root && layer.kind != LayerKind::Root {
            (origin, NO_CLIP)
        } else {
            let node = &self.nodes[parent as usize];
            (origin, if node.clips() { intersect(clip, clip_of(node.padding_box(above))) } else { clip })
        };
        frames.insert(n, frame);
        frame
    }

    /// Emits the subtree of `n` at `origin`, `opacity` and `clip` into `enc`,
    /// or copies it when `enc` is partial and nothing in it changed.
    fn encode_node(
        &mut self,
        n: u32,
        origin: Point,
        opacity: f32,
        clip: [f32; 4],
        is_layer_root: bool,
        enc: &mut Encoding,
    ) {
        if self.nodes[n as usize].style.display == style::Display::None {
            self.nodes[n as usize].touched = false;
            self.forget_emitted(n);
            return;
        }
        if enc.partial && !is_layer_root && self.can_copy(n, origin, opacity, clip, enc.epoch) {
            self.copy_subtree(n, enc);
            return;
        }
        let shown = self.shown_paint(n).opacity;
        self.dissolve_at_rest(n, opacity, shown);
        let group = self.nodes[n as usize].fades;
        if group {
            flush(&mut enc.cmds, &mut enc.seg, enc.out.len());
            enc.cmds.push(Cmd::FadeStart { node: n, opacity });
        }
        let turns = self.rotates(n);
        self.nodes[n as usize].turns = turns;
        if turns {
            flush(&mut enc.cmds, &mut enc.seg, enc.out.len());
            enc.cmds.push(Cmd::TurnStart { node: n, origin, clip: array_rect(clip) });
        }
        let start = enc.out.len() as u32;
        let apart = self.emit_own(n, origin, opacity, if turns { NO_CLIP } else { clip }, &mut enc.out);
        enc.wrote(start..enc.out.len() as u32);
        if let Some(at) = apart.blur {
            isolate_blur(&mut enc.cmds, &mut enc.seg, start as usize, at);
        }
        if let Some((at, image)) = apart.image {
            isolate_image(&mut enc.cmds, &mut enc.seg, at, image);
        }
        if let Some((at, shader)) = apart.shader {
            flush(&mut enc.cmds, &mut enc.seg, at);
            enc.cmds.push(Cmd::Shaded { at: at as u32, shader });
            enc.seg = at as u32 + 2;
        }
        if turns {
            flush(&mut enc.cmds, &mut enc.seg, enc.out.len());
            enc.cmds.push(Cmd::TurnEnd);
        }
        let node = &mut self.nodes[n as usize];
        node.inst_start = start;
        node.inst_len = enc.out.len() as u32 - start;
        node.inst_epoch = enc.epoch;
        node.touched = false;
        node.drawn_origin = origin;
        node.drawn_opacity = opacity;
        node.drawn_clip = clip;
        let cut = node.clips().then(|| node.padding_box(origin));
        if node.own_layer != NONE && !is_layer_root {
            let own = node.own_layer;
            node.copyable = false;
            node.sub_len = enc.out.len() as u32 - start;
            flush(&mut enc.cmds, &mut enc.seg, enc.out.len());
            enc.cmds.push(Cmd::Child { layer: own, origin, clip: array_rect(clip), cut, opacity });
            return;
        }
        let children_copyable = self.encode_children(n, origin, opacity, clip, cut, enc);
        if group {
            flush(&mut enc.cmds, &mut enc.seg, enc.out.len());
            enc.cmds.push(Cmd::FadeEnd);
        }
        let node = &mut self.nodes[n as usize];
        node.copyable = !apart.any() && !node.fades && !turns && children_copyable;
        node.sub_len = enc.out.len() as u32 - start;
    }

    /// Whether the paint of `n`, or what a transition of it starts from, is
    /// rotated or stands in depth. The states keep the rotation of the base paint, and may have a pose of their own.
    pub(crate) fn rotates(&self, n: u32) -> bool {
        let node = &self.nodes[n as usize];
        let turned = |paint: &Paint| paint.transform.rotate != 0. || !paint.pose.is_flat();
        let states = [&node.rare.hover, &node.rare.active].into_iter().flatten();
        turned(&node.paint)
            || node.rare.anim.as_deref().is_some_and(|a| turned(&a.from))
            || states.into_iter().any(|state| !state.paint.pose.is_flat())
    }

    /// A fade group at rest stops being one. At rest means that no transition
    /// runs on it and that its opacity and the one above it are 1. It would be
    /// encoded at 1 either way, so the bits do not change.
    fn dissolve_at_rest(&mut self, n: u32, opacity: f32, shown: f32) {
        let node = &mut self.nodes[n as usize];
        if node.fades && opacity == 1. && shown == 1. && node.rare.anim.is_none() {
            node.fades = false;
        }
    }

    /// Encodes the children of `n` in the order they are drawn in. When `n` is a fade group they are
    /// encoded at 1, as its own paint is. Otherwise they fade with `n`'s
    /// opacity, which is baked in. Returns whether every child can be copied.
    fn encode_children(
        &mut self,
        n: u32,
        origin: Point,
        opacity: f32,
        clip: [f32; 4],
        cut: Option<Rect>,
        enc: &mut Encoding,
    ) -> bool {
        let below = self.paint_alpha(n, opacity, self.shown_paint(n).opacity);
        let child_clip = cut.map_or(clip, |cut| intersect(clip, clip_of(cut)));
        let mut copyable = true;
        let order = self.drawn_order(n);
        for k in 0..self.nodes[n as usize].children.len() {
            let c = order.as_ref().map_or_else(|| self.nodes[n as usize].children[k], |order| order[k]);
            let loc = self.nodes[c as usize].layout.location;
            let origin = Point { x: origin.x + loc.x, y: origin.y + loc.y };
            self.encode_node(c, origin, below, child_clip, false, enc);
            let child = &self.nodes[c as usize];
            copyable &= child.style.display == style::Display::None || child.copyable;
        }
        copyable
    }

    /// Whether the subtree of `n` can be copied: none of it was touched, it
    /// was emitted in the layer's current epoch, and it is drawn with the same
    /// origin, opacity and clip, bit for bit.
    fn can_copy(&self, n: u32, origin: Point, opacity: f32, clip: [f32; 4], epoch: u32) -> bool {
        let node = &self.nodes[n as usize];
        !node.touched
            && node.copyable
            && node.inst_epoch == epoch
            && node.drawn_origin.x.to_bits() == origin.x.to_bits()
            && node.drawn_origin.y.to_bits() == origin.y.to_bits()
            && node.drawn_opacity.to_bits() == opacity.to_bits()
            && node.drawn_clip.map(f32::to_bits) == clip.map(f32::to_bits)
    }

    /// Clears the epoch of a hidden subtree. Its instances leave the layer's
    /// buffer, so no later partial encode may copy them from it.
    fn forget_emitted(&mut self, n: u32) {
        let node = &mut self.nodes[n as usize];
        if node.inst_epoch == 0 {
            return;
        }
        node.inst_epoch = 0;
        for k in 0..node.children.len() {
            let c = self.nodes[n as usize].children[k];
            self.forget_emitted(c);
        }
    }

    /// Copies the instances of the subtree of `n` from the last encode, and
    /// moves the starts of its nodes to where the copy lands.
    fn copy_subtree(&mut self, n: u32, enc: &mut Encoding) {
        let node = &self.nodes[n as usize];
        let (from, len) = (node.inst_start, node.sub_len);
        let to = enc.out.len() as u32;
        enc.out.extend_from_slice(&enc.old[from as usize..(from + len) as usize]);
        enc.copied += len;
        let delta = to.wrapping_sub(from);
        if delta != 0 {
            self.shift_starts(n, delta);
            enc.wrote(to..to + len);
        }
    }

    /// Adds `delta` to the start of every shown node in the subtree of `n`.
    fn shift_starts(&mut self, n: u32, delta: u32) {
        let node = &mut self.nodes[n as usize];
        node.inst_start = node.inst_start.wrapping_add(delta);
        for k in 0..node.children.len() {
            let c = self.nodes[n as usize].children[k];
            if self.nodes[c as usize].style.display != style::Display::None {
                self.shift_starts(c, delta);
            }
        }
    }

    /// `v` rounded to a device pixel.
    pub(crate) fn snap_to_device(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    /// The box at `origin` of `size`, with both edges snapped to device pixels.
    fn snapped_box(&self, origin: Point, size: style::Size<f32>) -> Rect {
        let x0 = self.snap_to_device(origin.x);
        let y0 = self.snap_to_device(origin.y);
        Rect::new(
            x0,
            y0,
            self.snap_to_device(origin.x + size.width) - x0,
            self.snap_to_device(origin.y + size.height) - y0,
        )
    }

    /// The node's own shadow, gradient, quads and glyphs, moved by its
    /// transform, but not turned by it: the plan does that. Returns the instances that need draw calls of their own.
    fn emit_own(&mut self, n: u32, origin: Point, opacity: f32, clip: [f32; 4], out: &mut Vec<Instance>) -> Apart {
        if !self.shown_paint(n).transform.is_drawable() {
            return Apart::default();
        }
        let start = out.len();
        let mut apart = self.emit_drawing(n, origin, opacity, clip, out);
        let shown = self.shown_paint(n);
        // The plan does all of the transform of a node that stands in depth.
        if !shown.transform.is_identity() && shown.pose.is_flat() {
            let node = &self.nodes[n as usize];
            let size = node.layout.size;
            let centre = Point { x: origin.x + size.width / 2., y: origin.y + size.height / 2. };
            for inst in out[start..].iter_mut().filter(|i| !is_spare(i)) {
                transform_instance(inst, centre, shown.transform, self.scale);
            }
            if let Some((_, edge)) = &mut apart.edge {
                let (at, scale) =
                    (shown.transform.moved(centre, Point { x: edge.x, y: edge.y }), shown.transform.scale);
                *edge = Rect::new(at.x, at.y, edge.w * scale, edge.h * scale);
            }
        }
        if let Some((at, edge)) = apart.edge {
            out[at].clip = intersect(out[at].clip, clip_of(edge));
        }
        apart
    }

    /// The alpha the paint of `n` and its children are encoded at, given the
    /// product `above` of its ancestors' opacities and its own `shown` opacity.
    /// A fade group is encoded at 1: the plan multiplies its opacity in.
    fn paint_alpha(&self, n: u32, above: f32, shown: f32) -> f32 {
        if self.nodes[n as usize].fades { 1. } else { above * shown }
    }

    fn emit_drawing(&mut self, n: u32, origin: Point, opacity: f32, clip: [f32; 4], out: &mut Vec<Instance>) -> Apart {
        // A field's instances all carry its box as their clip.
        let is_field = self.host_of_field(n).is_some();
        let clip = if is_field { self.box_clip(n, origin, clip) } else { clip };
        let shown = self.shown_paint(n);
        let alpha = self.paint_alpha(n, opacity, shown.opacity);
        let apart = if self.native_glass && self.glass_of(n).is_some() {
            self.emit_box(n, &crate::glass::over_glass(&shown), origin, alpha, clip, out)
        } else {
            self.emit_box(n, &shown, origin, alpha, clip, out)
        };
        if alpha > 0.
            && let Some(painter) = self.nodes[n as usize].rare.painter.clone()
        {
            let size = self.nodes[n as usize].layout.size;
            let size = crate::geom::Size { w: size.width, h: size.height };
            painter(&mut crate::canvas::Canvas { size, origin, clip, alpha, out });
        }
        if self.nodes[n as usize].text.is_some() && alpha > 0. {
            if is_field {
                self.emit_field(n, origin, alpha, clip, out);
            } else {
                // The glyphs of a clipping text node are cut to its box.
                let text_clip = if self.nodes[n as usize].clips() { self.box_clip(n, origin, clip) } else { clip };
                let from = out.len();
                self.emit_text(n, origin, alpha, text_clip, out);
                self.keep_room(n, from, text_clip, out);
            }
        }
        if self.nodes[n as usize].rare.icon.is_some() && alpha > 0. {
            self.emit_icon(n, origin, alpha, clip, out);
        }
        apart
    }

    /// Keeps the room of the text instances of `n` written since `from`. A text
    /// that draws as many as it did, and has no room, is left as it is.
    #[inline]
    fn keep_room(&mut self, n: u32, from: usize, clip: [f32; 4], out: &mut Vec<Instance>) {
        let used = out.len() - from;
        let node = &mut self.nodes[n as usize];
        if node.held as usize == used + 1 {
            return;
        }
        if node.held == 0 && used < ROOM_LIMIT {
            node.held = used as u16 + 1;
        } else {
            self.settle_text(n, from, clip, out);
        }
    }

    /// Pads the text instances of `n` written since `from` with instances that
    /// draw nothing, up to the room the node keeps. A text gets room when its
    /// glyph count changes, and so does not fit where it was.
    #[inline(never)]
    fn settle_text(&mut self, n: u32, from: usize, clip: [f32; 4], out: &mut Vec<Instance>) {
        let node = &mut self.nodes[n as usize];
        let (held, total) = next_held(node.held, out.len() - from);
        node.held = held;
        out.resize(from + total, Instance { clip, ..SPARE });
    }

    /// The box part of a node that shows `paint`, in the order its instances
    /// must keep: outer shadows, blurred backdrop, gradient or fill, image or shader, border, inset
    /// shadows, then ring. Returns the instances that need draw calls of their own.
    fn emit_box(
        &self,
        n: u32,
        paint: &Paint,
        origin: Point,
        alpha: f32,
        clip: [f32; 4],
        out: &mut Vec<Instance>,
    ) -> Apart {
        let mut apart = Apart::default();
        let node = &self.nodes[n as usize];
        let rect = self.snapped_box(origin, node.layout.size);
        let visible = alpha > 0. && !rect.is_empty();
        if !visible {
            return apart;
        }
        let radii = paint.radius;
        let data = clamped_radii(radii, rect);
        // A node emits the same instances in every state it can show: its
        // own paint, its hover, focus and pressed paints and the paint a running transition
        // starts from. So hovering and transitions patch and never encode.
        let states = [&node.rare.hover, &node.rare.active, &node.rare.focus];
        let from = node.rare.anim.as_deref().map(|a| &a.from);
        let either = |f: fn(&Paint) -> bool| {
            f(&node.paint) || states.iter().any(|s| s.as_deref().is_some_and(|s| f(&s.paint))) || from.is_some_and(f)
        };
        let mut slots = Slots::default();
        if either(|p| !p.shadows.is_empty()) {
            let states = states.iter().filter_map(|s| s.as_deref()).map(|s| &s.paint);
            slots = states.chain(from).fold(node.paint.shadows.slots(), |max, p| max.max(p.shadows.slots()));
        }
        for k in (0..slots.outer).rev() {
            push_shadow(out, rect, radii, paint.shadows.at(false, k), clip, alpha);
        }
        if either(|p| p.backdrop_blur > 0.) {
            apart.blur = Some(out.len());
            out.push(Instance {
                rect: [rect.x, rect.y, rect.w, rect.h],
                data,
                clip,
                color: Color::WHITE.opacity(alpha).pack_premul(),
                border: paint.backdrop_blur.max(0.),
                kind: KIND_BLUR,
                ..Default::default()
            });
        }
        // A gradient replaces the solid fill. Where only another state has
        // one, it is flat in the background colour.
        let gradient = either(|p| p.gradient.is_some());
        if gradient {
            let g = paint.gradient.unwrap_or(Gradient { angle: 0., from: paint.bg, to: paint.bg });
            push_gradient(out, rect, data, clip, g, alpha);
        }
        // No state changes the image, so only the base is read.
        let shaded = node.paint.shader.is_some();
        let image = node.paint.image.filter(|_| !shaded);
        let image = image.and_then(|f| self.image(f.id).map(|im| (f, (im.width, im.height))));
        let mut b = node.layout.border;
        if slots.inset > 0 {
            // An inset shadow starts where the border ends, so that edge is on a device pixel.
            b = b.map(|w| snap_width(w, self.scale));
        }
        let border_visible =
            either(|p| p.border_color.is_visible()) && (b.top > 0. || b.right > 0. || b.bottom > 0. || b.left > 0.);
        let c = paint.border_color.opacity(alpha);
        if uniform_border(b) && border_visible && !gradient && image.is_none() && !shaded {
            out.push(quad(rect, data, clip, paint.bg.opacity(alpha), c, b.top));
        } else {
            if !gradient && either(|p| p.bg.is_visible()) {
                out.push(quad(rect, data, clip, paint.bg.opacity(alpha), Color::TRANSPARENT, 0.));
            }
            if let Some((fill, size)) = image {
                let inside = inside_border(rect, b);
                let radius = (largest_corner(paint.radius) - widest(b)).max(0.);
                let (instance, edge) = image_instance(fill, size, radius, inside, alpha, clip);
                out.push(instance);
                apart.image = Some((out.len() - 1, fill.id));
                apart.edge = edge.map(|edge| (out.len() - 1, edge));
            }
            if let Some(fill) = node.paint.shader.as_deref() {
                // Its colours and numbers ease, and its shader does not.
                let shown = paint.shader.as_deref().filter(|shown| shown.shader == fill.shader).unwrap_or(fill);
                let inside = inside_border(rect, b);
                let radius = (largest_corner(paint.radius) - widest(b)).max(0.).min(inside.w.min(inside.h) * 0.5);
                apart.shader = Some((out.len(), fill.shader));
                out.extend(shader::instances(shown, self.shader_moment(n), inside, radius, alpha, clip));
            }
            if border_visible {
                push_border(out, rect, data, clip, c, b);
            }
        }
        if slots.inset > 0 {
            let (inside, radii) = self.padding_shape(rect, b, data);
            for k in (0..slots.inset).rev() {
                out.push(inset_instance(inside, radii, paint.shadows.at(true, k), clip, alpha, self.scale));
            }
        }
        if either(|p| p.ring.is_some()) {
            push_ring(out, rect, data, clip, paint.ring.unwrap_or_default(), alpha);
        }
        apart
    }

    /// The box inside the border `b` of `rect`, with its edges on device pixels,
    /// and its corners: `radii` less the wider border at each.
    fn padding_shape(&self, rect: Rect, b: style::Rect<f32>, radii: [f32; 4]) -> (Rect, Corners) {
        let inner = inside_border(rect, b);
        let (x, y) = (self.snap_to_device(inner.x), self.snap_to_device(inner.y));
        let (right, bottom) = (self.snap_to_device(inner.right()), self.snap_to_device(inner.bottom()));
        let [tl, tr, br, bl] = radii;
        let corners = Corners {
            tl: (tl - b.top.max(b.left)).max(0.),
            tr: (tr - b.top.max(b.right)).max(0.),
            br: (br - b.bottom.max(b.right)).max(0.),
            bl: (bl - b.bottom.max(b.left)).max(0.),
        };
        (Rect::new(x, y, (right - x).max(0.), (bottom - y).max(0.)), corners)
    }

    /// The box the icon of node `n` is laid out in, for the node at `origin`, before it is put on device pixels.
    fn fitted_icon(&self, n: u32, origin: Point) -> Option<Rect> {
        let node = &self.nodes[n as usize];
        let view = self.icon_of(node.rare.icon?)?.view_box();
        Some(fit(node.content_box(origin), (view.w, view.h), Fit::Contain).0)
    }

    /// The device pixels the icon of node `n` covers, as x, y, width and height, for the node at `origin`.
    fn icon_pixels(&self, n: u32, origin: Point) -> Option<[f32; 4]> {
        let drawn = self.fitted_icon(n, origin)?;
        let s = self.scale;
        let (x0, y0) = ((drawn.x * s).round(), (drawn.y * s).round());
        Some([x0, y0, (drawn.right() * s).round() - x0, (drawn.bottom() * s).round() - y0])
    }

    /// What the own paint of node `n` at `origin` turns about: the centre of its
    /// box, moved by as much as putting what it draws on whole device pixels
    /// moved that, which is up to half a pixel. About the centre itself an icon
    /// or a box would go round its place. A canvas is drawn where it is laid out.
    fn turning_centre(&self, n: u32, origin: Point, xf: Transform) -> Point {
        let node = &self.nodes[n as usize];
        let size = node.layout.size;
        let centre = Point { x: origin.x + size.width / 2., y: origin.y + size.height / 2. };
        if let (Some(laid), Some(pixels)) = (self.fitted_icon(n, origin), self.icon_pixels(n, origin)) {
            let [x, y, w, h] = pixels.map(|v| v / self.scale);
            let (x, y) = moved_mask(x, y, centre, xf, self.scale);
            let (about, laid) = (xf.moved(centre, centre), xf.moved(centre, laid.center()));
            Point { x: about.x + x + w * xf.scale / 2. - laid.x, y: about.y + y + h * xf.scale / 2. - laid.y }
        } else if node.rare.painter.is_some() {
            xf.moved(centre, centre)
        } else {
            xf.moved(centre, self.snapped_box(origin, size).center())
        }
    }

    /// One instance for the icon of node `n`: its mask from the atlas, fitted
    /// and centred in the content box, and snapped to whole device pixels. It
    /// is tinted by the node's text colour.
    fn emit_icon(&mut self, n: u32, origin: Point, alpha: f32, clip: [f32; 4], out: &mut Vec<Instance>) {
        let Some(id) = self.nodes[n as usize].rare.icon else { return };
        let Some([x0, y0, w, h]) = self.icon_pixels(n, origin) else { return };
        let s = self.scale;
        if w < 1. || h < 1. {
            return;
        }
        let (dw, dh) = (w as u32, h as u32);
        // A mask atlas holds a side of at most MAX_MASK_SIDE pixels: a larger icon is not rasterized, which would allocate
        // the whole raster first.
        if dw > MAX_MASK_SIDE || dh > MAX_MASK_SIDE {
            return;
        }
        let key = (id.idx, dw, dh);
        let atlas = match self.icon_masks.get(&key) {
            Some(&at) => at,
            None => {
                let coverage = self.icons[id.idx as usize].rasterize(dw, dh);
                let Some(at) = self.text.mask(dw as usize, dh as usize, &coverage) else { return };
                self.icon_masks.insert(key, at);
                at
            }
        };
        out.push(Instance {
            rect: [x0 / s, y0 / s, w / s, h / s],
            data: atlas.map(|v| v as f32),
            clip,
            color: self.tinted(n).unwrap_or(self.nodes[n as usize].ts.color).opacity(alpha).pack_premul(),
            kind: KIND_GLYPH,
            ..Default::default()
        });
        if let (Some(ink), Some(icon)) = (self.gradient_ink(n, origin, alpha), out.last_mut()) {
            ink.fill(icon);
        }
    }

    /// The gradient that the text and the icon of node `n`, whose box is at `origin`, are filled with.
    fn gradient_ink(&self, n: u32, origin: Point, alpha: f32) -> Option<GradientInk> {
        let gradient = self.shown_paint(n).text_gradient?;
        Some(GradientInk::new(gradient, self.snapped_box(origin, self.nodes[n as usize].layout.size), alpha))
    }

    fn emit_text(&mut self, n: u32, origin: Point, alpha: f32, clip: [f32; 4], out: &mut Vec<Instance>) {
        let mut t = self.nodes[n as usize].text.take().expect("text node");
        let content_box = self.nodes[n as usize].content_box(origin);
        let content = Point { x: content_box.x, y: content_box.y };
        let content_w = content_box.w;
        ensure_run(&mut t, &mut *self.text, &mut self.shapes, self.frame, &mut self.work.shapes);
        let ellipsis = ellipsis_run(&t, &mut *self.text, &mut self.shapes, self.frame);
        let wrap_width = t.wrap_width(content_w);
        ensure_lines(&mut t, wrap_width, ellipsis.as_ref());
        let (run, dots) = t.drawn();
        let (run, dots) = (run.cloned().expect("shaped"), dots.cloned());
        let selected = self.selected_rows(n, &t);
        let tinted = self.tinted(n).map(|color| TextStyle { color, ..(*t.style).clone() });
        let style = tinted.as_ref().unwrap_or(&t.style);
        let ink = self.gradient_ink(n, origin, alpha);
        let mut draw =
            TextDraw::new(self.scale, style, &t.spans, content, Placement::of(&t.style, content_w), alpha, clip);
        draw.ink = ink;
        let effect = self.nodes[n as usize].rare.letters.clone();
        let starts = if effect.is_some() { letters::starts(&run) } else { Vec::new() };
        let shown = effect.as_ref().map(|paint| Letters { paint, starts: &starts, origin, after: None });
        draw.letters = shown;
        if !selected.is_empty() {
            draw.selected = &selected;
            draw.selected_fill = self.selection_fill(n).opacity(alpha);
        }
        self.push_glyphs(&run, &t.lines, &draw, out);
        if let (Some(dots), Some(last)) = (dots, t.lines.last().copied()) {
            // The ellipsis ends the last line, so it moves with that line. Its width includes the ellipsis, so it starts that much before the end.
            let top = content.y + (t.lines.len() - 1) as f32 * t.style.line_height_px();
            let x = content.x + line_shift(t.style.align, content_w, last.width) + last.width - dots.width;
            let mut draw = TextDraw::new(self.scale, style, &[], Point { x, y: top }, Placement::plain(), alpha, clip);
            draw.ink = ink;
            draw.letters = shown.map(|letters| Letters { after: Some(t.text.len()), ..letters });
            self.push_glyphs(&dots, &[LineSpan::whole(&dots)], &draw, out);
        }
        self.nodes[n as usize].text = Some(t);
    }

    /// One glyph instance per glyph of `lines`, the first line at the draw's
    /// place, each line `line_height` below the last. Each line has its rules
    /// around its glyphs. With spans, the backgrounds of all lines come first,
    /// under every glyph and rule.
    pub(crate) fn push_glyphs(
        &mut self,
        run: &ShapedRun,
        lines: &[LineSpan],
        draw: &TextDraw,
        out: &mut Vec<Instance>,
    ) {
        if !draw.spans.is_empty() {
            push_backgrounds(run, lines, draw, out);
        }
        if !draw.selected.is_empty() {
            self.push_selected(run, lines, draw, out);
        }
        let rules = draw.placement.rules;
        let underline = rules && (draw.style.underline || !draw.spans.is_empty());
        let line_through = rules && (draw.style.line_through || !draw.spans.is_empty());
        for (k, line) in lines.iter().enumerate() {
            let at = line_at(draw, run.metrics, k, line);
            if underline {
                push_rules(run, line, draw, at, Rule::Underline, out);
            }
            for_each_part(run, line, draw.spans, |span, from, to| match draw.letters {
                Some(letters) => self.push_letters(letters, run, (k, line), from..to, span, draw, at, out),
                None => self.push_part_glyphs(&run.glyphs[from..to], span, draw, at, out),
            });
            if line_through {
                push_rules(run, line, draw, at, Rule::LineThrough, out);
            }
        }
    }

    /// The fill behind the selected part of each line. Rows share their edges, on a device pixel.
    fn push_selected(&self, run: &ShapedRun, lines: &[LineSpan], draw: &TextDraw, out: &mut Vec<Instance>) {
        for &(k, from, to) in draw.selected {
            let at = line_at(draw, run.metrics, k, &lines[k]);
            let (top, bottom) = (self.snap_to_device(at.top), self.snap_to_device(at.top + draw.line_height));
            let rect = Rect::new(at.line_x + from, top, to - from, bottom - top);
            out.push(quad(rect, [0.; 4], draw.clip, draw.selected_fill, Color::TRANSPARENT, 0.));
        }
    }

    /// The glyphs of one part of a line, all in one span, so they share a colour.
    fn push_part_glyphs(
        &mut self,
        glyphs: &[ShapedGlyph],
        span: Option<&StyledSpan>,
        draw: &TextDraw,
        at: LineAt,
        out: &mut Vec<Instance>,
    ) {
        let from = out.len();
        if small_alphabet(glyphs) {
            self.push_part_with::<true>(glyphs, span, draw, at, out);
        } else {
            self.push_part_with::<false>(glyphs, span, draw, at, out);
        }
        if let Some(ink) = draw.ink.filter(|_| span.is_none_or(|s| s.color.is_none())) {
            out[from..].iter_mut().filter(|i| i.kind == KIND_GLYPH).for_each(|glyph| ink.fill(glyph));
        }
    }

    /// `MEMO` is chosen per part, not per glyph: a test in the loop cost Chinese text 5 to 10 % of its encode.
    fn push_part_with<const MEMO: bool>(
        &mut self,
        glyphs: &[ShapedGlyph],
        span: Option<&StyledSpan>,
        draw: &TextDraw,
        at: LineAt,
        out: &mut Vec<Instance>,
    ) {
        let (color, emoji_color) = ink(span.and_then(|s| s.color).unwrap_or(draw.style.color), draw.alpha);
        let s = draw.scale;
        for g in glyphs {
            let x_dev = (at.line_x + g.x - at.x0) * s;
            let ix = x_dev.floor();
            let subpixel = (((x_dev - ix) * SUBPIXEL_VARIANTS) as u8).min(SUBPIXEL_VARIANTS as u8 - 1);
            let key = GlyphKey {
                font: g.font,
                glyph: g.id,
                size_bits: draw.size_bits,
                scale_bits: draw.scale_bits,
                subpixel,
            };
            let place = if MEMO { self.glyph_memo.get(key, |key| self.text.glyph(key)) } else { self.text.glyph(key) };
            let Some(a) = place else { continue };
            // An emoji sits on the device pixel nearest to its origin, as the system puts it.
            let (ix, kind, color) =
                if a.colored { (x_dev.round(), KIND_COLOR_GLYPH, emoji_color) } else { (ix, KIND_GLYPH, color) };
            out.push(Instance {
                rect: [
                    (ix + a.left as f32) / s,
                    (at.baseline_dev - (g.y * s).round() - a.top as f32) / s,
                    a.atlas[2] as f32 / s,
                    a.atlas[3] as f32 / s,
                ],
                data: [a.atlas[0] as f32, a.atlas[1] as f32, a.atlas[2] as f32, a.atlas[3] as f32],
                clip: draw.clip,
                color,
                kind,
                ..Default::default()
            });
        }
    }

    fn build_plan(&mut self) {
        let mut plan = std::mem::take(&mut self.plan);
        plan.clear();
        let root_layer = self.nodes[self.root as usize].own_layer;
        let viewport = Rect::new(0., 0., self.viewport.w, self.viewport.h);
        let at = Place { offset: Point::default(), zoom: 1., turn: NO_TURN, warp: None, clip: viewport, cut: None };
        self.plan_layer(root_layer, at, 1., &mut plan);
        let host_layer = self.nodes[self.overlay_host as usize].own_layer;
        self.plan_layer(host_layer, at, 1., &mut plan);
        self.plan = plan;
    }

    /// Plans a layer drawn at `at` and multiplied by `opacity`: the opacity of the layer's ancestors.
    fn plan_layer(&self, l: u32, at: Place, opacity: f32, plan: &mut Vec<DrawItem>) {
        let layer = &self.layers[l as usize];
        // A layer whose root has a zero, negative or not finite scale is not drawn, and neither is what it holds.
        if !self.shown_paint(layer.root).transform.is_drawable() {
            return;
        }
        // A layer that does not draw its root starts its children at 1, so its root's opacity is multiplied in here.
        let mut top =
            if layer.kind == LayerKind::Root { opacity } else { fade(opacity, self.shown_paint(layer.root).opacity) };
        // Nothing in a layer at opacity 0 is drawn, so its walk is skipped.
        if top <= 0. {
            return;
        }
        // The `top` of each enclosing fade group, to return to at its end.
        let mut outer: Vec<f32> = Vec::new();
        // Where the own paint of a node that turns is drawn, while it is.
        let mut own: Option<Place> = None;
        // Whether the next call is the first of the own paint of such a node, or the first after it. It does
        // not join the call before it, so the calls are the same ones when the node passes the angle 0.
        let mut apart = false;
        for cmd in &layer.cmds {
            match *cmd {
                Cmd::Draw { start, len, image } => {
                    let Place { offset, zoom, turn, warp, clip, cut } = own.unwrap_or(at);
                    if len > 0 && !(own.is_some() && clip.is_empty()) {
                        push_draw(
                            plan,
                            DrawItem {
                                layer: l,
                                start,
                                len,
                                offset,
                                zoom,
                                turn,
                                warp,
                                clip,
                                cut,
                                opacity: top,
                                image,
                                blur: None,
                                shader: None,
                            },
                            apart,
                        );
                        apart = false;
                    }
                }
                Cmd::Blur { at: start } | Cmd::Blurred { at: start } => {
                    let place = own.unwrap_or(at);
                    if let Some((clip, blur)) = self.blur_in(&layer.instances[start as usize], place) {
                        let Place { offset, zoom, turn, warp, cut, .. } = place;
                        let len = u32::from(matches!(cmd, Cmd::Blurred { .. }));
                        let (opacity, image, blur, shader) = (top, None, Some(blur), None);
                        push_draw(
                            plan,
                            DrawItem {
                                layer: l,
                                start,
                                len,
                                offset,
                                zoom,
                                turn,
                                warp,
                                clip,
                                cut,
                                opacity,
                                image,
                                blur,
                                shader,
                            },
                            true,
                        );
                    }
                }
                Cmd::Shaded { at: start, shader } => {
                    let Place { offset, zoom, turn, warp, clip, cut } = own.unwrap_or(at);
                    if !clip.is_empty() {
                        push_draw(
                            plan,
                            DrawItem {
                                layer: l,
                                start,
                                len: 2,
                                offset,
                                zoom,
                                turn,
                                warp,
                                clip,
                                cut,
                                opacity: top,
                                image: None,
                                blur: None,
                                shader: Some(shader),
                            },
                            true,
                        );
                        apart = false;
                    }
                }
                Cmd::TurnStart { node, origin, clip } => {
                    own = Some(self.place_turned(node, origin, clip, at));
                    apart = true;
                }
                Cmd::TurnEnd => {
                    own = None;
                    apart = true;
                }
                Cmd::FadeStart { node, opacity: above } => {
                    outer.push(top);
                    top = fade(fade(top, above), self.shown_paint(node).opacity);
                }
                Cmd::FadeEnd => top = outer.pop().unwrap_or(top),
                Cmd::Child { layer: child, origin, clip, cut, opacity: above } => {
                    let place = self.place_child(child, origin, clip, cut, at);
                    if place.clip.is_empty() {
                        continue;
                    }
                    self.plan_layer(child, place, fade(top, above), plan);
                }
            }
        }
    }

    /// The box in the window of the blur `inst`, which is drawn at `at`, cut to what
    /// shows of it, and its radius there. `None` when there is nothing to blur: no radius, no opacity, or no box in view.
    fn blur_in(&self, inst: &Instance, at: Place) -> Option<(Rect, f32)> {
        if inst.border <= 0. || inst.color >> 24 == 0 {
            return None;
        }
        let [x, y, w, h] = inst.rect;
        // The picture lies in the window, so the radius is the same on all of it, also when the box stands in depth.
        let radius = inst.border * at.warp.map_or(at.zoom, |warp| warp.zoom_at(Rect::new(x, y, w, h).center()));
        let shown = Rect::new(x, y, w, h).intersect(&array_rect(inst.clip));
        let shown = at.cut.map_or(shown, |cut| shown.intersect(&cut));
        if shown.is_empty() {
            return None;
        }
        let around = match &at.warp {
            Some(warp) => warp.around(shown),
            None => Some(Rect::around(shown.corners().map(|p| at.to_window(p)))),
        };
        let clip = match around {
            // What is behind the eye in part may reach anywhere.
            None => at.clip,
            Some(around) if at.upright() => at.clip.intersect(&around),
            Some(r) => {
                // The smoothed edge reaches half a device pixel out.
                let edge = 1. / self.scale;
                at.clip.intersect(&Rect::new(r.x - edge, r.y - edge, r.w + 2. * edge, r.h + 2. * edge))
            }
        };
        (!clip.is_empty()).then_some((clip, radius))
    }

    /// Where a child layer lands in the layer at `above`. The root's transform
    /// maps the layer's origin and its own cut about the root's centre, so the
    /// layer is drawn scaled, turned and moved. The cut of the ancestors stays
    /// where it is. At zoom 1 the origin snaps to device pixels, as text needs.
    fn place_child(&self, layer: u32, origin: Point, clip: Rect, cut: Option<Rect>, above: Place) -> Place {
        let child = &self.layers[layer as usize];
        let moved = self.shown_paint(child.root).moved();
        let xf = moved.transform;
        let size = self.nodes[child.root as usize].layout.size;
        let centre = Point { x: origin.x + size.width / 2., y: origin.y + size.height / 2. };
        let (scroll, base) = (child.scroll, child.base);
        let scrolled = Point { x: origin.x - (scroll.x - base.x), y: origin.y - (scroll.y - base.y) };
        if above.warp.is_some() || !moved.pose.is_flat() {
            // About the centre of the box on whole pixels, as the own paint of the node.
            let laid = self.snapped_box(origin, size);
            let to = Point { x: self.snap_to_device(scrolled.x), y: self.snap_to_device(scrolled.y) };
            let map = Warp::of(xf, moved.pose, laid.center()).after(&Warp::flat(to, 1., NO_TURN));
            let cut = cut.map(|c| Rect::new(c.x - scrolled.x, c.y - scrolled.y, c.w, c.h));
            let shown = Rect::new(origin.x - scrolled.x, origin.y - scrolled.y, size.width, size.height);
            return self.warped(above, map, shown, clip, cut);
        }
        let offset = self.snapped_offset(above, zoomed(above, xf), xf.moved(centre, scrolled));
        if above.upright() && xf.turn() == NO_TURN {
            let mut window_clip = clip.mapped(|p| above.to_window(p));
            if let Some(cut) = cut {
                window_clip = window_clip.intersect(&cut.mapped(|p| above.to_window(xf.moved(centre, p))));
            }
            let clip = above.clip.intersect(&window_clip);
            return Place { offset, zoom: zoomed(above, xf), turn: NO_TURN, warp: None, clip, cut: None };
        }
        // The box of the layer, on whole device pixels as its content is, so that
        // a child that fills it turns about its own centre.
        let corner = self.snapped_offset(above, zoomed(above, xf), xf.moved(centre, origin));
        let middle = self.snapped_box(Point::default(), size).center();
        let pivot = place(corner, zoomed(above, xf), above.turn, middle);
        let cut = cut.map(|c| Rect::new(c.x - scrolled.x, c.y - scrolled.y, c.w, c.h));
        self.askew(above, xf, offset, pivot, clip, cut)
    }

    /// Where the own paint of `node` is drawn, in the layer at `above` that it
    /// is encoded in. Its instances are scaled and moved by its transform, so
    /// what is left is the rotation, about the centre of its box.
    fn place_turned(&self, node: u32, origin: Point, clip: Rect, above: Place) -> Place {
        let moved = self.shown_paint(node).moved();
        let xf = moved.transform;
        let rotation = Transform { rotate: xf.rotate, ..Transform::IDENTITY };
        if above.warp.is_some() || !moved.pose.is_flat() {
            let laid = self.snapped_box(origin, self.nodes[node as usize].layout.size);
            let map = if moved.pose.is_flat() {
                Warp::of(rotation, Pose::FLAT, self.turning_centre(node, origin, xf))
            } else {
                Warp::of(xf, moved.pose, laid.center())
            };
            return self.warped(above, map, laid, clip, None);
        }
        if above.upright() && xf.turn() == NO_TURN {
            let clip = above.clip.intersect(&clip.mapped(|p| above.to_window(p)));
            return Place { clip, ..above };
        }
        let pivot = above.to_window(self.turning_centre(node, origin, xf));
        self.askew(above, rotation, above.offset, pivot, clip, None)
    }

    /// The window point that the point `p` of the layer at `above` lands on,
    /// on a device pixel when what is drawn there has zoom 1 and is not turned by a layer above.
    fn snapped_offset(&self, above: Place, zoom: f32, p: Point) -> Point {
        let at = above.to_window(p);
        if zoom == 1. && above.turn == NO_TURN {
            Point { x: self.snap_to_device(at.x), y: self.snap_to_device(at.y) }
        } else {
            at
        }
    }

    /// The place of a layer in the layer at `above`, scaled and turned by `xf`,
    /// when one of the two is turned. In the window, `offset` is where its origin
    /// lands before the rotation of `xf`, and `pivot` what that turns about. The cut
    /// of the ancestors, `clip`, is upright in `above`, and `cut` in the layer itself.
    ///
    /// A layer has one cut in its own coordinates. A cut that is askew in them, as that of
    /// a clipping node turned by another angle further up, becomes the box around it.
    fn askew(&self, above: Place, xf: Transform, offset: Point, pivot: Point, clip: Rect, cut: Option<Rect>) -> Place {
        let turn = xf.turn();
        let zoom = zoomed(above, xf);
        let mut place = Place {
            // At the angle 0 the point itself, and not one a rounding away.
            offset: if turn == NO_TURN {
                offset
            } else {
                let arm = turned(turn, Point { x: offset.x - pivot.x, y: offset.y - pivot.y });
                Point { x: pivot.x + arm.x, y: pivot.y + arm.y }
            },
            zoom,
            turn: {
                let both = turned(turn, Point { x: above.turn[0], y: above.turn[1] });
                [both.x, both.y]
            },
            warp: None,
            clip: above.clip,
            cut: None,
        };
        let mut from_above = above.cut;
        if above.upright() {
            place.clip = place.clip.intersect(&clip.mapped(|p| above.to_window(p)));
        } else {
            from_above = join_cuts(from_above, Some(clip));
        }
        // An empty cut stays empty, and the box around it when it is turned does not.
        let nothing_left = from_above.is_some_and(|r| r.is_empty());
        let from_above = from_above.map(|r| Rect::around(r.corners().map(|p| place.to_layer(above.to_window(p)))));
        place.cut = join_cuts(from_above, cut);
        if let Some(cut) = place.cut {
            // The smoothed edge of the cut reaches half a device pixel out.
            let edge = 1. / self.scale;
            let r = Rect::around(cut.corners().map(|p| place.to_window(p)));
            let r = Rect::new(r.x - edge, r.y - edge, r.w + 2. * edge, r.h + 2. * edge);
            place.clip = place.clip.intersect(&r);
        }
        if nothing_left || place.cut.is_some_and(|cut| cut.is_empty()) {
            place.clip = Rect::default();
        }
        place
    }

    /// The place of a layer that `map` takes into the layer at `above`, when one of the two stands in depth. `shown` is the
    /// box of the node in the layer. The cut of the ancestors, `clip`, is upright in `above`, and `cut` in the layer itself.
    /// As in [`Self::askew`], a cut of the ancestors that is askew in the layer becomes the box around it.
    fn warped(&self, above: Place, map: Warp, shown: Rect, clip: Rect, cut: Option<Rect>) -> Place {
        let whole = above.warp.unwrap_or_else(|| Warp::flat(above.offset, above.zoom, above.turn)).after(&map);
        // The smoothed edge of a cut reaches half a device pixel out.
        let edge = 1. / self.scale;
        let around = |r: Option<Rect>| {
            r.map_or(above.clip, |r| Rect::new(r.x - edge, r.y - edge, r.w + 2. * edge, r.h + 2. * edge))
        };
        let mut place = Place {
            offset: Point::default(),
            zoom: whole.least_zoom(shown),
            turn: NO_TURN,
            warp: Some(whole),
            clip: above.clip,
            cut: None,
        };
        let mut from_above = above.cut;
        if above.upright() {
            place.clip = place.clip.intersect(&clip.mapped(|p| above.to_window(p)));
        } else {
            from_above = join_cuts(from_above, Some(clip));
        }
        let nothing_left = from_above.is_some_and(|r| r.is_empty());
        if let Some(cut) = from_above {
            let seen = match &above.warp {
                Some(warp) => warp.around(cut),
                None => Some(Rect::around(cut.corners().map(|p| above.to_window(p)))),
            };
            place.clip = place.clip.intersect(&around(seen));
        }
        // What of the cut is behind the eye here has no place in the layer. Then the box in the window alone cuts.
        let from_above = from_above.and_then(|cut| map.inverse()?.around(cut));
        place.cut = join_cuts(from_above, cut);
        if let Some(cut) = place.cut {
            place.clip = place.clip.intersect(&around(whole.around(cut)));
        }
        if nothing_left || place.cut.is_some_and(|cut| cut.is_empty()) || whole.inverse().is_none() {
            place.clip = Rect::default();
        }
        place
    }
}

/// The zoom of what `xf` moves in the layer at `above`.
fn zoomed(above: Place, xf: Transform) -> f32 {
    above.zoom * xf.scale
}

/// `a * b` clamped to 0..=1. A NaN is 0, so an opacity that is not a number draws nothing.
pub(crate) fn fade(a: f32, b: f32) -> f32 {
    let v = a * b;
    if v.is_nan() { 0. } else { v.clamp(0., 1.) }
}

/// Adds a draw call to the plan. A call with opacity 0 is not added. A call
/// that goes on from the last one, with the same layer, place, cut and
/// opacity, and no image or shader, joins it unless it is `apart`, so a fade group that is back at 1 costs no call.
fn push_draw(plan: &mut Vec<DrawItem>, item: DrawItem, apart: bool) {
    if item.opacity <= 0. {
        return;
    }
    if let Some(last) = plan.last_mut()
        && !apart
        && item.image.is_none()
        && last.image.is_none()
        && last.blur.is_none()
        && last.shader.is_none()
        && last.layer == item.layer
        && last.start + last.len == item.start
        && last.offset == item.offset
        && last.zoom == item.zoom
        && last.turn == item.turn
        && last.warp == item.warp
        && last.clip == item.clip
        && last.cut == item.cut
        && last.opacity == item.opacity
    {
        last.len += item.len;
        return;
    }
    plan.push(item);
}

/// The writes of a partial encode done in place: the instances they write in
/// `buf`, each piece as its start in the layer and its range in `buf`, the
/// drawn place of each node written, and the nodes covered. Kept by the Ui, so
/// a frame reuses its buffers.
#[derive(Default)]
pub(crate) struct InPlace {
    epoch: u32,
    buf: Vec<Instance>,
    pieces: Vec<(u32, Range<u32>)>,
    updates: Vec<(u32, Point, f32, [f32; 4])>,
    covered: FastSet<u32>,
    /// The origin and clip found for the ancestors of the nodes written, so a walk to the root is made once.
    pub(crate) frames: FastMap<u32, (Point, [f32; 4])>,
    /// Scratch for `dirty_work`: a node holds `stamp` when it is dirty, and `stamp + 1` once it is counted.
    marks: Vec<u64>,
    stamp: u64,
}

impl InPlace {
    /// Empties the job for a new one in `epoch`, keeping its buffers.
    fn clear(&mut self, epoch: u32) {
        self.epoch = epoch;
        self.buf.clear();
        self.pieces.clear();
        self.updates.clear();
        self.covered.clear();
        self.frames.clear();
    }
}

/// What stays the same for every line and glyph of one text draw.
pub(crate) struct TextDraw<'a> {
    style: &'a TextStyle,
    spans: &'a [StyledSpan],
    /// The top left of the first line, in logical pixels.
    at: Point,
    placement: Placement,
    /// The selected part of each line, filled behind the glyphs.
    selected: &'a [SelectedRow],
    selected_fill: Color,
    /// What the glyphs and rules without a colour of their own are filled with, in place of the style's colour.
    ink: Option<GradientInk>,
    /// How the app draws the letters, when it does so itself.
    letters: Option<Letters<'a>>,
    alpha: f32,
    clip: [f32; 4],
    scale: f32,
    line_height: f32,
    size_bits: u32,
    scale_bits: u32,
    size_dev: f32,
    thickness: f32,
}

impl<'a> TextDraw<'a> {
    /// The draw of `style` text, with its `spans` if any, at `at`, on a page
    /// drawn at `scale`. A text's own spans are its `spans`; a plain text has none.
    pub(crate) fn new(
        scale: f32,
        style: &'a TextStyle,
        spans: &'a [StyledSpan],
        at: Point,
        placement: Placement,
        alpha: f32,
        clip: [f32; 4],
    ) -> Self {
        let size = usable_size(style.size).unwrap_or(0.);
        let size_dev = size * scale;
        Self {
            style,
            spans,
            at,
            placement,
            selected: &[],
            selected_fill: Color::TRANSPARENT,
            ink: None,
            letters: None,
            alpha,
            clip,
            scale,
            line_height: style.line_height_px(),
            size_bits: size.to_bits(),
            scale_bits: scale.to_bits(),
            size_dev,
            thickness: (size_dev / 16.).round().max(1.),
        }
    }
}

/// Where one line of a text sits: its top, the left of the line and the x of
/// its first glyph (both in logical pixels), and its baseline in device pixels.
#[derive(Clone, Copy)]
struct LineAt {
    top: f32,
    line_x: f32,
    x0: f32,
    baseline_dev: f32,
}

fn line_at(draw: &TextDraw, metrics: FontMetrics, k: usize, line: &LineSpan) -> LineAt {
    let top = draw.at.y + k as f32 * draw.line_height;
    let baseline = top + metrics.baseline(draw.line_height);
    LineAt {
        top,
        line_x: draw.at.x + line_shift(draw.placement.align, draw.placement.width, line.width),
        x0: line.x0,
        baseline_dev: (baseline * draw.scale).round(),
    }
}

/// The background of each span on each line, one rectangle per span and line.
fn push_backgrounds(run: &ShapedRun, lines: &[LineSpan], draw: &TextDraw, out: &mut Vec<Instance>) {
    for (k, line) in lines.iter().enumerate() {
        let at = line_at(draw, run.metrics, k, line);
        bg_pieces(run, line, draw.spans, |from, to, color| {
            if to > from {
                out.push(quad(
                    Rect::new(at.line_x + from, at.top, to - from, draw.line_height),
                    [0.; 4],
                    draw.clip,
                    color.opacity(draw.alpha),
                    Color::TRANSPARENT,
                    0.,
                ));
            }
        });
    }
}

/// The underline or line-through of one line, with the part of it each span gets.
fn push_rules(run: &ShapedRun, line: &LineSpan, draw: &TextDraw, at: LineAt, rule: Rule, out: &mut Vec<Instance>) {
    let rule_dev = match rule {
        Rule::Underline => at.baseline_dev + (draw.size_dev / 10.).round().max(1.),
        Rule::LineThrough => at.baseline_dev - (0.27 * draw.size_dev).round() - (draw.thickness / 2.).floor(),
    };
    rule_pieces(run, line, draw.spans, draw.style, rule, |from, to, color| {
        if to > from {
            push_rule(
                out,
                Rect::new(at.line_x + from, rule_dev / draw.scale, to - from, draw.thickness / draw.scale),
                color.opacity(draw.alpha),
                draw.clip,
            );
            if let (Some(ink), Some(rule)) = (draw.ink.filter(|_| color == draw.style.color), out.last_mut()) {
                ink.fill(rule);
            }
        }
    });
}

/// A linear gradient over a box, which the glyphs of a text show together: each one is
/// filled with the part of it that lies in its own box.
#[derive(Clone, Copy)]
struct GradientInk {
    /// The colours at the start and at the end: premultiplied, and faded.
    ends: [[f32; 4]; 2],
    /// The angle in radians, and the direction it stands for.
    angle: f32,
    dir: Point,
    /// The centre of the box, and how long the gradient is through it.
    centre: Point,
    length: f32,
}

impl GradientInk {
    fn new(g: Gradient, over: Rect, alpha: f32) -> Self {
        let angle = g.angle.to_radians();
        let dir = Point { x: angle.sin(), y: -angle.cos() };
        let premultiplied = |c: Color| {
            let a = c.a * alpha;
            [c.r * a, c.g * a, c.b * a, a]
        };
        GradientInk {
            ends: [g.from, g.to].map(premultiplied),
            angle,
            dir,
            centre: over.center(),
            length: across(over.w, over.h, dir).max(1e-4),
        }
    }

    /// The colour a fraction `t` of the way along the gradient, as an instance has it.
    fn color(&self, t: f32) -> u32 {
        let [from, to] = self.ends;
        let t = t.clamp(0., 1.);
        let q = |k: usize| ((from[k] + (to[k] - from[k]) * t).clamp(0., 1.) * 255. + 0.5) as u32;
        q(0) | q(1) << 8 | q(2) << 16 | q(3) << 24
    }

    /// Fills `inst`, a glyph or the box of a rule, with its part of the gradient. The
    /// gradient is straight, so in the box of the instance it is one as well, from the
    /// colour at the first corner that it reaches to that at the last.
    fn fill(&self, inst: &mut Instance) {
        let [x, y, w, h] = inst.rect;
        let from_centre = Point { x: x + w / 2. - self.centre.x, y: y + h / 2. - self.centre.y };
        let middle = (from_centre.x * self.dir.x + from_centre.y * self.dir.y) / self.length + 0.5;
        let half = across(w, h, self.dir) / self.length / 2.;
        inst.color = self.color(middle - half);
        inst.border_color = self.color(middle + half);
        inst.border = self.angle;
        inst.kind = if inst.kind == KIND_GLYPH { KIND_GRADIENT_GLYPH } else { KIND_GRADIENT };
    }
}

/// How long the line of a gradient in the direction `dir` is in a box of `w` by `h`, as CSS has it.
fn across(w: f32, h: f32, dir: Point) -> f32 {
    (w * dir.x).abs() + (h * dir.y).abs()
}

/// The colour of a glyph and the colour of an emoji drawn in the text's style.
/// An emoji keeps its own colours, at the alpha of the colour it is set in.
fn ink(color: Color, alpha: f32) -> (u32, u32) {
    (color.opacity(alpha).pack_premul(), Color::WHITE.opacity(color.a * alpha).pack_premul())
}

/// The state of one encode of a layer: the instances of the last encode,
/// the ones written so far, and the draw calls.
struct Encoding<'a> {
    old: &'a [Instance],
    partial: bool,
    epoch: u32,
    out: Vec<Instance>,
    cmds: Vec<Cmd>,
    seg: u32,
    copied: u32,
    /// The ranges of `out` written or moved by a partial encode, in order.
    changed: Vec<Range<u32>>,
}

impl Encoding<'_> {
    /// Notes that `range` of `out` was written or moved. Only a partial
    /// encode keeps the notes, and a range that touches the last one joins it.
    fn wrote(&mut self, range: Range<u32>) {
        if !self.partial || range.is_empty() {
            return;
        }
        match self.changed.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => self.changed.push(range),
        }
    }
}

/// Set in what a text node `held` when it keeps room, which is then the rest of the number.
const HELD_ROOM: u16 = 0x8000;

/// What a node holds for a text too big to keep room: its count would not fit.
const NO_ROOM: u16 = HELD_ROOM - 1;

/// A text this big keeps no room.
const ROOM_LIMIT: usize = 0x7ff0;

/// What a node's text holds after it draws `used` instances, given what it `held`
/// before, and how many instances it takes then, room included. A text holds
/// its instance count plus one, until the count changes. From then on it holds
/// room in blocks of 8, which grows when the text needs it, and is given back at
/// once when the text needs less than a quarter of it.
pub(crate) fn next_held(held: u16, used: usize) -> (u16, usize) {
    if used >= ROOM_LIMIT {
        return (NO_ROOM, used);
    }
    let need = used.div_ceil(SPARE_STEP).max(1) * SPARE_STEP;
    if held & HELD_ROOM != 0 {
        let kept = (held & !HELD_ROOM) as usize;
        if kept >= need && kept <= (4 * used).max(SPARE_STEP) {
            return (held, kept);
        }
    } else if held == 0 || held as usize == used + 1 {
        return (used as u16 + 1, used);
    }
    (need as u16 | HELD_ROOM, need)
}

/// Whether `inst` is room a text keeps: such an instance is never moved, so it stays at zero.
pub(crate) fn is_spare(inst: &Instance) -> bool {
    inst.kind == KIND_GLYPH && inst.rect == [0.; 4] && inst.data == [0.; 4] && inst.color == 0
}

/// Moves and scales one emitted instance by a node's transform, about the
/// centre `c` of its box. Points map as [`Transform::moved`]: the plan turns them. Lengths scale,
/// except a gradient's angle. The clip is kept: it comes from the ancestors.
/// A glyph that is only moved, not scaled, lands on a device pixel, as an
/// unmoved one does; `device` is the device pixels per logical pixel.
fn transform_instance(inst: &mut Instance, c: Point, xf: Transform, device: f32) {
    let s = xf.scale;
    let map = |x: f32, y: f32| {
        let p = xf.moved(c, Point { x, y });
        (p.x, p.y)
    };
    let [x, y, z, w] = inst.rect;
    let is_mask = matches!(inst.kind, KIND_GLYPH | KIND_COLOR_GLYPH | KIND_GRADIENT_GLYPH);
    let (x, y) = if is_mask { moved_mask(x, y, c, xf, device) } else { map(x, y) };
    match inst.kind {
        KIND_SEGMENT => {
            let (z, w) = map(z, w);
            inst.rect = [x, y, z, w];
            inst.data[0] *= s;
        }
        KIND_POLY4 => {
            let (z, w) = map(z, w);
            let (dx, dy) = map(inst.data[0], inst.data[1]);
            let (ex, ey) = map(inst.data[2], inst.data[3]);
            inst.rect = [x, y, z, w];
            inst.data = [dx, dy, ex, ey];
        }
        _ => inst.rect = [x, y, z * s, w * s],
    }
    if matches!(inst.kind, KIND_QUAD | KIND_SHADOW | KIND_GRADIENT | KIND_INSET_SHADOW | KIND_BLUR) {
        inst.data = inst.data.map(|r| r * s);
    }
    if matches!(inst.kind, KIND_QUAD | KIND_SHADOW | KIND_IMAGE | KIND_INSET_SHADOW | KIND_BLUR | KIND_SHADER_MORE) {
        inst.border *= s;
    }
}

/// Where `xf`, about the centre `c`, moves the top left of a glyph or an icon.
/// At scale 1 it is on a device pixel already, and moves by whole device pixels.
fn moved_mask(x: f32, y: f32, c: Point, xf: Transform, device: f32) -> (f32, f32) {
    if xf.scale == 1. {
        let step = |t: f32| (t * device).round() / device;
        (x + step(xf.translate.x), y + step(xf.translate.y))
    } else {
        let p = xf.moved(c, Point { x, y });
        (p.x, p.y)
    }
}

/// The overlap of two clip rectangles, as `[x0, y0, x1, y1]`. When they do
/// not meet, the far edges stop at the near ones, so the result is empty.
pub(crate) fn intersect(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
    [x0, y0, a[2].min(b[2]).max(x0), a[3].min(b[3]).max(y0)]
}

/// The clip `[x0, y0, x1, y1]` of the box `r`.
fn clip_of(r: Rect) -> [f32; 4] {
    [r.x, r.y, r.right(), r.bottom()]
}

/// The rectangle of a clip given as x0, y0, x1, y1.
fn array_rect([x0, y0, x1, y1]: [f32; 4]) -> Rect {
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The box inside the border of the given widths: the padding box.
fn inside_border(rect: Rect, b: style::Rect<f32>) -> Rect {
    rect.inset(Edges { top: b.top, right: b.right, bottom: b.bottom, left: b.left })
}

/// The widest of the border's sides.
fn widest(b: style::Rect<f32>) -> f32 {
    b.top.max(b.right).max(b.bottom).max(b.left)
}

fn largest_corner(r: Corners) -> f32 {
    r.tl.max(r.tr).max(r.br).max(r.bl)
}

/// The instance of an image in the box `rect`: `fill`'s fit of an image of
/// `size`, with corner radius `radius`, clamped to the drawn rectangle. One with
/// a hole is larger than the image, and comes with the edge that it is to be cut to.
fn image_instance(
    fill: ImageFill,
    size: (u32, u32),
    radius: f32,
    rect: Rect,
    alpha: f32,
    clip: [f32; 4],
) -> (Instance, Option<Rect>) {
    let (shown, uv) = fit(rect, (size.0 as f32, size.1 as f32), fill.fit);
    if let Some(hole) = fill.hole.filter(|hole| hole.radius > 0. && !shown.is_empty()) {
        // The hole is in the middle of what the shader draws, so that is larger than the image and cut to it.
        let (x, y) = (rect.x + hole.centre.x, rect.y + hole.centre.y);
        let w = (x - shown.x).abs().max((shown.right() - x).abs());
        let h = (y - shown.y).abs().max((shown.bottom() - y).abs());
        let across = |to: f32| uv[0] + (to - shown.x) / shown.w * (uv[2] - uv[0]);
        let down = |to: f32| uv[1] + (to - shown.y) / shown.h * (uv[3] - uv[1]);
        let instance = Instance {
            rect: [x - w, y - h, 2. * w, 2. * h],
            data: [across(x - w), down(y - h), across(x + w), down(y + h)],
            clip,
            color: Color::WHITE.opacity(alpha).pack_premul(),
            border_color: 0,
            border: -hole.radius,
            kind: KIND_IMAGE,
        };
        return (instance, Some(shown));
    }
    let instance = Instance {
        rect: [shown.x, shown.y, shown.w, shown.h],
        data: uv,
        clip,
        color: Color::WHITE.opacity(alpha).pack_premul(),
        border_color: 0,
        border: radius.min(shown.w.min(shown.h) * 0.5),
        kind: KIND_IMAGE,
    };
    (instance, None)
}

/// A focus ring around the box `rect` with corner radii `radii`: a clear quad
/// whose border is the ring, `gap` px outside the box. The inner edge has the
/// box's radius plus the gap, and a square corner stays square.
fn push_ring(out: &mut Vec<Instance>, rect: Rect, radii: [f32; 4], clip: [f32; 4], ring: Ring, alpha: f32) {
    let d = ring.gap + ring.width;
    let outer = Rect::new(rect.x - d, rect.y - d, rect.w + 2. * d, rect.h + 2. * d);
    let outer_radii = radii.map(|r| if r > 0. { r + d } else { 0. });
    out.push(quad(outer, outer_radii, clip, Color::TRANSPARENT, ring.color.opacity(alpha), ring.width));
}

/// A rule of a text line, as a rectangle in logical pixels.
fn push_rule(out: &mut Vec<Instance>, rule: Rect, color: Color, clip: [f32; 4]) {
    out.push(quad(rule, [0.; 4], clip, color, Color::TRANSPARENT, 0.));
}

/// A rectangle or rounded quad with a fill and a border colour.
pub(crate) fn quad(r: Rect, radii: [f32; 4], clip: [f32; 4], bg: Color, border_color: Color, border: f32) -> Instance {
    Instance {
        rect: [r.x, r.y, r.w, r.h],
        data: radii,
        clip,
        color: bg.pack_premul(),
        border_color: border_color.pack_premul(),
        border,
        kind: KIND_QUAD,
    }
}

/// The shadow of a box: its shape, moved by the offset and grown by the
/// spread, blurred over `sh.blur`.
fn push_shadow(out: &mut Vec<Instance>, rect: Rect, radii: Corners, sh: Shadow, clip: [f32; 4], alpha: f32) {
    let spread = sh.spread;
    let (w, h) = ((rect.w + 2. * spread).max(0.), (rect.h + 2. * spread).max(0.));
    let shape = Rect::new(rect.x + sh.offset.x - spread, rect.y + sh.offset.y - spread, w, h);
    let shape_max_r = w.min(h) * 0.5;
    let grow = |r: f32| (r + spread).clamp(0., shape_max_r);
    let pad = sh.blur * 1.5;
    out.push(Instance {
        rect: [shape.x - pad, shape.y - pad, shape.w + 2. * pad, shape.h + 2. * pad],
        data: [grow(radii.tl), grow(radii.tr), grow(radii.br), grow(radii.bl)],
        clip,
        color: sh.color.opacity(alpha).pack_premul(),
        border_color: 0,
        border: sh.blur,
        kind: KIND_SHADOW,
    });
}

/// A box filled with the gradient `g`, from its `from` colour to its `to`
/// colour at angle `g.angle`.
fn push_gradient(out: &mut Vec<Instance>, rect: Rect, data: [f32; 4], clip: [f32; 4], g: Gradient, alpha: f32) {
    out.push(Instance {
        rect: [rect.x, rect.y, rect.w, rect.h],
        data,
        clip,
        color: g.from.opacity(alpha).pack_premul(),
        border_color: g.to.opacity(alpha).pack_premul(),
        border: g.angle.to_radians(),
        kind: KIND_GRADIENT,
    });
}

/// A box's border in colour `c`: one ring when all four sides match, else one
/// bar per side that has a width.
fn push_border(out: &mut Vec<Instance>, rect: Rect, data: [f32; 4], clip: [f32; 4], c: Color, b: style::Rect<f32>) {
    if uniform_border(b) {
        out.push(quad(rect, data, clip, Color::TRANSPARENT, c, b.top));
        return;
    }
    let edges = [
        (b.top, Rect::new(rect.x, rect.y, rect.w, b.top)),
        (b.bottom, Rect::new(rect.x, rect.bottom() - b.bottom, rect.w, b.bottom)),
        (b.left, Rect::new(rect.x, rect.y, b.left, rect.h)),
        (b.right, Rect::new(rect.right() - b.right, rect.y, b.right, rect.h)),
    ];
    for (w, r) in edges {
        if w > 0. {
            out.push(quad(r, [0.; 4], clip, c, Color::TRANSPARENT, 0.));
        }
    }
}

/// The corner radii of `rect`, each at most half its shorter side.
fn clamped_radii(radii: Corners, rect: Rect) -> [f32; 4] {
    let max_r = rect.w.min(rect.h) * 0.5;
    [radii.tl.min(max_r), radii.tr.min(max_r), radii.br.min(max_r), radii.bl.min(max_r)]
}

/// Whether the four sides of a border are the same width.
fn uniform_border(b: style::Rect<f32>) -> bool {
    b.top == b.right && b.top == b.bottom && b.top == b.left
}

fn flush(cmds: &mut Vec<Cmd>, seg: &mut u32, len: usize) {
    let len = len as u32;
    if len > *seg {
        cmds.push(Cmd::Draw { start: *seg, len: len - *seg, image: None });
    }
    *seg = len;
}

/// The instances of a node that are drawn by calls of their own.
#[derive(Clone, Copy, Default)]
struct Apart {
    /// The index of the blurred backdrop.
    blur: Option<usize>,
    /// The index of the image, and its id.
    image: Option<(usize, ImageId)>,
    /// The index of an image that is drawn past its edge, and that edge, which it is cut to.
    edge: Option<(usize, Rect)>,
    /// The index of the first of the two instances of a shader, and the shader.
    shader: Option<(usize, &'static Shader)>,
}

impl Apart {
    fn any(&self) -> bool {
        self.blur.is_some() || self.image.is_some() || self.shader.is_some()
    }
}

/// Ends the open draw call before instance `from`, where the paint of a node begins, asks there for a
/// blur, and makes instance `at` a draw call of its own that draws it.
fn isolate_blur(cmds: &mut Vec<Cmd>, seg: &mut u32, from: usize, at: usize) {
    flush(cmds, seg, from);
    cmds.push(Cmd::Blur { at: at as u32 });
    flush(cmds, seg, at);
    cmds.push(Cmd::Blurred { at: at as u32 });
    *seg = at as u32 + 1;
}

/// Ends the open draw call before instance `at` and makes that instance a
/// draw call of its own, bound to `image`.
fn isolate_image(cmds: &mut Vec<Cmd>, seg: &mut u32, at: usize, image: ImageId) {
    flush(cmds, seg, at);
    cmds.push(Cmd::Draw { start: at as u32, len: 1, image: Some(image) });
    *seg = at as u32 + 1;
}
