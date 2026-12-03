//! What a child of a grid asks of its tracks, and how it sits in its cell.
//! A child is sized against an area, the room of its cell or an estimate of it.

use taffy::prelude::AvailableSpace;
use taffy::style::{AlignItems, AlignItemsKeyword, BoxSizing, Overflow};
use taffy::{Line, LayoutInput, LayoutPartialTree, MaybeMath, MaybeResolve, OofCandidates, Rect, RequestedAxis, ResolveOrZero, RunMode, Size, SizingMode, Style};

use crate::grid::Cell;
use crate::grid_tracks::{Ask, Lane, fixed_span, sum};
use crate::layout::taffy_id;
use crate::tree::Ui;

pub(crate) fn zero(_: *const (), _: f32) -> f32 {
    0.
}

/// A child that takes a cell.
pub(crate) struct Item {
    pub node: u32,
    pub cell: Cell,
    /// The min-content size on each axis, as it was asked for the last time.
    seen: [Option<f32>; 2],
    /// What the child handed up for the out-of-flow nodes below it.
    pub oof: OofCandidates,
}

impl Item {
    pub fn new(node: u32, cell: Cell) -> Item {
        Item { node, cell, seen: [None; 2], oof: OofCandidates::new() }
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
    /// The aspect ratio gives the minimum size before the padding and the border make it
    /// at least that big when the child is asked what it wants (`asked`), and after it when it is placed.
    pub fn new(style: &Style, area: Size<Option<f32>>, asked: bool) -> Fit {
        let padding = style.padding.resolve_or_zero(area.width, zero);
        let border = style.border.resolve_or_zero(area.width, zero);
        let padding_border = (padding + border).sum_axes();
        let adjust = if style.box_sizing == BoxSizing::ContentBox { padding_border } else { Size::ZERO };
        let ratio = style.aspect_ratio;
        let size = style.size.maybe_resolve(area, zero).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        let min = style.min_size.maybe_resolve(area, zero);
        let min = if asked { min.maybe_apply_aspect_ratio(ratio).maybe_add(adjust) } else { min.maybe_add(adjust) };
        let min = min.or(padding_border.map(Some)).maybe_max(padding_border);
        let max = style.max_size.maybe_resolve(area, zero).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        Fit { size, min: if asked { min } else { min.maybe_apply_aspect_ratio(ratio) }, max, padding, border, ratio }
    }

    /// The size a child takes in `room`: its own, or the room along an axis where it
    /// stretches and has no auto margin. Its limits and its aspect ratio count.
    pub fn sized(&self, room: Size<Option<f32>>, stretch: Size<bool>, auto: Size<bool>) -> Size<Option<f32>> {
        let width = self.size.width.or(room.width.filter(|_| stretch.width && !auto.width));
        let both = Size { width, height: self.size.height }.maybe_apply_aspect_ratio(self.ratio);
        let height = both.height.or(room.height.filter(|_| stretch.height && !auto.height));
        Size { width: both.width, height }.maybe_apply_aspect_ratio(self.ratio).maybe_clamp(self.min, self.max)
    }
}

/// Whether an alignment stretches a child along its axis.
pub(crate) fn stretches(align: AlignItems) -> bool {
    matches!(align.keyword, AlignItemsKeyword::Stretch | AlignItemsKeyword::Normal)
}

/// The sums of the margins of a child, with auto margins as 0. A percent margin of the sides
/// is 0, and one of the top and the bottom is of `basis`.
fn margin_sums(style: &Style, basis: Option<f32>) -> Size<f32> {
    let m = &style.margin;
    let side = |l: taffy::LengthPercentageAuto| l.resolve_or_zero(Some(0.), zero);
    let line = |l: taffy::LengthPercentageAuto| l.resolve_or_zero(basis, zero);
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
        Fit::new(style, area, true).sized(room, Size { width: stretches(align.0), height: stretches(align.1) }, auto_margins(style))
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
        let margin = self.style(item).margin.resolve_or_zero(area.width, zero);
        let (room, taken) = if self.horizontal { (area.height, margin.top + margin.bottom) } else { (area.width, margin.left + margin.right) };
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
        let (padding, border) = (style.padding.resolve_or_zero(area.width, zero), style.border.resolve_or_zero(area.width, zero));
        let adjust = if style.box_sizing == BoxSizing::ContentBox { (padding + border).sum_axes() } else { Size::ZERO };
        let basis = on(area, horizontal);
        let (min, max) = if horizontal { (style.min_size.width, style.max_size.width) } else { (style.min_size.height, style.max_size.height) };
        let extra = on(adjust.map(Some), horizontal);
        let own = style.size.maybe_resolve(area, zero).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        if let Some(size) = on(own, horizontal) {
            return Some(size.maybe_clamp(min.maybe_resolve(basis, zero).maybe_add(extra), max.maybe_resolve(basis, zero).maybe_add(extra)));
        }
        let floor = style.min_size.maybe_resolve(area.map(|s| s.unwrap_or(0.)), zero).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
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
        let (padding, border) = (style.padding.resolve_or_zero(area.width, zero), style.border.resolve_or_zero(area.width, zero));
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
        matches!(if self.horizontal { overflow.x } else { overflow.y }, Overflow::Hidden | Overflow::Scroll)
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
fn measure(ui: &mut Ui, node: u32, horizontal: bool, known: Size<Option<f32>>, parent: Size<Option<f32>>, space: Size<AvailableSpace>) -> f32 {
    let axis = if horizontal { RequestedAxis::Horizontal } else { RequestedAxis::Vertical };
    let input = LayoutInput {
        run_mode: RunMode::ComputeSize,
        sizing_mode: SizingMode::InherentSize,
        axis,
        known_dimensions: known,
        known_dimensions_are_definite: Size { width: true, height: true },
        parent_size: parent,
        available_space: space,
        vertical_margins_are_collapsible: Line::FALSE,
    };
    let size = LayoutPartialTree::compute_child_layout(ui, taffy_id(&ui.nodes, node), input).size;
    if horizontal { size.width } else { size.height }
}
