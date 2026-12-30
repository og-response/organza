//! Layout of a grid container: its size, and the box of each child in its cell.
//! The tracks are sized in `grid_tracks.rs`, what a child asks of them in `grid_item.rs`.

use std::ops::Range;

use crate::absolute_layout::finish_container;
use crate::grid::{Cell, Span, Track, place};
use crate::grid_item::{Asker, Estimate, Fit, Item, auto_margins, lanes_of};
use crate::grid_tracks::{Lane, Room, Work, size_axis, sum};
use crate::layout_math::{Resolve, Sizes, extent_in_parent, overflow_reaching_parent};
use crate::layout_scratch::Stack;
use crate::layout_types::{
    AvailableSpace, Candidate, Layout, LayoutInput, LayoutOutput, Line, PlacingArea, RequestedAxis, RunMode,
    SizingMode, StaticPosition,
};
use crate::style::{
    AlignContent, AlignContentKeyword, AlignItems, AlignItemsKeyword, AlignmentSafety, Direction, Display, Overflow,
    Point, Position, Rect, Size, Style,
};
use crate::tree::Ui;

/// What a grid container makes of its style and of the question it is asked.
struct Frame {
    padding: Rect<f32>,
    border: Rect<f32>,
    /// The padding and the border.
    inset: Rect<f32>,
    inset_sum: Size<f32>,
    /// The limits of the box of the container.
    min: Size<Option<f32>>,
    max: Size<Option<f32>>,
    /// The size the style or the parent gives to the box.
    given: Size<Option<f32>>,
    /// The size the box has when that is known, kept between the limits.
    outer: Size<Option<f32>>,
    /// The size inside the padding and the border, when it is known.
    inner: Size<Option<f32>>,
    /// What the parent offers to the tracks.
    available: Size<AvailableSpace>,
    /// How the children sit in their cells along a row and along a column.
    items: (AlignItems, AlignItems),
    /// How the tracks sit in the container along a row and along a column.
    content: (Pack, Pack),
    scroll: bool,
    gap: Size<f32>,
}

impl Frame {
    fn new(style: &Style, inputs: &LayoutInput) -> Frame {
        let parent = inputs.parent_size;
        let padding = style.padding.resolve_or_zero(parent.width);
        let border = style.border.resolve_or_zero(parent.width);
        let inset = padding + border;
        let inset_sum = inset.sum_axes();
        let Sizes { size, min, max } = Sizes::new(style, parent, inset_sum);
        let own = if inputs.sizing_mode == SizingMode::InherentSize { size } else { Size::NONE };
        let given = inputs.known_dimensions.or(own);
        let offered = given
            .map(|s| s.map(AvailableSpace::Definite))
            .unwrap_or(inputs.available_space)
            .maybe_clamp(min, max)
            .maybe_max(inset_sum);
        let outer = given.maybe_clamp(min, max).maybe_max(inset_sum);
        let inner = Size {
            width: outer.width.map(|w| w - inset_sum.width),
            height: outer.height.map(|h| h - inset_sum.height),
        };
        let inside = |s: AvailableSpace, by: f32| s.map_definite_value(|v| v - by);
        Frame {
            padding,
            border,
            inset,
            inset_sum,
            min,
            max,
            given,
            outer,
            inner,
            available: Size {
                width: inside(offered.width, inset_sum.width),
                height: inside(offered.height, inset_sum.height),
            },
            items: (style.justify_items, style.align_items),
            content: (Pack::of(style.justify_content), Pack::of(style.align_content)),
            scroll: style.is_scroll_container(),
            gap: Size {
                width: style.gap.width.resolve_or_zero(inner.width),
                height: style.gap.height.resolve_or_zero(inner.height),
            },
        }
    }

    /// The box of the container for tracks of this size, kept between the limits.
    fn box_for(&self, tracks: Size<f32>) -> Size<f32> {
        let given = Size {
            width: self.given.width.unwrap_or(tracks.width + self.inset_sum.width),
            height: self.given.height.unwrap_or(tracks.height + self.inset_sum.height),
        };
        given.maybe_clamp(self.min, self.max).maybe_max(self.inset_sum.map(Some))
    }

    /// The room inside the padding and the border for a box of this size.
    fn inside(&self, border_box: Size<f32>) -> Size<Option<f32>> {
        (border_box - self.inset_sum).map(|s| Some(s.max(0.)))
    }
}

/// How the tracks of one axis sit in the room of the container.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pack {
    how: How,
    /// Where the tracks overflow the room, they start at the start.
    safe: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    /// `normal` and `stretch`: the auto tracks grow to fill the room.
    Stretch,
    Start,
    End,
    Center,
    Between,
    Around,
    Evenly,
}

impl Pack {
    fn of(align: AlignContent) -> Pack {
        let how = match align.keyword {
            AlignContentKeyword::Start | AlignContentKeyword::FlexStart => How::Start,
            AlignContentKeyword::End | AlignContentKeyword::FlexEnd => How::End,
            AlignContentKeyword::Center => How::Center,
            AlignContentKeyword::SpaceBetween => How::Between,
            AlignContentKeyword::SpaceAround => How::Around,
            AlignContentKeyword::SpaceEvenly => How::Evenly,
            _ => How::Stretch,
        };
        Pack { how, safe: align.safety == AlignmentSafety::Safe }
    }

    /// Where the first track starts, and what each gap between two tracks takes on top of its size,
    /// for `tracks` tracks that leave `free` of the room. The spaces need room to share.
    fn split(self, free: f32, tracks: usize) -> (f64, f64) {
        let (free, n) = (f64::from(free), tracks as f64);
        let spaced = free > 0. && tracks > 0;
        match self.how {
            How::Stretch | How::Start => (0., 0.),
            _ if self.safe && free < 0. => (0., 0.),
            How::End => (free, 0.),
            How::Center => (free / 2., 0.),
            How::Between if spaced && tracks > 1 => (0., free / (n - 1.)),
            How::Around if spaced => (free / (2. * n), free / n),
            How::Evenly if spaced => (free / (n + 1.), free / (n + 1.)),
            How::Between | How::Around | How::Evenly => (0., 0.),
        }
    }
}

/// The lanes of a grid in each axis: a gap, a track, a gap, and so on, ending in a gap.
#[derive(Default)]
struct Tracks {
    cols: Stack<Lane>,
    rows: Stack<Lane>,
}

impl Tracks {
    /// The size of the tracks with the gaps between them.
    fn total(&self) -> Size<f32> {
        Size { width: sum(&self.cols, |l| l.base), height: sum(&self.rows, |l| l.base) }
    }
}

/// The lists one grid works with. See [`GridPool`](crate::layout_scratch::GridPool).
#[derive(Default)]
struct GridScratch {
    items: Stack<Item>,
    tracks: Tracks,
    spans: Stack<Span>,
    cells: Stack<Cell>,
    busy: Stack<usize>,
    sizing: Sizing,
    /// Where each lane starts.
    xs: Stack<f64>,
    ys: Stack<f64>,
}

/// The lists an axis is sized with.
#[derive(Default)]
struct Sizing {
    /// The lanes each child takes.
    spans: Stack<Range<usize>>,
    work: Work,
}

/// A set of lists, on the heap.
#[derive(Default)]
pub(crate) struct GridLists(Box<GridScratch>);

impl GridLists {
    /// The bytes of a set without the entries of its lists.
    pub const BYTES: usize = size_of::<GridScratch>();

    pub fn clear(&mut self) {
        let GridScratch { items, tracks, spans, cells, busy, sizing, xs, ys } = &mut *self.0;
        items.clear();
        tracks.cols.clear();
        tracks.rows.clear();
        spans.clear();
        cells.clear();
        busy.clear();
        sizing.spans.clear();
        sizing.work.clear();
        xs.clear();
        ys.clear();
    }

    pub fn settle(&mut self) {
        let GridScratch { items, tracks, spans, cells, busy, sizing, xs, ys } = &mut *self.0;
        items.settle();
        tracks.cols.settle();
        tracks.rows.settle();
        spans.settle();
        cells.settle();
        busy.settle();
        sizing.spans.settle();
        sizing.work.settle();
        xs.settle();
        ys.settle();
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        let GridScratch { items, tracks, spans, cells, busy, sizing, xs, ys } = &*self.0;
        Self::BYTES
            + items.bytes()
            + tracks.cols.bytes()
            + tracks.rows.bytes()
            + spans.bytes()
            + cells.bytes()
            + busy.bytes()
            + sizing.spans.bytes()
            + sizing.work.bytes()
            + xs.bytes()
            + ys.bytes()
    }
}

/// Lays out the grid container `n`. In a placing run the children get their boxes.
pub(crate) fn compute_grid(ui: &mut Ui, n: u32, inputs: &LayoutInput) -> LayoutOutput {
    let frame = Frame::new(&ui.nodes[n as usize].style, inputs);
    let measuring = inputs.run_mode == RunMode::ComputeSize;
    match (frame.outer.width, frame.outer.height) {
        (Some(width), Some(height)) if measuring => return LayoutOutput::from_outer_size(Size { width, height }),
        (Some(width), None) if measuring && inputs.axis == RequestedAxis::Horizontal => {
            return LayoutOutput::from_outer_size(Size { width, height: 0. });
        }
        _ => {}
    }
    let mut lists = ui.layout_scratch.grids.take();
    let output = lay_out(ui, n, inputs, frame, &mut lists.0);
    ui.layout_scratch.grids.put(lists);
    output
}

fn lay_out(ui: &mut Ui, n: u32, inputs: &LayoutInput, mut frame: Frame, lists: &mut GridScratch) -> LayoutOutput {
    let measuring = inputs.run_mode == RunMode::ComputeSize;
    place_children(ui, n, frame.gap, lists);
    let GridScratch { items, tracks, sizing, xs, ys, .. } = lists;
    size(ui, items, tracks, &frame, (true, Estimate::Fixed), sizing);
    let columns = tracks.total().width;
    frame.inner.width = frame.inner.width.or(Some(columns));
    if measuring && inputs.axis == RequestedAxis::Horizontal {
        return LayoutOutput::from_outer_size(Size {
            width: frame.box_for(Size { width: columns, height: 0. }).width,
            height: 0.,
        });
    }
    size(ui, items, tracks, &frame, (false, Estimate::Base), sizing);
    let mut border_box = frame.box_for(tracks.total());
    if measuring {
        return LayoutOutput::from_outer_size(border_box);
    }
    frame.inner = frame.inside(border_box);
    if rerun(ui, items, tracks, &frame, sizing) {
        border_box = frame.box_for(tracks.total());
    }
    let room = frame.inside(border_box).map(|s| s.unwrap_or(0.));
    offsets(&tracks.cols, frame.inset.left, frame.content.0, room.width, xs);
    offsets(&tracks.rows, frame.inset.top, frame.content.1, room.height, ys);
    finish(ui, n, items, (xs, ys), &frame, border_box)
}

/// Finds the children that take a cell, the cell each one gets, and the tracks of the grid.
/// The tracks are those of the template, then auto ones as far as the children reach.
fn place_children(ui: &Ui, n: u32, gap: Size<f32>, lists: &mut GridScratch) {
    let GridScratch { items, tracks, spans, cells, busy, .. } = lists;
    let node = &ui.nodes[n as usize];
    let grid = node.rare.grid.as_deref().expect("a grid container has tracks");
    let kids = node.children.iter().copied().filter(|&c| in_flow(ui, c));
    spans.clear();
    spans.extend(kids.clone().map(|c| span_of(ui, c)));
    let ncols = grid.columns.len().max(1);
    let used = place(spans, ncols, busy, cells);
    let lanes = |out: &mut Vec<Lane>, template: &[Track], count: usize, gap: f32| {
        out.clear();
        out.push(Lane::gap(0.));
        for i in 0..count {
            out.push(Lane::new(template.get(i).copied().unwrap_or(Track::Auto)));
            out.push(Lane::gap(if i + 1 < count { gap } else { 0. }));
        }
    };
    lanes(&mut tracks.cols, &grid.columns, ncols, gap.width);
    lanes(&mut tracks.rows, &grid.rows, used.max(grid.rows.len()).max(1), gap.height);
    items.clear();
    items.extend(kids.zip(cells.iter()).map(|(node, &cell)| Item::new(node, cell)));
}

/// Whether a child takes a cell: it is shown and it is in the flow.
fn in_flow(ui: &Ui, child: u32) -> bool {
    let style = &ui.nodes[child as usize].style;
    style.display != Display::None && !style.position.is_out_of_flow()
}

fn span_of(ui: &Ui, child: u32) -> Span {
    match ui.nodes[child as usize].rare.grid.as_deref() {
        Some(g) => Span { cols: g.col_span as usize, rows: g.row_span as usize, start: g.col_start as usize },
        None => Span { cols: 1, rows: 1, start: 0 },
    }
}

/// Sizes the tracks of one axis to the children: the horizontal one or the other, with this estimate of the other.
fn size(
    ui: &mut Ui,
    items: &mut [Item],
    tracks: &mut Tracks,
    frame: &Frame,
    (horizontal, estimate): (bool, Estimate),
    sizing: &mut Sizing,
) {
    let Sizing { spans, work } = sizing;
    spans.clear();
    spans.extend(items.iter().map(|i| lanes_of(&i.cell, horizontal)));
    let pick = |s: Size<Option<f32>>| s.main(horizontal);
    let (mine, other) = if horizontal { (&mut tracks.cols, &tracks.rows) } else { (&mut tracks.rows, &tracks.cols) };
    let room = Room {
        available: if horizontal { frame.available.width } else { frame.available.height },
        inner: pick(frame.inner),
        min: pick(frame.min.maybe_sub(frame.inset_sum.map(Some))),
        max: pick(frame.max.maybe_sub(frame.inset_sum.map(Some))),
        horizontal,
        stretch: (if horizontal { frame.content.0 } else { frame.content.1 }).how == How::Stretch,
    };
    let mut ask = Asker { ui, items, horizontal, other, estimate, items_align: frame.items };
    size_axis(mine, spans, &room, &mut ask, work);
}

/// Sizes the tracks again once the container has its box: the columns when a child
/// asks another min-content width than before, then the rows when a child asks another
/// height. Returns whether the columns were sized again.
fn rerun(ui: &mut Ui, items: &mut [Item], tracks: &mut Tracks, frame: &Frame, sizing: &mut Sizing) -> bool {
    let mut ask =
        Asker { ui, items, horizontal: true, other: &tracks.rows, estimate: Estimate::Base, items_align: frame.items };
    if !ask.min_content_changed(&tracks.cols) {
        return false;
    }
    size(ui, items, tracks, frame, (true, Estimate::Base), sizing);
    let mut ask =
        Asker { ui, items, horizontal: false, other: &tracks.cols, estimate: Estimate::Base, items_align: frame.items };
    if ask.min_content_changed(&tracks.rows) {
        size(ui, items, tracks, frame, (false, Estimate::Base), sizing);
    }
    true
}

/// Where each lane starts on one axis: the content start, the room the alignment puts before the
/// first track, then the sizes of the lanes before it, and the room it puts between two tracks.
/// Kept in double precision, so that the size of an area is the sum of its lanes and no less.
fn offsets(lanes: &[Lane], origin: f32, pack: Pack, room: f32, out: &mut Vec<f64>) {
    let tracks = lanes.len() / 2;
    let free = room - sum(lanes, |l| l.base);
    let (lead, between) = pack.split(free, tracks);
    let mut at = f64::from(origin) + lead;
    let last = lanes.len() - 1;
    out.clear();
    out.extend(lanes.iter().enumerate().map(|(i, l)| {
        let here = at;
        at += f64::from(l.base);
        if i > 0 && i < last && i % 2 == 0 {
            at += between;
        }
        here
    }));
}

/// The room of a cell: where it starts, and its size.
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Area {
    fn new(xs: &[f64], ys: &[f64], cols: &Range<usize>, rows: &Range<usize>) -> Area {
        Area {
            x: xs[cols.start] as f32,
            y: ys[rows.start] as f32,
            w: (xs[cols.end] - xs[cols.start]).max(0.) as f32,
            h: (ys[rows.end] - ys[rows.start]).max(0.) as f32,
        }
    }
}

/// What laying out a child in its cell leaves for the container.
struct Placed {
    /// The part of the content extent the child covers.
    extent: Rect<f32>,
    /// Where the box of the child starts, without its relative offset, and its height.
    y: f32,
    height: f32,
    baseline: Option<f32>,
}

/// Places the children in their cells and lays out the other children. The lanes start at `starts`, across and down.
fn finish(
    ui: &mut Ui,
    n: u32,
    items: &mut [Item],
    starts: (&[f64], &[f64]),
    frame: &Frame,
    border_box: Size<f32>,
) -> LayoutOutput {
    let (xs, ys) = starts;
    let first_candidate = ui.layout_scratch.candidates.len();
    let mut extent = Rect { left: 0., top: 0., right: xs[xs.len() - 1] as f32, bottom: ys[ys.len() - 1] as f32 };
    let mut first = None;
    for item in items.iter_mut() {
        let (cols, rows) = (lanes_of(&item.cell, true), lanes_of(&item.cell, false));
        let area = Area::new(xs, ys, &cols, &rows);
        let placed = place_child(ui, item, area, frame);
        extent = extent.union(placed.extent);
        first.get_or_insert(placed);
    }
    if frame.scroll {
        extent.right += frame.padding.right;
        extent.bottom += frame.padding.bottom;
    }
    if items.len() < ui.nodes[n as usize].children.len() {
        collect_candidates(ui, n, items, first_candidate, frame, border_box);
        ui.hide_children(n, SizingMode::InherentSize);
    }
    let mut output = LayoutOutput {
        scrollable_overflow_rect: extent,
        baseline: first.map(|p| p.y + p.baseline.unwrap_or(p.height)),
        candidates: (ui.layout_scratch.candidates.len() - first_candidate) as u32,
        ..LayoutOutput::from_outer_size(border_box)
    };
    let area = PlacingArea {
        size: border_box - frame.border.sum_axes(),
        offset: Point { x: frame.border.left, y: frame.border.top },
    };
    finish_container(ui, n, &mut output, area);
    output
}

/// Puts the boxes out of the flow in the order of the children. Those below the items lie in the scratch from `first` on.
/// The absolute and fixed children come between them.
fn collect_candidates(ui: &mut Ui, n: u32, items: &[Item], first: usize, frame: &Frame, border_box: Size<f32>) {
    let across = Line { start: frame.inset.left, end: border_box.width - frame.inset.right };
    let down = Line { start: frame.inset.top, end: border_box.height - frame.inset.bottom };
    let end = ui.layout_scratch.candidates.len();
    let mut from = first;
    let mut next = items.iter().peekable();
    for at in 0..ui.nodes[n as usize].children.len() {
        let child = ui.nodes[n as usize].children[at];
        if let Some(item) = next.next_if(|item| item.node == child) {
            let count = item.candidates as usize;
            ui.layout_scratch.candidates.extend_from_within(from..from + count);
            from += count;
            continue;
        }
        let style = &ui.nodes[child as usize].style;
        if style.display == Display::None {
            continue;
        }
        let align = |own: Option<AlignItems>, default: AlignItems, horizontal| {
            own.unwrap_or(default).resolve_self_relative(Direction::Ltr, Direction::Ltr, horizontal)
        };
        let place = Point {
            x: StaticPosition::from_alignment(align(style.justify_self, frame.items.0, true), across, false),
            y: StaticPosition::from_alignment(align(style.align_self, frame.items.1, false), down, false),
        };
        let candidate = Candidate { node: ui.id(child), position: style.position, place };
        ui.layout_scratch.candidates.push(candidate);
    }
    let len = ui.layout_scratch.candidates.len();
    ui.layout_scratch.candidates.copy_within(end..len, first);
    ui.layout_scratch.candidates.cut(first + len - end);
}

/// What the style of a child says about its place in an area.
struct Setting {
    fit: Fit,
    /// How the child sits along a row and along a column.
    justify: AlignItems,
    align: AlignItems,
    /// The margins, `None` for auto.
    margin: Rect<Option<f32>>,
    /// The room of the area without the margins.
    free: Size<f32>,
    /// The size to lay the child out at, where it is known.
    sized: Size<Option<f32>>,
    /// The insets: they move a child that is relative.
    inset: Rect<Option<f32>>,
    relative: bool,
    overflow: Point<Overflow>,
}

impl Setting {
    fn new(style: &Style, room: Size<f32>, items: (AlignItems, AlignItems)) -> Setting {
        let fit = Fit::new(style, room.map(Some));
        let ltr = Direction::Ltr;
        let own_or = |align: AlignItems, own: bool| match (align.keyword, own) {
            (AlignItemsKeyword::Normal, true) => AlignItems::START,
            (AlignItemsKeyword::Normal, false) => AlignItems::STRETCH,
            _ => align,
        };
        let justify = own_or(
            style.justify_self.unwrap_or(items.0).resolve_self_relative(ltr, ltr, true),
            fit.size.width.is_some(),
        );
        let align = own_or(
            style.align_self.unwrap_or(items.1).resolve_self_relative(ltr, ltr, false),
            fit.size.height.is_some() || style.aspect_ratio.is_some(),
        );
        let margin = style.margin.map(|m| m.resolve(room.width));
        let free = Size {
            width: (room.width - margin.left.unwrap_or(0.) - margin.right.unwrap_or(0.)).max(0.),
            height: (room.height - margin.top.unwrap_or(0.) - margin.bottom.unwrap_or(0.)).max(0.),
        };
        let stretch = Size {
            width: justify.keyword == AlignItemsKeyword::Stretch,
            height: align.keyword == AlignItemsKeyword::Stretch,
        };
        let sized = fit.sized(free.map(Some), stretch, auto_margins(style));
        let inset = Rect {
            left: style.inset.left.resolve(room.width),
            right: style.inset.right.resolve(room.width),
            top: style.inset.top.resolve(room.height),
            bottom: style.inset.bottom.resolve(room.height),
        };
        Setting {
            fit,
            justify,
            align,
            margin,
            free,
            sized,
            inset,
            relative: style.position == Position::Relative,
            overflow: style.overflow,
        }
    }
}

/// Lays out one child in its area: it is sized, aligned in the area and moved by its insets.
fn place_child(ui: &mut Ui, item: &mut Item, area: Area, frame: &Frame) -> Placed {
    let room = Size { width: area.w, height: area.h };
    let set = Setting::new(&ui.nodes[item.node as usize].style, room, frame.items);
    let input = LayoutInput {
        known_dimensions: set.sized,
        parent_size: room.map(Some),
        available_space: set.free.map(AvailableSpace::Definite),
        ..LayoutInput::unsized_layout(SizingMode::InherentSize)
    };
    let output = ui.layout_child(item.node, &input);
    let size = set.sized.unwrap_or(output.size).maybe_clamp(set.fit.min, set.fit.max);
    let x = align_in(area.x, area.w, set.justify, size.width, set.margin.left, set.margin.right);
    let y = align_in(area.y, area.h, set.align, size.height, set.margin.top, set.margin.bottom);
    let shift =
        |start: Option<f32>, end: Option<f32>| if set.relative { start.or(end.map(|e| -e)).unwrap_or(0.) } else { 0. };
    let location =
        Point { x: x + shift(set.inset.left, set.inset.right), y: y + shift(set.inset.top, set.inset.bottom) };
    let rect = output.scrollable_overflow_rect;
    let layout = Layout {
        location,
        size,
        scrollable_overflow_rect: rect,
        scrollbar_size: Size::ZERO,
        border: set.fit.border,
        padding: set.fit.padding,
    };
    ui.set_layout(item.node, &layout);
    item.candidates = output.candidates;
    let from = ui.layout_scratch.candidates.len() - output.candidates as usize;
    ui.layout_scratch.candidates[from..].iter_mut().for_each(|c| c.translate(location));
    Placed {
        extent: extent_in_parent(
            Point { x: location.x - frame.border.left, y: location.y - frame.border.top },
            overflow_reaching_parent(set.overflow, false, size, rect),
            frame.scroll,
        ),
        y,
        height: size.height,
        baseline: if set.overflow.y.is_scroll_container() {
            // `clamp` keeps a baseline that is NaN, where `child_baseline` makes a number of it.
            Some(output.baseline.unwrap_or(size.height).clamp(0., size.height.max(0.)))
        } else {
            output.baseline
        },
    }
}

/// Where a child of `size` sits in the area that starts at `at` and is `room` wide, along an axis.
/// Auto margins take the room that is left, and win over the alignment.
fn align_in(at: f32, room: f32, align: AlignItems, size: f32, start: Option<f32>, end: Option<f32>) -> f32 {
    let fixed = (start.unwrap_or(0.), end.unwrap_or(0.));
    let free = (room - size - fixed.0 - fixed.1).max(0.);
    let autos = usize::from(start.is_none()) + usize::from(end.is_none());
    let share = if autos > 0 { free / autos as f32 } else { 0. };
    let margin = (start.unwrap_or(share), end.unwrap_or(share));
    let overflows = size + fixed.0 + fixed.1 > room;
    let keyword =
        if align.safety == AlignmentSafety::Safe && overflows { AlignItemsKeyword::Start } else { align.keyword };
    let offset = match keyword {
        _ if autos > 0 => margin.0,
        AlignItemsKeyword::End | AlignItemsKeyword::FlexEnd => room - size - margin.1,
        AlignItemsKeyword::Center => (room - size + margin.0 - margin.1) / 2.,
        _ => margin.0,
    };
    at + offset
}
