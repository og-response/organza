//! Layout of the top of a page against the viewport. Follows `compute_root_layout` of Taffy; see NOTICE.

use crate::absolute_layout::{Holder, place_candidates, place_out_of_flow};
use crate::layout_math::Sizes;
use crate::layout_types::{
    AvailableSpace, Candidate, Layout, LayoutInput, Line, PlacingArea, SizingMode, StaticEdge, StaticPosition,
};
use crate::style::{Display, Overflow, Point, Position, Size};
use crate::tree::Ui;

/// Lays out `n`, which has no parent, in a page of the size `viewport`. The page also places the boxes out of the
/// flow that no box below placed.
pub(crate) fn compute_root(ui: &mut Ui, n: u32, viewport: Size<f32>) {
    let style = &ui.nodes[n as usize].style;
    let (position, direction, overflow) = (style.position, style.direction, style.overflow);
    let (layout, candidates) = if position.is_out_of_flow() {
        // Without an inset, the box starts at the corner of the page.
        let (at, edge) = if direction.is_rtl() { (viewport.width, StaticEdge::End) } else { (0., StaticEdge::Start) };
        let place = Point {
            x: StaticPosition::at(Line::all(at), edge),
            y: StaticPosition::at(Line::all(0.), StaticEdge::Start),
        };
        let candidate = Candidate { node: ui.id(n), position, place };
        let area = PlacingArea { size: viewport, offset: Point::ZERO };
        let overflow = Point { x: Overflow::Visible, y: Overflow::Visible };
        place_out_of_flow(ui, &candidate, &Holder { area, direction, overflow })
    } else {
        lay_out_in_flow(ui, n, viewport)
    };
    if candidates > 0 {
        let size = Size {
            width: (viewport.width - layout.scrollbar_size.width).max(0.),
            height: (viewport.height - layout.scrollbar_size.height).max(0.),
        };
        let area = PlacingArea { size, offset: Point { x: -layout.location.x, y: -layout.location.y } };
        place_candidates(ui, candidates, &Holder { area, direction, overflow }, |_| true);
    }
}

/// Lays out a top node that is in the flow. Returns its layout, and how many boxes are left to place.
fn lay_out_in_flow(ui: &mut Ui, n: u32, viewport: Size<f32>) -> (Layout, u32) {
    let style = &ui.nodes[n as usize].style;
    let padding = style.padding.resolve_or_zero(viewport.width);
    let border = style.border.resolve_or_zero(viewport.width);
    let margin = style.margin.resolve_or_zero(viewport.width);
    let parent_size = viewport.map(Some);
    let room = (viewport - margin.sum_axes()).map(|v| v.max(0.));
    let mut known_dimensions = Size::NONE;
    if style.display == Display::Block {
        // A block fills the width.
        let edges = (padding + border).sum_axes();
        let sizes = Sizes::new(style, parent_size, edges);
        let own = sizes.size.maybe_clamp(sizes.min, sizes.max);
        let fill = Size { width: Some(room.width), height: None };
        known_dimensions = sizes.pinned().or(own).or(fill).maybe_max(edges);
    }
    let input = LayoutInput {
        known_dimensions,
        parent_size,
        available_space: room.map(AvailableSpace::Definite),
        ..LayoutInput::unsized_layout(SizingMode::InherentSize)
    };
    let output = ui.layout_child(n, &input);

    let style = &ui.nodes[n as usize].style;
    let rtl = style.direction.is_rtl();
    let x = if rtl { viewport.width - output.size.width - margin.right } else { margin.left };
    let mut location = Point { x, y: margin.top };
    if style.position == Position::Relative {
        let inset = style.inset.resolve_insets(viewport);
        let back = |v: Option<f32>| v.map(|v| -v);
        let x = if rtl { back(inset.right).or(inset.left) } else { inset.left.or(back(inset.right)) };
        location.x += x.unwrap_or(0.);
        location.y += inset.top.or(back(inset.bottom)).unwrap_or(0.);
    }
    let layout = Layout {
        location,
        size: output.size,
        scrollable_overflow_rect: output.scrollable_overflow_rect,
        scrollbar_size: style.scrollbar_gutter(),
        border,
        padding,
    };
    ui.set_layout(n, &layout);
    (layout, output.candidates)
}
