//! The question a parent asks a node, the answer it gets, and the box a node ends up with.
//! Follows the types in `tree/layout.rs` of Taffy; see NOTICE.

use crate::style::{AlignItems, AlignItemsKeyword, AlignmentSafety, Point, Position, Rect, Size};
use crate::tree::NodeId;

/// What a node is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunMode {
    /// Give the size and place everything below.
    PerformLayout,
    /// Give the size only.
    ComputeSize,
    /// Give everything below a box of no size: an ancestor is not shown.
    PerformHiddenLayout,
}

/// Whether the size the style gives counts. A flex item is measured without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SizingMode {
    ContentSize,
    InherentSize,
}

/// The axis a parent wants the size of. The answer on the other one may be wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestedAxis {
    Horizontal,
    Vertical,
    Both,
}

impl RequestedAxis {
    pub fn along(horizontal: bool) -> Self {
        if horizontal { Self::Horizontal } else { Self::Vertical }
    }
}

/// The room a node is offered on one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AvailableSpace {
    /// This many logical pixels.
    Definite(f32),
    /// As little as the content can take.
    MinContent,
    /// As much as the content wants.
    MaxContent,
}

impl AvailableSpace {
    pub fn is_definite(self) -> bool {
        matches!(self, Self::Definite(_))
    }

    pub fn into_option(self) -> Option<f32> {
        match self {
            Self::Definite(v) => Some(v),
            _ => None,
        }
    }

    /// `value` where it is known, else this room.
    pub fn maybe_set(self, value: Option<f32>) -> Self {
        value.map_or(self, Self::Definite)
    }

    pub fn map_definite_value(self, f: impl FnOnce(f32) -> f32) -> Self {
        match self {
            Self::Definite(v) => Self::Definite(f(v)),
            _ => self,
        }
    }
}

/// A value at the start and one at the end of an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line<T> {
    pub start: T,
    pub end: T,
}

impl<T: Copy> Line<T> {
    pub const fn all(v: T) -> Self {
        Self { start: v, end: v }
    }
}

impl Line<bool> {
    pub const FALSE: Self = Self::all(false);
}

/// Margins that collapse: the largest positive one and the most negative one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MarginSet {
    positive: f32,
    negative: f32,
}

impl MarginSet {
    pub const ZERO: Self = Self { positive: 0., negative: 0. };

    pub fn from_margin(margin: f32) -> Self {
        if margin >= 0. { Self { positive: margin, negative: 0. } } else { Self { positive: 0., negative: margin } }
    }

    pub fn with_margin(mut self, margin: f32) -> Self {
        if margin >= 0. {
            self.positive = self.positive.max(margin);
        } else {
            self.negative = self.negative.min(margin);
        }
        self
    }

    pub fn with_set(self, other: Self) -> Self {
        Self { positive: self.positive.max(other.positive), negative: self.negative.min(other.negative) }
    }

    /// The one margin they make together.
    pub fn resolve(self) -> f32 {
        self.positive + self.negative
    }
}

/// The question a parent asks a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LayoutInput {
    pub run_mode: RunMode,
    pub sizing_mode: SizingMode,
    pub axis: RequestedAxis,
    /// The size of the box where the parent has settled it.
    pub known_dimensions: Size<Option<f32>>,
    /// Whether a percent below may count on the known size. It may not on one that came from the content.
    pub known_dimensions_are_definite: Size<bool>,
    /// The size the percents of the node are of.
    pub parent_size: Size<Option<f32>>,
    /// The room for the box, without its margins.
    pub available_space: Size<AvailableSpace>,
    /// Whether the top and the bottom margin of the node may collapse with those of its children.
    pub vertical_margins_are_collapsible: Line<bool>,
}

impl LayoutInput {
    /// What the nodes below one that is not shown are asked.
    pub const HIDDEN: Self =
        Self { run_mode: RunMode::PerformHiddenLayout, ..Self::unsized_layout(SizingMode::InherentSize) };

    /// A measurement with nothing known and all the room there is.
    pub const fn measure(sizing_mode: SizingMode, axis: RequestedAxis) -> Self {
        Self { run_mode: RunMode::ComputeSize, axis, ..Self::unsized_layout(sizing_mode) }
    }

    /// A layout with nothing known and all the room there is.
    pub const fn unsized_layout(sizing_mode: SizingMode) -> Self {
        Self {
            run_mode: RunMode::PerformLayout,
            sizing_mode,
            axis: RequestedAxis::Both,
            known_dimensions: Size::NONE,
            known_dimensions_are_definite: Size { width: true, height: true },
            parent_size: Size::NONE,
            available_space: Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent },
            vertical_margins_are_collapsible: Line::FALSE,
        }
    }
}

/// The side of its static place a box is put at on one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StaticEdge {
    Start,
    Center,
    End,
}

/// Where a box out of the flow goes on one axis when no inset says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StaticPosition {
    pub area: Line<f32>,
    pub edge: StaticEdge,
    pub safety: AlignmentSafety,
}

impl StaticPosition {
    pub fn at(area: Line<f32>, edge: StaticEdge) -> Self {
        Self { area, edge, safety: AlignmentSafety::Default }
    }

    /// The place an alignment gives in `area`. `SelfStart` and `SelfEnd` are resolved before.
    pub fn from_alignment(alignment: AlignItems, area: Line<f32>, rtl: bool) -> Self {
        let at_end = matches!(alignment.keyword, AlignItemsKeyword::End | AlignItemsKeyword::FlexEnd);
        let edge = match alignment.keyword {
            AlignItemsKeyword::Center => StaticEdge::Center,
            _ if at_end != rtl => StaticEdge::End,
            _ => StaticEdge::Start,
        };
        Self { area, edge, safety: alignment.safety }
    }
}

/// A box out of the flow on its way up to the box that places it. Its static place is in the
/// coordinates of the node that hands it up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Candidate {
    pub node: NodeId,
    pub position: Position,
    pub place: Point<StaticPosition>,
}

impl Candidate {
    /// Moves the static place by the place of the node that handed it up.
    pub fn translate(&mut self, by: Point<f32>) {
        let shift = |area: Line<f32>, by: f32| Line { start: area.start + by, end: area.end + by };
        self.place.x.area = shift(self.place.x.area, by.x);
        self.place.y.area = shift(self.place.y.area, by.y);
    }
}

/// The part of a box that boxes out of the flow are placed in: inside its border and its scroll bars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacingArea {
    pub size: Size<f32>,
    pub offset: Point<f32>,
}

/// The answer of a node. It owns no memory: the boxes out of the flow that still look for the
/// box that places them are the last `candidates` entries of the stack of the same name in the scratch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LayoutOutput {
    pub size: Size<f32>,
    /// What the content covers, from the corner inside the border.
    pub scrollable_overflow_rect: Rect<f32>,
    /// The first baseline, from the top of the box.
    pub baseline: Option<f32>,
    pub top_margin: MarginSet,
    pub bottom_margin: MarginSet,
    /// Whether the margins above and below the node collapse into one, as through an empty block.
    pub margins_can_collapse_through: bool,
    pub candidates: u32,
}

impl LayoutOutput {
    pub fn from_outer_size(size: Size<f32>) -> Self {
        Self {
            size,
            scrollable_overflow_rect: Rect::ZERO,
            baseline: None,
            top_margin: MarginSet::ZERO,
            bottom_margin: MarginSet::ZERO,
            margins_can_collapse_through: false,
            candidates: 0,
        }
    }

    /// Whether the answer says how margins collapse, so that its size is not the whole answer of a measurement.
    pub fn has_margins(&self) -> bool {
        self.margins_can_collapse_through || self.top_margin != MarginSet::ZERO || self.bottom_margin != MarginSet::ZERO
    }
}

/// The box of a node, in the coordinates of the box it is placed in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    pub location: Point<f32>,
    pub size: Size<f32>,
    pub scrollable_overflow_rect: Rect<f32>,
    pub scrollbar_size: Size<f32>,
    pub border: Rect<f32>,
    pub padding: Rect<f32>,
}

impl Layout {
    /// The box of a node that is not shown.
    pub const ZERO: Self = Self {
        location: Point::ZERO,
        size: Size::ZERO,
        scrollable_overflow_rect: Rect::ZERO,
        scrollbar_size: Size::ZERO,
        border: Rect::ZERO,
        padding: Rect::ZERO,
    };
}
