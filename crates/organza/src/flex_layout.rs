//! Layout of a flex container, in the steps of the CSS flexbox algorithm.
//! Follows `compute/flexbox.rs` of Taffy; see NOTICE.
//!
//! The items and the lines of a container lie on the stacks of the [scratch](crate::layout_scratch). An item is named by
//! its place there and not by a reference while its node is asked, because the layout of the node pushes its own items.

use std::ops::Range;

use crate::absolute_layout::finish_container;
use crate::layout_math::{
    Keyword, Maybe, Resolve, Sizes, alignment_fallback, alignment_offset, box_sizing_adjustment, child_baseline,
    overflow_contribution,
};
use crate::layout_types::{
    AvailableSpace, Candidate, Layout, LayoutInput, LayoutOutput, Line, PlacingArea, RequestedAxis, RunMode,
    SizingMode, StaticEdge, StaticPosition,
};
use crate::style::{
    AlignContent, AlignContentKeyword, AlignItems, AlignItemsKeyword, AlignmentSafety, Dimension, Direction, Display,
    FlexWrap, LengthPercentageAuto, Overflow, Point, Position, Rect, Size, Style,
};
use crate::tree::Ui;

/// An item of a flex container. Its sizes are those of the border box, and "outer" ones have the margins on top.
#[derive(Clone, Copy)]
pub(crate) struct FlexItem {
    node: u32,
    /// The place among all the children of the container.
    order: u32,
    size_style: Size<Dimension>,
    size: Size<Option<f32>>,
    min: Size<Option<f32>>,
    max: Size<Option<f32>>,
    ratio: Option<f32>,
    align: AlignItems,
    overflow: Point<Overflow>,
    grow: f32,
    shrink: f32,
    /// Whether the flex basis is a given size and not that of the content.
    basis_is_definite: bool,
    frozen: bool,
    margin_is_auto: Rect<bool>,
    margin: Rect<f32>,
    padding: Rect<f32>,
    border: Rect<f32>,
    /// How far its inset moves a relative item along the main and the cross axis.
    moved: Size<f32>,
    /// The least main size, from the style or from the content.
    least_main: f32,
    basis: f32,
    /// The basis without the padding and the border.
    inner_basis: f32,
    violation: f32,
    /// The main size before the line is filled, and the cross size before the item is stretched.
    hypothetical: Size<f32>,
    outer_hypothetical: Size<f32>,
    target: Size<f32>,
    outer_target: Size<f32>,
    baseline: f32,
    /// The space before the item along the main axis, and from the start of its line across.
    offset: Size<f32>,
    /// The boxes out of the flow below the item, as a place in the candidates of the scratch and a count.
    candidates: (u32, u32),
}

impl FlexItem {
    fn new<const ROW: bool>(style: &Style, node: u32, order: u32, flex: &Flex<ROW>) -> Self {
        let width = flex.inner.width;
        let padding = style.padding.resolve_or_zero(width);
        let border = style.border.resolve_or_zero(width);
        let adjust = box_sizing_adjustment(style, (padding + border).sum_axes());
        // A percent of a main size that comes from the content is not known.
        let basis = if flex.main_is_definite { flex.inner } else { flex.inner.with_main(ROW, None) };
        let size = style.size.resolve(basis).maybe_apply_aspect_ratio(style.aspect_ratio).maybe_add(adjust);
        Self {
            node,
            order,
            size_style: style.size,
            size,
            min: style.min_size.resolve(basis).maybe_add(adjust),
            max: style.max_size.resolve(basis).maybe_add(adjust),
            ratio: style.aspect_ratio,
            align: flex.align_item(style),
            overflow: style.overflow,
            grow: style.flex_grow,
            shrink: style.flex_shrink,
            basis_is_definite: false,
            frozen: false,
            margin_is_auto: style.margin.map(LengthPercentageAuto::is_auto),
            margin: style.margin.resolve_or_zero(width),
            padding,
            border,
            moved: if style.position == Position::Relative { flex.moved_by(style) } else { Size::ZERO },
            least_main: 0.,
            basis: 0.,
            inner_basis: 0.,
            violation: 0.,
            hypothetical: Size::ZERO,
            outer_hypothetical: Size::ZERO,
            target: Size::ZERO,
            outer_target: Size::ZERO,
            baseline: 0.,
            offset: Size::ZERO,
            candidates: (0, 0),
        }
    }

    fn scrolls(&self) -> bool {
        self.overflow.x.is_scroll_container() || self.overflow.y.is_scroll_container()
    }

    /// Whether a cross size of `Auto` takes the size of the line.
    fn aligns_by_stretch(&self, row: bool) -> bool {
        self.align == AlignItems::STRETCH && !self.margin_is_auto.cross(row).any()
    }

    /// Whether the cross size of the item is that of its line.
    fn stretches(&self, row: bool) -> bool {
        let cross = self.size_style.cross(row);
        !self.margin_is_auto.cross(row).any()
            && (cross == Dimension::Stretch || (self.align == AlignItems::STRETCH && cross.is_auto()))
    }

    fn aligns_by_baseline(&self, row: bool) -> bool {
        self.align == AlignItems::BASELINE && !self.margin_is_auto.cross(row).any()
    }

    /// The limits with a side that is not set filled in by the aspect ratio. They limit what the item is measured at,
    /// but not the size it gets.
    fn limits_by_ratio(&self) -> (Size<Option<f32>>, Size<Option<f32>>) {
        (self.min.maybe_apply_aspect_ratio(self.ratio), self.max.maybe_apply_aspect_ratio(self.ratio))
    }

    /// The length of the item in its line when the container is sized by its content.
    fn main_length(&self, row: bool) -> f32 {
        let edges = (self.padding + self.border).main(row).sum();
        (self.basis.maybe_max(self.min.main(row)) + self.margin.main(row).sum()).max(edges)
    }

    fn set_hypothetical_cross(&mut self, row: bool, size: f32) {
        self.hypothetical.set_cross(row, size);
        self.outer_hypothetical.set_cross(row, size + self.margin.cross(row).sum());
    }
}

/// A line of items, as a range of the items of the scratch.
#[derive(Clone, Copy)]
pub(crate) struct FlexLine {
    start: u32,
    end: u32,
    cross: f32,
    /// The space before the line across the container.
    offset: f32,
}

impl FlexLine {
    fn new(items: Range<usize>) -> Self {
        Self { start: items.start as u32, end: items.end as u32, cross: 0., offset: 0. }
    }

    fn items(&self) -> Range<usize> {
        self.start as usize..self.end as usize
    }

    fn len(&self) -> usize {
        self.items().len()
    }
}

/// What a flex container makes of its style and of the question it is asked. The main axis is horizontal when `ROW` is
/// set, so rows and columns each get code of their own that does not ask which one they are.
struct Flex<const ROW: bool> {
    /// The items run from the end of the main axis.
    reverse: bool,
    rtl: bool,
    wrap: bool,
    wrap_reverse: bool,
    min: Size<Option<f32>>,
    max: Size<Option<f32>>,
    border: Rect<f32>,
    /// The padding, the border and the room for scroll bars.
    inset: Rect<f32>,
    gutter: Size<f32>,
    scrolls: bool,
    gap: Size<f32>,
    align_items: AlignItems,
    align_content: AlignContent,
    justify_content: AlignContent,
    /// The size inside the inset, where it is known.
    inner: Size<Option<f32>>,
    /// Whether the main size, if it is known, is a given one and not that of the content.
    main_is_definite: bool,
    has_definite_main: bool,
    has_definite_cross: bool,
    has_definite_cross_space: bool,
    /// The size of the box, once the steps find it, and the size inside the inset.
    size: Size<f32>,
    inner_size: Size<f32>,
}

impl<const ROW: bool> Flex<ROW> {
    fn new(style: &Style, input: &LayoutInput, sizes: &Sizes, padding: Rect<f32>, border: Rect<f32>) -> Self {
        let row = ROW;
        let rtl = style.direction.is_rtl();
        let gutter = style.scrollbar_gutter();
        let mut inset = padding + border;
        inset.bottom += gutter.height;
        if rtl {
            inset.left += gutter.width;
        } else {
            inset.right += gutter.width;
        }
        let known = input.known_dimensions;
        let definite = input.known_dimensions_are_definite;
        let inner = known.maybe_sub(inset.sum_axes());
        let has_definite_cross = definite.cross(row) && known.cross(row).is_some();
        let normal_is = |align: AlignContent, normal| match align.keyword {
            AlignContentKeyword::Normal => normal,
            _ => align,
        };
        let gap = inner.unwrap_or(Size::ZERO);
        Self {
            reverse: style.flex_direction.is_reverse(),
            rtl,
            wrap: style.flex_wrap != FlexWrap::NoWrap,
            wrap_reverse: style.flex_wrap == FlexWrap::WrapReverse,
            min: sizes.min,
            max: sizes.max,
            border,
            inset,
            gutter,
            scrolls: style.is_scroll_container(),
            gap: style.gap.zip_map(gap, |gap, basis| gap.resolve_or_zero(basis)),
            align_items: stretch_if_normal(style.align_items),
            align_content: normal_is(style.align_content, AlignContent::STRETCH),
            justify_content: normal_is(style.justify_content, AlignContent::FLEX_START),
            inner,
            main_is_definite: definite.main(row),
            has_definite_main: definite.main(row) && known.main(row).is_some(),
            has_definite_cross,
            has_definite_cross_space: has_definite_cross || input.available_space.cross(row).is_definite(),
            size: Size::ZERO,
            inner_size: Size::ZERO,
        }
    }

    /// How a child is aligned across the container.
    fn align_item(&self, style: &Style) -> AlignItems {
        let own = if self.rtl { Direction::Rtl } else { Direction::Ltr };
        stretch_if_normal(style.align_self.unwrap_or(self.align_items)).resolve_self_relative(
            style.direction,
            own,
            !ROW,
        )
    }

    /// How far its inset moves a relative item along the main and the cross axis.
    fn moved_by(&self, style: &Style) -> Size<f32> {
        let inset = style.inset.resolve_insets(self.inner);
        let (main, cross) = (inset.main(ROW), inset.cross(ROW));
        let back = |v: Option<f32>| v.map(|v| -v);
        let main = if ROW && self.rtl { main.end.or(back(main.start)) } else { main.start.or(back(main.end)) };
        let cross = if !ROW && self.rtl { back(cross.end).or(cross.start) } else { cross.start.or(back(cross.end)) };
        Size::ZERO.with_main(ROW, main.unwrap_or(0.)).with_cross(ROW, cross.unwrap_or(0.))
    }

    /// The gaps between `count` items or lines on an axis with this gap.
    fn gaps(gap: f32, count: usize) -> f32 {
        if count <= 1 { 0. } else { gap * (count - 1) as f32 }
    }

    /// Takes the main size that is known, if one is.
    fn take_main_size(&mut self) -> bool {
        let Some(inner) = self.inner.main(ROW) else { return false };
        self.set_main_size(inner + self.inset.main(ROW).sum(), inner);
        true
    }

    fn set_main_size(&mut self, outer: f32, inner: f32) {
        self.size.set_main(ROW, outer);
        self.inner_size.set_main(ROW, inner);
    }

    /// Whether the sizes an item is laid out at are given ones, which percents below it can count on.
    fn definite(&self, item: &FlexItem) -> Size<bool> {
        let cross = item.stretches(ROW) || item.size.cross(ROW).is_some() || (!ROW && self.has_definite_cross_space);
        Size::all(self.has_definite_main || item.basis_is_definite).with_cross(ROW, cross)
    }
}

fn stretch_if_normal(align: AlignItems) -> AlignItems {
    if align.keyword == AlignItemsKeyword::Normal { AlignItems::STRETCH } else { align }
}

/// Lays out the flex container `n`. In a placing run the children get their boxes.
pub(crate) fn compute_flex(ui: &mut Ui, n: u32, input: &LayoutInput) -> LayoutOutput {
    let style = &ui.nodes[n as usize].style;
    let parent = input.parent_size;
    let padding = style.padding.resolve_or_zero(parent.width);
    let border = style.border.resolve_or_zero(parent.width);
    let edges = padding.sum_axes() + border.sum_axes();
    let sizes = Sizes::new(style, parent, edges);
    let own = if input.sizing_mode == SizingMode::InherentSize {
        sizes.size.maybe_clamp(sizes.min, sizes.max)
    } else {
        Size::NONE
    };
    let given = input.known_dimensions;
    let known = given.or(sizes.pinned().or(own).maybe_max(edges));
    if input.run_mode == RunMode::ComputeSize {
        match (known.width, known.height) {
            (Some(width), Some(height)) => return LayoutOutput::from_outer_size(Size { width, height }),
            (Some(width), None) if input.axis == RequestedAxis::Horizontal => {
                return LayoutOutput::from_outer_size(Size { width, height: 0. });
            }
            _ => {}
        }
    }
    // A size that the style gives is always definite.
    let definite = input.known_dimensions_are_definite.zip_map(given, |definite, given| definite || given.is_none());
    let input = &LayoutInput { known_dimensions: known, known_dimensions_are_definite: definite, ..*input };
    let suppresses_baseline = style.contain.suppresses_baseline();

    let items = ui.layout_scratch.flex_items.len();
    let lines = ui.layout_scratch.flex_lines.len();
    let mut output = if style.flex_direction.is_row() {
        Flex::<true>::new(style, input, &sizes, padding, border).lay_out(ui, n, input, items, lines)
    } else {
        Flex::<false>::new(style, input, &sizes, padding, border).lay_out(ui, n, input, items, lines)
    };
    ui.layout_scratch.flex_items.cut(items);
    ui.layout_scratch.flex_lines.cut(lines);
    if suppresses_baseline {
        output.baseline = None;
    }
    output
}

impl<const ROW: bool> Flex<ROW> {
    /// The steps of the layout. The items of the container are those of the scratch from `first_item` on, and its
    /// lines those from `first_line` on.
    fn lay_out(
        &mut self,
        ui: &mut Ui,
        n: u32,
        input: &LayoutInput,
        first_item: usize,
        first_line: usize,
    ) -> LayoutOutput {
        let row = ROW;
        let known = input.known_dimensions;
        let space = self.available(known, input.available_space);
        if ui.nodes[n as usize].children.is_empty() {
            return self.lay_out_empty(ui, input, space);
        }
        // The lines of a column break by the height that is offered.
        ui.layout_scratch.tells_open |= !row && self.wrap;
        let only_items = self.push_items(ui, n);
        let items = first_item..ui.layout_scratch.flex_items.len();
        for i in items.clone() {
            self.find_basis(ui, i, space);
        }
        self.push_lines(ui, items, space);
        let lines = first_line..ui.layout_scratch.flex_lines.len();

        if !self.take_main_size() {
            self.find_main_size(ui, lines.clone(), space);
            // A percent gap is of the size that was just found.
            let gap = ui.nodes[n as usize].style.gap.main(row).resolve_or_zero(self.inner_size.main(row));
            self.gap.set_main(row, gap);
        }
        let measuring = input.run_mode == RunMode::ComputeSize;
        if measuring && input.axis == RequestedAxis::along(row) {
            return LayoutOutput::from_outer_size(Size::ZERO.with_main(row, self.size.main(row)));
        }

        for l in lines.clone() {
            let line = ui.layout_scratch.flex_lines[l].items();
            self.resolve_flexible_lengths(&mut ui.layout_scratch.flex_items[line]);
        }
        for l in lines.clone() {
            for i in ui.layout_scratch.flex_lines[l].items() {
                self.find_cross_size(ui, i, known, space);
            }
        }
        if row {
            for l in lines.clone() {
                self.find_baselines(ui, l, known, space);
            }
        }
        let scratch = &mut ui.layout_scratch;
        let (all, own) = (&mut scratch.flex_items[..], &mut scratch.flex_lines[lines.clone()]);
        self.size_lines(all, own, known);
        self.stretch_lines(own, known);
        for line in own.iter() {
            for item in &mut all[line.items()] {
                let cross = self.used_cross_size(&ui.nodes[item.node as usize].style, item, line.cross);
                item.target.set_cross(row, cross);
                item.outer_target.set_cross(row, cross + item.margin.cross(row).sum());
            }
        }
        for line in own.iter() {
            self.justify(&mut all[line.items()]);
        }
        for line in own.iter() {
            self.align_across(&mut all[line.items()], line.cross);
        }
        let lines_cross = self.set_cross_size(own, known);
        if measuring {
            return LayoutOutput::from_outer_size(self.size);
        }
        self.align_lines(own, lines_cross);

        let candidates = ui.layout_scratch.candidates.len();
        let overflow = self.place_items(ui, lines.clone());
        if !only_items || ui.layout_scratch.candidates.len() > candidates {
            self.collect_candidates(ui, n, first_item, candidates);
        }
        if !only_items {
            ui.hide_children(n, SizingMode::ContentSize);
        }
        let mut output = LayoutOutput {
            scrollable_overflow_rect: overflow,
            baseline: self.baseline(ui, lines),
            candidates: (ui.layout_scratch.candidates.len() - candidates) as u32,
            ..LayoutOutput::from_outer_size(self.size)
        };
        finish_container(ui, n, &mut output, self.placing_area());
        output
    }

    /// The layout of a container that has no children.
    fn lay_out_empty(&mut self, ui: &mut Ui, input: &LayoutInput, space: Size<AvailableSpace>) -> LayoutOutput {
        if !self.take_main_size() {
            self.find_main_size(ui, 0..0, space);
        }
        if input.run_mode == RunMode::ComputeSize && input.axis == RequestedAxis::along(ROW) {
            return LayoutOutput::from_outer_size(Size::ZERO.with_main(ROW, self.size.main(ROW)));
        }
        self.set_cross_size(&[], input.known_dimensions);
        LayoutOutput::from_outer_size(self.size)
    }

    /// The part of the box that boxes out of the flow are placed in.
    fn placing_area(&self) -> PlacingArea {
        let gutter = self.gutter;
        let sides = if self.rtl { (gutter.width, 0.) } else { (0., gutter.width) };
        let inset = self.border + Rect { left: sides.0, right: sides.1, top: 0., bottom: gutter.height };
        PlacingArea { size: self.size - inset.sum_axes(), offset: Point { x: inset.left, y: inset.top } }
    }

    /// Pushes an item for each child that is shown and in the flow. Returns whether that is every child.
    fn push_items(&self, ui: &mut Ui, n: u32) -> bool {
        let Ui { nodes, layout_scratch: scratch, .. } = ui;
        let children = &nodes[n as usize].children;
        let mut all = true;
        scratch.flex_items.reserve(children.len());
        for (order, &child) in children.iter().enumerate() {
            let style = &nodes[child as usize].style;
            if style.display == Display::None || style.position.is_out_of_flow() {
                all = false;
            } else {
                scratch.flex_items.push(FlexItem::new(style, child, order as u32, self));
            }
        }
        all
    }

    /// The room for the items.
    fn available(&self, known: Size<Option<f32>>, offered: Size<AvailableSpace>) -> Size<AvailableSpace> {
        let inset = self.inset.sum_axes();
        let axis = |known: Option<f32>, offered: AvailableSpace, inset: f32| match known {
            Some(size) => AvailableSpace::Definite((size - inset).max(0.)),
            None => offered.maybe_sub(inset).maybe_max(0.),
        };
        Size {
            width: axis(known.width, offered.width, inset.width),
            height: axis(known.height, offered.height, inset.height),
        }
    }

    /// Finds the flex basis of an item, its least main size and its main size before the line is filled.
    fn find_basis(&self, ui: &mut Ui, i: usize, space: Size<AvailableSpace>) {
        let row = ROW;
        let Ui { nodes, layout_scratch: scratch, .. } = ui;
        let item = &scratch.flex_items[i];
        let node = item.node;
        let (min, max) = item.limits_by_ratio();
        let inner_cross = self.inner.cross(row);
        // The limits take the place of an open height, each of the other one.
        scratch.tells_open |= row && (min.height.is_some() || max.height.is_some());
        let cross_space = match space.cross(row) {
            AvailableSpace::Definite(v) => AvailableSpace::Definite(
                (inner_cross.unwrap_or(v) - item.margin.cross(row).sum())
                    .max(0.)
                    .maybe_clamp(min.cross(row), max.cross(row)),
            ),
            AvailableSpace::MinContent => AvailableSpace::MinContent.maybe_set(min.cross(row)),
            AvailableSpace::MaxContent => AvailableSpace::MaxContent.maybe_set(max.cross(row)),
        };
        let mut cross_is_definite = item.size.cross(row).is_some();
        let mut cross = item.size.cross(row).maybe_clamp(min.cross(row), max.cross(row));
        if cross.is_none() && item.aligns_by_stretch(row) {
            cross = cross_space.into_option();
            cross_is_definite = !self.wrap && self.has_definite_cross && inner_cross.is_some();
        }
        // The main size of the parent is not given, so a percent of it counts for nothing.
        let ask = LayoutInput {
            known_dimensions: Size::NONE.with_cross(row, cross),
            parent_size: Size::NONE.with_cross(row, inner_cross),
            ..LayoutInput::measure(SizingMode::ContentSize, RequestedAxis::along(row))
        };
        let by_content = |main| LayoutInput { available_space: Size::all(main).with_cross(row, cross_space), ..ask };

        let given = self.given_basis(&nodes[node as usize].style, item);
        let ratio = item.ratio;
        let by_ratio = || {
            let (ratio, cross) = ratio.zip(cross).filter(|_| cross_is_definite)?;
            Some(if row { cross * ratio } else { cross / ratio })
        };
        let overflow = if row { item.overflow.x } else { item.overflow.y };
        let stated = item.min.main(row).or(overflow.is_scroll_container().then_some(0.));
        let size = item.size.main(row);
        let all_edges = (item.padding + item.border).sum_axes().main(row);
        let (basis, definite) = match given {
            Some(Keyword::Exact(size)) => (size, true),
            other => match (by_ratio(), other) {
                (Some(size), _) => (size, true),
                (None, Some(Keyword::Measure(main))) => {
                    (ui.layout_child(node, &by_content(main)).size.main(row), false)
                }
                (None, _) => {
                    let open = AvailableSpace::MinContent == space.main(row);
                    let main = if open { AvailableSpace::MinContent } else { AvailableSpace::MaxContent };
                    (ui.layout_child(node, &by_content(main)).size.main(row), false)
                }
            },
        };
        let least_main = stated.unwrap_or_else(|| {
            let content = ui.layout_child(node, &by_content(AvailableSpace::MinContent)).size.main(row);
            content.maybe_min(size).maybe_min(max.main(row)).max(all_edges)
        });
        let item = &mut ui.layout_scratch.flex_items[i];
        item.basis_is_definite = definite;
        let edges = item.padding.main(row).sum() + item.border.main(row).sum();
        item.basis = basis.max(edges);
        item.inner_basis = item.basis - edges;
        item.least_main = least_main;
        let least = least_main.maybe_max(min.main(row)).max(all_edges);
        let main = item.basis.maybe_clamp(least, max.main(row));
        item.hypothetical.set_main(row, main);
        item.outer_hypothetical.set_main(row, main + item.margin.main(row).sum());
    }

    /// The basis that the style of an item gives: a size, or the room to measure the item in. `None` for a basis that
    /// is the size of the content.
    fn given_basis(&self, style: &Style, item: &FlexItem) -> Option<Keyword> {
        let row = ROW;
        let parent = if self.main_is_definite { self.inner.main(row) } else { None };
        let stretch = parent.maybe_sub(item.margin.main(row).sum()).maybe_max(0.);
        let basis = style.flex_basis;
        if basis == Dimension::Content {
            return None;
        }
        if basis.is_sizing_keyword() {
            return Keyword::new(basis, stretch, parent);
        }
        let adjust = box_sizing_adjustment(style, (item.padding + item.border).sum_axes()).main(row);
        let main = item.size.main(row).filter(|_| basis.is_auto());
        if let Some(size) = basis.resolve(parent).maybe_add(adjust).or(main) {
            return Some(Keyword::Exact(size));
        }
        if basis.is_auto() { Keyword::new(item.size_style.main(row), stretch, parent) } else { None }
    }

    /// Splits the items into lines.
    fn push_lines(&self, ui: &mut Ui, items: Range<usize>, space: Size<AvailableSpace>) {
        let row = ROW;
        let lines = &mut ui.layout_scratch.flex_lines;
        let room = match self.max.main(row) {
            // A main size that comes from the content does not break lines: the content was sized in one.
            _ if !self.wrap || !self.main_is_definite => AvailableSpace::MaxContent,
            Some(max) => {
                let room = space.main(row).into_option().unwrap_or(max);
                let room = if self.has_definite_main { room } else { room.min(max) };
                AvailableSpace::Definite(room.maybe_max(self.min.main(row)))
            }
            // The height of a column is that of its content, so the room around it breaks no lines.
            None if !row && !self.has_definite_main && space.main(row).is_definite() => AvailableSpace::MaxContent,
            None => space.main(row),
        };
        let room = match room {
            AvailableSpace::MaxContent => return lines.push(FlexLine::new(items)),
            AvailableSpace::MinContent => return lines.extend(items.map(|i| FlexLine::new(i..i + 1))),
            AvailableSpace::Definite(room) => room,
        };
        let gap = self.gap.main(row);
        let mut start = items.start;
        while start < items.end {
            let mut length = 0.;
            let fits = |&i: &usize| {
                let gap = if i == start { 0. } else { gap };
                length += ui.layout_scratch.flex_items[i].outer_hypothetical.main(row) + gap;
                length > room && i != start
            };
            let end = (start..items.end).find(fits).unwrap_or(items.end);
            lines.push(FlexLine::new(start..end));
            start = end;
        }
    }

    /// Finds the main size of the container from its items.
    fn find_main_size(&mut self, ui: &mut Ui, lines: Range<usize>, space: Size<AvailableSpace>) {
        let row = ROW;
        let inset = self.inset.main(row).sum();
        let gap = self.gap.main(row);
        let longest = |ui: &Ui| {
            let scratch = &ui.layout_scratch;
            let length = |line: &FlexLine| {
                let items = scratch.flex_items[line.items()].iter().map(|item| item.main_length(row)).sum::<f32>();
                items + Self::gaps(gap, line.len())
            };
            let lines = scratch.flex_lines[lines.clone()].iter();
            lines.map(length).max_by(|a, b| a.total_cmp(b)).unwrap_or(0.) + inset
        };
        let outer = match space.main(row) {
            AvailableSpace::Definite(room) => {
                let size = longest(ui);
                if lines.len() > 1 { size.max(room) } else { size }
            }
            AvailableSpace::MinContent if self.wrap => longest(ui),
            AvailableSpace::MinContent | AvailableSpace::MaxContent => {
                let mut main = 0f32;
                for l in lines {
                    main = main.max(self.content_length(ui, l, space));
                }
                main + inset
            }
        };
        let outer = outer.maybe_clamp(self.min.main(row), self.max.main(row)).max(inset - self.gutter.main(row));
        let inner = (outer - inset).max(0.);
        self.set_main_size(outer, inner);
        self.inner.set_main(row, Some(inner));
    }

    /// The length of a line whose items have the sizes they want.
    fn content_length(&self, ui: &mut Ui, l: usize, space: Size<AvailableSpace>) -> f32 {
        let line = ui.layout_scratch.flex_lines[l];
        let mut widest = 0f32;
        let size = |i: usize| {
            let size = self.content_size(ui, i, space);
            // A row that wraps is as wide as its widest item, which counts when another item has a negative margin.
            if self.wrap && ROW {
                widest = widest.max(size);
            }
            size
        };
        let total = line.items().map(size).sum::<f32>();
        widest.max(total + Self::gaps(self.gap.main(ROW), line.len()))
    }

    /// The outer main size an item has when the container is sized by its content.
    fn content_size(&self, ui: &mut Ui, i: usize, space: Size<AvailableSpace>) -> f32 {
        let wanted = self.contribution(ui, i, space);
        let item = &ui.layout_scratch.flex_items[i];
        let margins = item.margin.main(ROW).sum();
        let more = wanted - margins - item.basis;
        // The item takes the difference as its share of the space. Dividing by its factor and multiplying by it again
        // rounds, and the rounded number is the size.
        let (grow, shrink) = (item.grow.max(1.), item.shrink.max(1.) * item.inner_basis);
        let share = if more > 0. {
            more / grow
        } else if more < 0. {
            more / shrink
        } else {
            0.
        };
        let part = if share > 0. {
            grow * share
        } else if share < 0. && shrink != 0. {
            shrink * share
        } else {
            0.
        };
        item.basis + part + margins
    }

    /// The main size an item asks for when the container is sized by its content, margins included.
    fn contribution(&self, ui: &mut Ui, i: usize, space: Size<AvailableSpace>) -> f32 {
        let row = ROW;
        let item = &ui.layout_scratch.flex_items[i];
        let margins = item.margin.main(row).sum();
        let (min, size, max) = (item.min.main(row), item.size.main(row), item.max.main(row));
        let basis = if row { Some(item.basis).maybe_max(size) } else { Some(item.basis) };
        let least = basis.filter(|_| item.shrink == 0.);
        let most = basis.filter(|_| item.grow == 0.);
        let lower = min.maybe_max(least).or(least).unwrap_or(item.least_main).max(item.least_main);
        let upper = max.maybe_min(most).or(most).unwrap_or(f32::INFINITY);
        match size {
            Some(size) if upper <= lower || upper <= size => return size.min(upper).max(lower) + margins,
            None if upper <= lower => return lower + margins,
            _ if item.scrolls() => return item.basis + margins,
            _ => {}
        }
        let own_basis = item.basis;
        let inner = match size {
            Some(size) => size.max(item.padding.main(row).sum() + item.border.main(row).sum()),
            None => self.measured_main(ui, i, space),
        };
        let inner = if row { inner } else { inner.max(own_basis) };
        (inner + margins).maybe_clamp(min, max)
    }

    /// The main size of the content of an item in the room of the container.
    fn measured_main(&self, ui: &mut Ui, i: usize, space: Size<AvailableSpace>) -> f32 {
        let row = ROW;
        let item = &ui.layout_scratch.flex_items[i];
        let inner_cross = self.inner.cross(row);
        let cross_space = space
            .cross(row)
            .map_definite_value(|v| (inner_cross.unwrap_or(v) - item.margin.cross(row).sum()).max(0.))
            .maybe_clamp(item.min.cross(row), item.max.cross(row));
        let (min, max) = item.limits_by_ratio();
        let mut cross = item.size.cross(row).maybe_clamp(min.cross(row), max.cross(row));
        if item.align == AlignItems::STRETCH && cross.is_none() {
            cross = cross_space.into_option();
        }
        let input = LayoutInput {
            known_dimensions: Size::NONE.with_cross(row, cross),
            parent_size: self.inner,
            available_space: space.with_cross(row, cross_space),
            ..LayoutInput::measure(SizingMode::ContentSize, RequestedAxis::along(row))
        };
        let by_ratio = item.ratio.zip(cross).map(|(ratio, cross)| if row { cross * ratio } else { cross / ratio });
        let measured = ui.layout_child(item.node, &input).size.main(row);
        measured.maybe_max(by_ratio)
    }

    /// Grows or shrinks the items of a line to the main size of the container.
    fn resolve_flexible_lengths(&self, items: &mut [FlexItem]) {
        let row = ROW;
        let gaps = Self::gaps(self.gap.main(row), items.len());
        let inner = self.inner.main(row);
        let wanted = gaps + items.iter().map(|item| item.outer_hypothetical.main(row)).sum::<f32>();
        let growing = wanted < inner.unwrap_or(0.);
        let shrinking = wanted > inner.unwrap_or(0.);
        let exact = !growing && !shrinking;
        for item in items.iter_mut() {
            let size = item.hypothetical.main(row);
            item.target.set_main(row, size);
            if exact
                || (item.grow == 0. && item.shrink == 0.)
                || (growing && item.basis > size)
                || (shrinking && item.basis < size)
            {
                item.frozen = true;
                item.outer_target.set_main(row, size + item.margin.main(row).sum());
            }
        }
        if exact {
            return;
        }
        let length = |item: &FlexItem| {
            if item.frozen { item.outer_target.main(row) } else { item.basis + item.margin.main(row).sum() }
        };
        let used = gaps + items.iter().map(length).sum::<f32>();
        let first_free = inner.maybe_sub(used).unwrap_or(0.);
        loop {
            let (mut all_frozen, mut space) = (true, 0f32);
            let (mut grow, mut shrink) = (0f32, 0f32);
            for item in items.iter() {
                space += length(item);
                if !item.frozen {
                    all_frozen = false;
                    grow += item.grow;
                    shrink += item.shrink;
                }
            }
            if all_frozen {
                return;
            }
            let used = gaps + space;
            let left = inner.maybe_sub(used);
            // Factors that sum to less than 1 share only that part of the space.
            let free = if growing && grow < 1. {
                (first_free * grow - gaps).maybe_min(left)
            } else if shrinking && shrink < 1. {
                (first_free * shrink - gaps).maybe_max(left)
            } else {
                left.unwrap_or(wanted - used)
            };
            if free.is_normal() {
                if growing && grow > 0. {
                    for item in items.iter_mut().filter(|item| !item.frozen) {
                        item.target.set_main(row, item.basis + free * (item.grow / grow));
                    }
                } else if shrinking && shrink > 0. {
                    let factor = |item: &FlexItem| item.inner_basis * item.shrink;
                    let sum: f32 = items.iter().filter(|item| !item.frozen).map(factor).sum();
                    if sum > 0. {
                        for item in items.iter_mut().filter(|item| !item.frozen) {
                            item.target.set_main(row, item.basis + free * (factor(item) / sum));
                        }
                    }
                }
            }
            let mut total = 0f32;
            for item in items.iter_mut().filter(|item| !item.frozen) {
                let target = item.target.main(row);
                let clamped = target.maybe_clamp(item.least_main, item.max.main(row)).max(0.);
                item.violation = clamped - target;
                item.target.set_main(row, clamped);
                item.outer_target.set_main(row, clamped + item.margin.main(row).sum());
                total += item.violation;
            }
            for item in items.iter_mut().filter(|item| !item.frozen) {
                item.frozen = if total > 0. {
                    item.violation > 0.
                } else if total < 0. {
                    item.violation < 0.
                } else {
                    true
                };
            }
        }
    }

    /// Finds the cross size of an item before it is stretched.
    fn find_cross_size(&self, ui: &mut Ui, i: usize, known: Size<Option<f32>>, space: Size<AvailableSpace>) {
        let row = ROW;
        let item = &mut ui.layout_scratch.flex_items[i];
        // The line has the size of the container, so an item that fills it is not measured.
        if !self.wrap && known.cross(row).is_some() && item.stretches(row) && !item.aligns_by_baseline(row) {
            return;
        }
        let edges = (item.padding + item.border).cross(row).sum();
        let (min, max) = item.limits_by_ratio();
        let (min, max) = (min.cross(row), max.cross(row));
        let given = item.size.cross(row).maybe_clamp(min, max).maybe_max(edges);
        if let Some(size) = given {
            item.set_hypothetical_cross(row, size);
            return;
        }
        let margins = item.margin.cross(row).sum();
        let main_space = (self.size.main(row) - item.margin.main(row).sum()).max(0.);
        let inner_cross = self.inner.cross(row);
        let stretch = inner_cross.maybe_sub(margins).maybe_max(0.);
        let cross_space = match Keyword::new(item.size_style.cross(row), stretch, inner_cross) {
            Some(Keyword::Measure(room)) => room,
            _ => space.cross(row).map_definite_value(|v| (v - margins).max(0.)).maybe_clamp(min, max).maybe_max(edges),
        };
        let input = LayoutInput {
            known_dimensions: Size::NONE.with_main(row, Some(item.target.main(row))),
            known_dimensions_are_definite: self.definite(item),
            parent_size: self.inner,
            available_space: Size::all(cross_space).with_main(row, AvailableSpace::Definite(main_space)),
            ..LayoutInput::measure(SizingMode::ContentSize, RequestedAxis::along(!row))
        };
        let node = item.node;
        let size = ui.layout_child(node, &input).size.cross(row);
        ui.layout_scratch.flex_items[i].set_hypothetical_cross(row, size.maybe_clamp(min, max).max(edges));
    }

    /// Finds the baselines of the items of a row that are aligned by them. One such item alone is at the start.
    fn find_baselines(&self, ui: &mut Ui, l: usize, known: Size<Option<f32>>, space: Size<AvailableSpace>) {
        let items = ui.layout_scratch.flex_lines[l].items();
        if ui.layout_scratch.flex_items[items.clone()].iter().filter(|item| item.aligns_by_baseline(true)).count() <= 1
        {
            return;
        }
        for i in items {
            let item = ui.layout_scratch.flex_items[i];
            if !item.aligns_by_baseline(true) {
                continue;
            }
            let room =
                Size { width: AvailableSpace::Definite(self.size.width), height: space.height.maybe_set(known.height) };
            let input = LayoutInput {
                known_dimensions: Size { width: Some(item.target.width), height: Some(item.hypothetical.height) },
                known_dimensions_are_definite: self.definite(&item),
                parent_size: self.inner,
                available_space: room.maybe_sub(item.margin.sum_axes()).maybe_max(Size::ZERO),
                ..LayoutInput::unsized_layout(SizingMode::ContentSize)
            };
            let output = ui.layout_child(item.node, &input);
            ui.drop_candidates(&output);
            let height = output.size.height;
            let baseline = child_baseline(output.baseline, height, item.overflow.y).unwrap_or(height);
            ui.layout_scratch.flex_items[i].baseline = baseline + item.margin.top;
        }
    }

    /// Finds the cross size of each line.
    fn size_lines(&self, items: &[FlexItem], lines: &mut [FlexLine], known: Size<Option<f32>>) {
        let row = ROW;
        let (min, max) = (self.min.cross(row), self.max.cross(row));
        if let (false, Some(size)) = (self.wrap, known.cross(row)) {
            lines[0].cross = (size.maybe_clamp(min, max) - self.inset.cross(row).sum()).max(0.);
            return;
        }
        for line in lines.iter_mut() {
            let items = &items[line.items()];
            let top = items.iter().map(|item| item.baseline).fold(0f32, f32::max);
            let size = |item: &FlexItem| {
                let size = item.outer_hypothetical.cross(row);
                if item.aligns_by_baseline(row) { top - item.baseline + size } else { size }
            };
            line.cross = items.iter().map(size).fold(0f32, f32::max);
        }
        if !self.wrap {
            let inset = self.inset.cross(row).sum();
            lines[0].cross = lines[0].cross.maybe_clamp(min.maybe_sub(inset), max.maybe_sub(inset));
        }
    }

    /// Gives the lines the space the container has left across, when they stretch.
    fn stretch_lines(&self, lines: &mut [FlexLine], known: Size<Option<f32>>) {
        if self.align_content != AlignContent::STRETCH {
            return;
        }
        let row = ROW;
        let (min, max) = (self.min.cross(row), self.max.cross(row));
        let room = known
            .cross(row)
            .or(min)
            .maybe_clamp(min, max)
            .maybe_sub(self.inset.cross(row).sum())
            .maybe_max(0.)
            .unwrap_or(0.);
        let gaps = Self::gaps(self.gap.cross(row), lines.len());
        let used = lines.iter().map(|line| line.cross).sum::<f32>() + gaps;
        if used < room {
            let part = (room - used) / lines.len() as f32;
            lines.iter_mut().for_each(|line| line.cross += part);
        }
    }

    /// The cross size of an item: that of its line if it stretches, else the one found before.
    fn used_cross_size(&self, style: &Style, item: &FlexItem, line: f32) -> f32 {
        let row = ROW;
        if !item.stretches(row) {
            return item.hypothetical.cross(row);
        }
        let adjust = box_sizing_adjustment(style, (item.padding + item.border).sum_axes());
        let max = style.max_size.resolve(self.inner).maybe_add(adjust);
        (line - item.margin.cross(row).sum()).max(0.).maybe_clamp(item.min.cross(row), max.cross(row))
    }

    /// Shares out the space a line has left along the main axis: to auto margins, else as `justify-content` says.
    fn justify(&self, items: &mut [FlexItem]) {
        let row = ROW;
        let gap = self.gap.main(row);
        let count = items.len();
        let used = Self::gaps(gap, count) + items.iter().map(|item| item.outer_target.main(row)).sum::<f32>();
        let mut free = self.inner_size.main(row) - used;
        let autos = |item: &FlexItem| {
            let auto = item.margin_is_auto.main(row);
            usize::from(auto.start) + usize::from(auto.end)
        };
        let autos = items.iter().map(autos).sum::<usize>();
        if free > 0. && autos > 0 {
            let part = free / autos as f32;
            for item in items.iter_mut() {
                let auto = item.margin_is_auto.main(row);
                let (start, end) = main_sides(&mut item.margin, row);
                if auto.start {
                    *start = part;
                }
                if auto.end {
                    *end = part;
                }
            }
            free = 0.;
        }
        let keyword = alignment_fallback(free, count, self.justify_content);
        for (i, item) in items.iter_mut().enumerate() {
            let first = if self.reverse { i + 1 == count } else { i == 0 };
            item.offset.set_main(row, alignment_offset(free, count, gap, keyword, self.reverse, first));
        }
    }

    /// Shares out the space each item has left across its line: to auto margins, else as `align-self` says.
    fn align_across(&self, items: &mut [FlexItem], line: f32) {
        let row = ROW;
        let top = items.iter().map(|item| item.baseline).fold(0f32, f32::max);
        let below = items
            .iter()
            .filter(|item| item.aligns_by_baseline(row))
            .map(|item| item.outer_target.cross(row) - item.baseline)
            .fold(0f32, f32::max);
        for item in items {
            let free = line - item.outer_target.cross(row);
            let auto = item.margin_is_auto.cross(row);
            let (start, end) = main_sides(&mut item.margin, !row);
            match (auto.start, auto.end) {
                (true, true) => (*start, *end) = (free / 2., free / 2.),
                (true, false) => *start = free,
                (false, true) => *end = free,
                (false, false) => {
                    let offset = self.cross_offset(item, free, top, below);
                    item.offset.set_cross(row, offset);
                }
            }
        }
    }

    /// Where an item with `free` space across its line starts. `top` and `below` are the greatest
    /// distances from the baseline to the start and to the end of the items aligned by it.
    fn cross_offset(&self, item: &FlexItem, free: f32, top: f32, below: f32) -> f32 {
        use AlignItemsKeyword as K;
        let row = ROW;
        let swapped = !row && self.rtl;
        let flex_swapped = self.wrap_reverse != swapped;
        let safe = item.align.safety == AlignmentSafety::Safe && free < 0.;
        let at_end = match if safe { K::Start } else { item.align.keyword } {
            K::Start | K::SelfStart => swapped,
            K::End | K::SelfEnd => !swapped,
            K::FlexStart | K::Stretch | K::Normal => flex_swapped,
            K::FlexEnd => !flex_swapped,
            K::Center => return free / 2.,
            K::Baseline if row && self.wrap_reverse => {
                return free + item.outer_target.cross(row) - below - item.baseline;
            }
            K::Baseline if row => return top - item.baseline,
            // A column has no baselines across it.
            K::Baseline => self.wrap_reverse != (swapped && !self.wrap),
        };
        if at_end { free } else { 0. }
    }

    /// Finds the cross size of the container. Returns the sum of the lines without the gaps.
    fn set_cross_size(&mut self, lines: &[FlexLine], known: Size<Option<f32>>) -> f32 {
        let row = ROW;
        let gaps = Self::gaps(self.gap.cross(row), lines.len());
        let total = lines.iter().map(|line| line.cross).sum::<f32>();
        let inset = self.inset.cross(row).sum();
        let outer = known
            .cross(row)
            .unwrap_or(total + gaps + inset)
            .maybe_clamp(self.min.cross(row), self.max.cross(row))
            .max(inset - self.gutter.cross(row));
        self.size.set_cross(row, outer);
        self.inner_size.set_cross(row, (outer - inset).max(0.));
        total
    }

    /// Places the lines across the container as `align-content` says.
    fn align_lines(&self, lines: &mut [FlexLine], total: f32) {
        let gap = self.gap.cross(ROW);
        let count = lines.len();
        let free = self.inner_size.cross(ROW) - total - Self::gaps(gap, count);
        let keyword = alignment_fallback(free, count, self.align_content);
        for (i, line) in lines.iter_mut().enumerate() {
            let first = if self.wrap_reverse { i + 1 == count } else { i == 0 };
            line.offset = alignment_offset(free, count, gap, keyword, self.wrap_reverse, first);
        }
    }

    /// Lays out and places the items of all lines. Returns the scrollable overflow.
    fn place_items(&self, ui: &mut Ui, lines: Range<usize>) -> Rect<f32> {
        let row = ROW;
        let rtl_column = !row && self.rtl;
        let mut across =
            if rtl_column { self.size.width - self.inset.cross(row).end } else { self.inset.cross(row).start };
        let mut overflow = Rect::ZERO;
        let count = lines.len();
        for k in 0..count {
            let l = if self.wrap_reverse { lines.end - 1 - k } else { lines.start + k };
            let line = ui.layout_scratch.flex_lines[l];
            if rtl_column {
                across -= line.offset + line.cross;
            }
            let mut along =
                if row && self.rtl { self.size.width - self.inset.main(row).end } else { self.inset.main(row).start };
            // The place of a line in a column that runs right to left has its offset in it already.
            let offset = if rtl_column { 0. } else { line.offset };
            let items = line.items();
            for k in 0..items.len() {
                let i = if self.reverse { items.end - 1 - k } else { items.start + k };
                self.place_item(ui, i, &mut along, (across, offset), &mut overflow);
            }
            if !rtl_column {
                across += line.offset + line.cross;
            }
        }
        // The padding after the content can be scrolled to, so it counts as overflow of a box that scrolls.
        if self.scrolls {
            overflow.right += if self.rtl {
                self.inset.left - self.border.left - self.gutter.width
            } else {
                self.inset.right - self.border.right - self.gutter.width
            };
            overflow.bottom += self.inset.bottom - self.border.bottom - self.gutter.height;
        }
        overflow
    }

    /// Lays out and places one item. `along` is the place the item before it ended at,
    /// and `line` is the place of its line and the offset that comes on top.
    fn place_item(&self, ui: &mut Ui, i: usize, along: &mut f32, line: (f32, f32), overflow: &mut Rect<f32>) {
        let row = ROW;
        let rtl_row = row && self.rtl;
        let item = &ui.layout_scratch.flex_items[i];
        let node = item.node;
        let input = LayoutInput {
            known_dimensions: item.target.map(Some),
            known_dimensions_are_definite: self.definite(item),
            parent_size: self.inner,
            available_space: (self.size - item.margin.sum_axes()).map(|s| AvailableSpace::Definite(s.max(0.))),
            ..LayoutInput::unsized_layout(SizingMode::ContentSize)
        };
        let output = ui.layout_child(node, &input);
        let size = output.size;
        let scratch = &mut ui.layout_scratch;
        let item = &mut scratch.flex_items[i];
        let (margin, offset) = (item.margin.main(row), item.offset.main(row));
        let main = if rtl_row {
            *along - offset - margin.end - item.moved.main(row) - size.width
        } else {
            *along + offset + margin.start + item.moved.main(row)
        };
        let cross_start = line.0 + item.offset.cross(row) + line.1 + item.margin.cross(row).start;
        let cross = cross_start + item.moved.cross(row);
        let location = if row { Point { x: main, y: cross } } else { Point { x: cross, y: main } };
        let inner_baseline = child_baseline(output.baseline, size.height, item.overflow.y).unwrap_or(size.height);
        let top = if row { cross_start } else { *along + offset + margin.start };

        let candidates = scratch.candidates.len() - output.candidates as usize;
        scratch.candidates[candidates..].iter_mut().for_each(|c| c.translate(location));
        item.baseline = top + inner_baseline;
        item.candidates = (candidates as u32, output.candidates);

        let step = offset + margin.sum() + size.main(row);
        if rtl_row {
            *along -= step;
        } else {
            *along += step;
        }
        let x = if self.rtl {
            self.size.width - (location.x + size.width) - self.border.right
        } else {
            location.x - self.border.left
        };
        let from_start = Point { x, y: location.y - self.border.top };
        let style = &ui.nodes[node as usize].style;
        let rect = output.scrollable_overflow_rect;
        *overflow = overflow.union(overflow_contribution(style, from_start, size, rect, self.scrolls));
        let layout = Layout {
            location,
            size,
            scrollable_overflow_rect: rect,
            scrollbar_size: style.scrollbar_gutter(),
            border: item.border,
            padding: item.padding,
        };
        ui.set_layout(node, &layout);
    }

    /// Puts the boxes out of the flow in the order of the children. Those below the items lie in the scratch from `first`
    /// on, in the order the items were placed. The children that are out of the flow themselves come between them.
    fn collect_candidates(&self, ui: &mut Ui, n: u32, first_item: usize, first: usize) {
        let end = ui.layout_scratch.candidates.len();
        let mut next = first_item;
        for order in 0..ui.nodes[n as usize].children.len() {
            let child = ui.nodes[n as usize].children[order];
            let node = &ui.nodes[child as usize];
            if node.style.display == Display::None {
                continue;
            }
            if node.style.position.is_out_of_flow() {
                let position = node.style.position;
                let place = self.static_place(&node.style);
                let node = ui.id(child);
                ui.layout_scratch.candidates.push(Candidate { node, position, place });
                continue;
            }
            let item = &ui.layout_scratch.flex_items[next];
            debug_assert!(item.order == order as u32);
            let (from, count) = (item.candidates.0 as usize, item.candidates.1 as usize);
            ui.layout_scratch.candidates.extend_from_within(from..from + count);
            next += 1;
        }
        let len = ui.layout_scratch.candidates.len();
        ui.layout_scratch.candidates.copy_within(end..len, first);
        ui.layout_scratch.candidates.cut(first + len - end);
    }

    /// Where a child out of the flow would be if it was the only item.
    fn static_place(&self, style: &Style) -> Point<StaticPosition> {
        use AlignContentKeyword as C;
        use AlignItemsKeyword as K;
        let row = ROW;
        let within = |inset: Line<f32>, size: f32| Line { start: inset.start, end: size - inset.end };
        let edge = |at_end: bool| if at_end { StaticEdge::End } else { StaticEdge::Start };
        let (rtl_row, rtl_column) = (row && self.rtl, !row && self.rtl);

        let reversed = self.reverse != rtl_row;
        let main = match self.justify_content.keyword {
            C::Start => edge(rtl_row),
            C::End => edge(!rtl_row),
            C::FlexStart | C::SpaceBetween | C::Normal | C::Stretch => edge(reversed),
            C::FlexEnd => edge(!reversed),
            C::SpaceEvenly | C::SpaceAround | C::Center => StaticEdge::Center,
        };
        let align = self.align_item(style);
        let reversed = self.wrap_reverse != rtl_column;
        let cross = match align.keyword {
            K::Start | K::Baseline | K::SelfStart => edge(rtl_column),
            K::End | K::SelfEnd => edge(!rtl_column),
            K::Stretch | K::FlexStart | K::Normal => edge(reversed),
            K::FlexEnd => edge(!reversed),
            K::Center => StaticEdge::Center,
        };
        let main = StaticPosition::at(within(self.inset.main(row), self.size.main(row)), main);
        let area = within(self.inset.cross(row), self.size.cross(row));
        let cross = StaticPosition { area, edge: cross, safety: align.safety };
        if row { Point { x: main, y: cross } } else { Point { x: cross, y: main } }
    }

    /// The first baseline: that of the line nearest to the start, which is the last one when the lines are reversed.
    fn baseline(&self, ui: &Ui, lines: Range<usize>) -> Option<f32> {
        let lines = &ui.layout_scratch.flex_lines[lines];
        let line = if self.wrap_reverse { lines.last() } else { lines.first() }?;
        let items = &ui.layout_scratch.flex_items[line.items()];
        let item = if ROW {
            items.iter().find(|item| item.aligns_by_baseline(true)).or(items.first())
        } else if self.reverse {
            items.last()
        } else {
            items.first()
        };
        item.map(|item| item.baseline)
    }
}

/// The start and the end of `sides` along the main axis.
fn main_sides(sides: &mut Rect<f32>, row: bool) -> (&mut f32, &mut f32) {
    if row { (&mut sides.left, &mut sides.right) } else { (&mut sides.top, &mut sides.bottom) }
}
