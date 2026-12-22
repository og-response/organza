//! What a child of a grid asks of its tracks, and how it sits in its cell.
//! A child is sized against an area, the room of its cell or an estimate of it.

use crate::grid::Cell;
use crate::grid_tracks::{Ask, Lane, fixed_span, sum};
use crate::layout_math::{Resolve, box_sizing_adjustment};
use crate::layout_types::{AvailableSpace, LayoutInput, RequestedAxis, SizingMode};
use crate::style::{AlignItems, AlignItemsKeyword, LengthPercentageAuto, Rect, Size, Style};
use crate::tree::Ui;

/// A child that takes a cell.
pub(crate) struct Item {
    pub node: u32,
    pub cell: Cell,
    /// The min-content size on each axis, as it was asked for the last time.
    seen: [Option<f32>; 2],
    /// How many boxes out of the flow below the child it handed up.
    pub candidates: u32,
}

impl Item {
    pub fn new(node: u32, cell: Cell) -> Item {
        Item { node, cell, seen: [None; 2], candidates: 0 }
    }
}

/// The lanes a cell takes on one axis: its tracks and the gaps between them. Lane `2n + 1` is track `n`.
pub(crate) fn lanes_of(cell: &Cell, horizontal: bool) -> std::ops::Range<usize> {
    let (start, len) = if horizontal { (cell.col, cell.cols) } else { (cell.row, cell.rows) };
    2 * start + 1..2 * (start + len)
}

/// The size of the child along an axis.
fn on(size: Size<Option<f32>>, horizontal: bool) -> Option<f32> {
    if horizontal { size.width } else { size.height }
}

/// A child sized against an area: its own size, its limits and its padding with its border.
pub(crate) struct Fit {
    pub size: Size<Option<f32>>,
    pub min: Size<Option<f32>>,
    pub max: Size<Option<f32>>,
    pub padding: Rect<f32>,
    pub border: Rect<f32>,
    ratio: Option<f32>,
}

impl Fit {
    /// Resolves the sizes of `style` against `area`. The sizes of the box include its padding and border.
    pub fn new(style: &Style, area: Size<Option<f32>>) -> Fit {
        let padding = style.padding.resolve_or_zero(area.width);
        let border = style.border.resolve_or_zero(area.width);
        let padding_border = (padding + border).sum_axes();
        let adjust = box_sizing_adjustment(style, padding_border);
        let ratio = style.aspect_ratio;
        let min = style.min_size.resolve(area).maybe_add(adjust);
        let min = min.or(padding_border.map(Some)).maybe_max(padding_border);
        let max = style.max_size.resolve(area).maybe_add(adjust);
        let size = style.size.resolve(area).maybe_add(adjust).maybe_clamp(min, max).maybe_apply_aspect_ratio(ratio);
        Fit { size, min, max, padding, border, ratio }
    }

    /// The size a child takes in `room`: its own, or the room along an axis where it
    /// stretches and has no auto margin. Its limits count first, then its aspect ratio gives
    /// the size it has not, which its limits keep in turn.
    pub fn sized(&self, room: Size<Option<f32>>, stretch: Size<bool>, auto: Size<bool>) -> Size<Option<f32>> {
        let width = self.size.width.or(room.width.filter(|_| stretch.width && !auto.width));
        let height = self.size.height.or(room.height.filter(|_| stretch.height && !auto.height));
        let first = Size { width, height }.maybe_clamp(self.min, self.max).maybe_apply_aspect_ratio(self.ratio);
        first.maybe_clamp(self.min, self.max)
    }
}

/// Whether an alignment stretches a child along its axis. A child with an aspect ratio
/// takes its height from its width, so it does not stretch in height unless it says so.
pub(crate) fn stretches(align: AlignItems, ratio: bool) -> bool {
    match align.keyword {
        AlignItemsKeyword::Stretch => true,
        AlignItemsKeyword::Normal => !ratio,
        _ => false,
    }
}

/// The sums of the margins of a child, with auto margins as 0. A percent margin of the sides
/// is 0, and one of the top and the bottom is of `basis`.
fn margin_sums(style: &Style, basis: Option<f32>) -> Size<f32> {
    let m = &style.margin;
    let side = |l: LengthPercentageAuto| l.resolve_or_zero(Some(0.));
    let line = |l: LengthPercentageAuto| l.resolve_or_zero(basis);
    Size { width: side(m.left) + side(m.right), height: line(m.top) + line(m.bottom) }
}

/// Which margins of a child are auto: horizontal, then vertical.
pub(crate) fn auto_margins(style: &Style) -> Size<bool> {
    let m = &style.margin;
    Size { width: m.left.is_auto() || m.right.is_auto(), height: m.top.is_auto() || m.bottom.is_auto() }
}

/// How the estimate of the size of the other axis is made while an axis is sized.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Estimate {
    /// Only tracks of pixels count.
    Fixed,
    /// The tracks have the sizes they have now.
    Base,
}

/// What the children of a grid ask of the tracks of one axis.
pub(crate) struct Asker<'a> {
    pub ui: &'a mut Ui,
    pub items: &'a mut [Item],
    pub horizontal: bool,
    /// The lanes of the other axis.
    pub other: &'a [Lane],
    pub estimate: Estimate,
    /// The default alignment of the children: along the row, then along the column.
    pub items_align: (AlignItems, AlignItems),
}

impl Asker<'_> {
    fn style(&self, item: usize) -> &Style {
        &self.ui.nodes[self.items[item].node as usize].style
    }

    /// The room of the cell of a child as far as it is known: its width and its height.
    fn area(&self, item: usize, lanes: &[Lane]) -> Size<Option<f32>> {
        let cell = &self.items[item].cell;
        let (mine, theirs) = (lanes_of(cell, self.horizontal), lanes_of(cell, !self.horizontal));
        let mine = fixed_span(lanes, &mine);
        let theirs = match self.estimate {
            Estimate::Fixed => fixed_span(self.other, &theirs),
            Estimate::Base => Some(sum(&self.other[theirs], |l| l.base)),
        };
        if self.horizontal { Size { width: mine, height: theirs } } else { Size { width: theirs, height: mine } }
    }

    /// The size a child is given along an axis for its contributions: stretched in its area where it can.
    fn known(&self, item: usize, area: Size<Option<f32>>) -> Size<Option<f32>> {
        let style = self.style(item);
        let margins = margin_sums(style, area.width);
        let room = area.maybe_sub(margins).maybe_max(Size::ZERO);
        let align = (style.justify_self.unwrap_or(self.items_align.0), style.align_self.unwrap_or(self.items_align.1));
        Fit::new(style, area).sized(
            room,
            Size { width: stretches(align.0, false), height: stretches(align.1, style.aspect_ratio.is_some()) },
            auto_margins(style),
        )
    }

    /// The size of a child on this axis at the given constraint, margins not included.
    fn content(&mut self, item: usize, lanes: &[Lane], max: bool) -> f32 {
        let area = self.area(item, lanes);
        let known = self.known(item, area);
        let size = match on(known, self.horizontal) {
            Some(size) => size,
            None => measure(self.ui, self.items[item].node, self.horizontal, known, area, self.space(item, area, max)),
        };
        if !max {
            self.items[item].seen[usize::from(!self.horizontal)] = Some(size);
        }
        size
    }

    /// The space a child is offered to find its size: open on this axis, and on the other
    /// the room of its cell without its margins when that is known.
    fn space(&self, item: usize, area: Size<Option<f32>>, max: bool) -> Size<AvailableSpace> {
        let open = if max { AvailableSpace::MaxContent } else { AvailableSpace::MinContent };
        let margin = self.style(item).margin.resolve_or_zero(area.width);
        let (room, taken) = if self.horizontal {
            (area.height, margin.top + margin.bottom)
        } else {
            (area.width, margin.left + margin.right)
        };
        let other = room.map_or(open, |room| AvailableSpace::Definite((room - taken).max(0.)));
        if self.horizontal { Size { width: open, height: other } } else { Size { width: other, height: open } }
    }

    /// The margins of a child on this axis.
    fn margins(&self, item: usize, lanes: &[Lane]) -> f32 {
        let basis = if self.horizontal { None } else { self.area(item, lanes).width };
        let sums = margin_sums(self.style(item), basis);
        if self.horizontal { sums.width } else { sums.height }
    }

    /// The least size of a child without its margins.
    fn least(&mut self, item: usize, lanes: &[Lane]) -> f32 {
        let area = self.area(item, lanes);
        self.stated_least(item, area).unwrap_or_else(|| self.automatic_least(item, lanes, area))
    }

    /// The least size that the size, the minimum size or the overflow of a child state.
    fn stated_least(&self, item: usize, area: Size<Option<f32>>) -> Option<f32> {
        let (style, horizontal) = (self.style(item), self.horizontal);
        let ratio = style.aspect_ratio;
        let (padding, border) = (style.padding.resolve_or_zero(area.width), style.border.resolve_or_zero(area.width));
        let adjust = box_sizing_adjustment(style, (padding + border).sum_axes());
        let none = Size { width: false, height: false };
        if let Some(size) = on(Fit::new(style, area).sized(Size::NONE, none, none), horizontal) {
            return Some(size);
        }
        let floor =
            style.min_size.resolve(area.map(|s| s.unwrap_or(0.))).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        on(floor, horizontal).or(self.scrolls(item).then_some(0.))
    }

    /// The least size of a child that states none: its content, when it takes an auto track and no fraction
    /// track beside others, as far as the pixel tracks it takes allow. Else 0.
    fn automatic_least(&mut self, item: usize, lanes: &[Lane], area: Size<Option<f32>>) -> f32 {
        let range = lanes_of(&self.items[item].cell, self.horizontal);
        let spanned = &lanes[range.clone()];
        if !spanned.iter().any(Lane::is_auto) || (spanned.len() > 1 && spanned.iter().any(Lane::is_fr)) {
            return 0.;
        }
        let style = self.style(item);
        let (padding, border) = (style.padding.resolve_or_zero(area.width), style.border.resolve_or_zero(area.width));
        let edges = on((padding + border).sum_axes().map(Some), self.horizontal).unwrap_or(0.);
        let limit = fixed_span(lanes, &range).map_or(f32::INFINITY, |limit| limit.max(edges));
        self.content(item, lanes, false).min(limit)
    }
}

impl Ask for Asker<'_> {
    fn minimum(&mut self, item: usize, lanes: &[Lane]) -> f32 {
        self.least(item, lanes) + self.margins(item, lanes)
    }

    fn min_content(&mut self, item: usize, lanes: &[Lane]) -> f32 {
        self.content(item, lanes, false) + self.margins(item, lanes)
    }

    fn max_content(&mut self, item: usize, lanes: &[Lane]) -> f32 {
        self.content(item, lanes, true) + self.margins(item, lanes)
    }

    fn scrolls(&self, item: usize) -> bool {
        let overflow = self.style(item).overflow;
        if self.horizontal { overflow.x } else { overflow.y }.is_scroll_container()
    }
}

impl Asker<'_> {
    /// Asks again for the min-content size of the children that take an auto track, and tells
    /// whether one of them changed since it was asked last.
    pub fn min_content_changed(&mut self, lanes: &[Lane]) -> bool {
        let mut changed = false;
        for item in 0..self.items.len() {
            if !lanes[lanes_of(&self.items[item].cell, self.horizontal)].iter().any(Lane::is_auto) {
                continue;
            }
            let before = self.items[item].seen[usize::from(!self.horizontal)];
            let now = self.content(item, lanes, false);
            changed |= before != Some(now);
        }
        changed
    }
}

/// The size a child has on one axis when it is laid out for the given constraints.
fn measure(
    ui: &mut Ui,
    node: u32,
    horizontal: bool,
    known: Size<Option<f32>>,
    parent: Size<Option<f32>>,
    space: Size<AvailableSpace>,
) -> f32 {
    let input = LayoutInput {
        known_dimensions: known,
        parent_size: parent,
        available_space: space,
        ..LayoutInput::measure(SizingMode::InherentSize, RequestedAxis::along(horizontal))
    };
    ui.layout_child(node, &input).size.main(horizontal)
}
