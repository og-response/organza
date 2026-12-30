//! Layout of a box that has content of its own and no children. Follows `compute/leaf.rs` of Taffy; see NOTICE.

use crate::layout_math::{Maybe, box_sizing_adjustment};
use crate::layout_types::{AvailableSpace, LayoutInput, LayoutOutput, RunMode, SizingMode};
use crate::style::{Display, Rect, Size, Style};

/// Lays out a box whose content `measure` sizes, from the sizes that are known and the room there is. With the size
/// it gives the first baseline of the content, from the content's top, if it has one.
pub(crate) fn compute_leaf(
    input: &LayoutInput,
    style: &Style,
    measure: impl FnOnce(Size<Option<f32>>, Size<AvailableSpace>) -> (Size<f32>, Option<f32>),
) -> LayoutOutput {
    let (parent, known) = (input.parent_size, input.known_dimensions);
    let padding = style.padding.resolve_or_zero(parent.width);
    let border = style.border.resolve_or_zero(parent.width);
    let edges = (padding + border).sum_axes();
    let (size, min, max, ratio) = if input.sizing_mode == SizingMode::InherentSize {
        let (adjust, ratio) = (box_sizing_adjustment(style, edges), style.aspect_ratio);
        let size = style.size.resolve(parent).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        let min = style.min_size.resolve(parent).maybe_apply_aspect_ratio(ratio).maybe_add(adjust);
        (known.or(size), min, style.max_size.resolve(parent).maybe_add(adjust), ratio)
    } else {
        (known, Size::NONE, Size::NONE, None)
    };

    let gutter = style.scrollbar_gutter();
    let mut inset = padding + border;
    inset.right += gutter.width;
    inset.bottom += gutter.height;
    let inset = inset.sum_axes();

    let over_zero = |v: Option<f32>| v.is_some_and(|v| v > 0.);
    let margins_stay_apart = style.display != Display::Block
        || style.is_scroll_container()
        || style.position.is_out_of_flow()
        || style.contain.contains_scrollable_overflow()
        || padding.top > 0.
        || padding.bottom > 0.
        || border.top > 0.
        || border.bottom > 0.
        || over_zero(size.height)
        || over_zero(min.height);

    let measuring = input.run_mode == RunMode::ComputeSize;
    if let (true, true, Some(width), Some(height)) = (measuring, margins_stay_apart, size.width, size.height) {
        return LayoutOutput::from_outer_size(Size { width, height }.maybe_clamp(min, max).maybe_max(edges));
    }

    let room = |size: Option<f32>, open: AvailableSpace, min: Option<f32>, max: Option<f32>, inset: f32| {
        open.maybe_set(size).map_definite_value(|v| v.maybe_clamp(min, max) - inset)
    };
    let (content, baseline) = measure(
        if measuring { known } else { Size::NONE },
        Size {
            width: room(size.width, input.available_space.width, min.width, max.width, inset.width),
            height: room(size.height, input.available_space.height, min.height, max.height, inset.height),
        },
    );
    let clamped = size.unwrap_or(content + inset).maybe_clamp(min, max);
    let by_ratio = ratio.map_or(0., |ratio| clamped.width / ratio);
    let outer = Size { width: clamped.width, height: clamped.height.max(by_ratio) }.maybe_max(edges);

    // The padding after the content can be scrolled to, so it counts as overflow of a box that scrolls.
    let (start, end) =
        if style.direction.is_rtl() { (padding.right, padding.left) } else { (padding.left, padding.right) };
    let scrolls = style.is_scroll_container();
    LayoutOutput {
        scrollable_overflow_rect: Rect {
            left: 0.,
            right: start + content.width + if scrolls { end } else { 0. },
            top: 0.,
            bottom: padding.top + content.height + if scrolls { padding.bottom } else { 0. },
        },
        baseline: baseline.map(|below_top| border.top + padding.top + below_top),
        margins_can_collapse_through: !margins_stay_apart && outer.height == 0. && content.height == 0.,
        ..LayoutOutput::from_outer_size(outer)
    }
}
