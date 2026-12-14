//! Layout of the boxes out of the flow: absolute and fixed ones. A container notes where such a child would be and
//! hands it up, until a node that places it is reached. Follows `compute/oof.rs` of Taffy; see NOTICE.

use crate::layout_math::{Keyword, Resolve, Sizes, overflow_contribution};
use crate::layout_types::{
    AvailableSpace, Candidate, Layout, LayoutInput, LayoutOutput, Line, PlacingArea, RequestedAxis, RunMode,
    SizingMode, StaticEdge, StaticPosition,
};
use crate::style::{
    AlignItems, AlignItemsKeyword, AlignmentSafety, Direction, Overflow, Point, Position, Rect, Size, Style,
};
use crate::tree::Ui;

/// Where a box of `size` starts at an edge of `area`.
fn at_edge(area: Line<f32>, size: f32, edge: StaticEdge) -> f32 {
    match edge {
        StaticEdge::Start => area.start,
        StaticEdge::End => area.end - size,
        StaticEdge::Center => (area.start + area.end - size) / 2.,
    }
}

/// What places a box on one axis. All places are from the start of the area the box is placed in.
struct Axis {
    /// The size of the area.
    area: f32,
    /// The insets and the margins, `None` for auto.
    inset: Line<Option<f32>>,
    margin: Line<Option<f32>>,
    place: StaticPosition,
    /// The alignment with `SelfStart` and `SelfEnd` resolved.
    align: AlignItems,
    horizontal: bool,
    /// The horizontal axis of a node that runs right to left.
    reversed: bool,
    /// The node that places the box holds its overflow back on this axis.
    scrolls: bool,
}

impl Axis {
    fn start_edge(&self) -> StaticEdge {
        if self.reversed { StaticEdge::End } else { StaticEdge::Start }
    }

    fn both_insets(&self) -> bool {
        self.inset.start.is_some() && self.inset.end.is_some()
    }

    /// The area between the insets. Where no inset is set, the static place and its edge take their part.
    /// When the insets cross, the weaker one gives way.
    fn between_insets(&self) -> Line<f32> {
        let (between, end_is_weaker) = match (self.inset.start, self.inset.end) {
            (Some(start), Some(end)) => (Line { start, end: self.area - end }, !self.reversed),
            (Some(start), None) => (Line { start, end: self.area }, true),
            (None, Some(end)) => (Line { start: 0., end: self.area - end }, false),
            (None, None) => {
                let place = self.place.area;
                let between = match self.place.edge {
                    StaticEdge::Start => Line { start: place.start, end: self.area },
                    StaticEdge::End => Line { start: 0., end: place.end },
                    StaticEdge::Center => {
                        let center = (place.start + place.end) / 2.;
                        let after = self.area - center;
                        if center.abs() <= after.abs() {
                            Line { start: 0., end: 2. * center }
                        } else {
                            Line { start: self.area - 2. * after, end: self.area }
                        }
                    }
                };
                (between, !self.reversed)
            }
        };
        match (between.end < between.start, end_is_weaker) {
            (true, true) => Line { end: between.start, ..between },
            (true, false) => Line { start: between.end, ..between },
            (false, _) => between,
        }
    }

    /// The size that fills the area between the insets, with the margins.
    fn stretched(&self) -> f32 {
        let between = self.between_insets();
        let margins = self.margin.start.unwrap_or(0.) + self.margin.end.unwrap_or(0.);
        (between.end - between.start - margins).max(0.)
    }

    /// Whether an auto size is the one that fills the area, and not the size of the content.
    fn stretches(&self, style: &Style) -> bool {
        self.both_insets()
            && match self.align.keyword {
                AlignItemsKeyword::Stretch => true,
                AlignItemsKeyword::Normal => !style.item_is_replaced && !style.item_is_table,
                _ => false,
            }
    }

    /// The margins of a box of `size`. Between two insets the auto ones take the room that is left.
    fn margins(&self, size: f32) -> Line<f32> {
        let between = self.between_insets();
        let free = between.end - between.start - size;
        match (self.margin.start, self.margin.end) {
            (Some(start), Some(end)) => Line { start, end },
            (start, end) if !self.both_insets() => Line { start: start.unwrap_or(0.), end: end.unwrap_or(0.) },
            (Some(start), None) => Line { start, end: free - start },
            (None, Some(end)) => Line { start: free - end, end },
            (None, None) if free < 0. && self.horizontal => {
                if self.reversed {
                    Line { start: free, end: 0. }
                } else {
                    Line { start: 0., end: free }
                }
            }
            (None, None) => Line::all(free / 2.),
        }
    }

    /// Where a box of `size` starts.
    fn position(&self, size: f32, margin: Line<f32>) -> f32 {
        let between = self.between_insets();
        let outer = size + margin.start + margin.end;
        match (self.inset.start, self.inset.end) {
            (None, None) => {
                let place = self.place;
                let start = if place.safety == AlignmentSafety::Safe && outer > between.end - between.start {
                    at_edge(between, outer, self.start_edge())
                } else {
                    at_edge(place.area, outer, place.edge)
                };
                start + margin.start
            }
            (Some(_), None) => between.start + margin.start,
            (None, Some(_)) => between.end - size - margin.end,
            // Auto margins took all the room.
            (Some(_), Some(_)) if self.margin.start.is_none() || self.margin.end.is_none() => {
                between.start + margin.start
            }
            (Some(_), Some(_)) => self.aligned(between, outer) + margin.start,
        }
    }

    /// Where a box of `outer` with its margins starts between two insets.
    fn aligned(&self, between: Line<f32>, outer: f32) -> f32 {
        let edge = StaticPosition::from_alignment(self.align, between, self.reversed).edge;
        let fits = outer <= between.end - between.start;
        match self.align.safety {
            AlignmentSafety::Unsafe => at_edge(between, outer, edge),
            AlignmentSafety::Safe if outer > between.end - between.start => at_edge(between, outer, self.start_edge()),
            AlignmentSafety::Safe => at_edge(between, outer, edge),
            AlignmentSafety::Default if fits || self.align.keyword == AlignItemsKeyword::Normal => {
                at_edge(between, outer, edge)
            }
            AlignmentSafety::Default => {
                // The box may leave the space between the insets, but not the area, unless the node can scroll to it.
                let mut limit = Line { start: between.start.min(0.), end: between.end.max(self.area) };
                match (self.scrolls, self.reversed) {
                    (true, true) => limit.start = f32::NEG_INFINITY,
                    (true, false) => limit.end = f32::INFINITY,
                    (false, _) => {}
                }
                if outer <= limit.end - limit.start {
                    at_edge(between, outer, edge).min(limit.end - outer).max(limit.start)
                } else {
                    at_edge(limit, outer, self.start_edge())
                }
            }
        }
    }
}

/// Fills in the sizes that a keyword names and that are not known yet.
fn resolve_keywords(
    ui: &mut Ui,
    node: u32,
    known: Size<Option<f32>>,
    area: Size<f32>,
    inset: Rect<Option<f32>>,
    margin: Rect<Option<f32>>,
) -> Size<Option<f32>> {
    let zero = |v: Option<f32>| v.unwrap_or(0.);
    let free = Size {
        width: (area.width - zero(inset.left) - zero(inset.right) - zero(margin.left) - zero(margin.right)).max(0.),
        height: (area.height - zero(inset.top) - zero(inset.bottom) - zero(margin.top) - zero(margin.bottom)).max(0.),
    };
    let style = ui.nodes[node as usize].style.size;
    let keyword = |known: Option<f32>, size, free, basis| match known {
        Some(_) => None,
        None => Keyword::new(size, Some(free), Some(basis)),
    };
    let width = keyword(known.width, style.width, free.width, area.width);
    let height = keyword(known.height, style.height, free.height, area.height);
    let ask = |axis| LayoutInput { parent_size: area.map(Some), ..LayoutInput::measure(SizingMode::ContentSize, axis) };
    let mut known = known;
    match (width, height) {
        (Some(Keyword::Measure(width)), Some(Keyword::Measure(height))) => {
            let input = LayoutInput { available_space: Size { width, height }, ..ask(RequestedAxis::Both) };
            return ui.layout_child(node, &input).size.map(Some);
        }
        (width, height) => {
            match width {
                Some(Keyword::Exact(width)) => known.width = Some(width),
                Some(Keyword::Measure(width)) => {
                    let available_space = Size { width, height: AvailableSpace::Definite(free.height) };
                    let input =
                        LayoutInput { known_dimensions: known, available_space, ..ask(RequestedAxis::Horizontal) };
                    known.width = Some(ui.layout_child(node, &input).size.width);
                }
                None => {}
            }
            match height {
                Some(Keyword::Exact(height)) => known.height = Some(height),
                Some(Keyword::Measure(height)) => {
                    let width = AvailableSpace::Definite(known.width.unwrap_or(free.width));
                    let available_space = Size { width, height };
                    let input =
                        LayoutInput { known_dimensions: known, available_space, ..ask(RequestedAxis::Vertical) };
                    known.height = Some(ui.layout_child(node, &input).size.height);
                }
                None => {}
            }
        }
    }
    known
}

/// The node that places boxes out of the flow: the part of it they are placed in, and how it runs and scrolls.
#[derive(Clone, Copy)]
pub(crate) struct Holder {
    pub area: PlacingArea,
    pub direction: Direction,
    pub overflow: Point<Overflow>,
}

/// Sizes and places one box out of the flow. Returns its layout, and how many boxes below it look further
/// for the box that places them: they are the last candidates of the scratch, from the corner of this box.
pub(crate) fn place_out_of_flow(ui: &mut Ui, candidate: &Candidate, holder: &Holder) -> (Layout, u32) {
    let node = candidate.node.idx;
    let PlacingArea { size: area, offset } = holder.area;
    let style = &ui.nodes[node as usize].style;
    let ratio = style.aspect_ratio;
    let margin = style.margin.map(|m| m.resolve(area.width));
    let padding = style.padding.resolve_or_zero(area.width);
    let border = style.border.resolve_or_zero(area.width);
    let edges = (padding + border).sum_axes();
    let inset = style.inset.resolve_insets(area);
    let sizes = Sizes::new(style, area.map(Some), edges);
    let (min, max) = (sizes.min.or(edges.map(Some)).maybe_max(edges), sizes.max);
    let mut known = sizes.size.maybe_clamp(min, max);

    let align = |own: Option<AlignItems>, horizontal| {
        own.unwrap_or(AlignItems::NORMAL).resolve_self_relative(style.direction, holder.direction, horizontal)
    };
    let from_area = |place: StaticPosition, offset: f32| StaticPosition {
        area: Line { start: place.area.start - offset, end: place.area.end - offset },
        ..place
    };
    let horizontal = Axis {
        area: area.width,
        inset: inset.main(true),
        margin: margin.main(true),
        place: from_area(candidate.place.x, offset.x),
        align: align(style.justify_self, true),
        horizontal: true,
        reversed: holder.direction.is_rtl(),
        scrolls: holder.overflow.x.is_scroll_container(),
    };
    let vertical = Axis {
        area: area.height,
        inset: inset.main(false),
        margin: margin.main(false),
        place: from_area(candidate.place.y, offset.y),
        align: align(style.align_self, false),
        horizontal: false,
        reversed: false,
        scrolls: holder.overflow.y.is_scroll_container(),
    };
    let stretches = Size { width: horizontal.stretches(style), height: vertical.stretches(style) };
    let is_table = style.item_is_table;
    let has_keyword = style.size.width.is_sizing_keyword() || style.size.height.is_sizing_keyword();
    let scrollbar_size = style.scrollbar_gutter();

    let stretched = Size { width: horizontal.stretched(), height: vertical.stretched() };
    let mut room = stretched;
    if is_table {
        let margins = margin.map(|m| m.unwrap_or(0.)).sum_axes();
        room.width = room.width.min((area.width - margins.width).max(0.));
        room.height = room.height.min((area.height - margins.height).max(0.));
    }
    let available_space = room.maybe_clamp(min, max).map(AvailableSpace::Definite);

    if has_keyword {
        known = resolve_keywords(ui, node, known, area, inset, margin);
        known = known.maybe_apply_aspect_ratio(ratio).maybe_clamp(min, max);
    }

    // An auto size fills the area between two insets where the alignment stretches, and is the size of the content
    // elsewhere. A width that stretches gives the height by the aspect ratio, unless both axes stretch by their style.
    let stretches = stretches.zip_map(known, |stretches, known| stretches && known.is_none());
    let both = stretches.width
        && stretches.height
        && horizontal.align.keyword == AlignItemsKeyword::Stretch
        && vertical.align.keyword == AlignItemsKeyword::Stretch;
    let ratio = if both { None } else { ratio };
    let mut min = min;
    if stretches.width {
        if is_table {
            min.width = Some(min.width.unwrap_or(0.).max(stretched.width));
        } else {
            known.width = Some(stretched.width);
            known = known.maybe_apply_aspect_ratio(ratio).maybe_clamp(min, max);
        }
    }
    if known.height.is_none() && stretches.height {
        if is_table {
            min.height = Some(min.height.unwrap_or(0.).max(stretched.height));
        } else {
            known.height = Some(stretched.height);
            known = known.maybe_apply_aspect_ratio(ratio).maybe_clamp(min, max);
        }
    }

    let ask = LayoutInput {
        known_dimensions: known,
        parent_size: area.map(Some),
        available_space,
        ..LayoutInput::measure(SizingMode::ContentSize, RequestedAxis::Both)
    };
    let size = match (known.width, known.height) {
        (Some(width), Some(height)) => Size { width, height },
        _ => known.unwrap_or(ui.layout_child(node, &ask).size),
    }
    .maybe_clamp(min, max);
    let output = ui
        .layout_child(node, &LayoutInput { run_mode: RunMode::PerformLayout, known_dimensions: size.map(Some), ..ask });

    let location = Point {
        x: horizontal.position(size.width, horizontal.margins(size.width)) + offset.x,
        y: vertical.position(size.height, vertical.margins(size.height)) + offset.y,
    };
    let rect = output.scrollable_overflow_rect;
    let layout = Layout { location, size, scrollable_overflow_rect: rect, scrollbar_size, border, padding };
    ui.set_layout(node, &layout);
    (layout, output.candidates)
}

/// Places the last `count` candidates of the scratch that `takes` accepts, and those of the boxes below them.
/// The others stay the last candidates. Returns how many stay, and the scrollable overflow of the boxes placed.
pub(crate) fn place_candidates(
    ui: &mut Ui,
    count: u32,
    holder: &Holder,
    takes: impl Fn(Position) -> bool,
) -> (u32, Rect<f32>) {
    let base = ui.layout_scratch.candidates.len() - count as usize;
    let first = ui.layout_scratch.placed.len();
    let sort = |ui: &mut Ui, from: usize| {
        let scratch = &mut ui.layout_scratch;
        let mut stay = from;
        for i in from..scratch.candidates.len() {
            let candidate = scratch.candidates[i];
            if takes(candidate.position) {
                scratch.placed.push(candidate);
            } else {
                scratch.candidates[stay] = candidate;
                stay += 1;
            }
        }
        scratch.candidates.cut(stay);
    };
    sort(ui, base);

    let mut overflow = Rect::ZERO;
    let scrolls = holder.overflow.x.is_scroll_container() || holder.overflow.y.is_scroll_container();
    let PlacingArea { size: area, offset } = holder.area;
    let mut next = first;
    while next < ui.layout_scratch.placed.len() {
        let candidate = ui.layout_scratch.placed[next];
        next += 1;
        let (layout, below) = place_out_of_flow(ui, &candidate, holder);
        let (at, size) = (layout.location, layout.size);
        let from = ui.layout_scratch.candidates.len() - below as usize;
        ui.layout_scratch.candidates[from..].iter_mut().for_each(|c| c.translate(at));
        sort(ui, from);
        // The scrollable overflow counts from the side a line starts on.
        let x = if holder.direction.is_rtl() { area.width - (at.x - offset.x) - size.width } else { at.x - offset.x };
        let style = &ui.nodes[candidate.node.idx as usize].style;
        let from_start = Point { x, y: at.y - offset.y };
        overflow =
            overflow.union(overflow_contribution(style, from_start, size, layout.scrollable_overflow_rect, scrolls));
    }
    ui.layout_scratch.placed.cut(first);
    ((ui.layout_scratch.candidates.len() - base) as u32, overflow)
}

/// Finishes the answer of a container whose own layout is done: places the boxes that look for it, from
/// the last `output.candidates` of the scratch, and leaves the others there.
pub(crate) fn finish_container(ui: &mut Ui, n: u32, output: &mut LayoutOutput, area: PlacingArea) {
    if output.candidates == 0 {
        return;
    }
    let style = &ui.nodes[n as usize].style;
    let holder = Holder { area, direction: style.direction, overflow: style.overflow };
    let positioned = style.position != Position::Static;
    let (stay, overflow) = place_candidates(ui, output.candidates, &holder, |p| positioned && p == Position::Absolute);
    output.candidates = stay;
    output.scrollable_overflow_rect = output.scrollable_overflow_rect.union(overflow);
}
