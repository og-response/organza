use std::borrow::Cow;
use std::collections::BinaryHeap;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use crate::access::Access;
use crate::changes::Changes;
use crate::color::Color;
use crate::drop::{Carry, Drops};
use crate::edit::{Clipboard, MemoryClipboard};
use crate::el::{
    AnyPressHandler, DragHandler, El, Handler, HoverHandler, KeyHandler, MetricsHandler, MoveHandler, Parts,
    PressHandler, Refine, SpanHandler, WheelHandler, div, finite_style,
};
use crate::geom::{Corners, Point, Rect, Size};
use crate::grid::{Grid, Track, clean_tracks};
use crate::hash::FastMap;
use crate::icon::{Icon, IconId};
use crate::image::{ImageFill, ImageSlot};
use crate::input::{Cursor, PressedLink};
use crate::layout::patches_in_place;
use crate::layout_cache::{Asked, LayoutCache};
use crate::layout_scratch::{Keeper, Scratch, Stack};
use crate::layout_types::Layout;
use crate::overlay::OpenOverlay;
use crate::pose::Pose;
use crate::rich::{Span, StyledSpan, joined, resolve_spans, same_run, shape_text};
use crate::scene::{Cmd, Instance};
use crate::shader::ShaderFill;
use crate::shadow::Shadows;
use crate::shared::{Pool, Shared};
use crate::style::{self, Dimension, Display, Overflow, Style};
use crate::text::{Ellipsis, FontId, LineSpan, ShapeCache, ShapedRun, TextBackend, TextStyle};
use crate::text_input::{Input, input_parts};
use crate::timing::{Anim, Shown, Timed, Timing, Velocity};

pub(crate) const NONE: u32 = u32::MAX;

/// A node handle. Stale handles (to removed nodes) are ignored by setters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    pub(crate) idx: u32,
    pub(crate) generation: u32,
}

impl NodeId {
    /// The handle as a number that no other node of its Ui has, for a system
    /// that names nodes by numbers.
    pub fn to_bits(self) -> u64 {
        u64::from(self.generation) << 32 | u64::from(self.idx)
    }
}

/// A ring drawn around the node's border box, outside it, as CSS `outline`
/// with `outline-offset`. Nothing inside the box is covered: `gap` px of the
/// box stay as they are between it and the ring.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Ring {
    /// The colour of the ring.
    pub color: Color,
    /// The width of the ring, in logical pixels.
    pub width: f32,
    /// The space between the box and the ring, in logical pixels.
    pub gap: f32,
}

impl Ring {
    fn lerp(self, to: Ring, t: f32) -> Ring {
        Ring { color: self.color.lerp(to.color, t), width: mix(self.width, to.width, t), gap: mix(self.gap, to.gap, t) }
    }
}

/// A linear gradient over the node's box. `angle` is in degrees and follows
/// CSS: 0 points to the top, 90 to the right.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Gradient {
    /// The angle in degrees, as CSS: 0 points to the top and 90 to the right.
    pub angle: f32,
    /// The colour at the start of the gradient.
    pub from: Color,
    /// The colour at the end of the gradient.
    pub to: Color,
}

impl Gradient {
    /// The gradient a fraction `t` of the way to `to`.
    fn lerp(self, to: Gradient, t: f32) -> Gradient {
        Gradient { angle: mix(self.angle, to.angle, t), from: self.from.lerp(to.from, t), to: self.to.lerp(to.to, t) }
    }
}

/// How a node and its subtree are moved: scaled and turned about the centre of
/// the node's border box, then moved by `translate` logical pixels. Layout does
/// not change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    /// The scale about the centre of the box. 1 is unchanged.
    pub scale: f32,
    /// The move in logical pixels, applied after the scale and the rotation.
    pub translate: Point,
    /// The rotation about the centre of the box, in degrees clockwise. 0 is unchanged.
    pub rotate: f32,
}

/// The cosine and sine of a rotation by `degrees`, exact for the quarter turns.
fn turn_of(degrees: f32) -> [f32; 2] {
    match degrees.rem_euclid(360.) {
        0. | 360. => NO_TURN,
        90. => [0., 1.],
        180. => [-1., 0.],
        270. => [0., -1.],
        d => {
            let (sin, cos) = d.to_radians().sin_cos();
            [cos, sin]
        }
    }
}

/// The cosine and sine of no rotation.
pub(crate) const NO_TURN: [f32; 2] = [1., 0.];

/// `v` turned about the origin by the rotation with this cosine and sine.
pub(crate) fn turned([cos, sin]: [f32; 2], v: Point) -> Point {
    Point { x: v.x * cos - v.y * sin, y: v.x * sin + v.y * cos }
}

impl Transform {
    /// No scale, no move and no rotation.
    pub const IDENTITY: Transform = Transform { scale: 1., translate: Point { x: 0., y: 0. }, rotate: 0. };

    /// Whether the transform changes nothing.
    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Whether the node shows at all: its scale is a positive finite number.
    pub fn is_drawable(&self) -> bool {
        self.scale > 0. && self.scale.is_finite()
    }

    /// The cosine and sine of the rotation.
    pub(crate) fn turn(self) -> [f32; 2] {
        if self.rotate == 0. { NO_TURN } else { turn_of(self.rotate) }
    }

    /// Maps a point of the node's box, `centre` being the centre of the box.
    pub(crate) fn apply(self, centre: Point, p: Point) -> Point {
        let turn = self.turn();
        if turn == NO_TURN {
            return self.moved(centre, p);
        }
        let v = turned(turn, Point { x: (p.x - centre.x) * self.scale, y: (p.y - centre.y) * self.scale });
        Point { x: centre.x + v.x + self.translate.x, y: centre.y + v.y + self.translate.y }
    }

    /// Maps a point as [`Self::apply`] does, without the rotation.
    pub(crate) fn moved(self, centre: Point, p: Point) -> Point {
        if self.scale == 1. && self.translate == Point::default() {
            return p;
        }
        Point {
            x: centre.x + (p.x - centre.x) * self.scale + self.translate.x,
            y: centre.y + (p.y - centre.y) * self.scale + self.translate.y,
        }
    }

    /// Undoes [`Self::apply`]: the point whose drawn place is `p`. None when
    /// the scale is not a positive finite number, since no point then lands on `p`.
    pub(crate) fn inverse(self, centre: Point, p: Point) -> Option<Point> {
        if self.is_identity() {
            return Some(p);
        }
        if !self.is_drawable() {
            return None;
        }
        let v = Point { x: p.x - centre.x - self.translate.x, y: p.y - centre.y - self.translate.y };
        let [cos, sin] = self.turn();
        let v = if [cos, sin] == NO_TURN { v } else { turned([cos, -sin], v) };
        Some(Point { x: centre.x + v.x / self.scale, y: centre.y + v.y / self.scale })
    }

    /// The cut `r` of what is above the node, as the content of the node has it
    /// for the point `p` above: the box that [`Self::inverse`] maps `r` to, for
    /// the same `centre`. Under a rotation the box would lie askew, so `p` is
    /// tested here: outside `r` nothing is left, and inside it all is.
    pub(crate) fn inverse_cut(self, centre: Point, r: Rect, p: Point) -> Option<Rect> {
        if self.turn() != NO_TURN {
            return r.contains(p).then_some(Rect::new(-1e7, -1e7, 2e7, 2e7));
        }
        let a = self.inverse(centre, Point { x: r.x, y: r.y })?;
        let b = self.inverse(centre, Point { x: r.right(), y: r.bottom() })?;
        Some(Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs()))
    }
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// What a node draws of itself, apart from text.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    /// The background colour.
    pub bg: Color,
    /// The border colour.
    pub border_color: Color,
    /// The corner radii, in logical pixels.
    pub radius: Corners,
    /// The shadows, the first on top. Outer ones are drawn under the box, inset ones on its fill, image and border.
    pub shadows: Shadows,
    /// The focus ring, if any.
    pub ring: Option<Ring>,
    /// The gradient fill, if any. It replaces the background.
    pub gradient: Option<Gradient>,
    /// The image drawn over the background.
    pub image: Option<ImageFill>,
    /// The shader that fills the box over the background, in place of the image.
    pub shader: Option<Box<ShaderFill>>,
    /// The colour of the text and the icons of the node and of what is in it, in
    /// place of the one they inherit. Text, icons and elements inside with a
    /// colour of their own keep it. `None` leaves the inherited colour.
    pub text_color: Option<Color>,
    /// The gradient that the node's own text or icon is filled with, in place of
    /// its colour. It runs over the node's box, and what is in the node does not
    /// inherit it.
    pub text_gradient: Option<Gradient>,
    /// How much of what is drawn behind the node is blurred in its box, as the
    /// radius of CSS `backdrop-filter: blur()`, in logical pixels. 0 for none.
    pub backdrop_blur: f32,
    /// The opacity, from 0 to 1.
    pub opacity: f32,
    /// The transform of the node and its subtree.
    pub transform: Transform,
    /// How the node and its subtree stand in depth.
    pub pose: Pose,
}

impl Paint {
    /// What a node draws that sets nothing.
    pub(crate) const NOTHING: Self = Self {
        bg: Color::TRANSPARENT,
        border_color: Color::TRANSPARENT,
        radius: Corners { tl: 0., tr: 0., br: 0., bl: 0. },
        shadows: Shadows::NONE,
        ring: None,
        gradient: None,
        image: None,
        shader: None,
        text_color: None,
        text_gradient: None,
        backdrop_blur: 0.,
        opacity: 1.,
        transform: Transform::IDENTITY,
        pose: Pose::FLAT,
    };
}

impl Default for Paint {
    fn default() -> Self {
        Self::NOTHING
    }
}

/// A logical extent the layout can use: finite and not negative. Any other value keeps `last`.
fn sane_extent(v: f32, last: f32) -> f32 {
    if v.is_finite() && v >= 0. { v } else { last }
}

/// A scale the encoder can use: finite and above 0. Any other value keeps `last`.
fn sane_scale(v: f32, last: f32) -> f32 {
    if v.is_finite() && v > 0. { v } else { last }
}

/// `a` at 0 and `b` at 1. Equal ends give that value at every `t`: a change
/// that leaves a value alone must not move it by rounding.
pub(crate) fn mix(a: f32, b: f32, t: f32) -> f32 {
    if a == b { a } else { a * (1. - t) + b * t }
}

impl Paint {
    /// The paint a fraction `t` of the way to `to`: 0 is this paint, 1 is
    /// `to`. Outer shadows move to outer ones and inset shadows to inset ones,
    /// each to the one at its place. A missing shadow moves as the other shadow
    /// in a transparent colour. A missing gradient moves as a flat gradient in the background
    /// colour. The image is `to`'s: images do not ease. The colours and numbers of a shader do, while it is the same one. So is the colour or the gradient of
    /// the text when only one of the two sets it, as the other end is what the node inherits.
    pub fn lerp(&self, to: &Paint, t: f32) -> Paint {
        let gradient = match (self.gradient, to.gradient) {
            (None, None) => None,
            (a, b) => {
                let flat = |angle: f32, bg: Color| Gradient { angle, from: bg, to: bg };
                let (a, b) = match (a, b) {
                    (Some(a), Some(b)) => (a, b),
                    (Some(a), None) => (a, flat(a.angle, to.bg)),
                    (None, Some(b)) => (flat(b.angle, self.bg), b),
                    (None, None) => unreachable!(),
                };
                Some(a.lerp(b, t))
            }
        };
        let ring = match (self.ring, to.ring) {
            (None, None) => None,
            (a, b) => {
                let clear = |r: Ring| Ring { color: Color::TRANSPARENT, ..r };
                let (a, b) = match (a, b) {
                    (Some(a), Some(b)) => (a, b),
                    (Some(a), None) => (a, clear(a)),
                    (None, Some(b)) => (clear(b), b),
                    (None, None) => unreachable!(),
                };
                Some(a.lerp(b, t))
            }
        };
        let r = (self.radius, to.radius);
        Paint {
            bg: self.bg.lerp(to.bg, t),
            border_color: self.border_color.lerp(to.border_color, t),
            radius: Corners {
                tl: mix(r.0.tl, r.1.tl, t),
                tr: mix(r.0.tr, r.1.tr, t),
                br: mix(r.0.br, r.1.br, t),
                bl: mix(r.0.bl, r.1.bl, t),
            },
            shadows: self.shadows.lerp(&to.shadows, t),
            ring,
            gradient,
            image: to.image,
            shader: match (&self.shader, &to.shader) {
                (Some(a), Some(b)) if a != b => Some(Box::new(a.lerp(b, t))),
                (_, b) => b.clone(),
            },
            text_color: match (self.text_color, to.text_color) {
                (Some(a), Some(b)) => Some(a.lerp(b, t)),
                (_, b) => b,
            },
            text_gradient: match (self.text_gradient, to.text_gradient) {
                (Some(a), Some(b)) => Some(a.lerp(b, t)),
                (_, b) => b,
            },
            backdrop_blur: mix(self.backdrop_blur, to.backdrop_blur, t),
            opacity: mix(self.opacity, to.opacity, t),
            transform: Transform {
                scale: mix(self.transform.scale, to.transform.scale, t),
                translate: Point {
                    x: mix(self.transform.translate.x, to.transform.translate.x, t),
                    y: mix(self.transform.translate.y, to.transform.translate.y, t),
                },
                rotate: mix(self.transform.rotate, to.transform.rotate, t),
            },
            pose: self.pose.lerp(to.pose, t),
        }
    }
}

/// The most text parts of removed nodes kept for new texts.
pub(crate) const SPARE_TEXTS: usize = 512;
/// A removed text part whose lines have room for more than this is not kept.
const SPARE_TEXT_LINES: usize = 16;
/// Nor is the memory of a cut with room for more glyphs than this.
const SPARE_CUT_GLYPHS: usize = 256;
/// A freed node keeps the room of its children for the node that takes its place, up to this many.
const KEPT_CHILDREN: usize = 16;
/// Freed layers keep the room of their lists for the layers that take their places: this many of them, each with
/// room for up to `KEPT_LAYER_INSTANCES` instances.
pub(crate) const KEPT_LAYERS: usize = 64;
const KEPT_LAYER_INSTANCES: usize = 256;

pub(crate) struct TextNode {
    /// The text. A new text is written into its buffer, which keeps its room.
    pub text: String,
    pub style: Rc<TextStyle>,
    pub font: FontId,
    /// The spans of a rich text. Empty for a plain text.
    pub spans: Box<[StyledSpan]>,
    pub run: Option<Rc<ShapedRun>>,
    pub lines: Vec<LineSpan>,
    /// The width `lines` were wrapped at; NaN when they are stale.
    pub lines_width: f32,
    /// The shaped "…" when the line limit cut the text in `lines`. For a text that is cut in its middle or at its start, all that
    /// is drawn: the glyphs that stay, with the "…" between them. `None` when nothing is cut.
    pub cut: Option<Rc<ShapedRun>>,
}

impl TextNode {
    /// Whether the text is cut in its middle or at its start when it does not fit.
    pub(crate) fn cuts_inside(&self) -> bool {
        let one_line = self.style.max_lines == 1 || (self.style.max_lines > 0 && !self.style.wrap);
        self.style.ellipsis != Ellipsis::End && one_line && !self.text.contains('\n')
    }

    /// The run that `lines` are the lines of, and the "…" after the last one.
    pub(crate) fn drawn(&self) -> (Option<&Rc<ShapedRun>>, Option<&Rc<ShapedRun>>) {
        match &self.cut {
            Some(cut) if self.cuts_inside() => (Some(cut), None),
            cut => (self.run.as_ref(), cut.as_ref()),
        }
    }

    /// Whether the text is one whole line at any width.
    pub(crate) fn one_line(&self) -> bool {
        !self.style.wrap && self.style.max_lines == 0
    }

    /// The width the lines of the text are made for, in a content box `content_w` wide.
    pub(crate) fn wrap_width(&self, content_w: f32) -> f32 {
        if self.one_line() { f32::INFINITY } else { content_w }
    }
}

/// What kind of layer a node roots: the page's, a scrolling one or a cached one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    /// The page's own layer and the overlay host's layer.
    Root,
    /// Children scroll on the axes their overflow makes `Scroll`, and are
    /// clipped to the padding box.
    Scroll,
    /// Children are cached in their own buffer. They are clipped only if
    /// the node clips.
    Cached,
}

/// What is drawn below a node in its layer must weigh at least this much for
/// the node to become a fade group when its opacity changes. See [`Ui::is_large`].
pub(crate) const FADE_MIN_WEIGHT: u32 = 32;

/// How far apart the points are that a layer can be encoded from. At twice as far from its point, an `f32` is still
/// 1/64 of a pixel fine.
pub(crate) const BASE_STEP: f32 = 65536.;

/// The base for a scroll of `at`: the one it has, `base`, unless `at` is above it or more than two steps below. A
/// scroll to and fro over one place so changes it once.
fn base_near(base: f32, at: f32) -> f32 {
    if (base..=base + 2. * BASE_STEP).contains(&at) { base } else { (at / BASE_STEP).floor() * BASE_STEP }
}

pub(crate) struct Layer {
    pub live: bool,
    pub root: u32,
    pub kind: LayerKind,
    pub instances: Vec<Instance>,
    pub cmds: Vec<Cmd>,
    pub version: u64,
    /// Counts encodes. A node holds instances in this layer only if it was
    /// encoded in the latest one.
    pub epoch: u32,
    /// Whether the layer must be encoded again. With `partial` unset every
    /// node is emitted again; with it set, only the touched nodes are, and
    /// the rest of the instances are copied.
    pub needs_encode: bool,
    pub partial: bool,
    /// The buffer a partial encode writes into before the swap. It belongs
    /// to this layer, so no layer keeps the capacity of another.
    pub spare: Vec<Instance>,
    /// The frame that last wrote into `spare`, or into `spare_cmds` while `spare` has no room.
    /// See [`Ui::drop_old_spares`].
    pub spare_frame: u64,
    /// The draw calls of the encode before the last, kept for their room.
    pub spare_cmds: Vec<Cmd>,
    /// Which instances changed at which version, for the renderers' partial copies.
    pub changes: Changes,
    /// How far the children are scrolled. Set with [`Layer::scroll_to`].
    pub scroll: Point,
    /// The point of the content that the instances are relative to. It stays near the scroll, so that a row
    /// millions of pixels down is drawn as finely as the first one. It is 0 in a layer that never scrolled far.
    pub base: Point,
    /// The nodes touched directly since the last encode. A partial encode
    /// may write their subtrees in place.
    pub dirty: Vec<u32>,
}

impl Layer {
    /// Whether a walk through the layer covers `n`: every node of the layer, and
    /// its root only when the layer emits its root. A walk stops at the root of
    /// a layer that is not a root layer, so the marks of the layer above stay.
    pub(crate) fn walks(&self, n: u32) -> bool {
        n != NONE && (n != self.root || self.kind == LayerKind::Root)
    }

    /// Where the root's border box lies in the coordinates of the instances.
    pub(crate) fn origin(&self) -> Point {
        Point { x: 0. - self.base.x, y: 0. - self.base.y }
    }

    /// Scrolls the children to `to`. The layer is encoded again only when that is far from its base.
    pub(crate) fn scroll_to(&mut self, to: Point) {
        self.scroll = to;
        if self.kind == LayerKind::Root {
            return;
        }
        let base = Point { x: base_near(self.base.x, to.x), y: base_near(self.base.y, to.y) };
        if base != self.base {
            self.base = base;
            self.mark_whole();
        }
    }

    /// Asks for an encode of every node in the layer.
    pub(crate) fn mark_whole(&mut self) {
        self.needs_encode = true;
        self.partial = false;
    }

    /// Asks for an encode in which only the touched nodes are emitted again.
    /// A whole encode asked for before stays whole.
    pub(crate) fn mark_partial(&mut self) {
        if !self.needs_encode {
            self.needs_encode = true;
            self.partial = true;
        }
    }
}

#[derive(Default)]
pub(crate) struct Handlers {
    pub on_click: Option<Handler>,
    pub on_scroll: Option<Handler>,
    pub on_metrics: Option<Box<MetricsHandler>>,
    pub on_key: Option<KeyHandler>,
    pub on_wheel: Option<WheelHandler>,
    pub on_drag: Option<DragHandler>,
    pub on_press: Option<PressHandler>,
    pub on_any_press: Option<AnyPressHandler>,
    pub on_hover: Option<HoverHandler>,
    pub on_move: Option<MoveHandler>,
    pub on_focus_visible: Option<HoverHandler>,
    /// Called with the index of the clicked link span of a rich text.
    pub on_span: Option<Box<SpanHandler>>,
    /// Set by `open_overlay`: called when a press lands outside the overlay, or Escape is pressed.
    pub on_dismiss: Option<Handler>,
    pub cursor: Option<Cursor>,
    /// The system's glass behind the node.
    pub glass: Option<crate::glass::Glass>,
    /// Whether a drag in the node selects the text below it.
    pub selectable: bool,
    /// Whether the text of the node is left out of the region around it.
    pub unselectable: bool,
    /// The fill of the text selected in the node. See [`El::selection_color`].
    pub selection_color: Option<Color>,
    /// Whether the node and its subtree are turned off. See [`El::disabled`].
    pub disabled: bool,
    /// Whether what is in the node is wrong. See [`El::invalid`].
    pub invalid: bool,
    /// How the node looks while it is turned off or wrong.
    pub marks: Marks,
    /// Whether a press on the node moves the window. See [`El::window_drag`].
    pub window_drag: bool,
    /// Whether the node is the window's maximize button. See [`El::window_maximize_button`].
    pub window_maximize_button: bool,
    /// The drag and drop of the node, if it has any.
    pub drops: Option<Box<Drops>>,
}

/// How a node looks while it is turned off or wrong, over what it shows else. See [`El::disabled_opacity`] and
/// [`El::invalid_border_color`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    pub off: Option<f32>,
    pub wrong: Option<Color>,
}

/// Whether any state of a node moves it. Such a node roots a layer of its
/// own, so its subtree moves with it without being encoded again.
fn moves(paint: &Paint, hover: Option<&StatePaint>, active: Option<&StatePaint>) -> bool {
    !paint.moved().is_identity() || [hover, active].into_iter().flatten().any(|s| !s.paint.moved().is_identity())
}

/// Whether `handlers` say how the node looks while it is turned off or wrong.
pub(crate) fn marked(handlers: Option<&Handlers>) -> bool {
    handlers.is_some_and(|h| h.marks != Marks::default())
}

/// How a node looks in one state: its base paint with some parts replaced.
pub(crate) struct StatePaint {
    pub refine: Refine,
    pub paint: Paint,
}

impl StatePaint {
    pub(crate) fn new(refine: Refine, base: &Paint) -> Box<StatePaint> {
        let paint = refine.apply(base);
        Box::new(StatePaint { refine, paint })
    }
}

pub(crate) struct Node {
    pub generation: u32,
    pub live: bool,
    pub parent: u32,
    pub children: Vec<u32>,
    /// The layout style. Nodes with the same one share it.
    pub style: Shared<Style>,
    /// What the node draws of itself in no special state. Nodes with the same one share it.
    pub paint: Shared<Paint>,
    pub hovered: bool,
    pub pressed: bool,
    /// Whether the node can take the focus.
    pub focusable: bool,
    /// The place of the node in Tab order within its focus root. See [`El::tab_index`].
    pub tab_index: i16,
    /// Whether a child of the node has, or had, an index in depth, so that its children may be drawn in another order
    /// than they have in the tree. See [`Ui::drawn_order`].
    pub stacks: bool,
    /// Whether the node and its subtree are skipped by the pointer.
    pub ignores_pointer: bool,
    pub focused: bool,
    pub text: Option<Box<TextNode>>,
    /// What few nodes have.
    pub rare: RareBox,
    pub ts: Rc<TextStyle>,
    /// Whether an ancestor may change the text colour this node inherits: the
    /// nearest one that `tints`. See [`Ui::text_color_of`].
    pub tinted: bool,
    /// Whether a paint of the node sets a text colour.
    pub tints: bool,
    /// Whether the node sets its own text colour, so it inherits none.
    pub own_text_color: bool,
    /// Whether the node is a text that is one whole line at any width.
    pub one_line: bool,
    /// The questions the parent asked this node and the answers it gave.
    pub cache: LayoutCache,
    /// Whether the node is in [`Ui::layout_changes`]: marked since the last pass.
    pub layout_marked: bool,
    /// Whether the node waits in the layout queue of the running pass.
    pub layout_queued: bool,
    pub layout: Layout,
    /// The layer this node's own paint is encoded into.
    pub layer: u32,
    /// The layer holding this node's children, if it roots one.
    pub own_layer: u32,
    pub inst_start: u32,
    pub inst_len: u32,
    pub inst_epoch: u32,
    /// How many instances the node and its subtree emitted together, from `inst_start`.
    pub sub_len: u32,
    /// The origin, opacity and clip the node was last emitted with.
    pub drawn_origin: Point,
    pub drawn_opacity: f32,
    pub drawn_clip: [f32; 4],
    /// Whether the node or something below it in its layer changed since the layer was encoded.
    pub touched: bool,
    /// Whether the subtree has no child layer and no image, so an encode may copy it.
    pub copyable: bool,
    /// Whether the node is a fade group: its own paint and its children are
    /// encoded at 1 and drawn with its opacity by the plan, so changing that
    /// opacity changes no instance.
    pub fades: bool,
    /// Whether the node's own paint is drawn by calls of its own, which the plan
    /// turns: a rotation changes no instance. An encode sets it when the node is
    /// rotated, see `Ui::rotates`, and clears it when it is not. Between two
    /// encodes a node whose angle is 0 again keeps it.
    pub turns: bool,
    /// What the node's text kept of its instances when it was last emitted: its
    /// glyph count plus one, or its room with `scene::HELD_ROOM` set. See `scene::next_held`.
    pub held: u16,
    pub paint_queued: bool,
    /// Whether the node looks otherwise while it is turned off or wrong: see [`Marks`].
    pub marked: bool,
    /// What hit testing keeps of the node.
    pub memo: crate::hit::HitMemo,
}

/// What few nodes have, in one box so that the others pay one pointer for all of it.
pub(crate) struct Rare {
    /// The grid part: the tracks of a grid container, and where the node goes in a grid.
    pub grid: Option<Box<Grid>>,
    /// The paint shown under the pointer, if the node sets one.
    pub hover: Option<Box<StatePaint>>,
    /// The paint shown while the node is pressed, if it sets one.
    pub active: Option<Box<StatePaint>>,
    /// The paint shown while the node has the focus from the keyboard, if it sets one.
    pub focus: Option<Box<StatePaint>>,
    /// How changes to the paint run, if the node has a transition.
    pub transition: Option<Box<Timing>>,
    /// The transition running now, if any.
    pub anim: Option<Box<Anim>>,
    pub handlers: Option<Box<Handlers>>,
    /// The state of a text input. Its one child is the field holding the text.
    pub input: Option<Box<Input>>,
    pub painter: Option<crate::canvas::Painter>,
    /// How the app draws the letters of the text, when it does so itself.
    pub letters: Option<crate::scene::LetterPaint>,
    /// What the app says about the node for a screen reader. None when it says nothing.
    pub access: Option<Box<Access>>,
    pub icon: Option<IconId>,
    /// The place of the node among its siblings in depth. See [`El::z_index`].
    pub z_index: i16,
}

impl Rare {
    const NONE: Self = Self {
        grid: None,
        hover: None,
        active: None,
        focus: None,
        transition: None,
        anim: None,
        handlers: None,
        input: None,
        painter: None,
        letters: None,
        access: None,
        icon: None,
        z_index: 0,
    };

    fn is_none(&self) -> bool {
        #[rustfmt::skip]
        let Self {
            grid, hover, active, focus, transition, anim, handlers, input, painter, letters, access, icon, z_index,
        } = self;
        let states = hover.is_none() && active.is_none() && focus.is_none();
        let paint = transition.is_none() && anim.is_none() && painter.is_none() && letters.is_none() && icon.is_none();
        states && paint && grid.is_none() && handlers.is_none() && input.is_none() && access.is_none() && *z_index == 0
    }
}

/// The [`Rare`] of a node. Reading one that the node does not have finds nothing in it. Writing makes the box, so what
/// only changes a part that is there goes through [`RareBox::get_mut`].
#[derive(Default)]
pub(crate) struct RareBox(Option<Box<Rare>>);

impl RareBox {
    /// No box when `rare` has nothing.
    fn new(rare: Rare) -> Self {
        Self((!rare.is_none()).then(|| Box::new(rare)))
    }

    pub fn get_mut(&mut self) -> Option<&mut Rare> {
        self.0.as_deref_mut()
    }

    #[cfg(test)]
    pub fn is_made(&self) -> bool {
        self.0.is_some()
    }
}

impl Deref for RareBox {
    type Target = Rare;
    #[inline(always)]
    fn deref(&self) -> &Rare {
        const NONE: &Rare = &Rare::NONE;
        self.0.as_deref().unwrap_or(NONE)
    }
}

impl DerefMut for RareBox {
    fn deref_mut(&mut self) -> &mut Rare {
        self.0.get_or_insert_with(|| Box::new(Rare::NONE))
    }
}

impl Node {
    /// The node's box inside its border and padding, when the node's top-left
    /// corner is at `origin`.
    pub fn content_box(&self, origin: Point) -> Rect {
        let (size, pad, b) = (self.layout.size, self.layout.padding, self.layout.border);
        Rect::new(
            origin.x + pad.left + b.left,
            origin.y + pad.top + b.top,
            size.width - pad.left - pad.right - b.left - b.right,
            size.height - pad.top - pad.bottom - b.top - b.bottom,
        )
    }

    /// The layer the node is drawn in: its own layer if it has one, else the layer it is in.
    pub fn draw_layer(&self) -> u32 {
        if self.own_layer != NONE { self.own_layer } else { self.layer }
    }

    /// The padding box: the border box inside its border, when the node's
    /// top-left corner is at `origin`.
    pub fn padding_box(&self, origin: Point) -> Rect {
        let (size, b) = (self.layout.size, self.layout.border);
        Rect::new(origin.x + b.left, origin.y + b.top, size.width - b.left - b.right, size.height - b.top - b.bottom)
    }

    /// Whether the node cuts its children to its padding box.
    pub fn clips(&self) -> bool {
        self.style.overflow.x != Overflow::Visible || self.style.overflow.y != Overflow::Visible
    }

    /// The paint the node shows: pressed wins over focus, and focus over hover.
    pub fn paint(&self) -> &Paint {
        match (&self.rare.active, &self.rare.focus, &self.rare.hover) {
            (Some(a), _, _) if self.pressed => &a.paint,
            (_, Some(f), _) if self.focused => &f.paint,
            (_, _, Some(h)) if self.hovered => &h.paint,
            _ => &self.paint,
        }
    }

    /// Whether a paint the node may show sets a text colour.
    fn sets_text_color(&self) -> bool {
        let states = [&self.rare.hover, &self.rare.active, &self.rare.focus];
        self.paint.text_color.is_some()
            || states.into_iter().flatten().any(|s| s.paint.text_color.is_some())
            || self.rare.anim.as_deref().is_some_and(|a| a.from.text_color.is_some())
    }

    pub fn moves(&self) -> bool {
        moves(&self.paint, self.rare.hover.as_deref(), self.rare.active.as_deref())
    }

    /// How the node looks while it is turned off or wrong.
    pub fn marks(&self) -> Marks {
        self.rare.handlers.as_ref().map(|h| h.marks).unwrap_or_default()
    }

    /// The border colour of the state that the node shows, when that state is one that the user is in just now.
    fn state_border(&self) -> Option<Color> {
        match (&self.rare.active, &self.rare.focus) {
            (Some(a), _) if self.pressed => a.refine.border_color,
            (_, Some(f)) if self.focused => f.refine.border_color,
            _ => None,
        }
    }

    /// Whether a drag in the node selects the text below it.
    pub fn selectable(&self) -> bool {
        self.rare.handlers.as_ref().is_some_and(|h| h.selectable)
    }

    /// Whether the node itself is turned off. See [`El::disabled`].
    pub fn disabled(&self) -> bool {
        self.rare.handlers.as_ref().is_some_and(|h| h.disabled)
    }

    /// Whether the node itself is said to be wrong. See [`El::invalid`].
    pub fn invalid(&self) -> bool {
        self.rare.handlers.as_ref().is_some_and(|h| h.invalid)
    }

    pub fn cursor(&self) -> Option<Cursor> {
        self.rare.handlers.as_ref().and_then(|h| h.cursor)
    }
}

/// Counters for the frame being built, reset by [`Ui::prepare`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    /// Layout passes run this frame.
    pub layout_runs: u32,
    /// Nodes whose layout was computed this frame.
    pub nodes_laid_out: u32,
    /// Layers encoded again this frame.
    pub layers_encoded: u32,
    /// Instances written by encoding this frame.
    pub instances_encoded: u32,
    /// Instances copied from the last encode of their layer this frame, instead of being written again.
    pub instances_copied: u32,
    /// Nodes whose instances were patched in place this frame.
    pub patches: u32,
    /// Text runs looked up in the shape cache this frame, whether found there or not.
    pub shapes: u32,
}

/// A retained tree of nodes built from [`El`]s, laid out, encoded into GPU instances and patched in place.
/// Methods take a [`NodeId`]. A stale id, one whose node was removed, is ignored.
///
/// Mounting, layout, encoding and hit testing walk the tree by recursion, so
/// keep it under 500 levels deep. On a main thread with 8 MB of stack, a debug
/// build overflows near 570 levels and a release build near 2 100.
pub struct Ui {
    pub(crate) nodes: Vec<Node>,
    pub(crate) free: Vec<u32>,
    /// The generation a node in a new slot starts with: above that of every slot a trim cut off.
    pub(crate) first_generation: u32,
    /// The text parts of removed nodes, kept for the next texts that are mounted. They stay in their boxes, which a
    /// node holds.
    #[allow(clippy::vec_box)]
    pub(crate) spare_texts: Vec<Box<TextNode>>,
    /// Text styles of removed nodes that nothing else held, kept for new nodes that refine their style.
    pub(crate) spare_styles: Vec<Rc<TextStyle>>,
    /// The text style of the root. A removed node holds it in place of its own.
    base_style: Rc<TextStyle>,
    /// The styles and the paints that new nodes may share with the ones before.
    pub(crate) styles: Pool<Style>,
    pub(crate) paints: Pool<Paint>,
    pub(crate) layers: Vec<Layer>,
    free_layers: Vec<u32>,
    /// How many freed layers kept the room of their lists.
    pub(crate) kept_layers: usize,
    /// The largest list of a layer freed since the last frame that kept none. A layer that is new in the next frame is
    /// encoded into it, and the frame drops it.
    pub(crate) freed_instances: Vec<Instance>,
    /// The top node: the root layer's root. It is the user's element, or a
    /// full-size parent of it when the element asks for a layer.
    pub(crate) root: u32,
    /// The user's element, the one [`Ui::root`] returns.
    pub(crate) page: u32,
    pub(crate) text: Box<dyn TextBackend>,
    pub(crate) shapes: ShapeCache,
    pub(crate) viewport: Size,
    pub(crate) scale: f32,
    pub(crate) layout_dirty: bool,
    /// Nodes marked for layout since the last pass. See [`Ui::layout`].
    pub(crate) layout_changes: Stack<u32>,
    /// The queue of the running pass: (depth, index), the deepest node first.
    pub(crate) layout_queue: BinaryHeap<(u32, u32)>,
    /// The most nodes the queue held in the running pass, and when it gives room back.
    pub(crate) layout_queue_peak: usize,
    pub(crate) layout_queue_keeper: Keeper,
    /// The questions a node held while a pass asks them again.
    pub(crate) layout_asked: Vec<Asked>,
    /// The working memory of the layout.
    pub(crate) layout_scratch: Scratch,
    /// Layouts computed in the tests, not from the cache. See `layout_tests`.
    #[cfg(test)]
    pub(crate) computed: u32,
    pub(crate) frame: u64,
    pub(crate) hovered: u32,
    pub(crate) pressed: u32,
    /// The link span the pointer went down on, until it is released.
    pub(crate) pressed_link: Option<PressedLink>,
    /// The node whose pressed paint is shown.
    pub(crate) active_node: u32,
    pub(crate) pointer: Option<Point>,
    /// The modifier keys held, as the platform last said.
    pub(crate) modifiers: crate::input::KeyModifiers,
    /// Set when layout, a scroll or a transform may have moved what is under
    /// the pointer. The next frame hit-tests again and clears it.
    pub(crate) hover_stale: bool,
    /// Scroll containers whose offset a layout clamped, not yet settled by a frame.
    pub(crate) scroll_moved: Vec<NodeId>,
    pub(crate) wants_frame: bool,
    /// Set by [`Ui::request_frame`]. A frame clears it at its start, so a request made during the frame is kept.
    pub(crate) requested: bool,
    /// When the app asked for a frame.
    pub(crate) wake: Option<std::time::Instant>,
    /// When something changes how it looks by itself, as the caret does.
    pub(crate) redraw: Option<std::time::Instant>,
    pub(crate) wants_tick: bool,
    pub(crate) work: FrameStats,
    pub(crate) last_stats: FrameStats,
    pub(crate) scratch: Vec<Instance>,
    pub(crate) glyph_memo: crate::glyph_memo::GlyphMemo,
    /// The buffers of a partial encode written in place. Kept, so a warm frame allocates nothing.
    pub(crate) in_place_job: crate::scene::InPlace,
    /// The ranges a partial encode wrote, kept for their room between encodes.
    pub(crate) encode_changed: Vec<std::ops::Range<u32>>,
    pub(crate) plan: Vec<crate::scene::DrawItem>,
    pub(crate) paint_dirty: Vec<u32>,
    /// The time transitions run by, set by [`Ui::advance_to`].
    pub(crate) now: std::time::Instant,
    /// Nodes with a transition running, in no particular order.
    pub(crate) animating: Vec<u32>,
    /// The timed animations, in the order they started.
    pub(crate) timed: Vec<Timed>,
    /// The timers that wait.
    pub(crate) timers: Vec<crate::timing::Timer>,
    /// The serial of the last timed animation started.
    pub(crate) timed_serial: u64,
    pub(crate) reduced: bool,
    pub(crate) images: Vec<ImageSlot>,
    pub(crate) free_images: Vec<u32>,
    pub(crate) icons: Vec<Icon>,
    /// Icon masks in the atlas, by icon index and device size.
    pub(crate) icon_masks: FastMap<(u32, u32, u32), [u16; 4]>,
    /// The earliest time the text atlas may start over again, set when a
    /// start over left a glyph or mask out.
    pub(crate) atlas_hold: Option<std::time::Instant>,
    /// Whether a start over was asked for during the hold, and waits for it to end.
    pub(crate) atlas_owed: bool,
    /// The focused node, or NONE.
    pub(crate) focused: u32,
    /// The node that had the focus before, from which Tab goes on when nothing has it.
    pub(crate) focus_left: Option<NodeId>,
    /// Whether the focus came from the keyboard, so the focused node shows its focus paint.
    pub(crate) focus_keyboard: bool,
    /// The node whose shown focus the `on_focus_visible` handlers were last told of.
    pub(crate) focus_told: Option<NodeId>,
    /// The nodes with an `on_focus_visible` handler that it was in, innermost first.
    pub(crate) focus_in: Vec<NodeId>,
    /// Whether the last press was of a key. See [`Ui::used_keyboard`].
    pub(crate) key_last: bool,
    /// Whether the pointer is a finger. See [`Ui::pointer_is_finger`].
    pub(crate) finger: bool,
    /// Whether the primary button is down. See [`Ui::is_button_down`].
    pub(crate) button_down: bool,
    /// The text input a primary press is selecting in, or NONE.
    pub(crate) drag_input: u32,
    /// The node whose `on_drag` handler gets the drag of the primary press, or NONE.
    pub(crate) node_drag: u32,
    /// The pointer's last position during a node drag.
    pub(crate) node_drag_at: Point,
    /// The value a press holds, and the files over the window.
    pub(crate) carry: Carry,
    pub(crate) clipboard: Box<dyn Clipboard>,
    /// The text selected on the page, outside the inputs.
    pub(crate) selection: Option<crate::selection::TextSelection>,
    /// The time, place, button and count of the last press.
    pub(crate) last_press: Option<(std::time::Instant, Point, crate::input::PointerButton, u32)>,
    /// The root of the overlays. It is the size of the window, and its children are the overlays.
    pub(crate) overlay_host: u32,
    /// The open overlays, bottom first.
    pub(crate) open_overlays: Vec<OpenOverlay>,
    /// The nodes with an `on_hover` handler that the pointer is in, innermost first.
    pub(crate) entered: Vec<NodeId>,
    /// The nodes with an `on_scroll_metrics` handler. Freeing a node removes it.
    pub(crate) metric_nodes: Vec<NodeId>,
    /// The nodes with a shader. Freeing a node removes it.
    pub(crate) moving: Vec<crate::shader::Moving>,
    /// The nodes with glass. Freeing a node removes it.
    pub(crate) glass_nodes: Vec<NodeId>,
    /// Whether the platform draws the glass.
    pub(crate) native_glass: bool,
    /// Whether the processor draws the page, as the platform said.
    pub(crate) drawn_in_software: bool,
    /// Whether the glass is dark, when the page said so.
    pub(crate) dark_glass: Option<bool>,
    /// The window around the page: its zoom, and what the page asks of it.
    pub(crate) window: crate::window::Window,
    /// The parts of the page that follow from a state.
    pub(crate) views: crate::view::Views,
}

impl Ui {
    /// Builds a tree with `root` as the page, for a window of `viewport` logical pixels at `scale` device pixels per logical pixel.
    /// `text` shapes and rasterises the text. Nothing is laid out until [`Ui::prepare`].
    pub fn new(text: Box<dyn TextBackend>, viewport: Size, scale: f32, root: El) -> Ui {
        let viewport = Size { w: sane_extent(viewport.w, 0.), h: sane_extent(viewport.h, 0.) };
        let scale = sane_scale(scale, 1.);
        let mut ui = Ui {
            nodes: Vec::new(),
            free: Vec::new(),
            first_generation: 0,
            spare_texts: Vec::new(),
            spare_styles: Vec::new(),
            base_style: Rc::new(TextStyle::default()),
            styles: Pool::default(),
            paints: Pool::default(),
            layers: Vec::new(),
            free_layers: Vec::new(),
            kept_layers: 0,
            freed_instances: Vec::new(),
            root: NONE,
            page: NONE,
            text,
            shapes: ShapeCache::default(),
            viewport,
            scale,
            layout_dirty: true,
            layout_changes: Stack::default(),
            layout_queue: BinaryHeap::new(),
            layout_queue_peak: 0,
            layout_queue_keeper: Keeper::default(),
            layout_asked: Vec::new(),
            layout_scratch: Scratch::default(),
            #[cfg(test)]
            computed: 0,
            frame: 0,
            hovered: NONE,
            pressed: NONE,
            pressed_link: None,
            active_node: NONE,
            pointer: None,
            modifiers: Default::default(),
            hover_stale: false,
            scroll_moved: Vec::new(),
            wants_frame: true,
            requested: false,
            wake: None,
            redraw: None,
            wants_tick: false,
            work: FrameStats::default(),
            last_stats: FrameStats::default(),
            scratch: Vec::new(),
            glyph_memo: Default::default(),
            in_place_job: Default::default(),
            encode_changed: Vec::new(),
            plan: Vec::new(),
            paint_dirty: Vec::new(),
            now: std::time::Instant::now(),
            animating: Vec::new(),
            timed: Vec::new(),
            timers: Vec::new(),
            timed_serial: 0,
            reduced: false,
            images: Vec::new(),
            free_images: Vec::new(),
            icons: Vec::new(),
            icon_masks: FastMap::default(),
            atlas_hold: None,
            atlas_owed: false,
            focused: NONE,
            focus_left: None,
            focus_keyboard: false,
            focus_told: None,
            focus_in: Vec::new(),
            key_last: false,
            finger: false,
            button_down: false,
            drag_input: NONE,
            node_drag: NONE,
            node_drag_at: Point::default(),
            carry: Carry::default(),
            clipboard: Box::new(MemoryClipboard::default()),
            selection: None,
            last_press: None,
            overlay_host: NONE,
            open_overlays: Vec::new(),
            entered: Vec::new(),
            metric_nodes: Vec::new(),
            moving: Vec::new(),
            glass_nodes: Vec::new(),
            native_glass: false,
            drawn_in_software: false,
            dark_glass: None,
            window: Default::default(),
            views: Default::default(),
        };
        // The first node of a view may be replaced, and the root never is.
        let root = if root.is_view() { div().size_full().child(root) } else { root };
        let root_layer = ui.alloc_layer(NONE, LayerKind::Root);
        let ts = ui.base_style.clone();
        // A root that asks for a layer goes under a full-size parent, so that
        // its layer is its own, as it is for any other node.
        let wrapped = root.0.layer.is_some();
        let top = if wrapped { div().size_full().child(root) } else { root };
        let top = ui.mount(top, NONE, root_layer, &ts);
        ui.root = top;
        ui.page = if wrapped { ui.nodes[top as usize].children[0] } else { top };
        ui.nodes[top as usize].layer = root_layer;
        ui.nodes[top as usize].own_layer = root_layer;
        ui.layers[root_layer as usize].root = top;
        let host_layer = ui.alloc_layer(NONE, LayerKind::Root);
        let host = ui.mount(div().size_full(), NONE, host_layer, &ts);
        ui.overlay_host = host;
        ui.nodes[host as usize].layer = host_layer;
        ui.nodes[host as usize].own_layer = host_layer;
        ui.layers[host_layer as usize].root = host;
        ui.mark_layout(top);
        ui.mark_layout(host);
        ui
    }

    /// The page: the element given to [`Ui::new`].
    pub fn root(&self) -> NodeId {
        self.id(self.page)
    }

    pub(crate) fn id(&self, idx: u32) -> NodeId {
        NodeId { idx, generation: self.nodes[idx as usize].generation }
    }

    pub(crate) fn resolve(&self, id: NodeId) -> Option<u32> {
        let n = self.nodes.get(id.idx as usize)?;
        (n.live && n.generation == id.generation).then_some(id.idx)
    }

    /// Whether `id` still names a live node: it was not removed.
    pub fn is_live(&self, id: NodeId) -> bool {
        self.resolve(id).is_some()
    }

    /// The window size in logical pixels.
    pub fn viewport(&self) -> Size {
        self.viewport
    }

    /// The device pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The number of frames prepared so far. [`Ui::prepare`] adds one.
    pub fn frame_number(&self) -> u64 {
        self.frame
    }

    /// The work done for the last frame: everything since the `prepare`
    /// before it, including layout run early by a virtual list.
    pub fn stats(&self) -> FrameStats {
        self.last_stats
    }

    /// The number of live nodes, including the page's root and the overlay host.
    pub fn node_count(&self) -> usize {
        self.nodes.len() - self.free.len()
    }

    /// The number of live layers.
    pub fn layer_count(&self) -> usize {
        self.layers.len() - self.free_layers.len()
    }

    /// Asks for one more frame, as an animation does each frame. A request
    /// made while [`Ui::prepare`] runs, in a handler or a timed call, asks for the frame after it.
    pub fn request_frame(&mut self) {
        self.wants_frame = true;
        self.requested = true;
    }

    /// Whether a frame is wanted: something changed, a transition runs, or a
    /// frame was requested. What `prepare` changes and draws itself asks for none.
    pub fn wants_frame(&self) -> bool {
        self.wants_frame
    }

    /// Starts the frame at `now`, which ends the wait for every wake up to
    /// then. The platform calls it before `App::frame`.
    pub fn start_frame(&mut self, now: std::time::Instant) {
        self.advance_to(now);
        self.wake.take_if(|at| *at <= now);
        if self.redraw.take_if(|at| *at <= now).is_some() || self.next_timer().is_some_and(|at| at <= now) {
            self.wants_frame = true;
        }
    }

    /// Sets the time that transitions run by, as [`Ui::start_frame`] does. The
    /// platform calls it before an event; without either, time stands still.
    pub fn advance_to(&mut self, now: std::time::Instant) {
        self.now = now;
    }

    /// Asks for a frame at `at` and none before it, as a timer does: the
    /// platform sleeps until then instead of ticking every refresh. The frame
    /// is drawn only if something changes in it, so news from another thread
    /// can ask for one now. Only the earliest time is kept, until a frame
    /// reaches it, so an app with a timer asks for its next time in every frame.
    pub fn wake_at(&mut self, at: std::time::Instant) {
        self.wake = Some(self.wake.map_or(at, |w| w.min(at)));
    }

    /// When the platform runs the next frame if nothing asks for one before.
    pub fn next_wake(&self) -> Option<std::time::Instant> {
        self.wake.into_iter().chain(self.redraw).chain(self.next_timer()).min()
    }

    /// Asks for the next display tick even if nothing is drawn in it, as a
    /// benchmark driver that steps every tick does.
    pub fn request_tick(&mut self) {
        self.wants_tick = true;
    }

    /// Whether a tick was asked for since the last call.
    pub fn take_tick(&mut self) -> bool {
        std::mem::take(&mut self.wants_tick)
    }

    /// Sets the window size in logical pixels and the device pixels per logical pixel.
    /// Layout runs again on the next frame. A new scale encodes every layer again.
    pub fn set_viewport(&mut self, viewport: Size, scale: f32) {
        let viewport =
            Size { w: sane_extent(viewport.w, self.viewport.w), h: sane_extent(viewport.h, self.viewport.h) };
        let scale = sane_scale(scale, self.scale);
        if viewport == self.viewport && scale == self.scale {
            return;
        }
        let (rescaled, resized) = (scale != self.scale, viewport != self.viewport);
        self.viewport = viewport;
        self.scale = scale;
        self.mark_layout(self.root);
        self.mark_layout(self.overlay_host);
        if rescaled {
            self.mark_all_for_encode();
        }
        self.wants_frame = true;
        if resized {
            self.dismiss_resized();
        }
    }

    fn alloc_layer(&mut self, root: u32, kind: LayerKind) -> u32 {
        let mut layer = Layer {
            live: true,
            root,
            kind,
            instances: Vec::new(),
            cmds: Vec::new(),
            version: 1,
            epoch: 1,
            needs_encode: true,
            partial: false,
            spare: Vec::new(),
            spare_frame: self.frame,
            spare_cmds: Vec::new(),
            changes: Changes::default(),
            scroll: Point::default(),
            base: Point::default(),
            dirty: Vec::new(),
        };
        let i = match self.free_layers.pop() {
            Some(i) => {
                let old = &mut self.layers[i as usize];
                layer.version = old.version + 1;
                layer.changes = std::mem::take(&mut old.changes);
                layer.dirty = std::mem::take(&mut old.dirty);
                layer.dirty.clear();
                if old.instances.capacity() > 0 {
                    // The freed layer emptied its lists and kept them for this one.
                    self.kept_layers -= 1;
                    layer.instances = std::mem::take(&mut old.instances);
                    layer.cmds = std::mem::take(&mut old.cmds);
                    layer.spare = std::mem::take(&mut old.spare);
                    layer.spare_cmds = std::mem::take(&mut old.spare_cmds);
                }
                *old = layer;
                i
            }
            None => {
                self.layers.push(layer);
                self.layers.len() as u32 - 1
            }
        };
        let layer = &mut self.layers[i as usize];
        layer.changes.reset(layer.version);
        i
    }

    /// Puts `node` in a freed slot, or at the end. In a freed slot it takes the room of the old node's children and
    /// layout cache.
    fn alloc_node(&mut self, mut node: Node) -> u32 {
        if let Some(i) = self.free.pop() {
            let old = &mut self.nodes[i as usize];
            let generation = old.generation.wrapping_add(1);
            if node.children.capacity() == 0 {
                node.children = std::mem::take(&mut old.children);
            }
            node.cache = std::mem::take(&mut old.cache);
            node.cache.reset();
            node.generation = generation;
            *old = node;
            i
        } else {
            node.generation = self.first_generation;
            self.nodes.push(node);
            self.nodes.len() as u32 - 1
        }
    }

    /// Builds `el` under `parent` (NONE for the root) in `layer`.
    pub(crate) fn mount(&mut self, el: El, parent: u32, layer: u32, inherited: &Rc<TextStyle>) -> u32 {
        if el.is_view() {
            return self.mount_view(el, parent, layer, inherited);
        }
        let Parts {
            mut style,
            grid,
            paint,
            hover,
            active,
            transition,
            text,
            rich,
            text_style,
            children,
            layer: layer_kind,
            handlers,
            slots,
            painter,
            icon,
            input,
            focusable,
            ignores_pointer,
            focus,
            access,
            tab_index,
            z_index,
            enter_from,
            animation,
            key: _,
            own,
        } = *el.0;
        let (letters, own_animation) = own.map_or((None, None), |own| (own.letters, own.animation));
        let focusable = focusable || input.is_some();
        let (children, input) = match input {
            Some(spec) => {
                let (field, state) = input_parts(*spec, self.now);
                (std::iter::once(field).chain(children).collect(), Some(state))
            }
            None => (children, None),
        };
        self.size_to_content(&paint, icon, &mut style);
        let own_text_color = text_style.as_ref().is_some_and(|t| t.color.is_some());
        let tinted = parent != NONE && !own_text_color && {
            let p = &self.nodes[parent as usize];
            p.tints || p.tinted
        };
        let ts = match text_style {
            Some(refine) => self.text_style(refine.apply(inherited)),
            None => inherited.clone(),
        };
        let text = text.map(|t| {
            let font = self.text.font(&ts.font);
            let spans = match rich {
                Some(spans) => resolve_spans(&spans, &ts, font, &mut *self.text),
                None => Box::default(),
            };
            self.text_node(t, &ts, font, spans)
        });
        let state = |refine: Option<Box<Refine>>| refine.map(|r| StatePaint::new(*r, &paint));
        let (hover, active, focus) = (state(hover), state(active), state(focus));
        // A node that enters from a paint with a transform moves as a layer, like one with a transform.
        let enter = match (enter_from, transition.as_deref().copied()) {
            (Some(f), Some(timing)) if !self.reduced => {
                let mut from = (*paint).clone();
                f(&mut from);
                // An enter changes no image and no shader: the node shows its own.
                from.image = paint.image;
                from.shader = paint.shader.clone();
                from.make_finite();
                Some(Box::new(Anim { from, start: None, timing, velocity: Velocity::default() }))
            }
            _ => None,
        };
        let entering = enter.is_some();
        let enter_moves = enter.as_deref().is_some_and(|a| !a.from.moved().is_identity());
        let layer_kind = layer_kind.or_else(|| {
            (enter_moves || moves(&paint, hover.as_deref(), active.as_deref())).then_some(LayerKind::Cached)
        });
        let one_line = text.as_deref().is_some_and(TextNode::one_line);
        let (style, paint) = (self.styles.share(style), self.paints.share(paint));
        let access = access.filter(|a| **a != Access::default());
        let marked = marked(handlers.as_deref());
        let rare = Rare {
            grid,
            hover,
            active,
            focus,
            transition,
            anim: enter,
            handlers,
            input,
            painter,
            letters,
            access,
            icon,
            z_index,
        };
        let rare = RareBox::new(rare);
        let idx = self.alloc_node(Node {
            generation: 0,
            live: true,
            parent,
            children: Vec::new(),
            style,
            paint,
            hovered: false,
            pressed: false,
            focusable,
            tab_index,
            stacks: false,
            ignores_pointer,
            focused: false,
            text,
            rare,
            ts: ts.clone(),
            tinted,
            tints: false,
            own_text_color,
            one_line,
            cache: LayoutCache::new(),
            layout_marked: false,
            layout_queued: false,
            layout: Layout::ZERO,
            layer,
            own_layer: NONE,
            inst_start: 0,
            inst_len: 0,
            inst_epoch: 0,
            sub_len: 0,
            drawn_origin: Point::default(),
            drawn_opacity: 1.,
            drawn_clip: crate::scene::NO_CLIP,
            touched: false,
            copyable: false,
            fades: false,
            turns: false,
            held: 0,
            marked,
            paint_queued: false,
            memo: Default::default(),
        });
        let node = &mut self.nodes[idx as usize];
        node.tints = node.sets_text_color();
        if entering {
            self.animating.push(idx);
        }
        if z_index != 0 && parent != NONE {
            self.nodes[parent as usize].stacks = true;
        }
        self.nodes[idx as usize].children.reserve_exact(children.len());
        let child_layer = match layer_kind {
            Some(kind) if parent != NONE => {
                let l = self.alloc_layer(idx, kind);
                self.nodes[idx as usize].own_layer = l;
                l
            }
            _ => layer,
        };
        for child in children {
            let c = self.mount(child, idx, child_layer, &ts);
            self.nodes[idx as usize].children.push(c);
        }
        for slot in &slots {
            slot.set(self.id(idx), self.window_id());
        }
        for animation in [animation, own_animation].into_iter().flatten() {
            self.start_timed(self.id(idx), *animation);
        }
        if self.nodes[idx as usize].rare.handlers.as_ref().is_some_and(|h| h.on_metrics.is_some()) {
            self.metric_nodes.push(self.id(idx));
        }
        if self.glass_of(idx).is_some() {
            self.glass_nodes.push(self.id(idx));
        }
        if self.nodes[idx as usize].paint.shader.is_some() {
            self.note_shader(idx);
        }
        idx
    }

    /// A node's own text style, in the block of a removed node's style if one is kept.
    fn text_style(&mut self, style: TextStyle) -> Rc<TextStyle> {
        match self.spare_styles.pop() {
            Some(mut kept) => {
                *Rc::get_mut(&mut kept).expect("a kept style is held by nothing else") = style;
                kept
            }
            None => Rc::new(style),
        }
    }

    /// The text part of a new text node: a removed node's, if one is kept, so that its box and the room of its
    /// lines are used again.
    fn text_node(
        &mut self,
        text: String,
        style: &Rc<TextStyle>,
        font: FontId,
        spans: Box<[StyledSpan]>,
    ) -> Box<TextNode> {
        let Some(mut t) = self.spare_texts.pop() else {
            return Box::new(TextNode {
                text,
                style: style.clone(),
                font,
                spans,
                run: None,
                lines: Vec::new(),
                lines_width: f32::NAN,
                cut: None,
            });
        };
        t.text = text;
        t.style = style.clone();
        t.font = font;
        t.spans = spans;
        t.lines_width = f32::NAN;
        t
    }

    /// Keeps the text part of a removed node for a new text, without its run, so that the shape cache can drop that.
    fn keep_text_node(&mut self, mut t: Box<TextNode>) {
        if self.spare_texts.len() >= SPARE_TEXTS || t.lines.capacity() > SPARE_TEXT_LINES {
            return;
        }
        t.text = String::new();
        t.style = self.base_style.clone();
        t.spans = Box::default();
        if let Some(run) = t.run.take() {
            self.shapes.keep_composed(run);
        }
        // What a cut in the middle was written into serves the next one. A lone ellipsis is the shape cache's too.
        t.cut = t.cut.take().filter(|cut| Rc::strong_count(cut) == 1 && cut.glyphs.capacity() <= SPARE_CUT_GLYPHS);
        t.lines.clear();
        self.spare_texts.push(t);
    }

    /// The natural size of an image or icon node in logical pixels: the
    /// image's size, or the icon's view box.
    fn natural_size(&self, paint: &Paint, icon: Option<IconId>) -> Option<(f32, f32)> {
        if let Some(fill) = paint.image {
            let image = self.image(fill.id)?;
            return (image.width > 0 && image.height > 0).then_some((image.width as f32, image.height as f32));
        }
        let view = self.icon_of(icon?)?.view_box();
        (view.w > 0. && view.h > 0.).then_some((view.w, view.h))
    }

    /// Gives an image or icon node its natural size. With neither side set,
    /// both come from the content. With one set, the other keeps the
    /// content's aspect ratio. With both set, the style wins.
    pub(crate) fn size_to_content(&self, paint: &Paint, icon: Option<IconId>, style: &mut Shared<Style>) {
        let Some((w, h)) = self.natural_size(paint, icon) else { return };
        let size = &mut style.size;
        match (size.width.is_auto(), size.height.is_auto()) {
            (true, true) => *size = style::Size { width: Dimension::Length(w), height: Dimension::Length(h) },
            (false, true) => {
                if let Some(width) = length_px(size.width) {
                    size.height = Dimension::Length(width * h / w);
                }
            }
            (true, false) => {
                if let Some(height) = length_px(size.height) {
                    size.width = Dimension::Length(height * w / h);
                }
            }
            (false, false) => {}
        }
    }

    /// Makes room in the arena for `n` more nodes, less the freed slots they take. The arena grows to
    /// what they need, but by a quarter at least, so many small inserts copy it only a few times in
    /// all, and by no more than pushing the nodes one at a time would reach (the next power of two).
    fn reserve_nodes(&mut self, n: usize) {
        let total = self.nodes.len() + n.saturating_sub(self.free.len());
        let capacity = self.nodes.capacity();
        if total > capacity {
            let room = total.max(capacity + capacity / 4).min(total.next_power_of_two());
            self.nodes.reserve_exact(room - self.nodes.len());
        }
    }

    /// Appends `el` as the last child of `parent` and returns its id. Returns
    /// None when `parent` is stale, or is a text input, whose one child is its field.
    /// Nesting past the depth limit of [`Ui`] overflows the stack.
    pub fn append(&mut self, parent: NodeId, el: El) -> Option<NodeId> {
        let len = self.resolve(parent).map(|p| self.nodes[p as usize].children.len())?;
        self.insert(parent, len, el)
    }

    /// Inserts `el` as child number `index` of `parent`. An index past the end appends it.
    pub fn insert(&mut self, parent: NodeId, index: usize, el: El) -> Option<NodeId> {
        let p = self.resolve(parent)?;
        if self.nodes[p as usize].rare.input.is_some() {
            return None;
        }
        let pn = &self.nodes[p as usize];
        let layer = pn.draw_layer();
        let ts = pn.ts.clone();
        self.reserve_nodes(el.count());
        let c = self.mount(el, p, layer, &ts);
        self.link(p, index, c);
        Some(self.id(c))
    }

    /// Puts `c`, just mounted under `p`, into the list of its children as number `index`.
    pub(crate) fn link(&mut self, p: u32, index: usize, c: u32) {
        let children = &mut self.nodes[p as usize].children;
        let index = index.min(children.len());
        children.insert(index, c);
        self.hit_stale(p);
        self.mark_layout(p);
        self.touch(c);
        self.mark_partial(self.nodes[c as usize].layer);
        self.selection_grew(p);
    }

    /// Removes the node and its subtree. Removing an overlay closes it, and
    /// so does removing the owner of an overlay.
    pub fn remove(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id) else { return };
        if n == self.root || n == self.page || n == self.overlay_host {
            return;
        }
        if self.open_overlays.iter().any(|o| o.id == id) {
            return self.close_overlay(id);
        }
        let parent = self.nodes[n as usize].parent;
        if self.nodes[parent as usize].rare.input.is_some() {
            return;
        }
        self.free_node(id);
        self.close_orphans();
    }

    /// Takes a node and its subtree out of their parent, without closing overlays.
    pub(crate) fn free_node(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id) else { return };
        let parent = self.nodes[n as usize].parent;
        self.nodes[parent as usize].children.retain(|&c| c != n);
        self.hit_stale(parent);
        self.free_subtree(n);
        self.mark_layout(parent);
        let layer = self.nodes[parent as usize].draw_layer();
        self.touch_in(parent, layer);
        self.mark_partial(layer);
        self.drop_source_gone();
    }

    /// Removes every child of the node, and the overlays that are owned by them.
    pub fn clear_children(&mut self, id: NodeId) {
        let Some(n) = self.resolve(id) else { return };
        if self.nodes[n as usize].rare.input.is_some() {
            return;
        }
        let children = std::mem::take(&mut self.nodes[n as usize].children);
        if children.is_empty() {
            return;
        }
        for c in children {
            self.free_subtree(c);
        }
        self.hit_stale(n);
        let node = &self.nodes[n as usize];
        let layer = node.draw_layer();
        self.mark_layout(n);
        self.touch_in(n, layer);
        self.mark_partial(layer);
        self.drop_source_gone();
        self.close_orphans();
    }

    pub(crate) fn free_subtree(&mut self, n: u32) {
        let mut children = std::mem::take(&mut self.nodes[n as usize].children);
        for &c in &children {
            self.free_subtree(c);
        }
        if children.capacity() <= KEPT_CHILDREN {
            children.clear();
            self.nodes[n as usize].children = children;
        }
        if self.nodes[n as usize].rare.handlers.as_ref().is_some_and(|h| h.on_metrics.is_some()) {
            self.metric_nodes.retain(|id| id.idx != n);
        }
        if self.glass_of(n).is_some() {
            self.glass_nodes.retain(|id| id.idx != n);
        }
        if self.nodes[n as usize].paint.shader.is_some() {
            self.moving.retain(|m| m.node.idx != n);
        }
        if self.hovered == n {
            self.hovered = NONE;
        }
        if self.pressed == n {
            self.pressed = NONE;
        }
        if self.active_node == n {
            self.active_node = NONE;
        }
        if self.focused == n {
            self.focused = NONE;
            self.focus_keyboard = false;
        }
        if self.drag_input == n {
            self.drag_input = NONE;
        }
        self.selection_node_gone(n);
        // Only a node with a running change is queued, so only it needs taking out.
        if self.nodes[n as usize].rare.anim.is_some() {
            self.animating.retain(|&x| x != n);
        }
        if self.node_drag == n {
            self.node_drag = NONE;
        }
        let node = &mut self.nodes[n as usize];
        let text = node.let_go();
        let own = node.own_layer;
        let mut style = std::mem::replace(&mut node.ts, self.base_style.clone());
        if let Some(t) = text {
            self.keep_text_node(t);
        }
        // The node's children were freed first, so a style of its own is held by nothing else now.
        if self.spare_styles.len() < SPARE_TEXTS && Rc::get_mut(&mut style).is_some() {
            self.spare_styles.push(style);
        }
        if own != NONE {
            let l = &mut self.layers[own as usize];
            l.live = false;
            let room = [
                l.instances.capacity(),
                l.spare.capacity(),
                l.cmds.capacity(),
                l.spare_cmds.capacity(),
                l.dirty.capacity(),
            ];
            let small = room.iter().all(|&c| c <= KEPT_LAYER_INSTANCES);
            if self.kept_layers < KEPT_LAYERS && small && l.instances.capacity() > 0 {
                self.kept_layers += 1;
                l.instances.clear();
                l.cmds.clear();
                l.spare.clear();
                l.spare_cmds.clear();
                l.dirty.clear();
            } else {
                for list in [std::mem::take(&mut l.instances), std::mem::take(&mut l.spare)] {
                    if list.capacity() > self.freed_instances.capacity() {
                        self.freed_instances = list;
                    }
                }
                l.cmds = Vec::new();
                l.spare_cmds = Vec::new();
                l.dirty = Vec::new();
            }
            self.free_layers.push(own);
        }
        self.free.push(n);
    }

    /// The node's border-box size from the last layout.
    pub fn layout_size(&self, id: NodeId) -> Option<Size> {
        let n = self.resolve(id)?;
        let s = self.nodes[n as usize].layout.size;
        Some(Size { w: s.width, h: s.height })
    }

    /// The children of the node, in order. Empty for a leaf or a stale id.
    pub fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.resolve(id)
            .map(|n| self.nodes[n as usize].children.iter().map(|&c| self.id(c)).collect())
            .unwrap_or_default()
    }

    /// The parent of a node. Overlays have none: the overlay host is not a parent a caller sees.
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        let n = self.resolve(id)?;
        let p = self.nodes[n as usize].parent;
        (p != NONE && p != self.overlay_host).then(|| self.id(p))
    }

    /// Marks `n` for layout: the next pass asks it again. Its ancestors are
    /// not marked; the pass goes up only while the answers change.
    pub(crate) fn mark_layout(&mut self, n: u32) {
        if n == NONE {
            return;
        }
        self.layout_dirty = true;
        self.wants_frame = true;
        if !std::mem::replace(&mut self.nodes[n as usize].layout_marked, true) {
            self.layout_changes.push(n);
        }
    }

    pub(crate) fn mark_encode(&mut self, layer: u32) {
        if let Some(l) = self.layers.get_mut(layer as usize) {
            l.mark_whole();
        }
        self.wants_frame = true;
    }

    /// Asks for a partial encode of `layer`: the nodes touched since the last
    /// encode are emitted again and the rest are copied.
    pub(crate) fn mark_partial(&mut self, layer: u32) {
        if let Some(l) = self.layers.get_mut(layer as usize) {
            l.mark_partial();
        }
        self.wants_frame = true;
    }

    /// Marks `n` as changed, and its ancestors up to the root of its layer,
    /// so the next partial encode emits them again. A node already marked
    /// has its ancestors marked too, so the walk stops there. The root of a
    /// layer that is not a root layer is not emitted in it, so it is not marked.
    pub(crate) fn touch(&mut self, n: u32) {
        self.touch_in(n, self.nodes[n as usize].layer);
    }

    /// [`Ui::touch`] for the walk through `layer`, the layer that emits the
    /// children of `n`. A node with its own layer emits its children there,
    /// not in the layer its paint is in.
    pub(crate) fn touch_in(&mut self, n: u32, layer: u32) {
        let layer = &mut self.layers[layer as usize];
        layer.dirty.push(n);
        let mut cur = n;
        while layer.walks(cur) {
            let node = &mut self.nodes[cur as usize];
            if node.touched {
                break;
            }
            node.touched = true;
            cur = node.parent;
        }
    }

    /// Clears the marks that [`Ui::touch_in`] set above `n` in a walk through `layer`.
    pub(crate) fn clear_marks_above(&mut self, n: u32, layer: u32) {
        let layer = &self.layers[layer as usize];
        let mut cur = self.nodes[n as usize].parent;
        while layer.walks(cur) && self.nodes[cur as usize].touched {
            self.nodes[cur as usize].touched = false;
            cur = self.nodes[cur as usize].parent;
        }
    }

    /// Changes paint without changing layout: patched in place when the
    /// node keeps the same number of instances. A new image id re-encodes
    /// the layer instead.
    pub fn set_paint(&mut self, id: NodeId, f: impl FnOnce(&mut Paint)) {
        let Some(n) = self.resolve(id) else { return };
        let from = self.transition_from(n);
        let node = &mut self.nodes[n as usize];
        let before = &*node.paint;
        // A running transition may have finished unseen, moving the opacity
        // shown since the layer was encoded. Replacing it must encode again.
        let was_animating = node.rare.anim.is_some();
        let mut paint = before.clone();
        f(&mut paint);
        let mut changed = paint != *before;
        if changed && paint.make_finite() {
            changed = paint != *before;
        }
        if changed {
            if let Some(Rare { hover, active, focus, .. }) = node.rare.get_mut() {
                for state in [hover, active, focus].into_iter().flatten() {
                    state.paint = state.refine.apply(&paint);
                }
            }
            let opacity_changed = paint.opacity != before.opacity || was_animating;
            let shader = |p: &Paint| p.shader.as_ref().map(|f| f.shader);
            let shader_changed = shader(&paint) != shader(before);
            let bound_changed = shader_changed || paint.image.map(|f| f.id) != before.image.map(|f| f.id);
            let transform_changed = paint.moved() != before.moved();
            node.paint.set(paint);
            if transform_changed {
                self.hover_stale = true;
                self.hit_stale(n);
            }
            self.promote(n);
            if shader_changed {
                self.note_shader(n);
            }
            if bound_changed {
                // A texture or a shader is bound per draw call, so the node is emitted again.
                let layer = self.nodes[n as usize].layer;
                self.touch(n);
                self.mark_partial(layer);
            }
            self.queue_paint_change(n, opacity_changed);
            self.note_text_color(n);
        }
        self.transition_to(n, from);
    }

    /// Changes how near to the eye the node is drawn among its siblings, as [`El::z_index`] sets it. It is cheap enough
    /// for each frame of an animation: the parent is drawn again only when the index changes. Does nothing for a stale id.
    pub fn set_z_index(&mut self, id: NodeId, index: i16) {
        if let Some(n) = self.resolve(id) {
            self.set_z(n, index);
        }
    }

    /// How near to the eye the node is drawn among its siblings. None for a stale id.
    pub fn z_index(&self, id: NodeId) -> Option<i16> {
        self.resolve(id).map(|n| self.nodes[n as usize].rare.z_index)
    }

    pub(crate) fn set_z(&mut self, n: u32, index: i16) {
        let node = &mut self.nodes[n as usize];
        let (parent, layer) = (node.parent, node.layer);
        if node.rare.z_index == index || parent == NONE {
            return;
        }
        node.rare.z_index = index;
        // Its instances are elsewhere in the layer now.
        node.inst_epoch = 0;
        self.nodes[parent as usize].stacks = true;
        self.hover_stale = true;
        self.touch(n);
        self.mark_partial(layer);
    }

    /// The children of `n` from the lowest to the topmost, when that may be another order than that of the tree.
    pub(crate) fn drawn_order(&self, n: u32) -> Option<Vec<u32>> {
        let node = &self.nodes[n as usize];
        node.stacks.then(|| {
            let mut children = node.children.clone();
            children.sort_by_key(|&c| self.nodes[c as usize].rare.z_index);
            children
        })
    }

    /// Gives a node that moves a layer of its own, so its children move with
    /// it. Its children move to that layer, which is then encoded.
    pub(crate) fn promote(&mut self, n: u32) {
        let node = &self.nodes[n as usize];
        if n == self.root || node.own_layer != NONE || !node.moves() {
            return;
        }
        let parent_layer = node.layer;
        let own = self.alloc_layer(n, LayerKind::Cached);
        self.nodes[n as usize].own_layer = own;
        self.nodes[n as usize].fades = false;
        self.move_paint_to_layer(n, parent_layer, own);
        self.mark_encode(parent_layer);
    }

    /// Moves the paint of the descendants of `n` that are in layer `from` to
    /// layer `to`, down to the layer roots.
    fn move_paint_to_layer(&mut self, n: u32, from: u32, to: u32) {
        for k in 0..self.nodes[n as usize].children.len() {
            let c = self.nodes[n as usize].children[k];
            let child = &mut self.nodes[c as usize];
            if child.layer != from {
                continue;
            }
            // Its instances are in the old layer; the epoch is per layer, so
            // zero it lest the new layer's epoch match by chance.
            child.inst_epoch = 0;
            child.layer = to;
            if child.own_layer == NONE {
                self.move_paint_to_layer(c, from, to);
            }
        }
    }

    /// Queues a change of paint. The node is patched. When its opacity
    /// changed, its children fade with it. A fade group and a node whose
    /// children are in a layer of their own need no encode: the plan
    /// multiplies the opacity in. Any other node becomes a fade group if it is
    /// large, and its subtree is encoded again either way. The decision reads
    /// only the tree, never the last encode, so it does not depend on what was
    /// drawn before.
    pub(crate) fn queue_paint_change(&mut self, n: u32, opacity_changed: bool) {
        self.queue_paint(n);
        if !opacity_changed || self.nodes[n as usize].children.is_empty() || self.has_child_layer(n) {
            return;
        }
        if self.nodes[n as usize].fades {
            return;
        }
        self.nodes[n as usize].fades = self.is_large(n);
        self.touch(n);
        self.mark_partial(self.nodes[n as usize].layer);
    }

    /// Whether the children of `n` are drawn in a layer of their own.
    fn has_child_layer(&self, n: u32) -> bool {
        let own = self.nodes[n as usize].own_layer;
        own != NONE && self.layers[own as usize].kind != LayerKind::Root
    }

    /// Whether what is drawn below `n` in its layer weighs at least
    /// [`FADE_MIN_WEIGHT`]. A node weighs 1, plus the bytes of its text. A node
    /// with a painter weighs the minimum by itself. The walk stops as soon as the
    /// weight is reached, and it does not enter child layers.
    pub(crate) fn is_large(&self, n: u32) -> bool {
        let mut left = FADE_MIN_WEIGHT;
        self.spend_below(n, &mut left)
    }

    /// Takes the weight of the nodes below `n` from `left`. Returns whether `left` ran out.
    fn spend_below(&self, n: u32, left: &mut u32) -> bool {
        for &c in &self.nodes[n as usize].children {
            let node = &self.nodes[c as usize];
            if node.style.display == Display::None {
                continue;
            }
            let text = node.text.as_ref().map_or(0, |t| t.text.len().min(FADE_MIN_WEIGHT as usize) as u32);
            let weight = if node.rare.painter.is_some() { FADE_MIN_WEIGHT } else { 1 + text };
            if weight >= *left {
                return true;
            }
            *left -= weight;
            if node.own_layer == NONE && self.spend_below(c, left) {
                return true;
            }
        }
        false
    }

    /// The paint the node shows when nothing moves: that of its state, and over it how it looks when it is turned off
    /// or wrong.
    pub(crate) fn target_paint(&self, n: u32) -> Cow<'_, Paint> {
        let node = &self.nodes[n as usize];
        let paint = node.paint();
        if !node.marked {
            return Cow::Borrowed(paint);
        }
        let marks = node.marks();
        let off = marks.off.filter(|_| node.disabled());
        let wrong = marks.wrong.filter(|_| node.state_border().is_none() && self.nearest(n, Node::invalid) != NONE);
        if off.is_none() && wrong.is_none() {
            return Cow::Borrowed(paint);
        }
        let mut paint = paint.clone();
        paint.opacity = off.map_or(paint.opacity, |off| paint.opacity.min(off));
        paint.border_color = wrong.unwrap_or(paint.border_color);
        Cow::Owned(paint)
    }

    /// The paint the node shows now: its target, moved from the transition's
    /// start paint while a transition runs.
    pub(crate) fn shown_paint(&self, n: u32) -> Cow<'_, Paint> {
        let target = self.target_paint(n);
        match &self.nodes[n as usize].rare.anim {
            Some(anim) => Cow::Owned(anim.paint_at(&target, self.now)),
            None => target,
        }
    }

    /// Before a change of target paint: what the node shows, its speed and
    /// its target, if the node has a transition.
    pub(crate) fn transition_from(&self, n: u32) -> Option<Shown> {
        let node = &self.nodes[n as usize];
        node.rare.transition.as_ref()?;
        let target = self.target_paint(n).into_owned();
        let velocity = node.rare.anim.as_deref().map_or_else(Velocity::default, |a| a.velocity_at(&target, self.now));
        let mut paint = self.shown_paint(n).into_owned();
        if node.tints && node.rare.anim.is_some() {
            // Between two colours, the inherited one among them: what it shows now is the start of the next change.
            paint.text_color = Some(self.text_color_of(n));
        }
        Some(Shown { paint, velocity, target })
    }

    /// After a change of target paint: starts a transition from the paint
    /// shown before it, unless the target did not move. A spring keeps the
    /// speed it had. Under reduced motion the change shows at once.
    pub(crate) fn transition_to(&mut self, n: u32, from: Option<Shown>) {
        let Some(from) = from else { return };
        let (now, reduced) = (self.now, self.reduced);
        let target = self.target_paint(n);
        if *target == from.target {
            return;
        }
        let Some(timing) = self.nodes[n as usize].rare.transition.as_deref().copied() else { return };
        let velocity = if matches!(timing, Timing::Spring { .. }) { from.velocity } else { Velocity::default() };
        // A spring at its new target that still has speed keeps moving.
        let at_rest = from.paint == *target && velocity == Velocity::default();
        let node = &mut self.nodes[n as usize];
        if reduced || at_rest {
            node.rare.anim = None;
            // Queued only while a change runs, so the node leaves the queue with its change.
            self.animating.retain(|&x| x != n);
            return;
        }
        // A change before the node is first drawn keeps its enter waiting.
        let start = node.rare.anim.as_deref().is_none_or(|a| a.start.is_some()).then_some(now);
        node.rare.anim = Some(Box::new(Anim { from: from.paint, start, timing, velocity }));
        if !self.animating.contains(&n) {
            self.animating.push(n);
        }
    }

    /// The colour of the text or the icon of `n`, or the one that what is in it
    /// inherits: its own, else the one the paint of an ancestor sets now.
    pub(crate) fn text_color_of(&self, n: u32) -> Color {
        let node = &self.nodes[n as usize];
        let inherited = if node.tinted {
            self.text_color_of(node.parent)
        } else {
            node.text.as_ref().map_or(node.ts.color, |t| t.style.color)
        };
        if !node.tints {
            return inherited;
        }
        let target = node.paint().text_color.unwrap_or(inherited);
        match &node.rare.anim {
            Some(anim) => anim.color_at(anim.from.text_color.unwrap_or(inherited), target, self.now),
            None => target,
        }
    }

    /// [`Ui::text_color_of`] when the paint of the node or of an ancestor may
    /// change it, and `None` when the colour in its style holds.
    pub(crate) fn tinted(&self, n: u32) -> Option<Color> {
        let node = &self.nodes[n as usize];
        (node.tints || node.tinted).then(|| self.text_color_of(n))
    }

    /// After a change of the paints of `n`: when one sets a text colour for the
    /// first time, the nodes that inherit the colour get to know it may change.
    pub(crate) fn note_text_color(&mut self, n: u32) {
        if self.nodes[n as usize].tints || !self.nodes[n as usize].sets_text_color() {
            return;
        }
        self.nodes[n as usize].tints = true;
        self.set_tinted_below(n, true);
        self.queue_tinted(n);
    }

    /// Says of everything below `n` that inherits its text colour whether an ancestor may change it.
    fn set_tinted_below(&mut self, n: u32, tinted: bool) {
        for k in 0..self.nodes[n as usize].children.len() {
            let c = self.nodes[n as usize].children[k];
            let child = &mut self.nodes[c as usize];
            if child.own_text_color || child.tinted == tinted {
                continue;
            }
            child.tinted = tinted;
            // What is below a node that tints follows that node either way.
            if !child.tints {
                self.set_tinted_below(c, tinted);
            }
        }
    }

    /// Queues the texts and the icons below `n` that inherit their colour from it.
    pub(crate) fn queue_tinted(&mut self, n: u32) {
        for k in 0..self.nodes[n as usize].children.len() {
            let c = self.nodes[n as usize].children[k];
            let child = &self.nodes[c as usize];
            if child.own_text_color {
                continue;
            }
            if child.text.is_some() || child.rare.icon.is_some() {
                self.queue_paint(c);
            }
            self.queue_tinted(c);
        }
    }

    /// Runs a canvas node's painter again, or the [`El::letter_effect`] of a text, for data it reads that changed.
    pub fn repaint(&mut self, id: NodeId) {
        if let Some(n) = self.resolve(id) {
            self.queue_paint(n);
        }
    }

    /// Sets the background colour. See [`Ui::set_paint`].
    pub fn set_bg(&mut self, id: NodeId, bg: Color) {
        self.set_paint(id, |p| p.bg = bg);
    }

    /// Sets the opacity, from 0 to 1. See [`Ui::set_paint`].
    pub fn set_opacity(&mut self, id: NodeId, opacity: f32) {
        self.set_paint(id, |p| p.opacity = opacity);
    }

    /// Changes how the node looks while the pointer is over it.
    pub fn set_hover(&mut self, id: NodeId, f: impl FnOnce(&mut Refine)) {
        let Some(n) = self.resolve(id) else { return };
        let from = self.transition_from(n);
        let node = &mut self.nodes[n as usize];
        let mut refine = node.rare.hover.take().map(|h| h.refine).unwrap_or_default();
        f(&mut refine);
        node.rare.hover = Some(StatePaint::new(refine, &node.paint));
        // A node with a hover paint can be the hovered one, so the hover may move.
        self.hover_stale = true;
        self.promote(n);
        // The instances depend on the hover paint even when the node is not
        // hovered, so the node is always queued.
        self.transition_to(n, from);
        self.queue_paint(n);
        self.note_text_color(n);
    }

    /// Changes how the node looks while it is pressed.
    pub fn set_active(&mut self, id: NodeId, f: impl FnOnce(&mut Refine)) {
        let Some(n) = self.resolve(id) else { return };
        let from = self.transition_from(n);
        let node = &mut self.nodes[n as usize];
        let mut refine = node.rare.active.take().map(|a| a.refine).unwrap_or_default();
        f(&mut refine);
        node.rare.active = Some(StatePaint::new(refine, &node.paint));
        self.promote(n);
        // As with the hover paint, the node is queued though it may not be pressed.
        self.transition_to(n, from);
        self.queue_paint(n);
        self.note_text_color(n);
    }

    /// Changes the layout style: the node and its parent are laid out again, and
    /// more ancestors while their sizes change.
    /// A focused node that becomes hidden loses the focus.
    pub fn set_style(&mut self, id: NodeId, f: impl FnOnce(&mut Style)) {
        let Some(n) = self.resolve(id) else { return };
        let node = &mut self.nodes[n as usize];
        let mut style = (*node.style).clone();
        f(&mut style);
        let changed = style != *node.style;
        if changed {
            // Only a changed style can have a bad number. A repair that gives back the old style still counts as a change.
            finite_style(&mut style);
        }
        let display_changed = style.display != node.style.display;
        if changed {
            node.style.set(style);
            let (layer, parent) = (node.layer, node.parent);
            self.hit_stale(n);
            self.mark_layout(n);
            self.mark_layout(parent);
            self.touch(n);
            self.mark_partial(layer);
        }
        if display_changed && self.focused != NONE && !self.is_shown(self.focused) {
            self.blur();
        }
    }

    /// Turns the node and all it holds off, or on again. See [`El::disabled`].
    /// The focus in it is lost, a press that has begun does not click, and
    /// `on_drag` hears of no more moves, only of the end.
    pub fn set_disabled(&mut self, id: NodeId, disabled: bool) {
        let Some(n) = self.resolve(id) else { return };
        if self.nodes[n as usize].disabled() == disabled {
            return;
        }
        let from = self.transition_from(n);
        let node = &mut self.nodes[n as usize];
        node.rare.handlers.get_or_insert_default().disabled = disabled;
        if node.marks().off.is_some() {
            self.transition_to(n, from);
            self.queue_paint_change(n, true);
        }
        if self.focused != NONE && self.is_disabled(self.focused) {
            self.blur();
        }
        // What is under a still pointer changed.
        self.hover_stale = true;
        self.request_frame();
    }

    /// Says that what is in the node is wrong, or right again. See [`El::invalid`].
    pub fn set_invalid(&mut self, id: NodeId, invalid: bool) {
        let Some(n) = self.resolve(id) else { return };
        if self.nodes[n as usize].invalid() == invalid {
            return;
        }
        let mut marked = Vec::new();
        self.marked_as_wrong(n, &mut marked);
        let from: Vec<_> = marked.iter().map(|&n| self.transition_from(n)).collect();
        self.nodes[n as usize].rare.handlers.get_or_insert_default().invalid = invalid;
        for (n, from) in marked.into_iter().zip(from) {
            self.transition_to(n, from);
            self.queue_paint(n);
        }
    }

    /// Adds `n` and the nodes below it that look otherwise when they are wrong.
    fn marked_as_wrong(&self, n: u32, into: &mut Vec<u32>) {
        let node = &self.nodes[n as usize];
        if node.marks().wrong.is_some() {
            into.push(n);
        }
        node.children.iter().for_each(|&c| self.marked_as_wrong(c, into));
    }

    /// Whether the node or one that holds it is turned off, so that the user cannot use it: for a widget that does something
    /// a while after a press. See [`El::disabled`].
    pub fn disabled(&self, id: NodeId) -> bool {
        self.resolve(id).is_some_and(|n| self.is_disabled(n))
    }

    /// Whether `n` or a node above it is turned off.
    pub(crate) fn is_disabled(&self, n: u32) -> bool {
        self.nearest(n, Node::disabled) != NONE
    }

    /// Changes the columns of a grid container, for example when the window gets narrow.
    /// Does nothing on a node that is not a grid, or when the columns stay the same.
    pub fn set_grid_columns(&mut self, id: NodeId, tracks: impl IntoIterator<Item = Track>) {
        let Some(n) = self.resolve(id) else { return };
        let tracks = clean_tracks(tracks);
        let rare = self.nodes[n as usize].rare.get_mut();
        let Some(grid) = rare.and_then(|r| r.grid.as_deref_mut()).filter(|g| g.container) else { return };
        if grid.columns == tracks {
            return;
        }
        grid.columns = tracks;
        let (layer, parent) = (self.nodes[n as usize].layer, self.nodes[n as usize].parent);
        self.mark_layout(n);
        self.mark_layout(parent);
        self.touch(n);
        self.mark_partial(layer);
    }

    /// The width of `text` on one line in `style`, in logical pixels, without a
    /// node for it. For a widget that places things by the width of a letter, as
    /// a code editor and a terminal do.
    pub fn text_width(&mut self, text: &str, style: &TextStyle) -> f32 {
        let font = self.text.font(&style.font);
        shape_text(font, style, text, &[], &mut *self.text, &mut self.shapes, self.frame).width
    }

    /// Sets the text of a text node. A change that keeps the size is
    /// patched without layout.
    /// A field's text is its input's, so it is not set here.
    pub fn set_text(&mut self, id: NodeId, text: &str) {
        let Some(n) = self.resolve(id) else { return };
        if self.host_of_field(n).is_some() {
            return;
        }
        self.set_text_node(n, text, Box::default());
    }

    /// Sets the text and the styles of a text node. A span sets only what it
    /// names. A change that keeps the size is patched without layout, and the
    /// same spans again change nothing. Does nothing for a stale id, for a node
    /// that is not a text, and for the field of a text input.
    pub fn set_rich_text<I, S>(&mut self, id: NodeId, spans: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<Span>,
    {
        let Some(n) = self.resolve(id) else { return };
        if self.host_of_field(n).is_some() {
            return;
        }
        let spans: Vec<Span> = spans.into_iter().map(Into::into).collect();
        let Some(t) = self.nodes[n as usize].text.as_deref() else { return };
        let (style, font) = (t.style.clone(), t.font);
        let text = joined(&spans);
        let resolved = resolve_spans(&spans, &style, font, &mut *self.text);
        self.set_text_node(n, &text, resolved);
    }

    pub(crate) fn set_text_node(&mut self, n: u32, text: &str, spans: Box<[StyledSpan]>) {
        let frame = self.frame;
        let Some(t) = self.nodes[n as usize].text.as_deref() else { return };
        if &*t.text == text && *t.spans == *spans {
            return;
        }
        if self.pressed_link.as_ref().is_some_and(|p| p.id.idx == n) {
            self.pressed_link = None;
        }
        let t = self.nodes[n as usize].text.as_deref().unwrap();
        let (font, style) = (t.font, t.style.clone());
        if &*t.text == text && same_run(&t.spans, &spans, font, text.len()) {
            // The same pieces in the same fonts: the run and the lines stay, and only the paint changes.
            self.nodes[n as usize].text.as_deref_mut().unwrap().spans = spans;
            self.queue_paint(n);
            return;
        }
        let run = shape_text(font, &style, text, &spans, &mut *self.text, &mut self.shapes, frame);
        self.work.shapes += 1;
        let t = self.nodes[n as usize].text.as_deref_mut().unwrap();
        let in_place = patches_in_place(t, &run, text);
        t.text.clear();
        t.text.push_str(text);
        t.spans = spans;
        if in_place {
            t.lines.clear();
            t.lines.push(LineSpan::whole(&run));
        } else {
            t.lines_width = f32::NAN;
        }
        if let Some(old) = t.run.replace(run) {
            self.shapes.keep_composed(old);
        }
        if in_place {
            self.queue_paint(n);
        } else {
            let layer = self.nodes[n as usize].layer;
            self.mark_layout(n);
            self.touch(n);
            self.mark_partial(layer);
        }
        self.selection_text_changed(n);
    }

    /// Shows another icon in an icon node. The node keeps its box, and the icon
    /// is fitted into it, so nothing is laid out. Does nothing for another node.
    pub fn set_icon(&mut self, id: NodeId, icon: IconId) {
        let Some(n) = self.resolve(id) else { return };
        let shown = &mut self.nodes[n as usize].rare.icon;
        if shown.is_some_and(|shown| shown != icon) {
            *shown = Some(icon);
            self.queue_paint(n);
        }
    }

    /// Sets the text colour of a text node or the tint of an icon node. It is then
    /// the node's own colour, so a hover text colour of an ancestor does not change it.
    pub fn set_text_color(&mut self, id: NodeId, color: Color) {
        let Some(n) = self.resolve(id) else { return };
        let inherits = self.nodes[n as usize].tinted;
        if let Some(t) = self.nodes[n as usize].text.as_deref_mut() {
            if t.style.color == color && !inherits {
                self.nodes[n as usize].own_text_color = true;
                return;
            }
            // The first change copies a style the node shares; later ones change its own.
            Rc::make_mut(&mut t.style).color = color;
        } else if self.nodes[n as usize].rare.icon.is_some() {
            let node = &mut self.nodes[n as usize];
            if node.ts.color == color && !inherits {
                node.own_text_color = true;
                return;
            }
            Rc::make_mut(&mut node.ts).color = color;
        } else {
            return;
        }
        let node = &mut self.nodes[n as usize];
        (node.own_text_color, node.tinted) = (true, false);
        self.queue_paint(n);
        if inherits && !self.nodes[n as usize].tints {
            self.set_tinted_below(n, false);
            self.queue_tinted(n);
        }
    }

    /// The text of a text node, or None for any other node or a stale id.
    pub fn text(&self, id: NodeId) -> Option<&str> {
        let n = self.resolve(id)?;
        self.nodes[n as usize].text.as_deref().map(|t| &*t.text)
    }

    /// The node's base paint, not the hover, focus or pressed paint it may show. None for a stale id.
    pub fn paint(&self, id: NodeId) -> Option<&Paint> {
        self.resolve(id).map(|n| &*self.nodes[n as usize].paint)
    }

    /// The node's layout style. None for a stale id.
    pub fn style(&self, id: NodeId) -> Option<&Style> {
        self.resolve(id).map(|n| &*self.nodes[n as usize].style)
    }

    /// Replaces the click handler of the node. Does nothing for a stale id.
    pub fn set_on_click(&mut self, id: NodeId, handler: Handler) {
        let Some(n) = self.resolve(id) else { return };
        self.nodes[n as usize].rare.handlers.get_or_insert_with(Default::default).on_click = Some(handler);
    }

    /// Replaces the scroll handler of the node, as [`El::on_scroll`]. Does nothing for a stale id.
    pub fn set_on_scroll(&mut self, id: NodeId, handler: Handler) {
        let Some(n) = self.resolve(id) else { return };
        self.nodes[n as usize].rare.handlers.get_or_insert_with(Default::default).on_scroll = Some(handler);
    }
}

/// The value of a length dimension in pixels, `None` for percentages and keywords.
fn length_px(d: Dimension) -> Option<f32> {
    if let Dimension::Length(v) = d { Some(v) } else { None }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// ENC-2, HOSTILE-1: for every f32 `v` and `last`, `sane_extent` gives `v` when `v` is finite and
    /// not negative, else `last`; and a finite non-negative `last` always gives a finite non-negative extent.
    #[kani::proof]
    fn sane_extent_is_finite_and_not_negative() {
        let (v, last): (f32, f32) = (kani::any(), kani::any());
        let got = sane_extent(v, last);
        assert!(got == v && v.is_finite() && v >= 0. || got.to_bits() == last.to_bits() && !(v.is_finite() && v >= 0.));
        kani::assume(last.is_finite() && last >= 0.);
        assert!(got.is_finite() && got >= 0.);
    }

    /// The same for `sane_scale`: finite and above 0.
    #[kani::proof]
    fn sane_scale_is_finite_and_positive() {
        let (v, last): (f32, f32) = (kani::any(), kani::any());
        let got = sane_scale(v, last);
        assert!(got == v && v.is_finite() && v > 0. || got.to_bits() == last.to_bits() && !(v.is_finite() && v > 0.));
        kani::assume(last.is_finite() && last > 0.);
        assert!(got.is_finite() && got > 0.);
    }
}
