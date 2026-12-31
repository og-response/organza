use std::any::{Any, TypeId};
use std::cell::Cell;
use std::rc::Rc;

use crate::style::{
    self, AlignContent, AlignItems, Dimension, Display, FlexDirection, FlexWrap, LengthPercentage,
    LengthPercentageAuto, Overflow, Position, Style,
};

use crate::access::Access;
use crate::color::Color;
use crate::drop::{DropEntry, DropEvent};
use crate::focus::Key;
use crate::geom::{Corners, Point};
use crate::grid::{Grid, MAX_ROW_SPAN, Track, clean_tracks};
use crate::image::{Fit, ImageFill, ImageId};
use crate::input::{Cursor, DragEvent, PressEvent};
use crate::pose::Pose;
use crate::scene::Letter;
use crate::scroll_metrics::ScrollMetrics;
use crate::shadow::{Shadow, Shadows};
use crate::shared::Shared;
use crate::text::{Ellipsis, LineHeight, TextAlign, TextStyle};
use crate::text_input::InputSpec;
use crate::timing::{Animation, EnterFn, Timing};
use crate::tree::{Gradient, LayerKind, NodeId, Paint, Ring, Ui};
use crate::windows::WindowId;

/// A callback for a node's event. It gets the `Ui` and the node's id.
/// It may change the tree, and may remove its own node.
pub type Handler = Box<dyn FnMut(&mut Ui, NodeId)>;
pub(crate) type KeyHandler = Box<dyn FnMut(&mut Ui, NodeId, &Key) -> bool>;
pub(crate) type EditHandler = Box<dyn FnMut(&mut Ui, NodeId, &crate::EditCommand) -> bool>;
/// A wheel handler: it gets the wheel delta, and returns true when it takes the wheel.
pub(crate) type WheelHandler = Box<dyn FnMut(&mut Ui, NodeId, Point) -> bool>;
pub(crate) type DragHandler = Box<dyn FnMut(&mut Ui, NodeId, DragEvent)>;
pub(crate) type AnyPressHandler = Box<dyn FnMut(&mut Ui, NodeId, PressEvent)>;
/// A handler of the pointer's moves: it gets the point in the node's border box.
pub(crate) type MoveHandler = Box<dyn FnMut(&mut Ui, NodeId, Point)>;
/// A press handler: it returns true when it used the press.
pub(crate) type PressHandler = Box<dyn FnMut(&mut Ui, NodeId, PressEvent) -> bool>;
/// Called with a rich text's node and the index of the link span that was clicked.
pub(crate) type SpanHandler = dyn FnMut(&mut Ui, NodeId, usize);
pub(crate) type HoverHandler = Box<dyn FnMut(&mut Ui, NodeId, bool)>;

pub(crate) type MetricsCall = Box<dyn FnMut(&mut Ui, NodeId, ScrollMetrics)>;

/// The `on_scroll_metrics` handler, with the metrics it was last called with.
pub(crate) struct MetricsHandler {
    pub call: MetricsCall,
    pub last: Option<ScrollMetrics>,
}

/// Defines a helper that joins a handler that is already set to the next one:
/// the first runs, then the next one, unless the first one removed the node.
/// The arguments after the node are named and typed by the caller.
macro_rules! chain_fn {
    ($(#[$doc:meta])* $name:ident $(, $arg:ident : $ty:ty)*) => {
        $(#[$doc])*
        fn $name(
            first: Option<Box<dyn FnMut(&mut Ui, NodeId $(, $ty)*)>>,
            mut next: impl FnMut(&mut Ui, NodeId $(, $ty)*) + 'static,
        ) -> Box<dyn FnMut(&mut Ui, NodeId $(, $ty)*)> {
            match first {
                None => Box::new(next),
                Some(mut first) => Box::new(move |ui: &mut Ui, id: NodeId $(, $arg: $ty)*| {
                    first(ui, id $(, $arg)*);
                    if ui.is_live(id) {
                        next(ui, id $(, $arg)*);
                    }
                }),
            }
        }
    };
}

chain_fn!(
    /// Joins two click handlers. See [`El::on_click`].
    then_call
);
chain_fn!(
    /// Joins two drag handlers. See [`El::on_drag`].
    then_drag, e: DragEvent
);
chain_fn!(
    /// Joins two handlers of any press. See [`El::on_any_press`].
    then_any_press, press: PressEvent
);
chain_fn!(
    /// Joins two handlers of the pointer's moves. See [`El::on_move`].
    then_move, at: Point
);
chain_fn!(
    /// Joins two handlers of what begins and ends. See [`El::on_hover`] and [`El::on_focus_visible`].
    then_hover, entered: bool
);
chain_fn!(
    /// Joins two scroll metrics handlers. See [`El::on_scroll_metrics`].
    then_metrics, m: ScrollMetrics
);

/// Joins a wheel handler to the next one. Both run; the result is true when either took the wheel.
fn then_wheel(
    first: Option<WheelHandler>,
    mut next: impl FnMut(&mut Ui, NodeId, Point) -> bool + 'static,
) -> WheelHandler {
    match first {
        None => Box::new(next),
        Some(mut first) => Box::new(move |ui: &mut Ui, id: NodeId, delta: Point| {
            let took = first(ui, id, delta);
            let next_took = ui.is_live(id) && next(ui, id, delta);
            took || next_took
        }),
    }
}

/// [`then_call`] for a key handler: `next` runs only when the first one returned false.
fn then_key(first: Option<KeyHandler>, mut next: impl FnMut(&mut Ui, NodeId, &Key) -> bool + 'static) -> KeyHandler {
    match first {
        None => Box::new(next),
        Some(mut first) => Box::new(move |ui: &mut Ui, id: NodeId, key: &Key| {
            if first(ui, id, key) {
                return true;
            }
            ui.is_live(id) && next(ui, id, key)
        }),
    }
}

/// [`then_key`] for a press handler.
fn then_press(
    first: Option<PressHandler>,
    mut next: impl FnMut(&mut Ui, NodeId, PressEvent) -> bool + 'static,
) -> PressHandler {
    match first {
        None => Box::new(next),
        Some(mut first) => Box::new(move |ui: &mut Ui, id: NodeId, press: PressEvent| {
            first(ui, id, press) || (ui.is_live(id) && next(ui, id, press))
        }),
    }
}

/// A place to keep the id of a node, filled when the element that carries it is mounted.
///
/// Clones share the place. Read it with [`Slot::get`] after [`Ui::new`] or
/// [`Ui::append`] has mounted the element.
///
/// ```
/// use organza::text::FakeText;
/// use organza::{Slot, Ui, div, size};
///
/// let slot = Slot::default();
/// let page = div().child(div().slot(&slot));
/// let ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., page);
/// assert!(slot.get().is_some());
/// ```
#[derive(Clone, Default, Debug)]
pub struct Slot(Rc<Cell<Option<(NodeId, WindowId)>>>);

impl Slot {
    /// The id of the node this slot was given to at its latest mount, or None before one.
    /// The id is not cleared when the node is removed. Setters then ignore it.
    pub fn get(&self) -> Option<NodeId> {
        self.0.get().map(|(id, _)| id)
    }

    /// The window of the page that the node is in, or was. The page of another window may have a node with the same id.
    #[doc(hidden)]
    pub fn window(&self) -> Option<WindowId> {
        self.0.get().map(|(_, window)| window)
    }

    pub(crate) fn set(&self, id: NodeId, window: WindowId) {
        self.0.set(Some((id, window)));
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct TextRefine {
    pub size: Option<f32>,
    pub weight: Option<u16>,
    pub color: Option<Color>,
    pub line_height: Option<LineHeight>,
    pub letter_spacing: Option<f32>,
    pub family: Option<Rc<str>>,
    pub tabular: Option<bool>,
    pub italic: Option<bool>,
    pub wrap: Option<bool>,
    pub max_lines: Option<u32>,
    pub ellipsis: Option<Ellipsis>,
    pub align: Option<TextAlign>,
    pub underline: Option<bool>,
    pub line_through: Option<bool>,
}

impl TextRefine {
    pub fn apply(&self, base: &TextStyle) -> TextStyle {
        let mut s = base.clone();
        if let Some(v) = self.size {
            s.size = v;
        }
        if let Some(v) = self.weight {
            s.font.weight = v;
        }
        if let Some(v) = self.color {
            s.color = v;
        }
        if let Some(v) = &self.line_height {
            s.line_height = v.clone();
        }
        if let Some(v) = self.letter_spacing {
            s.letter_spacing = v;
            s.font.ligatures = v == 0.;
        }
        if let Some(v) = &self.family {
            s.font.family = Some(v.clone());
        }
        if let Some(v) = self.tabular {
            s.font.tabular = v;
        }
        if let Some(v) = self.italic {
            s.font.italic = v;
        }
        if let Some(v) = self.wrap {
            s.wrap = v;
        }
        if let Some(v) = self.max_lines {
            s.max_lines = v;
        }
        if let Some(v) = self.ellipsis {
            s.ellipsis = v;
        }
        if let Some(v) = self.align {
            s.align = v;
        }
        if let Some(v) = self.underline {
            s.underline = v;
        }
        if let Some(v) = self.line_through {
            s.line_through = v;
        }
        s
    }
}

/// What a hover, pressed or focused state changes. `None` keeps the base paint's value.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Refine {
    /// The background colour. `None` keeps the base background.
    pub bg: Option<Color>,
    /// The border colour. `None` keeps the base border colour.
    pub border_color: Option<Color>,
    /// The colour of the text and the icons in the node. `None` keeps the one they have.
    pub text_color: Option<Color>,
    /// The shadows, in place of the base ones. `None` keeps the base shadows, and an empty list shows none.
    pub shadows: Option<Shadows>,
    /// The focus ring. `None` keeps the base ring.
    pub ring: Option<Ring>,
    /// The gradient fill. `None` keeps the base fill.
    pub gradient: Option<Gradient>,
    /// The scale about the box's centre, as [`El::scale`]. 1 is unchanged.
    pub scale: Option<f32>,
    /// The move in logical pixels, as [`El::translate`].
    pub translate: Option<Point>,
    /// How the node stands in depth, as [`El::pose`]. `None` keeps the base pose.
    pub pose: Option<Pose>,
}

impl Refine {
    /// The base paint with the changes made.
    pub(crate) fn apply(&self, base: &Paint) -> Paint {
        let mut p = base.clone();
        p.bg = self.bg.unwrap_or(p.bg);
        p.border_color = self.border_color.unwrap_or(p.border_color);
        if let Some(shadows) = &self.shadows {
            p.shadows = shadows.clone();
        }
        p.text_color = self.text_color.or(p.text_color);
        p.ring = self.ring.or(p.ring);
        p.gradient = self.gradient.or(p.gradient);
        p.transform.scale = self.scale.unwrap_or(p.transform.scale);
        p.transform.translate = self.translate.unwrap_or(p.transform.translate);
        p.pose = self.pose.unwrap_or(p.pose);
        p.make_finite();
        p
    }
}

/// A description of a node and its children, mounted once with
/// [`Ui::append`]. Method names follow GPUI's and Tailwind's.
#[must_use]
pub struct El(pub(crate) Box<Parts>);

/// What an [`El`] holds. It lives on the heap, so that a builder method moves a pointer and not all of this: the code
/// of a page is then a fraction as large, and so is the stack it needs.
pub(crate) struct Parts {
    pub(crate) style: Shared<Style>,
    pub(crate) grid: Option<Box<Grid>>,
    pub(crate) paint: Shared<Paint>,
    pub(crate) hover: Option<Box<Refine>>,
    pub(crate) active: Option<Box<Refine>>,
    pub(crate) transition: Option<Box<Timing>>,
    pub(crate) enter_from: Option<Box<EnterFn>>,
    pub(crate) animation: Option<Box<Animation>>,
    pub(crate) text: Option<String>,
    /// The spans of a rich text. `text` is their joined text.
    pub(crate) rich: Option<Box<[crate::rich::Span]>>,
    pub(crate) text_style: Option<Box<TextRefine>>,
    pub(crate) children: Vec<El>,
    pub(crate) layer: Option<LayerKind>,
    pub(crate) handlers: Option<Box<crate::tree::Handlers>>,
    pub(crate) focusable: bool,
    pub(crate) tab_index: i16,
    pub(crate) z_index: i16,
    pub(crate) ignores_pointer: bool,
    pub(crate) focus: Option<Box<Refine>>,
    pub(crate) slots: Vec<Slot>,
    pub(crate) painter: Option<crate::canvas::Painter>,
    pub(crate) icon: Option<crate::icon::IconId>,
    pub(crate) input: Option<Box<InputSpec>>,
    pub(crate) access: Option<Box<Access>>,
    /// What names the element among its siblings. See [`El::key`].
    pub(crate) key: Option<std::num::NonZeroU64>,
    /// What few elements have.
    pub(crate) own: Option<Box<crate::view::Own>>,
}

impl El {
    /// How many nodes mounting this element makes: itself, the field of a text input, and its descendants.
    pub(crate) fn count(&self) -> usize {
        1 + usize::from(self.0.input.is_some()) + self.0.children.iter().map(El::count).sum::<usize>()
    }
}

/// An empty box with no paint, text or children. Build it with the methods of [`El`].
#[inline(never)]
pub fn div() -> El {
    El(Box::new(Parts {
        style: Shared::default(),
        grid: None,
        paint: Shared::default(),
        hover: None,
        active: None,
        transition: None,
        enter_from: None,
        animation: None,
        text: None,
        rich: None,
        text_style: None,
        children: Vec::new(),
        layer: None,
        handlers: None,
        focusable: false,
        tab_index: 0,
        z_index: 0,
        ignores_pointer: false,
        focus: None,
        slots: Vec::new(),
        painter: None,
        icon: None,
        input: None,
        access: None,
        key: None,
        own: None,
    }))
}

/// A node drawn by `paint`: lines, shapes and arcs, see [`crate::Canvas`].
/// Size it with styles like any other node.
pub fn canvas(paint: impl Fn(&mut crate::Canvas) + 'static) -> El {
    let mut el = div();
    el.0.painter = Some(std::rc::Rc::new(paint));
    el
}

/// An image drawn in the element's padding box. Without a width or a height
/// in its style, each missing size is the image's own, in logical pixels.
pub fn img(id: ImageId) -> El {
    let mut el = div();
    el.0.paint.image = Some(ImageFill { id, fit: Fit::Fill, hole: None });
    el
}

/// An icon drawn in the element's content box, fitted and centred with its
/// aspect kept. It is tinted by the element's text colour. Without a width or
/// a height in its style, each missing size is the icon's view box size, in
/// logical pixels.
pub fn icon(id: crate::icon::IconId) -> El {
    let mut el = div();
    el.0.icon = Some(id);
    el
}

/// An editable text: one line, a box of lines with [`El::multiline`], or a password with [`El::password`].
/// Its text is read with [`crate::Ui::input_text`]. It takes focus on a
/// press, and shows the text cursor. Give it a width, as an input in a row
/// or a column is otherwise as wide as its text.
pub fn text_input(initial: &str) -> El {
    let mut el = div().overflow_hidden().layer();
    el.0.handlers.get_or_insert_default().cursor = Some(Cursor::Text);
    el.0.input = Some(Box::new(InputSpec {
        initial: initial.to_string(),
        placeholder: None,
        multiline: false,
        password: false,
        on_change: None,
        on_submit: None,
        enter_submits: false,
        on_edit: None,
        keys_first: false,
        caret: None,
    }));
    el
}

/// A text leaf.
pub fn text(s: impl Into<String>) -> El {
    let mut el = div();
    el.0.text = Some(s.into());
    el
}

impl From<&str> for El {
    fn from(s: &str) -> El {
        text(s)
    }
}

impl From<String> for El {
    fn from(s: String) -> El {
        text(s)
    }
}

/// A number a frame can use: a finite one. Any other value acts as `default`, the value a field has when it is not set.
pub(crate) fn finite_or(v: f32, default: f32) -> f32 {
    if v.is_finite() { v } else { default }
}

/// A length a builder sets: a value that is not finite is not set, so the field keeps its default.
fn dim(v: f32) -> Dimension {
    if v.is_finite() { Dimension::Length(v) } else { Dimension::Auto }
}

fn lpa(v: f32) -> LengthPercentageAuto {
    if v.is_finite() { LengthPercentageAuto::Length(v) } else { LengthPercentageAuto::Auto }
}

fn point(x: f32, y: f32) -> Point {
    Point { x: finite_or(x, 0.), y: finite_or(y, 0.) }
}

/// Replaces every length and percentage of a style that is not finite by the value it has when not set. `El::style` and
/// `Ui::set_style` are the only ways a closure can set a style, so a bad value acts as if it had not been set. One sum
/// over the numbers tests them all: it is not finite when a term is not (or when it overflows, which the repair then leaves
/// alone).
pub(crate) fn finite_style(style: &mut Style) {
    let sum = style.size.width.number()
        + style.size.height.number()
        + style.min_size.width.number()
        + style.min_size.height.number()
        + style.max_size.width.number()
        + style.max_size.height.number()
        + style.flex_basis.number()
        + style.inset.left.number()
        + style.inset.right.number()
        + style.inset.top.number()
        + style.inset.bottom.number()
        + style.margin.left.number()
        + style.margin.right.number()
        + style.margin.top.number()
        + style.margin.bottom.number()
        + style.padding.left.number()
        + style.padding.right.number()
        + style.padding.top.number()
        + style.padding.bottom.number()
        + style.border.left.number()
        + style.border.right.number()
        + style.border.top.number()
        + style.border.bottom.number()
        + style.gap.width.number()
        + style.gap.height.number()
        + style.flex_grow
        + style.flex_shrink
        + style.scrollbar_width
        + style.aspect_ratio.unwrap_or(0.);
    if !sum.is_finite() {
        repair_style(style);
    }
}

#[cold]
fn repair_style(style: &mut Style) {
    let bad = |v: f32| !v.is_finite();
    let dim = |d: Dimension| match d {
        Dimension::Length(v) | Dimension::Percent(v) if bad(v) => Dimension::Auto,
        _ => d,
    };
    let auto = |d: LengthPercentageAuto| match d {
        LengthPercentageAuto::Length(v) | LengthPercentageAuto::Percent(v) if bad(v) => LengthPercentageAuto::Auto,
        _ => d,
    };
    let zero = |d: LengthPercentageAuto| match d {
        LengthPercentageAuto::Length(v) | LengthPercentageAuto::Percent(v) if bad(v) => {
            LengthPercentageAuto::Length(0.)
        }
        _ => d,
    };
    let spacing = |d: LengthPercentage| match d {
        LengthPercentage::Length(v) | LengthPercentage::Percent(v) if bad(v) => LengthPercentage::Length(0.),
        _ => d,
    };
    style.size.width = dim(style.size.width);
    style.size.height = dim(style.size.height);
    style.flex_basis = dim(style.flex_basis);
    style.min_size.width = auto(style.min_size.width);
    style.min_size.height = auto(style.min_size.height);
    style.max_size.width = auto(style.max_size.width);
    style.max_size.height = auto(style.max_size.height);
    style.inset.left = auto(style.inset.left);
    style.inset.right = auto(style.inset.right);
    style.inset.top = auto(style.inset.top);
    style.inset.bottom = auto(style.inset.bottom);
    style.margin.left = zero(style.margin.left);
    style.margin.right = zero(style.margin.right);
    style.margin.top = zero(style.margin.top);
    style.margin.bottom = zero(style.margin.bottom);
    style.padding.left = spacing(style.padding.left);
    style.padding.right = spacing(style.padding.right);
    style.padding.top = spacing(style.padding.top);
    style.padding.bottom = spacing(style.padding.bottom);
    style.border.left = spacing(style.border.left);
    style.border.right = spacing(style.border.right);
    style.border.top = spacing(style.border.top);
    style.border.bottom = spacing(style.border.bottom);
    style.gap.width = spacing(style.gap.width);
    style.gap.height = spacing(style.gap.height);
    if style.aspect_ratio.is_some_and(bad) {
        style.aspect_ratio = None;
    }
    style.flex_grow = finite_or(style.flex_grow, 0.);
    style.flex_shrink = finite_or(style.flex_shrink, 1.);
    style.scrollbar_width = finite_or(style.scrollbar_width, 0.);
}

impl Paint {
    /// Replaces every number that is not finite by the value it has when not set. One sum over the numbers tests them all, as
    /// in `finite_style`; the repair runs only when it is bad, and returns whether it ran. The scale is not in the sum: a node
    /// scaled to 0, a negative number, NaN or infinity is skipped (tests in access_tests and tests), not drawn at 1.
    pub(crate) fn make_finite(&mut self) -> bool {
        let (t, r) = (self.transform.translate, &self.radius);
        let mut sum = self.opacity + t.x + t.y + self.transform.rotate + r.tl + r.tr + r.br + r.bl;
        sum += self.shadows.sum() + self.pose.sum();
        if let Some(ring) = &self.ring {
            sum += ring.width + ring.gap;
        }
        for g in [&self.gradient, &self.text_gradient].into_iter().flatten() {
            sum += g.angle;
        }
        sum += self.backdrop_blur;
        if let Some(fill) = &self.shader {
            sum += fill.sum();
        }
        if let Some(hole) = self.image.and_then(|fill| fill.hole) {
            sum += hole.centre.x + hole.centre.y + hole.radius;
        }
        if sum.is_finite() {
            return false;
        }
        self.repair();
        true
    }

    #[cold]
    fn repair(&mut self) {
        let t = self.transform.translate;
        self.opacity = finite_or(self.opacity, 1.);
        self.transform.translate = point(t.x, t.y);
        self.transform.rotate = finite_or(self.transform.rotate, 0.);
        let r = &mut self.radius;
        for c in [&mut r.tl, &mut r.tr, &mut r.br, &mut r.bl] {
            *c = finite_or(*c, 0.);
        }
        self.shadows.repair();
        self.pose.repair();
        if let Some(ring) = &mut self.ring {
            ring.width = finite_or(ring.width, 0.);
            ring.gap = finite_or(ring.gap, 0.);
        }
        for g in [&mut self.gradient, &mut self.text_gradient].into_iter().flatten() {
            g.angle = finite_or(g.angle, 0.);
        }
        self.backdrop_blur = finite_or(self.backdrop_blur, 0.);
        if let Some(hole) = self.image.as_mut().and_then(|fill| fill.hole.as_mut()) {
            hole.centre = point(hole.centre.x, hole.centre.y);
            hole.radius = finite_or(hole.radius, 0.);
        }
        if let Some(fill) = &mut self.shader {
            **fill = fill.repaired();
        }
    }
}

fn len(v: f32) -> LengthPercentage {
    LengthPercentage::Length(finite_or(v, 0.))
}

macro_rules! edge_setters {
    ($field:ident, $what:literal, $all:ident, $x:ident, $y:ident, $t:ident, $r:ident, $b:ident, $l:ident) => {
        #[doc = concat!("Sets the ", $what, " on all four sides, in logical pixels.")]
        pub fn $all(mut self, v: f32) -> Self {
            self.0.style.$field = style::Rect { left: len(v), right: len(v), top: len(v), bottom: len(v) };
            self
        }
        #[doc = concat!("Sets the ", $what, " on the left and right sides, in logical pixels.")]
        pub fn $x(mut self, v: f32) -> Self {
            self.0.style.$field.left = len(v);
            self.0.style.$field.right = len(v);
            self
        }
        #[doc = concat!("Sets the ", $what, " on the top and bottom sides, in logical pixels.")]
        pub fn $y(mut self, v: f32) -> Self {
            self.0.style.$field.top = len(v);
            self.0.style.$field.bottom = len(v);
            self
        }
        #[doc = concat!("Sets the ", $what, " on the top side, in logical pixels.")]
        pub fn $t(mut self, v: f32) -> Self {
            self.0.style.$field.top = len(v);
            self
        }
        #[doc = concat!("Sets the ", $what, " on the right side, in logical pixels.")]
        pub fn $r(mut self, v: f32) -> Self {
            self.0.style.$field.right = len(v);
            self
        }
        #[doc = concat!("Sets the ", $what, " on the bottom side, in logical pixels.")]
        pub fn $b(mut self, v: f32) -> Self {
            self.0.style.$field.bottom = len(v);
            self
        }
        #[doc = concat!("Sets the ", $what, " on the left side, in logical pixels.")]
        pub fn $l(mut self, v: f32) -> Self {
            self.0.style.$field.left = len(v);
            self
        }
    };
}

impl El {
    /// Appends `child` as the last child.
    pub fn child(mut self, child: impl Into<El>) -> Self {
        // Most elements have one or two children, and the first push makes room for four.
        if self.0.children.capacity() == 0 {
            self.0.children.reserve_exact(2);
        }
        self.0.children.push(child.into());
        self
    }

    /// Appends each of `children`, in order.
    pub fn children<I: IntoIterator<Item = E>, E: Into<El>>(mut self, children: I) -> Self {
        self.0.children.extend(children.into_iter().map(Into::into));
        self
    }

    /// Applies `f` when `condition` is true, and returns the element unchanged otherwise.
    pub fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }

    /// Stores the node's id in `slot` when the element is mounted. See [`Slot`].
    /// Calling it again adds another slot: every one gets the id.
    pub fn slot(mut self, slot: &Slot) -> Self {
        self.0.slots.push(slot.clone());
        self
    }

    /// Changes the layout style directly, for the properties the other methods do not cover.
    pub fn style(mut self, f: impl FnOnce(&mut Style)) -> Self {
        f(&mut self.0.style);
        finite_style(&mut self.0.style);
        self
    }

    /// Makes the node a flex container, unless it is hidden.
    fn make_flex(&mut self) {
        if self.0.style.display != Display::None {
            self.0.style.display = Display::Flex;
        }
    }

    /// Sets a flex property. A grid container keeps its display, so the property
    /// applies to it as a grid, and a flex node stays flex.
    fn tune_flex(&mut self) {
        if !self.0.grid.as_ref().is_some_and(|g| g.container) {
            self.make_flex();
        }
    }

    // Display and flex.
    /// Makes the node a flex container, with its children in a row unless [`El::flex_col`] is used.
    /// A hidden node stays hidden.
    pub fn flex(mut self) -> Self {
        self.make_flex();
        self
    }
    /// Makes the node a flex container whose children stack in a column.
    pub fn flex_col(mut self) -> Self {
        self.make_flex();
        self.0.style.flex_direction = FlexDirection::Column;
        self
    }
    /// Makes the node a flex container whose children lie in a row.
    pub fn flex_row(mut self) -> Self {
        self.make_flex();
        self.0.style.flex_direction = FlexDirection::Row;
        self
    }
    /// Makes the node a flex container whose children wrap onto new lines.
    pub fn flex_wrap(mut self) -> Self {
        self.make_flex();
        self.0.style.flex_wrap = FlexWrap::Wrap;
        self
    }
    /// Makes the node a grid container with these columns. Its rows are the
    /// tracks of [`El::grid_rows`], then auto. A hidden node stays hidden.
    pub fn grid_columns(mut self, tracks: impl IntoIterator<Item = Track>) -> Self {
        if self.0.style.display != Display::None {
            self.0.style.display = Display::Block;
        }
        let grid = self.grid_part();
        grid.container = true;
        grid.columns = clean_tracks(tracks);
        self
    }
    /// Makes the node a grid container with `n` equal columns.
    pub fn grid_cols(self, n: usize) -> Self {
        self.grid_columns(std::iter::repeat_n(Track::Fr(1.), n))
    }
    /// Sets the first rows of the grid. The rows after them are auto.
    pub fn grid_rows(mut self, tracks: impl IntoIterator<Item = Track>) -> Self {
        self.grid_part().rows = clean_tracks(tracks);
        self
    }
    /// How many columns the node takes in its grid. The default is 1.
    pub fn col_span(mut self, n: usize) -> Self {
        self.grid_part().col_span = saturate(n);
        self
    }
    /// How many rows the node takes in its grid. The default is 1. At most 1000: more counts as 1000.
    pub fn row_span(mut self, n: usize) -> Self {
        self.grid_part().row_span = saturate(n.min(MAX_ROW_SPAN));
        self
    }
    /// The column the node starts in, counted from 1, as in CSS. The default places it automatically.
    pub fn col_start(mut self, n: usize) -> Self {
        self.grid_part().col_start = saturate(n);
        self
    }
    /// The grid part of the node, made when it has none yet.
    fn grid_part(&mut self) -> &mut Grid {
        self.0.grid.get_or_insert_with(|| Box::new(Grid::new(false)))
    }
    /// Hides the node and its subtree from layout and paint. Builders that make
    /// a node flex keep it hidden.
    pub fn hidden(mut self) -> Self {
        self.0.style.display = Display::None;
        self
    }
    /// Lets the node grow and shrink with the free space of its flex parent, from a basis of 0.
    pub fn flex_1(mut self) -> Self {
        self.0.style.flex_grow = 1.;
        self.0.style.flex_shrink = 1.;
        self.0.style.flex_basis = Dimension::Percent(0.);
        self
    }
    /// Lets the node take a share of the free space of its flex parent, with grow factor 1.
    pub fn flex_grow(mut self) -> Self {
        self.0.style.flex_grow = 1.;
        self
    }
    /// Stops the node from shrinking in its flex parent.
    pub fn flex_shrink_0(mut self) -> Self {
        self.0.style.flex_shrink = 0.;
        self
    }
    /// Centres the children across the cross axis, or in height in a grid. Makes the node a flex container unless it is a grid.
    pub fn items_center(mut self) -> Self {
        self.tune_flex();
        self.0.style.align_items = AlignItems::CENTER;
        self
    }
    /// Aligns the children to the start of the cross axis, or of the height in a grid. Makes the node a flex container unless it is a grid.
    pub fn items_start(mut self) -> Self {
        self.tune_flex();
        self.0.style.align_items = AlignItems::FLEX_START;
        self
    }
    /// Aligns the children to the end of the cross axis, or of the height in a grid. Makes the node a flex container unless it is a grid.
    pub fn items_end(mut self) -> Self {
        self.tune_flex();
        self.0.style.align_items = AlignItems::FLEX_END;
        self
    }
    /// Aligns the children on their text baselines: that of the first line in each. A child with no text in it stands
    /// on the baseline with its bottom. In a grid it acts as `items_start`. Makes the node a flex container unless it is a grid.
    pub fn items_baseline(mut self) -> Self {
        self.tune_flex();
        self.0.style.align_items = AlignItems::BASELINE;
        self
    }
    /// Centres the children on the main axis. Makes the node a flex container unless it is a grid, where it centres the columns.
    pub fn justify_center(mut self) -> Self {
        self.tune_flex();
        self.0.style.justify_content = AlignContent::CENTER;
        self
    }
    /// Packs the children at the end of the main axis. Makes the node a flex container unless it is a grid, where it packs the columns at the end.
    pub fn justify_end(mut self) -> Self {
        self.tune_flex();
        self.0.style.justify_content = AlignContent::FLEX_END;
        self
    }
    /// Spreads the children apart, with the free space between them. Makes the node a flex container unless it is a grid, where it spreads the columns apart.
    pub fn justify_between(mut self) -> Self {
        self.tune_flex();
        self.0.style.justify_content = AlignContent::SPACE_BETWEEN;
        self
    }
    /// Sets a gap of `v` logical pixels between the children, and between the rows and the columns of a grid. Makes the node a flex container unless it is a grid.
    pub fn gap(mut self, v: f32) -> Self {
        self.tune_flex();
        self.0.style.gap = style::Size { width: len(v), height: len(v) };
        self
    }
    /// Sets a gap of `v` logical pixels between columns. Makes the node a flex container unless it is a grid.
    pub fn gap_x(mut self, v: f32) -> Self {
        self.tune_flex();
        self.0.style.gap.width = len(v);
        self
    }
    /// Sets a gap of `v` logical pixels between rows. Makes the node a flex container unless it is a grid.
    pub fn gap_y(mut self, v: f32) -> Self {
        self.tune_flex();
        self.0.style.gap.height = len(v);
        self
    }

    // Size.
    /// Sets the width in logical pixels.
    pub fn w(mut self, v: f32) -> Self {
        self.0.style.size.width = dim(v);
        self
    }
    /// Sets the height in logical pixels.
    pub fn h(mut self, v: f32) -> Self {
        self.0.style.size.height = dim(v);
        self
    }
    /// Sets the width and the height to `v` logical pixels each.
    pub fn size(self, v: f32) -> Self {
        self.w(v).h(v)
    }
    /// Makes the width the full width of the parent.
    pub fn w_full(mut self) -> Self {
        self.0.style.size.width = Dimension::Percent(1.);
        self
    }
    /// Makes the height the full height of the parent.
    pub fn h_full(mut self) -> Self {
        self.0.style.size.height = Dimension::Percent(1.);
        self
    }
    /// Makes the width and the height the full size of the parent.
    pub fn size_full(self) -> Self {
        self.w_full().h_full()
    }
    /// Makes the width the fraction `f` of the parent's width: 0.5 is half, 1 is all of it.
    pub fn w_frac(mut self, f: f32) -> Self {
        self.0.style.size.width = if f.is_finite() { Dimension::Percent(f) } else { Dimension::Auto };
        self
    }
    /// Sets the minimum width in logical pixels.
    pub fn min_w(mut self, v: f32) -> Self {
        self.0.style.min_size.width = lpa(v);
        self
    }
    /// Sets the minimum height in logical pixels.
    pub fn min_h(mut self, v: f32) -> Self {
        self.0.style.min_size.height = lpa(v);
        self
    }
    /// Lets the width shrink to 0, so a flex item can be narrower than its content.
    pub fn min_w_0(self) -> Self {
        self.min_w(0.)
    }
    /// Lets the height shrink to 0.
    pub fn min_h_0(self) -> Self {
        self.min_h(0.)
    }
    /// Sets the maximum width in logical pixels.
    pub fn max_w(mut self, v: f32) -> Self {
        self.0.style.max_size.width = lpa(v);
        self
    }
    /// Sets the maximum height in logical pixels.
    pub fn max_h(mut self, v: f32) -> Self {
        self.0.style.max_size.height = lpa(v);
        self
    }

    // Spacing.
    edge_setters!(padding, "padding", p, px, py, pt, pr, pb, pl);
    edge_setters!(border, "border width", border_all, border_x, border_y, border_t, border_r, border_b, border_l);

    /// Sets the border width on all four sides, in logical pixels. Its colour is set with [`El::border_color`].
    pub fn border(self, v: f32) -> Self {
        self.border_all(v)
    }

    // Position.
    /// Places the node in the normal flow, offset by its insets. This is the default.
    pub fn relative(mut self) -> Self {
        self.0.style.position = Position::Relative;
        self
    }
    /// Takes the node out of the flow. It is placed by its insets, against its parent's box.
    pub fn absolute(mut self) -> Self {
        self.0.style.position = Position::Absolute;
        self
    }
    /// Sets the top inset in logical pixels: the distance from the top of the parent's box.
    pub fn top(mut self, v: f32) -> Self {
        self.0.style.inset.top = lpa(v);
        self
    }
    /// Sets the right inset in logical pixels: the distance from the right of the parent's box.
    pub fn right(mut self, v: f32) -> Self {
        self.0.style.inset.right = lpa(v);
        self
    }
    /// Sets the bottom inset in logical pixels: the distance from the bottom of the parent's box.
    pub fn bottom(mut self, v: f32) -> Self {
        self.0.style.inset.bottom = lpa(v);
        self
    }
    /// Sets the left inset in logical pixels: the distance from the left of the parent's box.
    pub fn left(mut self, v: f32) -> Self {
        self.0.style.inset.left = lpa(v);
        self
    }

    // Overflow and layers.
    /// Children scroll vertically in their own layer. X is hidden and does not scroll.
    pub fn overflow_y_scroll(mut self) -> Self {
        self.0.style.overflow = style::Point { x: Overflow::Hidden, y: Overflow::Scroll };
        self.0.layer = Some(LayerKind::Scroll);
        self
    }
    /// Children scroll sideways in their own layer. Y is hidden and does not scroll.
    pub fn overflow_x_scroll(mut self) -> Self {
        self.0.style.overflow = style::Point { x: Overflow::Scroll, y: Overflow::Hidden };
        self.0.layer = Some(LayerKind::Scroll);
        self
    }
    /// Children scroll both ways in their own layer.
    pub fn overflow_scroll(mut self) -> Self {
        self.0.style.overflow = style::Point { x: Overflow::Scroll, y: Overflow::Scroll };
        self.0.layer = Some(LayerKind::Scroll);
        self
    }
    /// Children are clipped to the padding box. This needs no layer: each
    /// instance carries the clip rectangle of its clipping ancestors. On a text
    /// node it cuts the text itself, by the node's own box. A transform on that
    /// node does not move the cut: put the transform on a wrapper.
    pub fn overflow_hidden(mut self) -> Self {
        self.0.style.overflow = style::Point { x: Overflow::Hidden, y: Overflow::Hidden };
        self
    }
    /// Children are encoded in their own layer: changes inside do not
    /// re-encode the parent's layer.
    pub fn layer(mut self) -> Self {
        if self.0.layer.is_none() {
            self.0.layer = Some(LayerKind::Cached);
        }
        self
    }

    // Paint.
    /// Sets the background colour.
    pub fn bg(mut self, c: Color) -> Self {
        self.0.paint.bg = c;
        self
    }
    /// Sets the border colour. Nothing is drawn without a border width.
    pub fn border_color(mut self, c: Color) -> Self {
        self.0.paint.border_color = c;
        self
    }
    /// Rounds the corners with radius `r` in logical pixels. A radius is cut to half the smaller side.
    pub fn rounded(mut self, r: f32) -> Self {
        self.0.paint.radius = Corners::all(finite_or(r, 0.));
        self
    }
    /// Rounds each corner by its own radius, for a part that ends a row or a column.
    pub fn rounded_corners(mut self, r: Corners) -> Self {
        let [tl, tr, br, bl] = [r.tl, r.tr, r.br, r.bl].map(|r| finite_or(r, 0.));
        self.0.paint.radius = Corners { tl, tr, br, bl };
        self
    }
    /// Rounds the corners as far as they go, so a square becomes a circle.
    pub fn rounded_full(self) -> Self {
        self.rounded(9999.)
    }
    /// Sets the opacity, from 0 to 1. It multiplies with the opacity of the ancestors, so the subtree fades with it.
    pub fn opacity(mut self, o: f32) -> Self {
        self.0.paint.opacity = finite_or(o, 1.);
        self
    }
    /// How the image fits the box: stretched by default, see [`Fit`]. Does
    /// nothing on a node without an image.
    pub fn object_fit(mut self, fit: Fit) -> Self {
        if let Some(image) = &mut self.0.paint.image {
            image.fit = fit;
        }
        self
    }
    /// A soft shadow, as CSS `box-shadow`: the box moved by `offset`, grown by
    /// `spread` (negative shrinks it) and blurred by `blur`. The shadow is drawn
    /// under the whole box, so it shows through a box with no fill. It takes the
    /// place of every shadow set before: [`El::shadows`] sets several.
    pub fn shadow(self, color: Color, offset: Point, blur: f32, spread: f32) -> Self {
        self.shadows(Shadow::new(color, offset, blur, spread))
    }
    /// The shadows of the box, as CSS `box-shadow` with a list: the first is on
    /// top. Each one is outside the box or, with [`Shadow::inset`], inside it.
    /// It takes the place of every shadow set before.
    pub fn shadows(mut self, shadows: impl Into<Shadows>) -> Self {
        self.0.paint.shadows = shadows.into();
        if !self.0.paint.shadows.sum().is_finite() {
            self.0.paint.shadows.repair();
        }
        self
    }
    /// A linear gradient fill from `from` to `to`, as CSS: 0 degrees runs
    /// to the top, 90 to the right. It replaces the solid background.
    pub fn bg_gradient(mut self, angle_degrees: f32, from: Color, to: Color) -> Self {
        self.0.paint.gradient = Some(Gradient { angle: finite_or(angle_degrees, 0.), from, to });
        self
    }
    /// Fills the letters of the element's own text, or its icon, with a linear
    /// gradient from `from` to `to`, as CSS does with `background-clip: text`. The
    /// gradient runs over the element's box as that of [`El::bg_gradient`], so
    /// a text that is stretched across its parent shows only a part of it: give
    /// the parent [`El::items_start`]. It takes the place of the text colour. Emoji and
    /// spans with a colour of their own keep theirs, and elements inside do not inherit it.
    pub fn text_gradient(mut self, angle_degrees: f32, from: Color, to: Color) -> Self {
        self.0.paint.text_gradient = Some(Gradient { angle: finite_or(angle_degrees, 0.), from, to });
        self
    }
    /// Blurs what the page draws behind the element, in its box and its rounded
    /// corners, as CSS `backdrop-filter: blur()`. `radius` is in logical pixels: 8 to
    /// 24 look like frosted glass. The element's own fill is drawn over the blurred picture, so
    /// give it one that lets some of that through, such as `bg(rgba(0xffffffb0))`.
    ///
    /// Only what is inside the box is blurred, so nothing beside it bleeds in. What is
    /// behind the window is not blurred: that is [`crate::Glass::Window`]. A frame with a
    /// blur in it costs the GPU a few passes more over that box.
    pub fn backdrop_blur(mut self, radius: f32) -> Self {
        self.0.paint.backdrop_blur = finite_or(radius, 0.);
        self
    }
    /// Runs changes of paint over `timing`, such as hover paint. A duration
    /// eases with [`crate::Curve::Out`]; [`Timing::spring`] springs instead.
    pub fn transition(mut self, timing: impl Into<Timing>) -> Self {
        self.0.transition = Some(Box::new(timing.into()));
        self
    }
    /// Starts the node from the paint `f` makes of its own, and moves it to
    /// its own paint with its transition. The start is shown from the first
    /// frame that draws the node. Without a transition it does nothing, and
    /// it does nothing under reduced motion. An image change is ignored.
    pub fn enter_from(mut self, f: impl FnOnce(&mut Paint) + 'static) -> Self {
        self.0.enter_from = Some(Box::new(f));
        self
    }
    /// Calls `f` each frame with the position of `timing` from 0 to 1, from
    /// the node's first frame. See [`Ui::animate`].
    pub fn animate(mut self, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32) + 'static) -> Self {
        self.0.animation = Some(Box::new(Animation::new(timing, f)));
        self
    }
    /// Like [`El::animate`], for a widget that moves something in an element that it gives to the app, which may animate
    /// that too. A [`crate::View`] that draws the element again leaves it as it is. See [`Ui::animate_own`].
    pub fn animate_own(mut self, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32) + 'static) -> Self {
        let animation = Animation { own: true, ..Animation::new(timing, f) };
        self.0.own.get_or_insert_default().animation = Some(Box::new(animation));
        self
    }
    /// Like [`El::animate`], but starts over at the end of each round. See [`Ui::animate_loop`].
    pub fn animate_loop(mut self, timing: impl Into<Timing>, f: impl FnMut(&mut Ui, NodeId, f32) + 'static) -> Self {
        self.0.animation = Some(Box::new(Animation { looping: true, ..Animation::new(timing, f) }));
        self
    }
    /// Gives the node its own layer, as `will-change: transform` does, so
    /// that a later transform change moves its subtree without encoding it.
    /// Any transform builder calls this, whatever the value.
    fn moves(self) -> Self {
        self.layer()
    }
    /// Moves the node by `scale` about the centre of its box, and everything in
    /// it. Layout does not change. Hit testing follows it, so the node is hit
    /// where it is drawn, see [`Ui::hit_test`]. A scale that is zero, negative or
    /// not finite hides the node and everything in it, from the drawing and the
    /// pointer. The node gets its own layer, so changing the scale later does
    /// not encode the subtree. Not for the root.
    pub fn scale(mut self, scale: f32) -> Self {
        self.0.paint.transform.scale = scale;
        self.moves()
    }
    /// Turns the node and everything in it by `degrees` clockwise about the centre
    /// of its box: its fill, border and shadows, its text, icons and images, and its
    /// children, with the cut of the node if it clips. What clips the node from
    /// outside stays upright. Layout does not change. Hit testing follows it, see
    /// [`Ui::hit_test`]. A value that is not finite counts as 0. The node gets its
    /// own layer, as [`El::scale`] does. A change of the angle lays out nothing.
    /// The first angle other than 0 encodes the part of the layer the node is
    /// in, and no later one encodes anything, so it can run every frame, as from
    /// [`El::animate_loop`]. Coming back to 0 encodes nothing either, but when
    /// that part of the layer is encoded for another reason while the angle is
    /// 0, the next angle other than 0 is a first one again. Not for the root.
    ///
    /// ```
    /// use std::time::Duration;
    ///
    /// use organza::{Curve, El, IconId, Timing, icon};
    ///
    /// fn loading(id: IconId) -> El {
    ///     let round = Timing::ease(Duration::from_millis(900), Curve::Linear);
    ///     icon(id).size(16.).animate_loop(round, |ui, id, t| ui.set_paint(id, |p| p.transform.rotate = 360. * t))
    /// }
    /// ```
    pub fn rotate(mut self, degrees: f32) -> Self {
        self.0.paint.transform.rotate = finite_or(degrees, 0.);
        self.moves()
    }
    /// Moves the node and everything in it by `x` and `y` logical pixels. The
    /// node gets its own layer, as [`El::scale`] does. Hit testing follows it,
    /// see [`Ui::hit_test`]. Not for the root.
    pub fn translate(mut self, x: f32, y: f32) -> Self {
        self.0.paint.transform.translate = point(x, y);
        self.moves()
    }
    /// Turns the node and everything in it out of the page, about the centre of its box, and moves it nearer to the
    /// eye or away from it: a card that leans to the pointer, a cover of a gallery, a ring of pictures. All of it
    /// is drawn sharp, text too, with smooth edges, and hit testing follows it, see [`Ui::hit_test`]. Layout does not
    /// change. The node gets its own layer, as [`El::scale`] does, and a change of the pose encodes nothing after the first,
    /// as that of [`El::rotate`]. A box in the node with a pose of its own is drawn onto the plane of the
    /// node, as on a sheet: it does not come out of it. Nodes are drawn in the order of the tree, however far away
    /// they are: [`El::z_index`] changes it. Not for the root.
    pub fn pose(mut self, pose: Pose) -> Self {
        self.0.paint.pose = pose;
        self.0.paint.pose.repair();
        self.moves()
    }
    /// The pose shown while the pointer is over the node. It eases with [`El::transition`]. The node is hit where its
    /// base pose has it.
    pub fn hover_pose(mut self, pose: Pose) -> Self {
        self.0.hover.get_or_insert_with(Default::default).pose = Some(pose);
        self.moves()
    }
    /// The pose shown while the node is pressed. It eases with [`El::transition`].
    pub fn active_pose(mut self, pose: Pose) -> Self {
        self.0.active.get_or_insert_with(Default::default).pose = Some(pose);
        self.moves()
    }
    /// The background shown while the pointer is over the node. It eases with [`El::transition`].
    pub fn hover_bg(mut self, c: Color) -> Self {
        self.0.hover.get_or_insert_with(Default::default).bg = Some(c);
        self
    }
    /// The gradient shown while the pointer is over the node, as
    /// [`El::bg_gradient`]. It eases with [`El::transition`].
    pub fn hover_bg_gradient(mut self, angle_degrees: f32, from: Color, to: Color) -> Self {
        let gradient = Gradient { angle: finite_or(angle_degrees, 0.), from, to };
        self.0.hover.get_or_insert_with(Default::default).gradient = Some(gradient);
        self
    }
    /// The scale shown while the pointer is over the node. Eases with
    /// [`El::transition`].
    pub fn hover_scale(mut self, scale: f32) -> Self {
        self.0.hover.get_or_insert_with(Default::default).scale = Some(scale);
        self.moves()
    }
    /// The translation shown while the pointer is over the node.
    pub fn hover_translate(mut self, x: f32, y: f32) -> Self {
        self.0.hover.get_or_insert_with(Default::default).translate = Some(Point { x, y });
        self.moves()
    }
    /// The background shown from a primary mouse down on the node, or on one
    /// of its descendants, until the mouse goes up or leaves the window.
    pub fn active_bg(mut self, c: Color) -> Self {
        self.0.active.get_or_insert_with(Default::default).bg = Some(c);
        self
    }
    /// The gradient shown while the node is pressed, as [`El::bg_gradient`].
    pub fn active_bg_gradient(mut self, angle_degrees: f32, from: Color, to: Color) -> Self {
        let gradient = Gradient { angle: finite_or(angle_degrees, 0.), from, to };
        self.0.active.get_or_insert_with(Default::default).gradient = Some(gradient);
        self
    }
    /// The border colour shown while the node is pressed.
    pub fn active_border_color(mut self, c: Color) -> Self {
        self.0.active.get_or_insert_with(Default::default).border_color = Some(c);
        self
    }
    /// The scale shown while the node is pressed. The nearest node that sets
    /// a pressed paint is the one pressed.
    pub fn active_scale(mut self, scale: f32) -> Self {
        self.0.active.get_or_insert_with(Default::default).scale = Some(scale);
        self.moves()
    }
    /// The translation shown while the node is pressed.
    pub fn active_translate(mut self, x: f32, y: f32) -> Self {
        self.0.active.get_or_insert_with(Default::default).translate = Some(Point { x, y });
        self.moves()
    }
    /// The shadows shown while the node is pressed, in place of all the base
    /// ones. An empty list shows none.
    pub fn active_shadows(mut self, shadows: impl Into<Shadows>) -> Self {
        self.0.active.get_or_insert_with(Default::default).shadows = Some(shadows.into());
        self
    }
    /// The pointer shape over the node. Without it, the nearest ancestor's
    /// shape applies.
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.0.handlers.get_or_insert_default().cursor = Some(cursor);
        self
    }
    /// The border colour shown while the pointer is over the node.
    pub fn hover_border_color(mut self, c: Color) -> Self {
        self.0.hover.get_or_insert_with(Default::default).border_color = Some(c);
        self
    }
    /// The shadow shown while the pointer is over the node, as [`El::shadow`].
    /// Without it the node keeps its base shadow on hover.
    pub fn hover_shadow(self, color: Color, offset: Point, blur: f32, spread: f32) -> Self {
        self.hover_shadows(Shadow::new(color, offset, blur, spread))
    }
    /// The shadows shown while the pointer is over the node, in place of all the
    /// base ones. An empty list shows none.
    pub fn hover_shadows(mut self, shadows: impl Into<Shadows>) -> Self {
        self.0.hover.get_or_insert_with(Default::default).shadows = Some(shadows.into());
        self
    }

    /// The colour of the text and the icons in the node while the pointer is over
    /// it. They inherit it as they inherit [`El::text_color`]: one with a colour
    /// of its own, or inside an element with one, keeps that. It eases with the
    /// transition of this node.
    pub fn hover_text_color(mut self, c: Color) -> Self {
        self.0.hover.get_or_insert_with(Default::default).text_color = Some(c);
        self
    }
    /// The colour of the text and the icons in the node while it is pressed, as
    /// [`El::hover_text_color`].
    pub fn active_text_color(mut self, c: Color) -> Self {
        self.0.active.get_or_insert_with(Default::default).text_color = Some(c);
        self
    }
    /// The colour of the text and the icons in the node while it has the focus
    /// from the keyboard, as [`El::hover_text_color`].
    pub fn focus_text_color(mut self, c: Color) -> Self {
        self.0.focus.get_or_insert_with(Default::default).text_color = Some(c);
        self
    }

    // Text.
    fn refine(&mut self) -> &mut TextRefine {
        self.0.text_style.get_or_insert_with(Default::default)
    }
    /// Sets the font size in logical pixels. Sizes are rounded to 1/16 px when the text is shaped.
    pub fn text_size(mut self, size: f32) -> Self {
        self.refine().size = Some(size);
        self
    }
    /// Sets the font size to 12 logical pixels.
    pub fn text_xs(self) -> Self {
        self.text_size(12.)
    }
    /// Sets the font size to 14 logical pixels.
    pub fn text_sm(self) -> Self {
        self.text_size(14.)
    }
    /// Sets the font size to 16 logical pixels.
    pub fn text_base(self) -> Self {
        self.text_size(16.)
    }
    /// Sets the font size to 18 logical pixels.
    pub fn text_lg(self) -> Self {
        self.text_size(18.)
    }
    /// Sets the font size to 20 logical pixels.
    pub fn text_xl(self) -> Self {
        self.text_size(20.)
    }
    /// Sets the colour of the text, or the tint of an icon.
    pub fn text_color(mut self, c: Color) -> Self {
        self.refine().color = Some(c);
        self
    }
    /// Sets the font weight on the CSS scale: 400 is regular and 700 bold. See [`FONT_MEDIUM`], [`FONT_SEMIBOLD`] and [`FONT_BOLD`].
    pub fn font_weight(mut self, w: u16) -> Self {
        self.refine().weight = Some(w);
        self
    }
    /// Sets the font family by name, as the text backend knows it. Without one, the platform's UI font is used.
    pub fn font_family(mut self, family: &str) -> Self {
        self.refine().family = Some(family.into());
        self
    }
    /// Makes every digit take the same width, so columns of numbers line up.
    pub fn tabular_numbers(mut self) -> Self {
        self.refine().tabular = Some(true);
        self
    }
    /// Sets the italic face of the font. A family with no italic face is drawn upright.
    pub fn italic(mut self) -> Self {
        self.refine().italic = Some(true);
        self
    }
    /// Puts a rule under each line of the text, in the text's colour.
    pub fn underline(mut self) -> Self {
        self.refine().underline = Some(true);
        self
    }
    /// Puts a rule through the middle of each line of the text, in the text's colour.
    pub fn line_through(mut self) -> Self {
        self.refine().line_through = Some(true);
        self
    }
    /// Sets each line of the text at the left of its box. This is the default.
    pub fn text_left(self) -> Self {
        self.text_align(TextAlign::Left)
    }
    /// Centres each line of the text in its box.
    pub fn text_center(self) -> Self {
        self.text_align(TextAlign::Center)
    }
    /// Sets each line of the text at the right of its box.
    pub fn text_right(self) -> Self {
        self.text_align(TextAlign::Right)
    }
    fn text_align(mut self, align: TextAlign) -> Self {
        self.refine().align = Some(align);
        self
    }
    /// Sets the distance between lines in logical pixels. Without it, a line is 1.618 times the font size.
    pub fn line_height(mut self, lh: f32) -> Self {
        if lh.is_finite() {
            self.refine().line_height = Some(LineHeight::Px(lh));
        }
        self
    }
    /// Sets the distance between lines as so many times the font size, whatever that is: 1.2 is close, and 1.618 is
    /// what a text has without it. The texts inside inherit it as a share of their own size.
    pub fn line_height_times(mut self, times: f32) -> Self {
        if times.is_finite() {
            self.refine().line_height = Some(LineHeight::Relative(times));
        }
        self
    }
    /// Adds `px` logical pixels after each character, the last one of a line
    /// included, as CSS `letter-spacing`. It is a length like every other number
    /// of an element: multiply a design's `em` by the text size. The texts inside
    /// inherit the length, not a share of their own size, and 0 takes it away. A
    /// negative value sets the characters closer. Spaced text has no ligatures.
    /// Do not space text in a script whose letters join, such as Arabic.
    pub fn letter_spacing(mut self, px: f32) -> Self {
        self.refine().letter_spacing = Some(finite_or(px, 0.));
        self
    }
    /// Keeps the text on one line. It then runs past the box rather than wrap.
    pub fn whitespace_nowrap(mut self) -> Self {
        self.refine().wrap = Some(false);
        self
    }
    /// Draws each letter of the text as `f` says, for an effect: moved, scaled, faded, blurred, in other colours, or as
    /// another letter. `f` changes a [`Letter`]. The text stays one node: its layout, its lines, its selection and what a
    /// screen reader hears are those of the text without it.
    ///
    /// `f` runs when the text is drawn. For an effect that moves, call [`Ui::repaint`] on the node in each step of an
    /// animation, and let `f` read what the animation has changed. It is for a [`text()`] or a [`crate::rich_text`] itself,
    /// and is not inherited.
    pub fn letter_effect(mut self, f: impl Fn(&mut Letter) + 'static) -> Self {
        self.0.own.get_or_insert_default().letters = Some(Rc::new(f));
        self
    }
    /// Limits the text to `n` lines. Text left out ends the last line in "…". 0 takes the limit away.
    /// The limit is inherited, as `whitespace_nowrap` is, and a nearer setting wins.
    pub fn line_clamp(mut self, n: u32) -> Self {
        let refine = self.refine();
        (refine.max_lines, refine.ellipsis) = (Some(n), Some(Ellipsis::End));
        self
    }
    /// Keeps the text on one line, ending it in "…" when it does not fit. The same as `line_clamp(1)`.
    pub fn truncate(self) -> Self {
        self.line_clamp(1)
    }
    /// Keeps the text on one line, with "…" in its middle when it does not fit, so that both its start and its
    /// end stay in view. For what differs at its end: a path, a number, a name with an ending. A text with a
    /// newline in it is cut at its end. It is inherited, and a nearer `line_clamp` or `truncate` wins.
    pub fn truncate_middle(mut self) -> Self {
        let refine = self.refine();
        (refine.max_lines, refine.ellipsis) = (Some(1), Some(Ellipsis::Middle));
        self
    }
    /// Keeps the text on one line, with "…" at its start when it does not fit, so that its end stays in view. For a
    /// path whose last folder counts, or a log line. In all else it is as [`El::truncate_middle`].
    pub fn truncate_start(mut self) -> Self {
        let refine = self.refine();
        (refine.max_lines, refine.ellipsis) = (Some(1), Some(Ellipsis::Start));
        self
    }

    // Events.
    /// Calls `f` when the node is clicked, or a descendant that has no click handler of its own is.
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_click(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_click = Some(then_call(h.on_click.take(), f));
        self
    }
    /// Calls `f` when a pointer button goes down over the node or a node under it: which
    /// button, how many times in a row, with which modifier keys and where, see [`PressEvent`].
    /// The press goes from the node under the pointer up to the root. Return true when it is
    /// used: it then goes no further. It changes nothing else about the press: the focus, a drag
    /// and a click, which only the primary button has, go on as without the handler. The focus has
    /// moved when `f` runs, so one that it sets stays, and a click comes only at the release. For
    /// what must happen then, or by the keyboard too, use [`El::on_click`]. A screen reader presses
    /// a control or a list item with it, see [`Ui::access_press`].
    /// A second call adds another handler, which runs when the ones before it returned false.
    pub fn on_press(mut self, f: impl FnMut(&mut Ui, NodeId, PressEvent) -> bool + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_press = Some(then_press(h.on_press.take(), f));
        self
    }
    /// Calls `f` when a pointer button goes down over the node or a node under it, also when an
    /// [`El::on_press`] there uses the press: for what any press puts away, such as a tooltip.
    /// It runs before those, takes nothing from them, and is nothing that a screen reader offers
    /// to press. Like them it hears no press that closes an overlay.
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_any_press(mut self, f: impl FnMut(&mut Ui, NodeId, PressEvent) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_any_press = Some(then_any_press(h.on_any_press.take(), f));
        self
    }
    /// Calls `f` with the node and the index of the span, in the list given to [`rich_text`](crate::rich_text)
    /// or [`Ui::set_rich_text`], when a [`Span::link`](crate::Span::link) of this text is clicked: pressed and released over the
    /// same link. It runs instead of the `on_click` of the text and its ancestors, and the pointer is a hand
    /// over a link. A second call replaces the first handler.
    pub fn on_span_click(mut self, f: impl FnMut(&mut Ui, NodeId, usize) + 'static) -> Self {
        self.0.handlers.get_or_insert_default().on_span = Some(Box::new(f));
        self
    }
    /// Calls `f` when the node's scroll offset changes: by the wheel, by [`Ui::scroll_to`] or [`Ui::scroll_to_x`], or when a layout clamps it.
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_scroll(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_scroll = Some(then_call(h.on_scroll.take(), f));
        self
    }
    /// Calls `f` with the metrics of a scroll container when they differ from
    /// the last call: once at the first frame, then after each change of the
    /// offset, the content or the view. It runs in the frame's layout rounds, so
    /// what it changes is laid out and drawn in that frame. A node that is not
    /// a scroll container is never called. See [`crate::Ui::scroll_metrics`].
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_scroll_metrics(mut self, f: impl FnMut(&mut Ui, NodeId, ScrollMetrics) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        let (first, last) = match h.on_metrics.take() {
            Some(m) => (Some(m.call), m.last),
            None => (None, None),
        };
        h.on_metrics = Some(Box::new(MetricsHandler { call: then_metrics(first, f), last }));
        self
    }
    /// Lets the node take the focus, by a press or with Tab. Text inputs always can.
    /// A hidden node cannot take it, see [`Ui::focus`].
    pub fn focusable(mut self) -> Self {
        self.0.focusable = true;
        self
    }
    /// The place of the node in Tab order within its focus root: a lower
    /// index comes first, and nodes with the same index keep tree order. A
    /// negative index leaves Tab, but a click or [`Ui::focus`] still takes the
    /// focus. Does nothing on a node that is not focusable.
    pub fn tab_index(mut self, index: i16) -> Self {
        self.0.tab_index = index;
        self
    }
    /// How near to the eye the node is drawn among the children of its parent: one with a higher index is drawn over
    /// one with a lower index, and those with the same one are drawn in tree order. The pointer finds the one on top.
    /// Layout, Tab and a screen reader keep tree order. [`Ui::set_z_index`] changes it later.
    pub fn z_index(mut self, index: i16) -> Self {
        self.0.z_index = index;
        self
    }
    /// Turns the node and its subtree off, or on again, as [`Ui::set_disabled`]
    /// does later: for a button that has nothing to do now. The pointer finds
    /// the node above it in its place, so it takes no click and no hover, it
    /// cannot take the focus, and a screen reader says that it is disabled. It
    /// looks as [`El::disabled_opacity`] says.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.0.handlers.get_or_insert_default().disabled = disabled;
        self
    }
    /// The opacity shown while the node itself is [`El::disabled`], and not only
    /// one above it. A lower [`El::opacity`] stays as it is. Eases with
    /// [`El::transition`].
    pub fn disabled_opacity(mut self, opacity: f32) -> Self {
        self.0.handlers.get_or_insert_default().marks.off = Some(finite_or(opacity, 1.));
        self
    }
    /// Says that what is in the node is wrong, or right again, as [`Ui::set_invalid`]
    /// does later: for a field with a value that the app does not take. The node
    /// and what is below it then look as [`El::invalid_border_color`] says, and
    /// nothing else changes. Say what is wrong in words beside it.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.0.handlers.get_or_insert_default().invalid = invalid;
        self
    }
    /// The border colour shown while the node, or one above it, is [`El::invalid`].
    /// It wins over that of a hover. While the node is pressed or has the focus,
    /// the border colour of that state wins. Eases with [`El::transition`].
    pub fn invalid_border_color(mut self, c: Color) -> Self {
        self.0.handlers.get_or_insert_default().marks.wrong = Some(c);
        self
    }
    /// Makes the node and its subtree invisible to the pointer. Hover, presses,
    /// clicks, drags and the wheel reach what lies below them.
    pub fn ignore_pointer(mut self) -> Self {
        self.0.ignores_pointer = true;
        self
    }
    /// Lets the pointer select the text below the node, over all its texts in
    /// tree order: a drag selects, a double press selects a word and a triple
    /// press a paragraph. [`crate::EditCommand::Copy`] copies the selection, and
    /// [`Ui::selected_text`] reads it. A node inside that is clicked or
    /// dragged, and a text input, keep their presses, and their text is left out.
    ///
    /// The selection is dropped when a node that holds an end of it is
    /// removed. In a [`crate::VirtualList`], make each row selectable, not the list.
    pub fn selectable(mut self) -> Self {
        self.0.handlers.get_or_insert_default().selectable = true;
        self
    }
    /// The fill behind the text that is selected in the node and in what is
    /// below it: in a [`crate::text_input`] or in an [`El::selectable`] region.
    /// The nearest node that sets one wins. Without one it is #3b82f6 at 30 %.
    /// The text is drawn over it in its own colour, so give it a low alpha.
    pub fn selection_color(mut self, c: Color) -> Self {
        self.0.handlers.get_or_insert_default().selection_color = Some(c);
        self
    }
    /// Leaves the node and what is below it out of the [`El::selectable`]
    /// region around it: a press in it selects nothing, and its text is not copied.
    pub fn unselectable(mut self) -> Self {
        self.0.handlers.get_or_insert_default().unselectable = true;
        self
    }
    /// The background shown while the node has the focus from the keyboard,
    /// which is by Tab or [`Ui::focus_next`]. A press over it shows its
    /// pressed paint instead, and hover does not replace it. Eases with
    /// [`El::transition`].
    pub fn focus_bg(mut self, c: Color) -> Self {
        self.0.focus.get_or_insert_with(Default::default).bg = Some(c);
        self
    }
    /// The border colour shown while the node has the focus from the keyboard.
    pub fn focus_border_color(mut self, c: Color) -> Self {
        self.0.focus.get_or_insert_with(Default::default).border_color = Some(c);
        self
    }
    /// The shadow shown while the node has the focus from the keyboard, as [`El::shadow`].
    pub fn focus_shadow(self, color: Color, offset: Point, blur: f32, spread: f32) -> Self {
        self.focus_shadows(Shadow::new(color, offset, blur, spread))
    }
    /// The shadows shown while the node has the focus from the keyboard, in
    /// place of all the base ones. An empty list shows none.
    pub fn focus_shadows(mut self, shadows: impl Into<Shadows>) -> Self {
        self.0.focus.get_or_insert_with(Default::default).shadows = Some(shadows.into());
        self
    }
    /// A ring shown around the node while it has the focus from the keyboard:
    /// `width` wide and `gap` px outside its border box, as CSS `outline` with
    /// `outline-offset`. It changes no layout and no hit, and it eases with
    /// [`El::transition`].
    pub fn focus_ring(mut self, color: Color, width: f32, gap: f32) -> Self {
        self.0.focus.get_or_insert_with(Default::default).ring = Some(Ring { color, width, gap });
        self
    }
    /// Gives the node the keys that reach it: the focused node first, then
    /// its ancestors. Return true when the key is used, which stops the
    /// others. See [`Ui::key`].
    /// A second call adds another handler. The first one that returns true stops the later ones.
    pub fn on_key(mut self, f: impl FnMut(&mut Ui, NodeId, &Key) -> bool + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_key = Some(then_key(h.on_key.take(), f));
        self
    }
    /// Calls `f` with the node and the wheel delta in logical pixels when the
    /// wheel turns over the node or a node under it. Return true when the wheel
    /// is used: the walk to the ancestors stops there, and the node's own
    /// scrolling does not get the wheel. Every handler of a node runs, in the
    /// order added.
    pub fn on_wheel(mut self, f: impl FnMut(&mut Ui, NodeId, Point) -> bool + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_wheel = Some(then_wheel(h.on_wheel.take(), f));
        self
    }
    /// Gives the node the steps of a drag from a press on it, or on a
    /// descendant without a drag handler. See [`DragEvent`].
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_drag(mut self, f: impl FnMut(&mut Ui, NodeId, DragEvent) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_drag = Some(then_drag(h.on_drag.take(), f));
        self
    }
    /// Calls `f` with true when the pointer enters the node, and with false when it leaves.
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_hover(mut self, f: impl FnMut(&mut Ui, NodeId, bool) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_hover = Some(then_hover(h.on_hover.take(), f));
        self
    }
    /// Calls `f` at each move of the pointer over the node or a node under it, with the point in the node's border
    /// box: for what follows the pointer, such as the values of a chart at the place under it. It hears where the
    /// pointer comes in, and [`El::on_hover`] that it left. A finger moves the pointer too, where it comes down and while
    /// it is there: [`Ui::pointer_is_finger`] tells.
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_move(mut self, f: impl FnMut(&mut Ui, NodeId, Point) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_move = Some(then_move(h.on_move.take(), f));
        self
    }
    /// Calls `f` with true when the node, or one in it, begins to show that it
    /// has the focus, and with false when that ends. A focus from the keyboard
    /// shows, by Tab or [`Ui::focus_visible`], and that of a text input always
    /// does. `f` runs in the next frame, and not for a focus that is gone by then.
    /// A second call adds another handler: all of them run, in the order added.
    pub fn on_focus_visible(mut self, f: impl FnMut(&mut Ui, NodeId, bool) + 'static) -> Self {
        let h = self.0.handlers.get_or_insert_default();
        h.on_focus_visible = Some(then_hover(h.on_focus_visible.take(), f));
        self
    }

    /// Lets a press on the node, or on a node under it that has no value of
    /// its own, carry `value` once the pointer moves more than 4 logical
    /// pixels. The release drops it on the nearest node that has an
    /// [`El::on_drop`] for the value's type. A second call replaces the value.
    pub fn drag_value<T: 'static>(mut self, value: T) -> Self {
        let value: Rc<dyn Any> = Rc::new(value);
        self.0.handlers.get_or_insert_default().drops.get_or_insert_default().value = Some(value);
        self
    }

    /// Lets the value of [`El::drag_value`] go on outside of the window, as
    /// files that the system drags for other applications. `f` runs each time
    /// the drag leaves the window, and says with
    /// [`crate::Ui::drag_files_out`] which files those are, at once or some
    /// frames later. Over the window they are the value again. Where the system
    /// drags nothing out of a window, as on a phone and in a browser, `f` never
    /// runs. A second call replaces `f`.
    pub fn on_drag_out(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        self.0.handlers.get_or_insert_default().drops.get_or_insert_default().out = Some(Box::new(f));
        self
    }

    /// Calls `f` with a value of type `T` that is let go over the node, and
    /// with the point of the drop. A second call adds another handler, and
    /// several types can each have some: they run in the order added, for the
    /// type that was dropped. See [`crate::Ui::dragged`].
    pub fn on_drop<T: 'static>(mut self, mut f: impl FnMut(&mut Ui, NodeId, &T, DropEvent) + 'static) -> Self {
        let call: crate::drop::DropHandler =
            Box::new(move |ui: &mut Ui, id: NodeId, value: &dyn Any, event: DropEvent| {
                if let Some(value) = value.downcast_ref::<T>() {
                    f(ui, id, value, event);
                }
            });
        let entry = DropEntry { ty: TypeId::of::<T>(), call: Some(call) };
        self.0.handlers.get_or_insert_default().drops.get_or_insert_default().entries.push(entry);
        self
    }

    /// Calls `f` with true when a value or files that the node takes come
    /// over it, and with false when they leave, are dropped or the drag ends.
    /// Only the changes are reported. A second call adds another handler: all
    /// of them run, in the order added.
    pub fn on_drop_over(mut self, f: impl FnMut(&mut Ui, NodeId, bool) + 'static) -> Self {
        let drops = self.0.handlers.get_or_insert_default().drops.get_or_insert_default();
        drops.over = Some(then_hover(drops.over.take(), f));
        self
    }

    // Text inputs. These do nothing on other elements.

    /// The text shown while the input is empty, at half opacity.
    pub fn placeholder(mut self, s: &str) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.placeholder = Some(s.to_string());
        }
        self
    }
    /// Lets the input hold several lines: Enter inserts a newline and the
    /// text wraps to the width.
    pub fn multiline(mut self) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.multiline = true;
        }
        self
    }
    /// Makes the input one for a password, which shows a dot for each `char` of its text. The text cannot be copied or
    /// cut, moving and deleting by words go to the start or the end of it, and a double click selects all of it. A
    /// screen reader hears of a [`crate::Role::PasswordField`], whatever role is set, and does not get the text. It is
    /// always one line, also with [`El::multiline`]. [`crate::Ui::set_password_shown`] draws the text itself.
    pub fn password(mut self) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.password = true;
        }
        self
    }
    /// Makes Enter call [`El::on_submit`] in a multi-line input, as in a chat.
    /// Shift-Enter still inserts a newline.
    pub fn enter_submits(mut self) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.enter_submits = true;
        }
        self
    }
    /// Called once for each change of the text, after it changed.
    pub fn on_change(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.on_change = Some(Box::new(f));
        }
        self
    }
    /// Gives each edit of the keyboard to `f` before the input makes it: typed text, a move of the caret, a delete,
    /// paste, undo and the composing text of an input method. Return true when the edit is used: the input then
    /// leaves it. For an input that shows only a part of a text which the app keeps, such as the line of the caret in
    /// a code editor, and for one that has its own way with a key: [`EditCommand::Paste`](crate::EditCommand::Paste)
    /// with [`Ui::copied_text`], say. `f` may change the input with [`Ui::set_input_text`] and
    /// [`Ui::set_input_selection`].
    pub fn on_edit(mut self, f: impl FnMut(&mut Ui, NodeId, &crate::EditCommand) -> bool + 'static) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.on_edit = Some(Box::new(f));
        }
        self
    }
    /// Gives each key press to [`El::on_key`] of the input before it is typed or edits the text. Without it, an input
    /// sees only the keys that are no edit. A key for which the handler returns false goes the usual way, where it may come to it once more, and so does
    /// every key while an input method composes text.
    pub fn keys_first(mut self) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.keys_first = true;
        }
        self
    }
    /// The colour of the caret. Without one it has the colour of the text.
    pub fn caret_color(mut self, c: Color) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.caret = Some(c);
        }
        self
    }
    /// Called when Enter is pressed in a single-line input, or in a
    /// multi-line one with [`El::enter_submits`].
    pub fn on_submit(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        if let Some(spec) = &mut self.0.input {
            spec.on_submit = Some(Box::new(f));
        }
        self
    }
}

/// A medium font weight, 500, for [`El::font_weight`].
pub const FONT_MEDIUM: u16 = 500;
/// A semibold font weight, 600, for [`El::font_weight`].
pub const FONT_SEMIBOLD: u16 = 600;
/// A bold font weight, 700, for [`El::font_weight`].
pub const FONT_BOLD: u16 = 700;

/// A count as the grid stores it, at most `u16::MAX`.
fn saturate(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}
