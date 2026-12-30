//! The layout style of a node: how its box is sized and placed, as in CSS.
//!
//! [`div`](crate::div) and the methods of [`El`](crate::El) set the common parts. [`El::style`](crate::El::style)
//! and [`Ui::set_style`](crate::Ui::set_style) give the whole [`Style`]:
//!
//! ```
//! use organza::div;
//! use organza::style::{Dimension, LengthPercentageAuto};
//!
//! let half = div().style(|s| {
//!     s.size.width = Dimension::Percent(0.5);
//!     s.margin.left = LengthPercentageAuto::Auto;
//! });
//! ```

use std::ops::{Add, BitOr, Sub};

/// Four values, one for each side of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect<T> {
    /// The value of the left side.
    pub left: T,
    /// The value of the right side.
    pub right: T,
    /// The value of the top side.
    pub top: T,
    /// The value of the bottom side.
    pub bottom: T,
}

impl<T: Copy> Rect<T> {
    /// The same value on all four sides.
    pub const fn all(v: T) -> Self {
        Self { left: v, right: v, top: v, bottom: v }
    }

    /// The four sides with `f` applied to each.
    pub fn map<R>(self, f: impl Fn(T) -> R) -> Rect<R> {
        Rect { left: f(self.left), right: f(self.right), top: f(self.top), bottom: f(self.bottom) }
    }
}

impl Rect<f32> {
    pub(crate) const ZERO: Self = Self::all(0.);

    pub(crate) fn horizontal_axis_sum(self) -> f32 {
        self.left + self.right
    }

    pub(crate) fn vertical_axis_sum(self) -> f32 {
        self.top + self.bottom
    }

    /// What the sides take of the width and of the height.
    pub(crate) fn sum_axes(self) -> Size<f32> {
        Size { width: self.horizontal_axis_sum(), height: self.vertical_axis_sum() }
    }

    /// The smallest rectangle that holds both, with the sides as edges.
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            right: self.right.max(other.right),
            top: self.top.min(other.top),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

impl Add for Rect<f32> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self {
            left: self.left + rhs.left,
            right: self.right + rhs.right,
            top: self.top + rhs.top,
            bottom: self.bottom + rhs.bottom,
        }
    }
}

/// A width and a height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size<T> {
    /// The value of the horizontal axis.
    pub width: T,
    /// The value of the vertical axis.
    pub height: T,
}

impl<T: Copy> Size<T> {
    /// The same value on both axes.
    pub const fn all(v: T) -> Self {
        Self { width: v, height: v }
    }

    /// Both values with `f` applied to each.
    pub fn map<R>(self, f: impl Fn(T) -> R) -> Size<R> {
        Size { width: f(self.width), height: f(self.height) }
    }

    pub(crate) fn zip_map<U, R>(self, other: Size<U>, f: impl Fn(T, U) -> R) -> Size<R> {
        Size { width: f(self.width, other.width), height: f(self.height, other.height) }
    }
}

impl Size<f32> {
    pub(crate) const ZERO: Self = Self::all(0.);
}

impl Size<Option<f32>> {
    pub(crate) const NONE: Self = Self::all(None);

    /// Fills the side that is not known from the one that is, by the ratio of the width to the height.
    pub(crate) fn maybe_apply_aspect_ratio(self, aspect_ratio: Option<f32>) -> Self {
        match (aspect_ratio, self.width, self.height) {
            (Some(ratio), Some(width), None) => Self { height: Some(width / ratio), ..self },
            (Some(ratio), None, Some(height)) => Self { width: Some(height * ratio), ..self },
            _ => self,
        }
    }
}

impl<T: Copy> Size<Option<T>> {
    pub(crate) fn unwrap_or(self, alt: Size<T>) -> Size<T> {
        Size { width: self.width.unwrap_or(alt.width), height: self.height.unwrap_or(alt.height) }
    }

    pub(crate) fn or(self, alt: Self) -> Self {
        Self { width: self.width.or(alt.width), height: self.height.or(alt.height) }
    }
}

impl Add for Size<f32> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self { width: self.width + rhs.width, height: self.height + rhs.height }
    }
}

impl Sub for Size<f32> {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self { width: self.width - rhs.width, height: self.height - rhs.height }
    }
}

/// A value for the horizontal axis and one for the vertical axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point<T> {
    /// The value of the horizontal axis.
    pub x: T,
    /// The value of the vertical axis.
    pub y: T,
}

impl Point<f32> {
    pub(crate) const ZERO: Self = Self { x: 0., y: 0. };
}

/// A length in logical pixels or a share of the containing block's size, where 1 is all of it.
/// Two values are equal when they are the same kind and the bits of their numbers are the same.
#[derive(Clone, Copy, Debug)]
pub enum LengthPercentage {
    /// Logical pixels.
    Length(f32),
    /// A share of the containing block, where 1 is all of it.
    Percent(f32),
}

impl LengthPercentage {
    /// No length.
    pub const ZERO: Self = Self::Length(0.);

    pub(crate) fn number(self) -> f32 {
        match self {
            Self::Length(v) | Self::Percent(v) => v,
        }
    }
}

/// A [`LengthPercentage`], or `Auto`. An automatic margin takes the free space, an automatic inset leaves the
/// box where it is, and an automatic least or greatest size is no limit.
/// Two values are equal when they are the same kind and the bits of their numbers are the same.
#[derive(Clone, Copy, Debug)]
pub enum LengthPercentageAuto {
    /// Logical pixels.
    Length(f32),
    /// A share of the containing block, where 1 is all of it.
    Percent(f32),
    /// Left to the layout.
    Auto,
}

impl LengthPercentageAuto {
    /// No length.
    pub const ZERO: Self = Self::Length(0.);

    /// Whether the value is `Auto`.
    pub fn is_auto(self) -> bool {
        matches!(self, Self::Auto)
    }

    pub(crate) fn number(self) -> f32 {
        match self {
            Self::Length(v) | Self::Percent(v) => v,
            Self::Auto => 0.,
        }
    }
}

/// The width or the height of a box, or its size along a flex container before it grows or shrinks.
/// Two values are equal when they are the same kind and the bits of their numbers are the same.
#[derive(Clone, Copy, Debug)]
pub enum Dimension {
    /// Logical pixels.
    Length(f32),
    /// A share of the containing block, where 1 is all of it.
    Percent(f32),
    /// Left to the layout.
    Auto,
    /// As small as the content gets without overflowing.
    MinContent,
    /// As big as the content gets without wrapping.
    MaxContent,
    /// The free space, but not less than `MinContent` and not more than `MaxContent`.
    FitContent,
    /// As `FitContent`, with this many logical pixels in place of the free space.
    FitContentPx(f32),
    /// As `FitContent`, with this share of the containing block in place of the free space.
    FitContentPercent(f32),
    /// All of the free space.
    Stretch,
    /// The size of the content, whatever the width or height says. For `flex_basis`.
    Content,
}

impl Dimension {
    /// No length.
    pub const ZERO: Self = Self::Length(0.);

    /// Whether the value is `Auto`.
    pub fn is_auto(self) -> bool {
        matches!(self, Self::Auto)
    }

    /// Whether the value names a size that comes from the content or from the free space.
    pub(crate) fn is_sizing_keyword(self) -> bool {
        !matches!(self, Self::Length(_) | Self::Percent(_) | Self::Auto | Self::Content)
    }

    pub(crate) fn number(self) -> f32 {
        match self {
            Self::Length(v) | Self::Percent(v) | Self::FitContentPx(v) | Self::FitContentPercent(v) => v,
            _ => 0.,
        }
    }
}

macro_rules! equal_by_bits {
    ($($t:ty),*) => {$(
        impl PartialEq for $t {
            fn eq(&self, other: &Self) -> bool {
                std::mem::discriminant(self) == std::mem::discriminant(other)
                    && self.number().to_bits() == other.number().to_bits()
            }
        }
        impl Eq for $t {}
    )*};
}
equal_by_bits!(LengthPercentage, LengthPercentageAuto, Dimension);

/// How a node lays its children out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    /// One under the other. The margins between them collapse.
    /// A node made by [`El::grid_cols`](crate::El::grid_cols) lays its children out as a grid instead.
    Block,
    /// As `Block`, with margins that do not collapse with those outside.
    FlowRoot,
    /// In a row or a column that shares the free space out.
    #[default]
    Flex,
    /// The node and its children take no space and are not drawn.
    None,
}

/// What places a node, and whether it takes space among its siblings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    /// In the flow. An absolute descendant looks further up for the box it is placed in.
    #[default]
    Static,
    /// In the flow, then moved by its inset. Absolute descendants are placed in it.
    Relative,
    /// Out of the flow, placed by its inset in the closest ancestor that is not `Static`.
    Absolute,
    /// Out of the flow, placed by its inset in the page.
    Fixed,
    /// Laid out as `Relative`, but its inset does not move it.
    Sticky,
}

impl Position {
    /// Whether the node takes no space among its siblings.
    pub(crate) fn is_out_of_flow(self) -> bool {
        matches!(self, Self::Absolute | Self::Fixed)
    }
}

/// What `size`, `min_size` and `max_size` measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxSizing {
    /// The box with its padding and border.
    #[default]
    BorderBox,
    /// The content only. Padding and border come on top.
    ContentBox,
}

/// What a box does with content larger than it, on one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overflow {
    /// The content shows outside the box, and counts as overflow of the parent.
    #[default]
    Visible,
    /// The content is cut. The box still cannot get smaller than its content in a flex container.
    Clip,
    /// The content is cut, and the box may get smaller than it.
    Hidden,
    /// The content scrolls. The layout keeps `scrollbar_width` free for a scroll bar.
    Scroll,
}

impl Overflow {
    /// Whether the box holds its overflow back: `Hidden` or `Scroll`.
    pub(crate) fn is_scroll_container(self) -> bool {
        matches!(self, Self::Hidden | Self::Scroll)
    }
}

/// What a box keeps from the layout around it. Join two with `|`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contain(u8);

impl Contain {
    /// Nothing is kept in.
    pub const NONE: Self = Self(0);
    /// The box gives its parent no baseline and no scrollable overflow.
    pub const LAYOUT: Self = Self(1);
    /// The box gives its parent no scrollable overflow.
    pub const PAINT: Self = Self(2);
    /// `LAYOUT` and `PAINT` together.
    pub const CONTENT: Self = Self(3);

    pub(crate) fn bits(self) -> u8 {
        self.0
    }

    pub(crate) fn suppresses_baseline(self) -> bool {
        self.0 & Self::LAYOUT.0 != 0
    }

    /// Whether the box gives its parent no scrollable overflow. Such a box also lays out on its own:
    /// its margins do not collapse with those outside.
    pub(crate) fn contains_scrollable_overflow(self) -> bool {
        self != Self::NONE
    }
}

impl BitOr for Contain {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// The side a line starts on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// Left to right.
    #[default]
    Ltr,
    /// Right to left.
    Rtl,
}

impl Direction {
    pub(crate) fn is_rtl(self) -> bool {
        self == Self::Rtl
    }
}

/// How the children of a block that have a width of their own are placed across it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// At the start of the line.
    #[default]
    Auto,
    /// At the left, as `-webkit-left`.
    LegacyLeft,
    /// At the right, as `-webkit-right`.
    LegacyRight,
    /// In the middle, as `-webkit-center`.
    LegacyCenter,
}

/// The way a flex container runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexDirection {
    /// Along a line, from its start.
    #[default]
    Row,
    /// Down.
    Column,
    /// Along a line, from its end.
    RowReverse,
    /// Up.
    ColumnReverse,
}

impl FlexDirection {
    pub(crate) fn is_row(self) -> bool {
        matches!(self, Self::Row | Self::RowReverse)
    }

    pub(crate) fn is_reverse(self) -> bool {
        matches!(self, Self::RowReverse | Self::ColumnReverse)
    }
}

/// Whether a flex container starts a new line when one is full.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexWrap {
    /// All items stay in one line.
    #[default]
    NoWrap,
    /// A new line starts after the one before it.
    Wrap,
    /// A new line starts before the one before it.
    WrapReverse,
}

/// The place an [`AlignItems`] names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignItemsKeyword {
    /// The default of the layout: mostly `Stretch`.
    #[default]
    Normal,
    /// At the start of the axis.
    Start,
    /// At the end of the axis.
    End,
    /// At the start of the axis as the flex container runs.
    FlexStart,
    /// At the end of the axis as the flex container runs.
    FlexEnd,
    /// At the start as the item's own direction has it.
    SelfStart,
    /// At the end as the item's own direction has it.
    SelfEnd,
    /// In the middle.
    Center,
    /// With the first lines of text at one height.
    Baseline,
    /// As big as the space.
    Stretch,
}

/// The place an [`AlignContent`] names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignContentKeyword {
    /// The default of the layout.
    #[default]
    Normal,
    /// At the start of the axis.
    Start,
    /// At the end of the axis.
    End,
    /// At the start of the axis as the flex container runs.
    FlexStart,
    /// At the end of the axis as the flex container runs.
    FlexEnd,
    /// In the middle.
    Center,
    /// As big as the space.
    Stretch,
    /// Free space between the items.
    SpaceBetween,
    /// The same free space between the items and at both ends.
    SpaceEvenly,
    /// Free space between the items, and half as much at both ends.
    SpaceAround,
}

/// What happens when an aligned box is larger than its space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignmentSafety {
    /// The default of the layout.
    #[default]
    Default,
    /// The box stays where the alignment puts it.
    Unsafe,
    /// The box goes to the start, so nothing is lost before it.
    Safe,
}

/// Where one box goes in the space it has. Also the type of `align_self`, `justify_items` and `justify_self`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlignItems {
    /// The place.
    pub keyword: AlignItemsKeyword,
    /// What happens when the box is larger than the space.
    pub safety: AlignmentSafety,
}

/// Where a group of boxes goes in the space it has, and the space between them. Also the type of `justify_content`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AlignContent {
    /// The place.
    pub keyword: AlignContentKeyword,
    /// What happens when the boxes are larger than the space.
    pub safety: AlignmentSafety,
}

macro_rules! alignments {
    ($t:ident, $k:ident, $($name:ident = $word:ident $safety:ident),* $(,)?) => {
        impl $t {
            $(
                #[doc = concat!("[`", stringify!($k), "::", stringify!($word), "`], with the safety [`AlignmentSafety::", stringify!($safety), "`].")]
                pub const $name: Self = Self { keyword: $k::$word, safety: AlignmentSafety::$safety };
            )*

            /// The same place with another safety.
            pub const fn with_safety(self, safety: AlignmentSafety) -> Self {
                Self { safety, ..self }
            }
        }
    };
}

alignments!(
    AlignItems,
    AlignItemsKeyword,
    NORMAL = Normal Default,
    START = Start Default,
    END = End Default,
    FLEX_START = FlexStart Default,
    FLEX_END = FlexEnd Default,
    SELF_START = SelfStart Default,
    SELF_END = SelfEnd Default,
    CENTER = Center Default,
    BASELINE = Baseline Default,
    STRETCH = Stretch Default,
    SAFE_START = Start Safe,
    SAFE_END = End Safe,
    SAFE_FLEX_START = FlexStart Safe,
    SAFE_FLEX_END = FlexEnd Safe,
    SAFE_SELF_START = SelfStart Safe,
    SAFE_SELF_END = SelfEnd Safe,
    SAFE_CENTER = Center Safe,
);

alignments!(
    AlignContent,
    AlignContentKeyword,
    NORMAL = Normal Default,
    START = Start Default,
    END = End Default,
    FLEX_START = FlexStart Default,
    FLEX_END = FlexEnd Default,
    CENTER = Center Default,
    STRETCH = Stretch Default,
    SPACE_BETWEEN = SpaceBetween Default,
    SPACE_EVENLY = SpaceEvenly Default,
    SPACE_AROUND = SpaceAround Default,
    SAFE_START = Start Safe,
    SAFE_END = End Safe,
    SAFE_FLEX_START = FlexStart Safe,
    SAFE_FLEX_END = FlexEnd Safe,
    SAFE_CENTER = Center Safe,
);

impl AlignItems {
    /// `SelfStart` and `SelfEnd` as `Start` and `End` of the container. They swap when the item runs the other way.
    pub(crate) fn resolve_self_relative(self, item: Direction, container: Direction, axis_is_inline: bool) -> Self {
        let flip = axis_is_inline && item != container;
        let keyword = match (self.keyword, flip) {
            (AlignItemsKeyword::SelfStart, false) | (AlignItemsKeyword::SelfEnd, true) => AlignItemsKeyword::Start,
            (AlignItemsKeyword::SelfStart, true) | (AlignItemsKeyword::SelfEnd, false) => AlignItemsKeyword::End,
            (other, _) => other,
        };
        Self { keyword, ..self }
    }
}

/// Everything that sizes and places a node and its children. The fields are the CSS properties of the same names.
///
/// A number that is NaN or infinite counts as if it was not set.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// How the children are laid out.
    pub display: Display,
    /// Whether the node is a table, which a block does not stretch.
    pub item_is_table: bool,
    /// Whether the node shows content with a size of its own, such as an image.
    pub item_is_replaced: bool,
    /// Whether a least size from the content gives way to a percent in `size` or `max_size`, as for an image.
    pub item_is_compressible_replaced: bool,
    /// What the sizes measure.
    pub box_sizing: BoxSizing,
    /// The side a line starts on.
    pub direction: Direction,
    /// What happens to content larger than the box, on each axis.
    pub overflow: Point<Overflow>,
    /// The room a scroll bar takes on an axis that scrolls, in logical pixels.
    pub scrollbar_width: f32,
    /// What the box keeps from the layout around it.
    pub contain: Contain,
    /// What places the node.
    pub position: Position,
    /// How far each side of the node is from the same side of the box it is placed in.
    /// It moves a `Relative` node from its place in the flow.
    pub inset: Rect<LengthPercentageAuto>,
    /// The width and the height.
    pub size: Size<Dimension>,
    /// The least width and height.
    pub min_size: Size<LengthPercentageAuto>,
    /// The greatest width and height.
    pub max_size: Size<LengthPercentageAuto>,
    /// The width divided by the height, for a side that is not set.
    pub aspect_ratio: Option<f32>,
    /// The space outside the border.
    pub margin: Rect<LengthPercentageAuto>,
    /// The space between the border and the content.
    pub padding: Rect<LengthPercentage>,
    /// The width of the border.
    pub border: Rect<LengthPercentage>,
    /// Where the children go across a flex container, or down the cells of a grid.
    pub align_items: AlignItems,
    /// Where this node goes, in place of the parent's `align_items`.
    pub align_self: Option<AlignItems>,
    /// Where the children go along the cells of a grid.
    pub justify_items: AlignItems,
    /// Where this node goes, in place of the parent's `justify_items`.
    pub justify_self: Option<AlignItems>,
    /// Where the lines of a flex container, the rows of a grid or the children of a block go down the node.
    pub align_content: AlignContent,
    /// Where the items of a flex container or the columns of a grid go along it.
    pub justify_content: AlignContent,
    /// The space between the children of a flex container or a grid.
    pub gap: Size<LengthPercentage>,
    /// Where the children of a block go across it.
    pub text_align: TextAlign,
    /// The way a flex container runs.
    pub flex_direction: FlexDirection,
    /// Whether a flex container has more than one line.
    pub flex_wrap: FlexWrap,
    /// The size along the flex container before the node grows or shrinks.
    pub flex_basis: Dimension,
    /// The share of the free space the node takes.
    pub flex_grow: f32,
    /// The share of the missing space the node gives up.
    pub flex_shrink: f32,
}

impl Style {
    /// The style a node starts from: a flex row with no size, margin, padding or border.
    pub const DEFAULT: Self = Self {
        display: Display::Flex,
        item_is_table: false,
        item_is_replaced: false,
        item_is_compressible_replaced: false,
        box_sizing: BoxSizing::BorderBox,
        direction: Direction::Ltr,
        overflow: Point { x: Overflow::Visible, y: Overflow::Visible },
        scrollbar_width: 0.,
        contain: Contain::NONE,
        position: Position::Static,
        inset: Rect::all(LengthPercentageAuto::Auto),
        size: Size::all(Dimension::Auto),
        min_size: Size::all(LengthPercentageAuto::Auto),
        max_size: Size::all(LengthPercentageAuto::Auto),
        aspect_ratio: None,
        margin: Rect::all(LengthPercentageAuto::ZERO),
        padding: Rect::all(LengthPercentage::ZERO),
        border: Rect::all(LengthPercentage::ZERO),
        align_items: AlignItems::NORMAL,
        align_self: None,
        justify_items: AlignItems::NORMAL,
        justify_self: None,
        align_content: AlignContent::NORMAL,
        justify_content: AlignContent::NORMAL,
        gap: Size::all(LengthPercentage::ZERO),
        text_align: TextAlign::Auto,
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::NoWrap,
        flex_basis: Dimension::Auto,
        flex_grow: 0.,
        flex_shrink: 1.,
    };

    /// Whether an overflow on either axis is held back.
    pub(crate) fn is_scroll_container(&self) -> bool {
        self.overflow.x.is_scroll_container() || self.overflow.y.is_scroll_container()
    }

    /// The room for scroll bars: the width an axis that scrolls down takes, and the height one that scrolls across takes.
    pub(crate) fn scrollbar_gutter(&self) -> Size<f32> {
        let room = |overflow| if overflow == Overflow::Scroll { self.scrollbar_width } else { 0. };
        Size { width: room(self.overflow.y), height: room(self.overflow.x) }
    }

    pub(crate) fn is_compressible_replaced(&self) -> bool {
        self.item_is_replaced || self.item_is_compressible_replaced
    }
}

impl Default for Style {
    fn default() -> Self {
        Self::DEFAULT
    }
}
