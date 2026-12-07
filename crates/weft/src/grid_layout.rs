//! Layout of a grid container: its size, and the box of each child in its cell.
//! The tracks are sized in `grid_tracks.rs`, what a child asks of them in `grid_item.rs`.

use std::ops::Range;

use taffy::prelude::{AvailableSpace, NodeId as TaffyId};
use taffy::style::{
    AlignContent, AlignContentKeyword, AlignItems, AlignItemsKeyword, AlignmentSafety, BoxSizing, Direction, Overflow,
    Position,
};
use taffy::{
    AxisStaticPosition, Baselines, Layout, LayoutInput, LayoutOutput, LayoutPartialTree, Line, MaybeMath, MaybeResolve,
    OofCandidate, OofCandidates, OofPositioningArea, Point, Rect, RequestedAxis, ResolveOrZero, RunMode, Size,
    SizingMode, Style,
};

use crate::grid::{Span, Track, place};
use crate::grid_item::{Asker, Estimate, Fit, Item, auto_margins, lanes_of, zero};
use crate::grid_tracks::{Lane, Room, size_axis, sum};
use crate::layout::{ix, taffy_id};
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
        let padding = style.padding.resolve_or_zero(parent.width, zero);
        let border = style.border.resolve_or_zero(parent.width, zero);
        let inset = padding + border;
        let inset_sum = inset.sum_axes();
        let adjust = if style.box_sizing == BoxSizing::ContentBox { inset_sum } else { Size::ZERO };
        let ratio = style.aspect_ratio;
        let min = style.min_size.maybe_resolve(parent, zero).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        let max = style.max_size.maybe_resolve(parent, zero).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        let own = if inputs.sizing_mode == SizingMode::InherentSize {
            style.size.maybe_resolve(parent, zero).maybe_apply_aspect_ratio(ratio).maybe_add(adjust)
        } else {
            Size::NONE
        };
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
            scroll: matches!(style.overflow.x, Overflow::Hidden | Overflow::Scroll)
                || matches!(style.overflow.y, Overflow::Hidden | Overflow::Scroll),
            gap: Size {
                width: style.gap.width.resolve_or_zero(inner.width, zero),
                height: style.gap.height.resolve_or_zero(inner.height, zero),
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
struct Tracks {
    cols: Vec<Lane>,
    rows: Vec<Lane>,
}

impl Tracks {
    /// The size of the tracks with the gaps between them.
    fn total(&self) -> Size<f32> {
        Size { width: sum(&self.cols, |l| l.base), height: sum(&self.rows, |l| l.base) }
    }
}

/// Lays out the grid container `id`. In a placing run the children get their boxes.
pub(crate) fn compute_grid(ui: &mut Ui, id: TaffyId, inputs: LayoutInput) -> LayoutOutput {
    let n = ix(id);
    let mut frame = Frame::new(&ui.nodes[n].style, &inputs);
    let measuring = inputs.run_mode == RunMode::ComputeSize;
    match (frame.outer.width, frame.outer.height) {
        (Some(width), Some(height)) if measuring => return LayoutOutput::from_outer_size(Size { width, height }),
        (Some(width), None) if measuring && inputs.axis == RequestedAxis::Horizontal => {
            return LayoutOutput::from_outer_size(Size { width, height: 0. });
        }
        _ => {}
    }
    let (mut items, mut tracks) = place_children(ui, n, frame.gap);
    size(ui, &mut items, &mut tracks, &frame, true, Estimate::Fixed);
    let columns = tracks.total().width;
    frame.inner.width = frame.inner.width.or(Some(columns));
    if measuring && inputs.axis == RequestedAxis::Horizontal {
        return LayoutOutput::from_outer_size(Size {
            width: frame.box_for(Size { width: columns, height: 0. }).width,
            height: 0.,
        });
    }
    size(ui, &mut items, &mut tracks, &frame, false, Estimate::Base);
    let mut border_box = frame.box_for(tracks.total());
    if measuring {
        return LayoutOutput::from_outer_size(border_box);
    }
    frame.inner = frame.inside(border_box);
    if rerun(ui, &mut items, &mut tracks, &frame) {
        border_box = frame.box_for(tracks.total());
    }
    finish(ui, n, &mut items, &tracks, &frame, border_box)
}

/// The children that take a cell, with the cell each one gets, and the tracks of the grid.
/// The tracks are those of the template, then auto ones as far as the children reach.
fn place_children(ui: &Ui, n: usize, gap: Size<f32>) -> (Vec<Item>, Tracks) {
    let node = &ui.nodes[n];
    let grid = node.grid.as_deref().expect("a grid container has tracks");
    let kids: Vec<u32> = node.children.iter().copied().filter(|&c| in_flow(ui, c)).collect();
    let spans: Vec<Span> = kids.iter().map(|&c| span_of(ui, c)).collect();
    let ncols = grid.columns.len().max(1);
    let (cells, used) = place(&spans, ncols);
    let lanes = |template: &[Track], count: usize, gap: f32| {
        let tracks = (0..count).flat_map(|i| {
            [
                Lane::new(template.get(i).copied().unwrap_or(Track::Auto)),
                Lane::gap(if i + 1 < count { gap } else { 0. }),
            ]
        });
        std::iter::once(Lane::gap(0.)).chain(tracks).collect()
    };
    let tracks = Tracks {
        cols: lanes(&grid.columns, ncols, gap.width),
        rows: lanes(&grid.rows, used.max(grid.rows.len()).max(1), gap.height),
    };
    (kids.into_iter().zip(cells).map(|(node, cell)| Item::new(node, cell)).collect(), tracks)
}

/// Whether a child takes a cell: it is shown and it is in the flow.
fn in_flow(ui: &Ui, child: u32) -> bool {
    let style = &ui.nodes[child as usize].style;
    style.display != taffy::Display::None && !matches!(style.position, Position::Absolute | Position::Fixed)
}

fn span_of(ui: &Ui, child: u32) -> Span {
    match ui.nodes[child as usize].grid.as_deref() {
        Some(g) => Span { cols: g.col_span as usize, rows: g.row_span as usize, start: g.col_start as usize },
        None => Span { cols: 1, rows: 1, start: 0 },
    }
}

/// Sizes the tracks of one axis to the children.
fn size(ui: &mut Ui, items: &mut [Item], tracks: &mut Tracks, frame: &Frame, horizontal: bool, estimate: Estimate) {
    let spans: Vec<Range<usize>> = items.iter().map(|i| lanes_of(&i.cell, horizontal)).collect();
    let pick = |s: Size<Option<f32>>| if horizontal { s.width } else { s.height };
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
    size_axis(mine, &spans, &room, &mut ask);
}

/// Sizes the tracks again once the container has its box: the columns when a child
/// asks another min-content width than before, then the rows when a child asks another
/// height. Returns whether the columns were sized again.
fn rerun(ui: &mut Ui, items: &mut [Item], tracks: &mut Tracks, frame: &Frame) -> bool {
    let mut ask =
        Asker { ui, items, horizontal: true, other: &tracks.rows, estimate: Estimate::Base, items_align: frame.items };
    if !ask.min_content_changed(&tracks.cols) {
        return false;
    }
    size(ui, items, tracks, frame, true, Estimate::Base);
    let mut ask =
        Asker { ui, items, horizontal: false, other: &tracks.cols, estimate: Estimate::Base, items_align: frame.items };
    if ask.min_content_changed(&tracks.rows) {
        size(ui, items, tracks, frame, false, Estimate::Base);
    }
    true
}

/// Where each lane starts on one axis: the content start, the room the alignment puts before the
/// first track, then the sizes of the lanes before it, and the room it puts between two tracks.
/// Kept in double precision, so that the size of an area is the sum of its lanes and no less.
fn offsets(lanes: &[Lane], origin: f32, pack: Pack, room: f32) -> Vec<f64> {
    let tracks = lanes.len() / 2;
    let free = room - sum(lanes, |l| l.base);
    let (lead, between) = pack.split(free, tracks);
    let mut at = f64::from(origin) + lead;
    let last = lanes.len() - 1;
    lanes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let here = at;
            at += f64::from(l.base);
            if i > 0 && i < last && i % 2 == 0 {
                at += between;
            }
            here
        })
        .collect()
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

/// Places the children in their cells and lays out the other children. The tracks have their final sizes.
fn finish(
    ui: &mut Ui,
    n: usize,
    items: &mut [Item],
    tracks: &Tracks,
    frame: &Frame,
    border_box: Size<f32>,
) -> LayoutOutput {
    let room = frame.inside(border_box).map(|s| s.unwrap_or(0.));
    let (xs, ys) = (
        offsets(&tracks.cols, frame.inset.left, frame.content.0, room.width),
        offsets(&tracks.rows, frame.inset.top, frame.content.1, room.height),
    );
    let mut extent = Rect { left: 0., top: 0., right: xs[xs.len() - 1] as f32, bottom: ys[ys.len() - 1] as f32 };
    let mut first = None;
    for (order, item) in items.iter_mut().enumerate() {
        let (cols, rows) = (lanes_of(&item.cell, true), lanes_of(&item.cell, false));
        let area = Area::new(&xs, &ys, &cols, &rows);
        let placed = place_child(ui, item, order as u32, area, frame);
        extent = extent.union(placed.extent);
        first.get_or_insert(placed);
    }
    if frame.scroll {
        extent.right += frame.padding.right;
        extent.bottom += frame.padding.bottom;
    }
    let baseline = first.map(|p| p.y + p.baseline.unwrap_or(p.height));
    let mut output = LayoutOutput::from_sizes_and_baselines(border_box, extent, Baselines::from_first(baseline));
    out_of_flow(ui, n, items, frame, border_box, &mut output);
    output
}

/// Lays out the hidden children, and hands the absolute and fixed children on as candidates,
/// with what the children hand up, in the order of the children.
fn out_of_flow(
    ui: &mut Ui,
    n: usize,
    items: &mut [Item],
    frame: &Frame,
    border_box: Size<f32>,
    output: &mut LayoutOutput,
) {
    let content = Rect {
        left: frame.inset.left,
        right: border_box.width - frame.inset.right,
        top: frame.inset.top,
        bottom: border_box.height - frame.inset.bottom,
    };
    let mut candidates = OofCandidates::new();
    let mut order = items.len() as u32;
    let mut next = items.iter_mut().peekable();
    for at in 0..ui.nodes[n].children.len() {
        let child = ui.nodes[n].children[at];
        if let Some(item) = next.next_if(|item| item.node == child) {
            candidates.append(&mut item.oof);
            continue;
        }
        let id = taffy_id(&ui.nodes, child);
        let style = &ui.nodes[child as usize].style;
        if style.display == taffy::Display::None {
            LayoutPartialTree::set_unrounded_layout(ui, id, &Layout::with_order(order));
            LayoutPartialTree::compute_child_layout(ui, id, hidden_input());
        } else {
            let justify =
                style.justify_self.unwrap_or(frame.items.0).resolve_self_relative(Direction::Ltr, Direction::Ltr, true);
            let align =
                style.align_self.unwrap_or(frame.items.1).resolve_self_relative(Direction::Ltr, Direction::Ltr, false);
            candidates.push(OofCandidate {
                node: id,
                order,
                position: style.position,
                static_position: Point {
                    x: AxisStaticPosition::from_alignment(
                        justify,
                        Line { start: content.left, end: content.right },
                        false,
                    ),
                    y: AxisStaticPosition::from_alignment(
                        align,
                        Line { start: content.top, end: content.bottom },
                        false,
                    ),
                },
            });
        }
        order += 1;
    }
    output.oof_candidates = candidates;
    output.oof_positioning_area = Some(OofPositioningArea {
        size: border_box - frame.border.sum_axes(),
        offset: Point { x: frame.border.left, y: frame.border.top },
    });
}

fn hidden_input() -> LayoutInput {
    LayoutInput {
        run_mode: RunMode::PerformLayout,
        sizing_mode: SizingMode::InherentSize,
        axis: RequestedAxis::Both,
        known_dimensions: Size::NONE,
        known_dimensions_are_definite: Size { width: true, height: true },
        parent_size: Size::NONE,
        available_space: Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent },
        vertical_margins_are_collapsible: Line::FALSE,
    }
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
        let margin = style.margin.map(|m| m.resolve_to_option(room.width, zero));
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
            left: style.inset.left.resolve_to_option(room.width, zero),
            right: style.inset.right.resolve_to_option(room.width, zero),
            top: style.inset.top.resolve_to_option(room.height, zero),
            bottom: style.inset.bottom.resolve_to_option(room.height, zero),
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
fn place_child(ui: &mut Ui, item: &mut Item, order: u32, area: Area, frame: &Frame) -> Placed {
    let room = Size { width: area.w, height: area.h };
    let set = Setting::new(&ui.nodes[item.node as usize].style, room, frame.items);
    let id = taffy_id(&ui.nodes, item.node);
    let input = LayoutInput {
        run_mode: RunMode::PerformLayout,
        sizing_mode: SizingMode::InherentSize,
        axis: RequestedAxis::Both,
        known_dimensions: set.sized,
        known_dimensions_are_definite: Size { width: true, height: true },
        parent_size: room.map(Some),
        available_space: set.free.map(AvailableSpace::Definite),
        vertical_margins_are_collapsible: Line::FALSE,
    };
    let mut output = LayoutPartialTree::compute_child_layout(ui, id, input);
    let size = set.sized.unwrap_or(output.size).maybe_clamp(set.fit.min, set.fit.max);
    let (x, margin_x) = align_in(area.x, area.w, set.justify, size.width, set.margin.left, set.margin.right);
    let (y, margin_y) = align_in(area.y, area.h, set.align, size.height, set.margin.top, set.margin.bottom);
    let shift =
        |start: Option<f32>, end: Option<f32>| if set.relative { start.or(end.map(|e| -e)).unwrap_or(0.) } else { 0. };
    let location =
        Point { x: x + shift(set.inset.left, set.inset.right), y: y + shift(set.inset.top, set.inset.bottom) };
    let mut layout = Layout::with_order(order);
    layout.location = location;
    layout.size = size;
    layout.scrollable_overflow_rect = output.scrollable_overflow_rect;
    layout.padding = set.fit.padding;
    layout.border = set.fit.border;
    layout.margin = Rect { left: margin_x.0, right: margin_x.1, top: margin_y.0, bottom: margin_y.1 };
    LayoutPartialTree::set_unrounded_layout(ui, id, &layout);
    item.oof = output.oof_candidates.take();
    item.oof.translate(location);
    let first = output.baselines.first;
    let scrolls = matches!(set.overflow.y, Overflow::Hidden | Overflow::Scroll);
    Placed {
        extent: extent_of(
            Point { x: location.x - frame.border.left, y: location.y - frame.border.top },
            size,
            output.scrollable_overflow_rect,
            set.overflow,
            frame.scroll,
        ),
        y,
        height: size.height,
        baseline: if scrolls { Some(first.unwrap_or(size.height).clamp(0., size.height.max(0.))) } else { first },
    }
}

/// Where a child of `size` sits in the area that starts at `at` and is `room` wide, along an axis, and its margins there.
/// Auto margins take the room that is left, and win over the alignment.
fn align_in(
    at: f32,
    room: f32,
    align: AlignItems,
    size: f32,
    start: Option<f32>,
    end: Option<f32>,
) -> (f32, (f32, f32)) {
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
    (at + offset, margin)
}

/// The part of the content extent of a container that a child covers, from `at`, the
/// corner of its box inside the border of the container. A child that clips covers
/// its own box, the others also what spills out of them.
fn extent_of(
    at: Point<f32>,
    size: Size<f32>,
    spill: Rect<f32>,
    overflow: Point<Overflow>,
    parent_scrolls: bool,
) -> Rect<f32> {
    let clips = matches!(overflow.x, Overflow::Hidden | Overflow::Scroll)
        || matches!(overflow.y, Overflow::Hidden | Overflow::Scroll);
    let spills = Point { x: !clips && overflow.x == Overflow::Visible, y: !clips && overflow.y == Overflow::Visible };
    let end = Size {
        width: if spills.x { size.width.max(spill.right) } else { size.width },
        height: if spills.y { size.height.max(spill.bottom) } else { size.height },
    };
    if end.width <= 0. || end.height <= 0. {
        return Rect::ZERO;
    }
    let start =
        Point { x: if spills.x { spill.left.min(0.) } else { 0. }, y: if spills.y { spill.top.min(0.) } else { 0. } };
    let covered =
        Rect { left: at.x + start.x, right: at.x + end.width, top: at.y + start.y, bottom: at.y + end.height };
    if parent_scrolls && (covered.right <= 0. || covered.bottom <= 0.) { Rect::ZERO } else { covered }
}
