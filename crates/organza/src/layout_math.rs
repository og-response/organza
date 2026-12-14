//! Numbers that may not be known, lengths that need a basis, and the parts of CSS alignment and
//! overflow that more than one layout uses. The alignment, the overflow and the sizing keywords
//! follow `compute/common` of Taffy; see NOTICE.

use crate::layout_types::{AvailableSpace, Line};
use crate::style::{
    AlignContent, AlignContentKeyword, AlignmentSafety, BoxSizing, Dimension, LengthPercentage, LengthPercentageAuto,
    Overflow, Point, Rect, Size, Style,
};

/// A number on the right of a sum or a limit, which may not be known.
pub(crate) trait Known: Copy {
    fn known(self) -> Option<f32>;
}

impl Known for f32 {
    fn known(self) -> Option<f32> {
        Some(self)
    }
}

impl Known for Option<f32> {
    fn known(self) -> Option<f32> {
        self
    }
}

/// Sums and limits where either side may not be known. What is not known on the left stays so,
/// and what is not known on the right changes nothing.
pub(crate) trait Maybe: Copy {
    fn change(self, f: impl FnOnce(f32) -> f32) -> Self;

    fn maybe_max(self, rhs: impl Known) -> Self {
        rhs.known().map_or(self, |r| self.change(|l| l.max(r)))
    }

    fn maybe_min(self, rhs: impl Known) -> Self {
        rhs.known().map_or(self, |r| self.change(|l| l.min(r)))
    }

    fn maybe_add(self, rhs: impl Known) -> Self {
        rhs.known().map_or(self, |r| self.change(|l| l + r))
    }

    fn maybe_sub(self, rhs: impl Known) -> Self {
        rhs.known().map_or(self, |r| self.change(|l| l - r))
    }

    /// Kept between the limits. The lower one wins.
    fn maybe_clamp(self, min: impl Known, max: impl Known) -> Self {
        self.maybe_min(max).maybe_max(min)
    }
}

impl Maybe for f32 {
    fn change(self, f: impl FnOnce(f32) -> f32) -> Self {
        f(self)
    }
}

impl Maybe for Option<f32> {
    fn change(self, f: impl FnOnce(f32) -> f32) -> Self {
        self.map(f)
    }
}

impl Maybe for AvailableSpace {
    fn change(self, f: impl FnOnce(f32) -> f32) -> Self {
        self.map_definite_value(f)
    }
}

impl<T> Size<T> {
    pub(crate) fn maybe_max<K: Known>(self, rhs: Size<K>) -> Self
    where
        T: Maybe,
    {
        self.zip_map(rhs, |l, r| l.maybe_max(r))
    }

    pub(crate) fn maybe_add<K: Known>(self, rhs: Size<K>) -> Self
    where
        T: Maybe,
    {
        self.zip_map(rhs, |l, r| l.maybe_add(r))
    }

    pub(crate) fn maybe_sub<K: Known>(self, rhs: Size<K>) -> Self
    where
        T: Maybe,
    {
        self.zip_map(rhs, |l, r| l.maybe_sub(r))
    }

    pub(crate) fn maybe_clamp<K: Known, L: Known>(self, min: Size<K>, max: Size<L>) -> Self
    where
        T: Maybe,
    {
        Self {
            width: self.width.maybe_clamp(min.width, max.width),
            height: self.height.maybe_clamp(min.height, max.height),
        }
    }
}

/// A length that may be a percent of a basis. Without the basis a percent is not known.
pub(crate) trait Resolve: Copy {
    fn resolve(self, basis: impl Known) -> Option<f32>;

    fn resolve_or_zero(self, basis: impl Known) -> f32 {
        self.resolve(basis).unwrap_or(0.)
    }
}

impl Resolve for LengthPercentage {
    fn resolve(self, basis: impl Known) -> Option<f32> {
        match self {
            Self::Length(v) => Some(v),
            Self::Percent(p) => basis.known().map(|b| b * p),
        }
    }
}

impl Resolve for LengthPercentageAuto {
    fn resolve(self, basis: impl Known) -> Option<f32> {
        match self {
            Self::Length(v) => Some(v),
            Self::Percent(p) => basis.known().map(|b| b * p),
            Self::Auto => None,
        }
    }
}

impl Resolve for Dimension {
    fn resolve(self, basis: impl Known) -> Option<f32> {
        match self {
            Self::Length(v) => Some(v),
            Self::Percent(p) => basis.known().map(|b| b * p),
            _ => None,
        }
    }
}

impl<T> Size<T> {
    pub(crate) fn resolve<K: Known>(self, basis: Size<K>) -> Size<Option<f32>>
    where
        T: Resolve,
    {
        self.zip_map(basis, |l, b| l.resolve(b))
    }
}

impl<T> Rect<T> {
    /// All four sides are of the width, as CSS has it.
    pub(crate) fn resolve_or_zero(self, width: impl Known) -> Rect<f32>
    where
        T: Resolve,
    {
        self.map(|l| l.resolve_or_zero(width))
    }
}

impl Rect<LengthPercentageAuto> {
    /// The insets of a box placed in an area of this size.
    pub(crate) fn resolve_insets<K: Known>(self, area: Size<K>) -> Rect<Option<f32>> {
        Rect {
            left: self.left.resolve(area.width),
            right: self.right.resolve(area.width),
            top: self.top.resolve(area.height),
            bottom: self.bottom.resolve(area.height),
        }
    }
}

/// The size and the limits a style gives to a border box.
#[derive(Clone, Copy)]
pub(crate) struct Sizes {
    pub size: Size<Option<f32>>,
    pub min: Size<Option<f32>>,
    pub max: Size<Option<f32>>,
}

/// What the sizes of a style need on top to be the sizes of the border box.
pub(crate) fn box_sizing_adjustment(style: &Style, padding_border: Size<f32>) -> Size<f32> {
    if style.box_sizing == BoxSizing::ContentBox { padding_border } else { Size::ZERO }
}

impl Sizes {
    /// The sizes in a parent of this size. The aspect ratio gives a side that is not set.
    pub fn new(style: &Style, parent: Size<Option<f32>>, padding_border: Size<f32>) -> Self {
        let adjust = box_sizing_adjustment(style, padding_border);
        let whole = |size: Size<Option<f32>>| size.maybe_apply_aspect_ratio(style.aspect_ratio).maybe_add(adjust);
        Self {
            size: whole(style.size.resolve(parent)),
            min: whole(style.min_size.resolve(parent)),
            max: whole(style.max_size.resolve(parent)),
        }
    }

    /// The size on the axes where the least size is the greatest size or more.
    pub fn pinned(&self) -> Size<Option<f32>> {
        self.min.zip_map(self.max, |min, max| min.filter(|min| max.is_some_and(|max| max <= *min)))
    }
}

/// The main and the cross axis of a flex container: `row` tells whether the main one is horizontal.
impl<T: Copy> Size<T> {
    pub(crate) fn main(self, row: bool) -> T {
        if row { self.width } else { self.height }
    }

    pub(crate) fn cross(self, row: bool) -> T {
        self.main(!row)
    }

    pub(crate) fn set_main(&mut self, row: bool, v: T) {
        *(if row { &mut self.width } else { &mut self.height }) = v;
    }

    pub(crate) fn set_cross(&mut self, row: bool, v: T) {
        self.set_main(!row, v);
    }

    pub(crate) fn with_main(mut self, row: bool, v: T) -> Self {
        self.set_main(row, v);
        self
    }

    pub(crate) fn with_cross(self, row: bool, v: T) -> Self {
        self.with_main(!row, v)
    }
}

impl<T: Copy> Rect<T> {
    /// The left and the right side of a row, the top and the bottom of a column.
    pub(crate) fn main(self, row: bool) -> Line<T> {
        if row { Line { start: self.left, end: self.right } } else { Line { start: self.top, end: self.bottom } }
    }

    pub(crate) fn cross(self, row: bool) -> Line<T> {
        self.main(!row)
    }
}

impl Line<f32> {
    pub fn sum(self) -> f32 {
        self.start + self.end
    }
}

impl Line<bool> {
    pub fn any(self) -> bool {
        self.start || self.end
    }
}

/// How a size that names its content or the free space is found.
pub(crate) enum Keyword {
    /// The box is measured in this room.
    Measure(AvailableSpace),
    Exact(f32),
}

impl Keyword {
    /// `stretch` is the free space without the margins, and `basis` what a percent is of. `None` for a size that is
    /// no keyword, and for one that needs a size that is not known: it counts as auto.
    pub fn new(size: Dimension, stretch: Option<f32>, basis: Option<f32>) -> Option<Self> {
        let within = |room: f32| Self::Measure(AvailableSpace::Definite(room));
        match size {
            Dimension::MinContent => Some(Self::Measure(AvailableSpace::MinContent)),
            Dimension::MaxContent => Some(Self::Measure(AvailableSpace::MaxContent)),
            Dimension::FitContent => stretch.map(within),
            Dimension::FitContentPx(limit) => Some(within(limit)),
            Dimension::FitContentPercent(p) => basis.map(|b| within(b * p)),
            Dimension::Stretch => stretch.map(Self::Exact),
            Dimension::Length(_) | Dimension::Percent(_) | Dimension::Auto | Dimension::Content => None,
        }
    }
}

/// The first baseline a child gives to its container. A box that holds its overflow back always has one, inside it.
pub(crate) fn child_baseline(baseline: Option<f32>, height: f32, overflow_y: Overflow) -> Option<f32> {
    if overflow_y.is_scroll_container() { Some(baseline.unwrap_or(height).min(height).max(0.)) } else { baseline }
}

/// The keyword an alignment of `items` boxes comes down to. Boxes that overflow are not spread out,
/// and a single one has nothing to be spread out from.
pub(crate) fn alignment_fallback(free: f32, items: usize, alignment: AlignContent) -> AlignContentKeyword {
    use AlignContentKeyword as K;
    let (mut keyword, mut safe) = (alignment.keyword, alignment.safety == AlignmentSafety::Safe);
    if items <= 1 || free <= 0. {
        (keyword, safe) = match keyword {
            K::Normal | K::Stretch | K::SpaceBetween => (K::FlexStart, true),
            K::SpaceAround | K::SpaceEvenly => (K::Center, true),
            other => (other, safe),
        };
    }
    if free <= 0. && safe { K::Start } else { keyword }
}

/// The space before one of `items` boxes: from the start of the container for the first one, else from the box before it.
pub(crate) fn alignment_offset(
    free: f32,
    items: usize,
    gap: f32,
    keyword: AlignContentKeyword,
    reversed: bool,
    first: bool,
) -> f32 {
    use AlignContentKeyword as K;
    if !first {
        let free = free.max(0.);
        return gap
            + match keyword {
                K::SpaceBetween => free / (items - 1) as f32,
                K::SpaceAround => free / items as f32,
                K::SpaceEvenly => free / (items + 1) as f32,
                _ => 0.,
            };
    }
    match keyword {
        K::FlexStart if reversed => free,
        K::FlexEnd if reversed => 0.,
        K::End | K::FlexEnd => free,
        K::Center => free / 2.,
        K::SpaceAround if free >= 0. => (free / items as f32) / 2.,
        K::SpaceEvenly if free >= 0. => free / (items + 1) as f32,
        K::SpaceAround | K::SpaceEvenly => free / 2.,
        K::Normal | K::Start | K::FlexStart | K::Stretch | K::SpaceBetween => 0.,
    }
}

/// The extents of the scrollable overflow that reach the parent, from the corner of the box: start and end across,
/// then start and end down. They are 0 for a box that covers nothing.
/// The overflow of a box that clips or is `contained` stays inside, and only the box itself counts.
pub(crate) fn overflow_reaching_parent(
    overflow: Point<Overflow>,
    contained: bool,
    size: Size<f32>,
    rect: Rect<f32>,
) -> Rect<f32> {
    let held = contained || overflow.x.is_scroll_container() || overflow.y.is_scroll_container();
    let escapes = |o: Overflow| !held && o == Overflow::Visible;
    let (x, y) = (escapes(overflow.x), escapes(overflow.y));
    let end = Size {
        width: if x { size.width.max(rect.right) } else { size.width },
        height: if y { size.height.max(rect.bottom) } else { size.height },
    };
    if end.width <= 0. || end.height <= 0. {
        return Rect::ZERO;
    }
    Rect {
        left: if x { rect.left.min(0.) } else { 0. },
        right: end.width,
        top: if y { rect.top.min(0.) } else { 0. },
        bottom: end.height,
    }
}

/// What a child adds to the scrollable overflow of its parent. `at` is its corner, from the point the parent
/// scrolls from. A box wholly before that point cannot be scrolled to, so a parent that scrolls leaves it out.
pub(crate) fn overflow_contribution(
    style: &Style,
    at: Point<f32>,
    size: Size<f32>,
    rect: Rect<f32>,
    parent_scrolls: bool,
) -> Rect<f32> {
    let contained = style.contain.contains_scrollable_overflow();
    extent_in_parent(at, overflow_reaching_parent(style.overflow, contained, size, rect), parent_scrolls)
}

/// The part of the scrollable overflow of a parent that a child covers, from its corner and the extents that reach out.
pub(crate) fn extent_in_parent(at: Point<f32>, reach: Rect<f32>, parent_scrolls: bool) -> Rect<f32> {
    if reach.right <= 0. || reach.bottom <= 0. {
        return Rect::ZERO;
    }
    let covered =
        Rect { left: at.x + reach.left, right: at.x + reach.right, top: at.y + reach.top, bottom: at.y + reach.bottom };
    if parent_scrolls && (covered.right <= 0. || covered.bottom <= 0.) { Rect::ZERO } else { covered }
}
