use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use taffy::prelude::{Dimension, LengthPercentage, LengthPercentageAuto};
use taffy::style::{AlignContent, AlignItems, Display, FlexDirection, FlexWrap, Overflow, Position};

use crate::color::Color;
use crate::geom::{Corners, Point};
use crate::image::{Fit, ImageFill, ImageId};
use crate::focus::Key;
use crate::input::{Cursor, DragEvent};
use crate::scroll_metrics::ScrollMetrics;
use crate::text::{FontSpec, LineHeight, TextStyle};
use crate::text_input::InputSpec;
use crate::tree::{Gradient, LayerKind, NodeId, Paint, Shadow, Ui};

pub type Handler = Box<dyn FnMut(&mut Ui, NodeId)>;
pub(crate) type KeyHandler = Box<dyn FnMut(&mut Ui, NodeId, &Key) -> bool>;
pub(crate) type DragHandler = Box<dyn FnMut(&mut Ui, NodeId, DragEvent)>;
pub(crate) type HoverHandler = Box<dyn FnMut(&mut Ui, NodeId, bool)>;

pub(crate) type MetricsCall = Box<dyn FnMut(&mut Ui, NodeId, ScrollMetrics)>;

/// The `on_scroll_metrics` handler, with the metrics it was last called with.
pub(crate) struct MetricsHandler {
    pub call: MetricsCall,
    pub last: Option<ScrollMetrics>,
}

/// Receives a node's id when its element is mounted.
#[derive(Clone, Default, Debug)]
pub struct Slot(Rc<Cell<Option<NodeId>>>);

impl Slot {
    pub fn get(&self) -> Option<NodeId> {
        self.0.get()
    }

    pub(crate) fn set(&self, id: Option<NodeId>) {
        self.0.set(id);
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct TextRefine {
    pub size: Option<f32>,
    pub weight: Option<u16>,
    pub color: Option<Color>,
    pub line_height: Option<LineHeight>,
    pub family: Option<Rc<str>>,
    pub tabular: Option<bool>,
    pub wrap: Option<bool>,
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
        if let Some(v) = &self.family {
            s.font.family = Some(v.clone());
        }
        if let Some(v) = self.tabular {
            s.font.tabular = v;
        }
        if let Some(v) = self.wrap {
            s.wrap = v;
        }
        s
    }
}

/// What a hover, pressed or focused state changes. `None` keeps the base paint's value.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Refine {
    pub bg: Option<Color>,
    pub border_color: Option<Color>,
    pub shadow: Option<Shadow>,
    pub gradient: Option<Gradient>,
    pub scale: Option<f32>,
    pub translate: Option<Point>,
}

impl Refine {
    /// The base paint with the changes made.
    pub(crate) fn apply(&self, base: &Paint) -> Paint {
        let mut p = base.clone();
        p.bg = self.bg.unwrap_or(p.bg);
        p.border_color = self.border_color.unwrap_or(p.border_color);
        p.shadow = self.shadow.or(p.shadow);
        p.gradient = self.gradient.or(p.gradient);
        p.transform.scale = self.scale.unwrap_or(p.transform.scale);
        p.transform.translate = self.translate.unwrap_or(p.transform.translate);
        p
    }
}

/// A description of a node and its children, mounted once with
/// [`Ui::append`]. Method names follow GPUI's and Tailwind's.
#[must_use]
pub struct El {
    pub(crate) style: taffy::Style,
    pub(crate) paint: Paint,
    pub(crate) hover: Option<Refine>,
    pub(crate) active: Option<Refine>,
    pub(crate) transition: Option<Duration>,
    pub(crate) text: Option<String>,
    pub(crate) text_style: Option<TextRefine>,
    pub(crate) children: Vec<El>,
    pub(crate) layer: Option<LayerKind>,
    pub(crate) on_click: Option<Handler>,
    pub(crate) on_scroll: Option<Handler>,
    pub(crate) on_metrics: Option<MetricsHandler>,
    pub(crate) on_key: Option<KeyHandler>,
    pub(crate) on_drag: Option<DragHandler>,
    pub(crate) on_hover: Option<HoverHandler>,
    pub(crate) cursor: Option<Cursor>,
    pub(crate) focusable: bool,
    pub(crate) ignores_pointer: bool,
    pub(crate) focus: Option<Refine>,
    pub(crate) slot: Option<Slot>,
    pub(crate) painter: Option<crate::canvas::Painter>,
    pub(crate) icon: Option<crate::icon::IconId>,
    pub(crate) input: Option<InputSpec>,
}

pub fn div() -> El {
    El {
        style: taffy::Style { display: Display::Block, position: Position::Relative, ..Default::default() },
        paint: Paint::default(),
        hover: None,
        active: None,
        transition: None,
        text: None,
        text_style: None,
        children: Vec::new(),
        layer: None,
        on_click: None,
        on_scroll: None,
        on_metrics: None,
        on_key: None,
        on_drag: None,
        on_hover: None,
        cursor: None,
        focusable: false,
        ignores_pointer: false,
        focus: None,
        slot: None,
        painter: None,
        icon: None,
        input: None,
    }
}

/// A node drawn by `paint`: lines, shapes and arcs, see [`crate::Canvas`].
/// Size it with styles like any other node.
pub fn canvas(paint: impl Fn(&mut crate::Canvas) + 'static) -> El {
    let mut el = div();
    el.painter = Some(std::rc::Rc::new(paint));
    el
}

/// An image drawn in the element's padding box. Without a width or a height
/// in its style, each missing size is the image's own, in logical pixels.
pub fn img(id: ImageId) -> El {
    let mut el = div();
    el.paint.image = Some(ImageFill { id, fit: Fit::Fill });
    el
}

/// An icon drawn in the element's content box, fitted and centred with its
/// aspect kept. It is tinted by the element's text colour. Without a width or
/// a height in its style, each missing size is the icon's view box size, in
/// logical pixels.
pub fn icon(id: crate::icon::IconId) -> El {
    let mut el = div();
    el.icon = Some(id);
    el
}

/// An editable text: one line, or a box of lines with [`El::multiline`].
/// Its text is read with [`crate::Ui::input_text`]. It takes focus on a
/// press, and shows the text cursor. Give it a width, as an input in a row
/// or a column is otherwise as wide as its text.
pub fn text_input(initial: &str) -> El {
    let mut el = div().overflow_hidden().layer();
    el.cursor = Some(Cursor::Text);
    el.input = Some(InputSpec {
        initial: initial.to_string(),
        placeholder: None,
        multiline: false,
        on_change: None,
        on_submit: None,
    });
    el
}

/// A text leaf.
pub fn text(s: impl Into<String>) -> El {
    let mut el = div();
    el.text = Some(s.into());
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

fn len(v: f32) -> LengthPercentage {
    LengthPercentage::length(v)
}

macro_rules! edge_setters {
    ($field:ident, $all:ident, $x:ident, $y:ident, $t:ident, $r:ident, $b:ident, $l:ident) => {
        pub fn $all(mut self, v: f32) -> Self {
            self.style.$field = taffy::Rect { left: len(v), right: len(v), top: len(v), bottom: len(v) };
            self
        }
        pub fn $x(mut self, v: f32) -> Self {
            self.style.$field.left = len(v);
            self.style.$field.right = len(v);
            self
        }
        pub fn $y(mut self, v: f32) -> Self {
            self.style.$field.top = len(v);
            self.style.$field.bottom = len(v);
            self
        }
        pub fn $t(mut self, v: f32) -> Self {
            self.style.$field.top = len(v);
            self
        }
        pub fn $r(mut self, v: f32) -> Self {
            self.style.$field.right = len(v);
            self
        }
        pub fn $b(mut self, v: f32) -> Self {
            self.style.$field.bottom = len(v);
            self
        }
        pub fn $l(mut self, v: f32) -> Self {
            self.style.$field.left = len(v);
            self
        }
    };
}

impl El {
    pub fn child(mut self, child: impl Into<El>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<I: IntoIterator<Item = E>, E: Into<El>>(mut self, children: I) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }

    pub fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }

    pub fn slot(mut self, slot: &Slot) -> Self {
        self.slot = Some(slot.clone());
        self
    }

    pub fn style(mut self, f: impl FnOnce(&mut taffy::Style)) -> Self {
        f(&mut self.style);
        self
    }

    /// Makes the node a flex container, unless it is hidden.
    fn make_flex(&mut self) {
        if self.style.display != Display::None {
            self.style.display = Display::Flex;
        }
    }

    // Display and flex.
    pub fn flex(mut self) -> Self {
        self.make_flex();
        self
    }
    pub fn flex_col(mut self) -> Self {
        self.make_flex();
        self.style.flex_direction = FlexDirection::Column;
        self
    }
    pub fn flex_row(mut self) -> Self {
        self.make_flex();
        self.style.flex_direction = FlexDirection::Row;
        self
    }
    pub fn flex_wrap(mut self) -> Self {
        self.make_flex();
        self.style.flex_wrap = FlexWrap::Wrap;
        self
    }
    /// Hides the node and its subtree. Nothing set after it shows it again.
    pub fn hidden(mut self) -> Self {
        self.style.display = Display::None;
        self
    }
    pub fn flex_1(mut self) -> Self {
        self.style.flex_grow = 1.;
        self.style.flex_shrink = 1.;
        self.style.flex_basis = Dimension::percent(0.);
        self
    }
    pub fn flex_grow(mut self) -> Self {
        self.style.flex_grow = 1.;
        self
    }
    pub fn flex_shrink_0(mut self) -> Self {
        self.style.flex_shrink = 0.;
        self
    }
    pub fn items_center(mut self) -> Self {
        self.make_flex();
        self.style.align_items = AlignItems::CENTER;
        self
    }
    pub fn items_start(mut self) -> Self {
        self.make_flex();
        self.style.align_items = AlignItems::FLEX_START;
        self
    }
    pub fn items_end(mut self) -> Self {
        self.make_flex();
        self.style.align_items = AlignItems::FLEX_END;
        self
    }
    pub fn items_baseline(mut self) -> Self {
        self.make_flex();
        self.style.align_items = AlignItems::BASELINE;
        self
    }
    pub fn justify_center(mut self) -> Self {
        self.make_flex();
        self.style.justify_content = AlignContent::CENTER;
        self
    }
    pub fn justify_end(mut self) -> Self {
        self.make_flex();
        self.style.justify_content = AlignContent::FLEX_END;
        self
    }
    pub fn justify_between(mut self) -> Self {
        self.make_flex();
        self.style.justify_content = AlignContent::SPACE_BETWEEN;
        self
    }
    pub fn gap(mut self, v: f32) -> Self {
        self.make_flex();
        self.style.gap = taffy::Size { width: len(v), height: len(v) };
        self
    }
    pub fn gap_x(mut self, v: f32) -> Self {
        self.make_flex();
        self.style.gap.width = len(v);
        self
    }
    pub fn gap_y(mut self, v: f32) -> Self {
        self.make_flex();
        self.style.gap.height = len(v);
        self
    }

    // Size.
    pub fn w(mut self, v: f32) -> Self {
        self.style.size.width = Dimension::length(v);
        self
    }
    pub fn h(mut self, v: f32) -> Self {
        self.style.size.height = Dimension::length(v);
        self
    }
    pub fn size(self, v: f32) -> Self {
        self.w(v).h(v)
    }
    pub fn w_full(mut self) -> Self {
        self.style.size.width = Dimension::percent(1.);
        self
    }
    pub fn h_full(mut self) -> Self {
        self.style.size.height = Dimension::percent(1.);
        self
    }
    pub fn size_full(self) -> Self {
        self.w_full().h_full()
    }
    pub fn w_frac(mut self, f: f32) -> Self {
        self.style.size.width = Dimension::percent(f);
        self
    }
    pub fn min_w(mut self, v: f32) -> Self {
        self.style.min_size.width = LengthPercentageAuto::length(v);
        self
    }
    pub fn min_h(mut self, v: f32) -> Self {
        self.style.min_size.height = LengthPercentageAuto::length(v);
        self
    }
    pub fn min_w_0(self) -> Self {
        self.min_w(0.)
    }
    pub fn min_h_0(self) -> Self {
        self.min_h(0.)
    }
    pub fn max_w(mut self, v: f32) -> Self {
        self.style.max_size.width = LengthPercentageAuto::length(v);
        self
    }
    pub fn max_h(mut self, v: f32) -> Self {
        self.style.max_size.height = LengthPercentageAuto::length(v);
        self
    }

    // Spacing.
    edge_setters!(padding, p, px, py, pt, pr, pb, pl);
    edge_setters!(border, border_all, border_x, border_y, border_t, border_r, border_b, border_l);

    pub fn border(self, v: f32) -> Self {
        self.border_all(v)
    }

    // Position.
    pub fn relative(mut self) -> Self {
        self.style.position = Position::Relative;
        self
    }
    pub fn absolute(mut self) -> Self {
        self.style.position = Position::Absolute;
        self
    }
    pub fn top(mut self, v: f32) -> Self {
        self.style.inset.top = LengthPercentageAuto::length(v);
        self
    }
    pub fn right(mut self, v: f32) -> Self {
        self.style.inset.right = LengthPercentageAuto::length(v);
        self
    }
    pub fn bottom(mut self, v: f32) -> Self {
        self.style.inset.bottom = LengthPercentageAuto::length(v);
        self
    }
    pub fn left(mut self, v: f32) -> Self {
        self.style.inset.left = LengthPercentageAuto::length(v);
        self
    }

    // Overflow and layers.
    /// Children scroll vertically in their own layer.
    pub fn overflow_y_scroll(mut self) -> Self {
        self.style.overflow = taffy::Point { x: Overflow::Hidden, y: Overflow::Scroll };
        self.layer = Some(LayerKind::Scroll);
        self
    }
    /// Children are clipped to the padding box. This needs no layer: each
    /// instance carries the clip rectangle of its clipping ancestors.
    pub fn overflow_hidden(mut self) -> Self {
        self.style.overflow = taffy::Point { x: Overflow::Hidden, y: Overflow::Hidden };
        self
    }
    /// Children are encoded in their own layer: changes inside do not
    /// re-encode the parent's layer.
    pub fn layer(mut self) -> Self {
        if self.layer.is_none() {
            self.layer = Some(LayerKind::Cached);
        }
        self
    }

    // Paint.
    pub fn bg(mut self, c: Color) -> Self {
        self.paint.bg = c;
        self
    }
    pub fn border_color(mut self, c: Color) -> Self {
        self.paint.border_color = c;
        self
    }
    pub fn rounded(mut self, r: f32) -> Self {
        self.paint.radius = Corners::all(r);
        self
    }
    pub fn rounded_full(self) -> Self {
        self.rounded(9999.)
    }
    pub fn opacity(mut self, o: f32) -> Self {
        self.paint.opacity = o;
        self
    }
    /// How the image fits the box: stretched by default, see [`Fit`]. Does
    /// nothing on a node without an image.
    pub fn object_fit(mut self, fit: Fit) -> Self {
        if let Some(image) = &mut self.paint.image {
            image.fit = fit;
        }
        self
    }
    /// A soft shadow, as CSS `box-shadow`: the box moved by `offset`, grown by
    /// `spread` (negative shrinks it) and blurred by `blur`.
    pub fn shadow(mut self, color: Color, offset: Point, blur: f32, spread: f32) -> Self {
        self.paint.shadow = Some(Shadow { color, offset, blur, spread });
        self
    }
    /// A linear gradient fill from `from` to `to`, as CSS: 0 degrees runs
    /// to the top, 90 to the right. It replaces the solid background.
    pub fn bg_gradient(mut self, angle_degrees: f32, from: Color, to: Color) -> Self {
        self.paint.gradient = Some(Gradient { angle: angle_degrees, from, to });
        self
    }
    /// Eases changes of paint over `duration`, such as hover paint.
    pub fn transition(mut self, duration: Duration) -> Self {
        self.transition = Some(duration);
        self
    }
    /// Gives the node its own layer, as `will-change: transform` does, so
    /// that a later transform change moves its subtree without encoding it.
    /// Any transform builder calls this, whatever the value.
    fn moves(mut self) -> Self {
        if self.layer.is_none() {
            self.layer = Some(LayerKind::Cached);
        }
        self
    }
    /// Moves the node by `scale` about the centre of its box, and everything in
    /// it. Layout does not change. Not for the root. The node gets its own
    /// layer, so changing the scale later does not encode the subtree.
    pub fn scale(mut self, scale: f32) -> Self {
        self.paint.transform.scale = scale;
        self.moves()
    }
    /// Moves the node and everything in it by `x` and `y` logical pixels. The
    /// node gets its own layer, as [`El::scale`] does.
    pub fn translate(mut self, x: f32, y: f32) -> Self {
        self.paint.transform.translate = Point { x, y };
        self.moves()
    }
    pub fn hover_bg(mut self, c: Color) -> Self {
        self.hover.get_or_insert_with(Default::default).bg = Some(c);
        self
    }
    /// The scale shown while the pointer is over the node. Eases with
    /// [`El::transition`].
    pub fn hover_scale(mut self, scale: f32) -> Self {
        self.hover.get_or_insert_with(Default::default).scale = Some(scale);
        self.moves()
    }
    /// The translation shown while the pointer is over the node.
    pub fn hover_translate(mut self, x: f32, y: f32) -> Self {
        self.hover.get_or_insert_with(Default::default).translate = Some(Point { x, y });
        self.moves()
    }
    /// The background shown from a primary mouse down on the node, or on one
    /// of its descendants, until the mouse goes up or leaves the window.
    pub fn active_bg(mut self, c: Color) -> Self {
        self.active.get_or_insert_with(Default::default).bg = Some(c);
        self
    }
    /// The scale shown while the node is pressed. The nearest node that sets
    /// a pressed paint is the one pressed.
    pub fn active_scale(mut self, scale: f32) -> Self {
        self.active.get_or_insert_with(Default::default).scale = Some(scale);
        self.moves()
    }
    /// The translation shown while the node is pressed.
    pub fn active_translate(mut self, x: f32, y: f32) -> Self {
        self.active.get_or_insert_with(Default::default).translate = Some(Point { x, y });
        self.moves()
    }
    /// The pointer shape over the node. Without it, the nearest ancestor's
    /// shape applies.
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = Some(cursor);
        self
    }
    pub fn hover_border_color(mut self, c: Color) -> Self {
        self.hover.get_or_insert_with(Default::default).border_color = Some(c);
        self
    }
    /// The shadow shown while the pointer is over the node, as [`El::shadow`].
    /// Without it the node keeps its base shadow on hover.
    pub fn hover_shadow(mut self, color: Color, offset: Point, blur: f32, spread: f32) -> Self {
        self.hover.get_or_insert_with(Default::default).shadow = Some(Shadow { color, offset, blur, spread });
        self
    }

    // Text.
    fn refine(&mut self) -> &mut TextRefine {
        self.text_style.get_or_insert_with(Default::default)
    }
    pub fn text_size(mut self, size: f32) -> Self {
        self.refine().size = Some(size);
        self
    }
    pub fn text_xs(self) -> Self {
        self.text_size(12.)
    }
    pub fn text_sm(self) -> Self {
        self.text_size(14.)
    }
    pub fn text_base(self) -> Self {
        self.text_size(16.)
    }
    pub fn text_lg(self) -> Self {
        self.text_size(18.)
    }
    pub fn text_xl(self) -> Self {
        self.text_size(20.)
    }
    pub fn text_color(mut self, c: Color) -> Self {
        self.refine().color = Some(c);
        self
    }
    pub fn font_weight(mut self, w: u16) -> Self {
        self.refine().weight = Some(w);
        self
    }
    pub fn font_family(mut self, family: &str) -> Self {
        self.refine().family = Some(family.into());
        self
    }
    pub fn tabular_numbers(mut self) -> Self {
        self.refine().tabular = Some(true);
        self
    }
    pub fn line_height(mut self, lh: f32) -> Self {
        self.refine().line_height = Some(LineHeight::Px(lh));
        self
    }
    pub fn whitespace_nowrap(mut self) -> Self {
        self.refine().wrap = Some(false);
        self
    }

    // Events.
    pub fn on_click(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }
    pub fn on_scroll(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        self.on_scroll = Some(Box::new(f));
        self
    }
    /// Calls `f` with the metrics of a scroll container when they differ from
    /// the last call: once at the first frame, then after each change of the
    /// offset, the content or the view. It runs in the frame's layout rounds, so
    /// what it changes is laid out and drawn in that frame. A node that is not
    /// a scroll container is never called. See [`crate::Ui::scroll_metrics`].
    pub fn on_scroll_metrics(mut self, f: impl FnMut(&mut Ui, NodeId, ScrollMetrics) + 'static) -> Self {
        self.on_metrics = Some(MetricsHandler { call: Box::new(f), last: None });
        self
    }
    /// Lets the node take the focus, by a press or with Tab. Text inputs always can.
    pub fn focusable(mut self) -> Self {
        self.focusable = true;
        self
    }
    /// Makes the node and its subtree invisible to the pointer. Hover, presses,
    /// clicks, drags and the wheel reach what lies below them.
    pub fn ignore_pointer(mut self) -> Self {
        self.ignores_pointer = true;
        self
    }
    /// The background shown while the node has the focus from the keyboard,
    /// which is by Tab or [`Ui::focus_next`]. A press over it shows its
    /// pressed paint instead, and hover does not replace it. Eases with
    /// [`El::transition`].
    pub fn focus_bg(mut self, c: Color) -> Self {
        self.focus.get_or_insert_with(Default::default).bg = Some(c);
        self
    }
    /// The border colour shown while the node has the focus from the keyboard.
    pub fn focus_border_color(mut self, c: Color) -> Self {
        self.focus.get_or_insert_with(Default::default).border_color = Some(c);
        self
    }
    /// The shadow shown while the node has the focus from the keyboard, as [`El::shadow`].
    pub fn focus_shadow(mut self, color: Color, offset: Point, blur: f32, spread: f32) -> Self {
        self.focus.get_or_insert_with(Default::default).shadow = Some(Shadow { color, offset, blur, spread });
        self
    }
    /// Gives the node the keys that reach it: the focused node first, then
    /// its ancestors. Return true when the key is used, which stops the
    /// others. See [`Ui::key`].
    pub fn on_key(mut self, f: impl FnMut(&mut Ui, NodeId, &Key) -> bool + 'static) -> Self {
        self.on_key = Some(Box::new(f));
        self
    }
    /// Gives the node the steps of a drag from a press on it, or on a
    /// descendant without a drag handler. See [`DragEvent`].
    pub fn on_drag(mut self, f: impl FnMut(&mut Ui, NodeId, DragEvent) + 'static) -> Self {
        self.on_drag = Some(Box::new(f));
        self
    }
    /// Calls `f` with true when the pointer enters the node, and with false when it leaves.
    pub fn on_hover(mut self, f: impl FnMut(&mut Ui, NodeId, bool) + 'static) -> Self {
        self.on_hover = Some(Box::new(f));
        self
    }

    // Text inputs. These do nothing on other elements.

    /// The text shown while the input is empty, at half opacity.
    pub fn placeholder(mut self, s: &str) -> Self {
        if let Some(spec) = &mut self.input {
            spec.placeholder = Some(s.to_string());
        }
        self
    }
    /// Lets the input hold several lines: Enter inserts a newline and the
    /// text wraps to the width.
    pub fn multiline(mut self) -> Self {
        if let Some(spec) = &mut self.input {
            spec.multiline = true;
        }
        self
    }
    /// Called once for each change of the text, after it changed.
    pub fn on_change(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        if let Some(spec) = &mut self.input {
            spec.on_change = Some(Box::new(f));
        }
        self
    }
    /// Called when Enter is pressed in a single-line input.
    pub fn on_submit(mut self, f: impl FnMut(&mut Ui, NodeId) + 'static) -> Self {
        if let Some(spec) = &mut self.input {
            spec.on_submit = Some(Box::new(f));
        }
        self
    }
}

pub const FONT_MEDIUM: u16 = 500;
pub const FONT_SEMIBOLD: u16 = 600;
pub const FONT_BOLD: u16 = 700;

pub fn default_font() -> FontSpec {
    FontSpec::default()
}
