//! Layout of a block: its children one under the other, with the margins between them collapsed.
//! Follows `compute/block.rs` of Taffy; see NOTICE.
//!
//! As in the flex layout, the items of a block lie on a stack of the [scratch](crate::layout_scratch).

use std::ops::Range;

use crate::absolute_layout::finish_container;
use crate::layout_math::{
    Keyword, Maybe, Resolve, Sizes, alignment_fallback, alignment_offset, child_baseline, overflow_contribution,
};
use crate::layout_types::{
    AvailableSpace, Candidate, Layout, LayoutInput, LayoutOutput, Line, MarginSet, PlacingArea, RequestedAxis, RunMode,
    SizingMode, StaticEdge, StaticPosition,
};
use crate::style::{
    AlignContentKeyword, AlignItems, AlignItemsKeyword, AlignmentSafety, Dimension, Direction, Display, Point,
    Position, Rect, Size, Style, TextAlign,
};
use crate::tree::Ui;

/// A child of a block.
#[derive(Clone, Copy)]
pub(crate) struct BlockItem {
    node: u32,
    out_of_flow: bool,
    /// The margins of the child may collapse with those of its own children.
    shares_flow: bool,
    sizes: Sizes,
    padding: Rect<f32>,
    border: Rect<f32>,
    /// The box of the child once it is laid out. Of a child out of the flow, only the top of its static place.
    location: Point<f32>,
    size: Size<f32>,
    scrollable_overflow_rect: Rect<f32>,
    /// How many boxes out of the flow the child handed up, or 1 for a child that is out of the flow itself.
    candidates: u32,
}

impl BlockItem {
    fn new(style: &Style, node: u32, parent: Size<Option<f32>>) -> Self {
        let padding = style.padding.resolve_or_zero(parent.width);
        let border = style.border.resolve_or_zero(parent.width);
        let out_of_flow = style.position.is_out_of_flow();
        Self {
            node,
            out_of_flow,
            shares_flow: style.display == Display::Block
                && !style.item_is_table
                && !out_of_flow
                && !stands_apart(style),
            sizes: Sizes::new(style, parent, (padding + border).sum_axes()),
            padding,
            border,
            location: Point::ZERO,
            size: Size::ZERO,
            scrollable_overflow_rect: Rect::ZERO,
            candidates: 0,
        }
    }

    /// How the margins of the item collapse. It is part of each question, and the cache keeps the answers of one kind only.
    fn margins(&self) -> Line<bool> {
        Line::all(self.shares_flow)
    }
}

/// Whether the margins inside a box stay apart from those outside for a reason other than its border and padding.
fn stands_apart(style: &Style) -> bool {
    style.is_scroll_container()
        || style.align_content.keyword != AlignContentKeyword::Normal
        || style.contain.contains_scrollable_overflow()
}

/// What a block makes of its style and of the question it is asked.
struct Block {
    rtl: bool,
    scrolls: bool,
    text_align: TextAlign,
    justify_items: AlignItems,
    /// The width of the box.
    width: f32,
    padding: Rect<f32>,
    border: Rect<f32>,
    gutter: Rect<f32>,
    /// The padding, the border and the room for scroll bars.
    inset: Rect<f32>,
    /// The size the percents of the children are of.
    inner: Size<Option<f32>>,
    /// Whether a margin of a child can reach the edge of the box.
    touches: Line<bool>,
    /// Whether the margins of the children collapse with those of the box.
    collapses: Line<bool>,
}

/// What the children of a block leave for the block.
struct Flow {
    overflow: Rect<f32>,
    /// The height of the box around the children.
    height: f32,
    /// The margins that collapse with the top and the bottom one of the box.
    top: MarginSet,
    bottom: MarginSet,
    baseline: Option<f32>,
}

/// Lays out the block `n`. In a placing run the children get their boxes.
pub(crate) fn compute_block(ui: &mut Ui, n: u32, input: &LayoutInput) -> LayoutOutput {
    let style = &ui.nodes[n as usize].style;
    let parent = input.parent_size;
    let padding = style.padding.resolve_or_zero(parent.width);
    let border = style.border.resolve_or_zero(parent.width);
    let edges = (padding + border).sum_axes();
    let sizes = Sizes::new(style, parent, edges);
    let own = if input.sizing_mode == SizingMode::InherentSize {
        sizes.size.maybe_clamp(sizes.min, sizes.max)
    } else {
        Size::NONE
    };
    let known = input.known_dimensions.or(sizes.pinned()).or(own).maybe_max(edges);
    let measuring = input.run_mode == RunMode::ComputeSize;
    let width_only = input.axis == RequestedAxis::Horizontal;
    match (known.width, known.height) {
        (Some(width), Some(height)) if measuring => return LayoutOutput::from_outer_size(Size { width, height }),
        (Some(width), None) if measuring && width_only => {
            return LayoutOutput::from_outer_size(Size { width, height: 0. });
        }
        _ => {}
    }
    let suppresses_baseline = style.contain.suppresses_baseline();

    let gutter = style.scrollbar_gutter();
    let sides = if style.direction.is_rtl() { (gutter.width, 0.) } else { (0., gutter.width) };
    let gutter = Rect { left: sides.0, right: sides.1, top: 0., bottom: gutter.height };
    let inset = padding + border + gutter;
    // The aspect ratio gives the side that is not known, kept between the limits.
    let known = known.or(known.maybe_apply_aspect_ratio(style.aspect_ratio).maybe_clamp(sizes.min, sizes.max));
    let definite =
        Size { width: known.width, height: known.height.filter(|_| input.known_dimensions_are_definite.height) };
    let apart = stands_apart(style) || style.position.is_out_of_flow();
    let collapsible = input.vertical_margins_are_collapsible;
    let touches = Line {
        start: collapsible.start && !apart && padding.top == 0. && border.top == 0.,
        end: collapsible.end && !apart && padding.bottom == 0. && border.bottom == 0.,
    };
    let block = Block {
        rtl: style.direction.is_rtl(),
        scrolls: style.is_scroll_container(),
        text_align: style.text_align,
        justify_items: style.justify_items,
        width: 0.,
        padding,
        border,
        gutter,
        inset,
        inner: definite.maybe_sub(inset.sum_axes()),
        touches,
        collapses: Line { end: touches.end && sizes.size.height.is_none(), ..touches },
    };
    let input = &LayoutInput { known_dimensions: known, ..*input };
    let first = ui.layout_scratch.block_items.len();
    let mut output = block.lay_out(ui, n, input, &sizes, definite.height);
    ui.layout_scratch.block_items.cut(first);
    if suppresses_baseline {
        output.baseline = None;
    }
    output
}

impl Block {
    fn lay_out(
        mut self,
        ui: &mut Ui,
        n: u32,
        input: &LayoutInput,
        sizes: &Sizes,
        definite_height: Option<f32>,
    ) -> LayoutOutput {
        let (known, parent) = (input.known_dimensions, input.parent_size);
        let edges = (self.padding + self.border).sum_axes();
        let first = ui.layout_scratch.block_items.len();
        let all_shown = self.push_items(ui, n);
        let items = first..ui.layout_scratch.block_items.len();

        self.width = known.width.unwrap_or_else(|| {
            let inset = self.inset.horizontal_axis_sum();
            let room = input.available_space.width.maybe_sub(inset);
            let width = content_width(ui, items.clone(), room) + inset;
            width.maybe_clamp(sizes.min.width, sizes.max.width).max(edges.width)
        });
        let measuring = input.run_mode == RunMode::ComputeSize;
        match known.height {
            Some(height) if measuring => return LayoutOutput::from_outer_size(Size { width: self.width, height }),
            None if measuring && input.axis == RequestedAxis::Horizontal => {
                return LayoutOutput::from_outer_size(Size { width: self.width, height: 0. });
            }
            _ => {}
        }

        // The sides of the box are percents of the width of the parent. Where that is not known, they were 0 so far.
        let own = &ui.nodes[n as usize].style;
        let percent_height = definite_height.or(if input.sizing_mode == SizingMode::InherentSize {
            sizes.size.height.maybe_max(sizes.min.height)
        } else {
            None
        });
        if parent.width.is_none() {
            self.padding = own.padding.resolve_or_zero(self.width);
            self.border = own.border.resolve_or_zero(self.width);
            self.inset = self.padding + self.border + self.gutter;
        }
        let align_content = own.align_content;
        let margins = (own.margin.top.resolve_or_zero(parent.width), own.margin.bottom.resolve_or_zero(parent.width));

        let room = Room {
            width: (self.width - self.inset.horizontal_axis_sum()).max(0.),
            height: percent_height.maybe_sub(self.inset.vertical_axis_sum()),
        };
        let mut flow = self.flow(ui, input.run_mode, items.clone(), room);
        let height =
            known.height.unwrap_or(flow.height.maybe_clamp(sizes.min.height, sizes.max.height)).max(edges.height);
        let size = Size { width: self.width, height };
        if align_content.keyword != AlignContentKeyword::Normal {
            let inset = self.inset.vertical_axis_sum();
            let free = (height - inset) - (flow.height - inset);
            let keyword = alignment_fallback(free, 1, align_content);
            let offset = alignment_offset(free, 1, 0., keyword, false, true);
            self.shift(ui, items.clone(), offset, &mut flow);
        }

        // A box as high as its least height keeps the bottom margin of its last child inside.
        let held = sizes.min.height.is_some_and(|min| min > 0. && min >= height);
        let mut output = LayoutOutput {
            baseline: flow.baseline,
            top_margin: if self.collapses.start { flow.top } else { MarginSet::from_margin(margins.0) },
            bottom_margin: if self.collapses.end && !held { flow.bottom } else { MarginSet::from_margin(margins.1) },
            ..LayoutOutput::from_outer_size(size)
        };
        if measuring {
            return output;
        }

        self.commit(ui, items.clone());
        output.candidates = self.place_statically(ui, items);
        // The padding after the content can be scrolled to, so it counts as overflow of a box that scrolls.
        if self.scrolls {
            flow.overflow.right += if self.rtl { self.padding.left } else { self.padding.right };
            flow.overflow.bottom += self.padding.bottom;
        }
        output.scrollable_overflow_rect = flow.overflow;
        if !all_shown {
            ui.hide_children(n, SizingMode::InherentSize);
        }
        let inset = self.border + self.gutter;
        let area = PlacingArea { size: size - inset.sum_axes(), offset: Point { x: inset.left, y: inset.top } };
        finish_container(ui, n, &mut output, area);
        output
    }

    /// Pushes an item for each child that is shown. Returns whether that is every child.
    fn push_items(&self, ui: &mut Ui, n: u32) -> bool {
        let Ui { nodes, layout_scratch: scratch, .. } = ui;
        let children = &nodes[n as usize].children;
        let first = scratch.block_items.len();
        scratch.block_items.reserve(children.len());
        for &child in children {
            let style = &nodes[child as usize].style;
            if style.display != Display::None {
                scratch.block_items.push(BlockItem::new(style, child, self.inner));
            }
        }
        scratch.block_items.len() - first == children.len()
    }

    /// Where a box starts, counted from the corner the box scrolls from.
    fn place_from_start(&self, location: Point<f32>, size: Size<f32>) -> Point<f32> {
        let x = if self.rtl {
            self.width - (location.x + size.width) - self.border.right
        } else {
            location.x - self.border.left
        };
        Point { x, y: location.y - self.border.top }
    }

    /// What a laid out child adds to the scrollable overflow.
    fn overflow_of(&self, ui: &Ui, item: &BlockItem) -> Rect<f32> {
        overflow_contribution(
            &ui.nodes[item.node as usize].style,
            self.place_from_start(item.location, item.size),
            item.size,
            item.scrollable_overflow_rect,
            self.scrolls,
        )
    }

    /// Moves the children down by `offset`, as `align-content` says.
    fn shift(&self, ui: &mut Ui, items: Range<usize>, offset: f32, flow: &mut Flow) {
        flow.baseline = flow.baseline.map(|baseline| baseline + offset);
        let mut overflow = None;
        for i in items {
            let item = &mut ui.layout_scratch.block_items[i];
            item.location.y += offset;
            if !item.out_of_flow {
                let item = *item;
                overflow = Some(overflow.unwrap_or(Rect::ZERO).union(self.overflow_of(ui, &item)));
            }
        }
        flow.overflow = overflow.unwrap_or(flow.overflow);
    }

    /// Gives the children in the flow their boxes.
    fn commit(&self, ui: &mut Ui, items: Range<usize>) {
        for i in items {
            let item = &ui.layout_scratch.block_items[i];
            if item.out_of_flow {
                continue;
            }
            let node = item.node;
            let layout = Layout {
                location: item.location,
                size: item.size,
                scrollable_overflow_rect: item.scrollable_overflow_rect,
                scrollbar_size: ui.nodes[node as usize].style.scrollbar_gutter(),
                border: item.border,
                padding: item.padding,
            };
            ui.set_layout(node, &layout);
        }
    }

    /// Finishes the candidates the children left on the scratch, now that the children have their places.
    /// Returns how many there are.
    fn place_statically(&self, ui: &mut Ui, items: Range<usize>) -> u32 {
        let Ui { nodes, layout_scratch: scratch, .. } = ui;
        let items = &scratch.block_items[items];
        let total: u32 = items.iter().map(|item| item.candidates).sum();
        let mut at = scratch.candidates.len() - total as usize;
        for item in items {
            let own = &mut scratch.candidates[at..at + item.candidates as usize];
            at += own.len();
            if !item.out_of_flow {
                own.iter_mut().for_each(|c| c.translate(item.location));
                continue;
            }
            let style = &nodes[item.node as usize].style;
            let across = Line { start: self.inset.left, end: self.width - self.inset.right };
            let justify = self.justify_item(style);
            let down = style.align_self.unwrap_or(AlignItems::NORMAL);
            let down = down.resolve_self_relative(style.direction, self.direction(), false);
            own[0].place = Point {
                x: StaticPosition::from_alignment(justify, across, self.rtl),
                y: StaticPosition::from_alignment(down, Line::all(item.location.y), false),
            };
        }
        total
    }

    /// Lays out the children one under the other in a content box of the size `room`.
    fn flow(&self, ui: &mut Ui, run_mode: RunMode, items: Range<usize>, room: Room) -> Flow {
        let mut overflow = Rect::ZERO;
        let mut baseline = None;
        // The bottom of the content so far, without the margins that can still collapse with the next one.
        let mut bottom = self.inset.top;
        let mut static_top = self.inset.top;
        let mut first_margins = MarginSet::ZERO;
        let mut margins = MarginSet::ZERO;
        let mut at_start = true;
        for i in items {
            if ui.layout_scratch.block_items[i].out_of_flow {
                let item = &mut ui.layout_scratch.block_items[i];
                item.location.y = static_top;
                if run_mode == RunMode::PerformLayout {
                    item.candidates = 1;
                    let node = item.node;
                    self.push_candidate(ui, node);
                }
                continue;
            }
            let item = &ui.layout_scratch.block_items[i];
            let (node, question) = (item.node, item_question(item, room));
            let style = &ui.nodes[node as usize].style;
            let margin = style.margin.map(|m| m.resolve(room.width));
            let moved = if style.position == Position::Relative { self.moved_by(style, room) } else { Point::ZERO };
            let justify = self.justify_item(style);
            let overflow_y = style.overflow.y;
            let stretch = (room.width - margin.map(|m| m.unwrap_or(0.)).horizontal_axis_sum()).max(0.);

            let input = LayoutInput {
                run_mode,
                axis: RequestedAxis::Both,
                known_dimensions: self.item_size(ui, i, justify, room, stretch),
                available_space: Size { width: AvailableSpace::Definite(stretch), height: AvailableSpace::MaxContent },
                ..question
            };
            let output = ui.layout_child(node, &input);
            let size = output.size;
            let item = &mut ui.layout_scratch.block_items[i];
            item.size = size;
            item.scrollable_overflow_rect = output.scrollable_overflow_rect;
            item.candidates = output.candidates;

            let top_margins = output.top_margin.with_margin(margin.top.unwrap_or(0.));
            let bottom_margins = output.bottom_margin.with_margin(margin.bottom.unwrap_or(0.));
            // The first margins are the top margin of the box when they collapse with it, and take no space inside.
            let space = if at_start && self.collapses.start {
                0.
            } else if item.shares_flow {
                margins.with_set(top_margins).resolve()
            } else {
                margins.with_margin(margin.top.unwrap_or(0.)).resolve()
            };
            let x = self.place_across(item, margin, justify, moved.x, (room.width, stretch));
            let location = Point { x, y: bottom + space + moved.y };
            item.location = location;
            overflow = overflow.union(self.overflow_of(ui, &ui.layout_scratch.block_items[i]));
            if baseline.is_none() {
                let own = child_baseline(output.baseline, size.height, overflow_y);
                baseline = own.map(|own| location.y - moved.y + own);
            }

            let through = output.margins_can_collapse_through;
            if at_start {
                first_margins = first_margins.with_set(top_margins);
                if through {
                    first_margins = first_margins.with_set(bottom_margins);
                }
                at_start = through;
            }
            if through {
                margins = margins.with_set(top_margins).with_set(bottom_margins);
                static_top = bottom + size.height + space;
            } else {
                bottom = location.y - moved.y + size.height;
                margins = bottom_margins;
                static_top = bottom + margins.resolve();
            }
        }
        bottom += self.inset.bottom + if self.collapses.end { 0. } else { margins.resolve() };
        Flow { overflow, height: bottom.max(0.), top: first_margins, bottom: margins, baseline }
    }

    /// Notes a child that is out of the flow. Its static place is filled in when all the children have theirs.
    fn push_candidate(&self, ui: &mut Ui, n: u32) {
        let unplaced = StaticPosition::at(Line::all(0.), StaticEdge::Start);
        let (node, position) = (ui.id(n), ui.nodes[n as usize].style.position);
        ui.layout_scratch.candidates.push(Candidate { node, position, place: Point { x: unplaced, y: unplaced } });
    }

    fn direction(&self) -> Direction {
        if self.rtl { Direction::Rtl } else { Direction::Ltr }
    }

    /// How a child is aligned across the block.
    fn justify_item(&self, style: &Style) -> AlignItems {
        style.justify_self.unwrap_or(self.justify_items).resolve_self_relative(style.direction, self.direction(), true)
    }

    /// How far its inset moves a relative child.
    fn moved_by(&self, style: &Style, room: Room) -> Point<f32> {
        let inset = style.inset.resolve_insets(Size { width: Some(room.width), height: room.height });
        let back = |v: Option<f32>| v.map(|v| -v);
        let x = if self.rtl { back(inset.right).or(inset.left) } else { inset.left.or(back(inset.right)) };
        Point { x: x.unwrap_or(0.), y: inset.top.or(back(inset.bottom)).unwrap_or(0.) }
    }

    /// The size a child is laid out at, where it is known before. A width of `Auto` takes the free space, `stretch`.
    fn item_size(&self, ui: &mut Ui, i: usize, justify: AlignItems, room: Room, stretch: f32) -> Size<Option<f32>> {
        let item = &ui.layout_scratch.block_items[i];
        let style = &ui.nodes[item.node as usize].style;
        if (style.item_is_table || style.is_compressible_replaced()) && justify.keyword != AlignItemsKeyword::Stretch {
            return Size::NONE;
        }
        let height = item.sizes.size.height.or_else(|| {
            // A margin that can reach the edge of the block does not count.
            let height = room.height.filter(|_| style.size.height == Dimension::Stretch)?;
            let margin = style.margin.map(|m| m.resolve_or_zero(room.width));
            let height = if self.touches.start { height } else { height - margin.top };
            Some(if self.touches.end { height } else { height - margin.bottom })
        });
        let width =
            if aligns(justify) && style.size.width.is_auto() { Dimension::FitContent } else { style.size.width };
        let width = match (item.sizes.size.width, Keyword::new(width, Some(stretch), Some(room.width))) {
            (Some(width), _) | (None, Some(Keyword::Exact(width))) => width,
            (None, Some(Keyword::Measure(width))) => {
                let available_space = Size { width, height: AvailableSpace::MaxContent };
                let input = LayoutInput { available_space, ..item_question(item, room) };
                ui.layout_child(item.node, &input).size.width
            }
            (None, None) => stretch,
        };
        let sizes = &ui.layout_scratch.block_items[i].sizes;
        Size { width: Some(width), height }.maybe_clamp(sizes.min, sizes.max)
    }

    /// Where a child starts across the block. `room` is the width inside the inset, and what the margins leave of it.
    fn place_across(
        &self,
        item: &BlockItem,
        margin: Rect<Option<f32>>,
        justify: AlignItems,
        moved: f32,
        room: (f32, f32),
    ) -> f32 {
        let (room, stretch) = room;
        let width = item.size.width;
        let autos = usize::from(margin.left.is_none()) + usize::from(margin.right.is_none());
        let part = if autos > 0 { (stretch - width).max(0.) / autos as f32 } else { 0. };
        let (left, right) = (margin.left.unwrap_or(part), margin.right.unwrap_or(part));
        let free = room - (width + (left + right));
        if aligns(justify) && autos == 0 {
            use AlignItemsKeyword as K;
            let keep = justify.safety == AlignmentSafety::Safe && free < 0.;
            let offset = match if keep { K::Start } else { justify.keyword } {
                K::Center => free / 2.,
                K::End | K::FlexEnd | K::SelfEnd if !self.rtl => free,
                K::End | K::FlexEnd | K::SelfEnd => 0.,
                _ if self.rtl => free,
                _ => 0.,
            };
            return self.inset.left + left + moved + offset;
        }
        // The sums below are in the order Taffy has them: another order rounds to other places.
        let x = match (item.shares_flow, self.rtl) {
            (true, false) => self.inset.left + moved + left,
            (false, false) => self.inset.left + left + moved,
            (true, true) => self.width - self.inset.right - width - right + moved,
            (false, true) => self.inset.left + room - width - right + moved,
        };
        let has_space = width + (left + right) < room;
        if aligns(justify) || !has_space {
            return x;
        }
        match (self.text_align, self.rtl) {
            (TextAlign::LegacyLeft, true) => x - free,
            (TextAlign::LegacyRight, false) => x + free,
            (TextAlign::LegacyCenter, false) => x + free / 2.,
            (TextAlign::LegacyCenter, true) => x - free / 2.,
            _ => x,
        }
    }
}

/// Whether an alignment puts a child somewhere in its space, where the others let it fill the space.
fn aligns(justify: AlignItems) -> bool {
    !matches!(justify.keyword, AlignItemsKeyword::Normal | AlignItemsKeyword::Stretch)
}

/// The size inside the inset of a block. The height is known only when it is a given one.
#[derive(Clone, Copy)]
struct Room {
    width: f32,
    height: Option<f32>,
}

/// A question about the width of a child in a block with this room.
fn item_question(item: &BlockItem, room: Room) -> LayoutInput {
    LayoutInput {
        parent_size: Size { width: Some(room.width), height: room.height },
        vertical_margins_are_collapsible: item.margins(),
        ..LayoutInput::measure(SizingMode::InherentSize, RequestedAxis::Horizontal)
    }
}

/// The width of the widest child, for a block whose width is that of its content.
fn content_width(ui: &mut Ui, items: Range<usize>, room: AvailableSpace) -> f32 {
    let mut widest = 0f32;
    for i in items {
        let item = &ui.layout_scratch.block_items[i];
        if item.out_of_flow {
            continue;
        }
        let style = &ui.nodes[item.node as usize].style;
        let edges = (item.padding + item.border).horizontal_axis_sum();
        let margins = style.margin.resolve_or_zero(room.into_option()).horizontal_axis_sum();
        let known = item.sizes.size.maybe_clamp(item.sizes.min, item.sizes.max);
        let width = match known.width {
            Some(width) => width,
            None => {
                let width = match Keyword::new(style.size.width, None, None) {
                    Some(Keyword::Measure(room)) => room,
                    _ => room.maybe_sub(margins),
                };
                let input = LayoutInput {
                    known_dimensions: known,
                    available_space: Size { width, height: AvailableSpace::MinContent },
                    vertical_margins_are_collapsible: item.margins(),
                    ..LayoutInput::measure(SizingMode::InherentSize, RequestedAxis::Horizontal)
                };
                ui.layout_child(item.node, &input).size.width
            }
        };
        widest = widest.max(width.max(edges) + margins);
    }
    widest
}
