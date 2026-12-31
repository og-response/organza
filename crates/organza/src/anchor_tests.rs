//! Anchored overlays: where they sit against their anchor and the window, and
//! how they follow it. On the headless `FakeText` backend, in an 800 by 600 window.

use crate::style;
use crate::text::FakeText;
use crate::*;

const GAP: f32 = 4.;

fn ui_of(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

/// A page with one anchor, a box at (`x`, `y`) of 80 by 30.
fn page_with_anchor(x: f32, y: f32, slot: &Slot) -> El {
    div().size_full().child(div().absolute().left(x).top(y).w(80.).h(30.).slot(slot))
}

fn anchored(node: NodeId, align: AnchorAlign, match_width: bool) -> Overlay {
    Overlay { anchor: Some(Anchor { node, gap: GAP, align, match_width }), ..Default::default() }
}

fn bounds_of(ui: &Ui, id: NodeId) -> Rect {
    ui.bounds(id).expect("live")
}

#[test]
fn an_overlay_sits_gap_px_below_its_anchor_and_starts_at_its_left_edge() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), Rect::new(100., 134., 50., 40.));
}

#[test]
fn an_overlay_is_placed_by_the_first_prepare_and_by_layout_alone() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.layout();
    assert_eq!(bounds_of(&ui, o).y, 134., "layout() alone places it");
}

#[test]
fn an_overlay_goes_above_when_it_does_not_fit_below_and_never_covers_its_anchor() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 560., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let r = bounds_of(&ui, o);
    assert_eq!(r, Rect::new(100., 516., 50., 40.), "its bottom is gap px above the anchor top at 560");
    assert!(r.bottom() <= 560.);
}

#[test]
fn an_overlay_that_fits_nowhere_below_or_above_takes_the_side_with_more_room_cut_to_it() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 500., &a));
    let o = ui.open_overlay(div().w(50.).h(600.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let r = bounds_of(&ui, o);
    assert_eq!((r.y, r.h), (8., 488.), "above, from the window's top margin to gap px over the anchor");
    assert!(r.bottom() <= 500.);
}

#[test]
fn an_overlay_below_is_cut_to_the_room_below_when_that_side_has_more_room() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 50., &a));
    let o = ui.open_overlay(div().w(50.).h(600.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let r = bounds_of(&ui, o);
    assert_eq!((r.y, r.h), (84., 508.), "below, down to 8 px above the window's bottom");
}

#[test]
fn an_overlay_that_ignores_the_pointer_lies_over_an_anchor_with_no_room_around_it() {
    let a = Slot::default();
    let mut ui = ui_of(div().size_full().slot(&a));
    let anchor = a.get().unwrap();
    let tip = ui.open_overlay(div().w(50.).h(40.).ignore_pointer(), anchored(anchor, AnchorAlign::Center, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, tip), Rect::new(375., 552., 50., 40.), "whole, 8 px above the window's bottom");
    let tall = ui.open_overlay(div().w(50.).h(900.).ignore_pointer(), anchored(anchor, AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, tall), Rect::new(8., 8., 50., 584.), "cut to the window less 8 px on each side");
}

#[test]
fn an_overlay_that_ignores_the_pointer_still_goes_below_or_above_when_it_fits_there() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 560., &a));
    let tip =
        ui.open_overlay(div().w(50.).h(40.).ignore_pointer(), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, tip).bottom(), 560. - GAP);
}

#[test]
fn a_centred_overlay_has_its_centre_on_the_anchor_centre() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(60.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Center, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).x, 110., "the anchor centre is at 140");
}

#[test]
fn an_overlay_at_the_end_has_its_right_edge_on_the_anchor_right_edge() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(60.).h(40.), anchored(a.get().unwrap(), AnchorAlign::End, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).right(), bounds_of(&ui, a.get().unwrap()).right());
}

#[test]
fn across_it_keeps_8_px_from_both_window_edges() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(0., 100., &a));
    let left = ui.open_overlay(div().w(60.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, left).x, 8.);

    let b = Slot::default();
    let mut ui = ui_of(page_with_anchor(780., 100., &b));
    let right = ui.open_overlay(div().w(60.).h(40.), anchored(b.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, right).right(), 800. - 8., "its right edge is 8 px from the window's");
}

#[test]
fn the_width_is_at_most_the_window_less_16_px() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(900.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let r = bounds_of(&ui, o);
    assert_eq!((r.x, r.w), (8., 784.));
}

#[test]
fn the_elements_own_max_width_still_holds() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(900.).max_w(300.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).w, 300.);
}

#[test]
fn match_width_makes_it_at_least_the_anchor_width_within_the_window() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, true));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).w, 80., "the anchor is 80 wide");

    let wide = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &wide).child(div().absolute().left(0.).top(200.).w(900.).h(10.)));
    let anchor = wide.get().unwrap();
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(anchor, AnchorAlign::Start, true));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).w, 80.);
}

#[test]
fn match_width_never_goes_past_the_window_less_16_px_nor_the_max_width() {
    let a = Slot::default();
    let root = div().size_full().child(div().absolute().left(0.).top(100.).w(790.).h(30.).slot(&a));
    let mut ui = ui_of(root);
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, true));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).w, 784.);

    let b = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &b));
    let o = ui.open_overlay(div().w(50.).max_w(60.).h(40.), anchored(b.get().unwrap(), AnchorAlign::Start, true));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).w, 60., "the element's max width holds over match_width");
}

#[test]
fn its_least_width_gives_way_to_the_window_and_comes_back_with_it() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(0., 100., &a));
    let o = ui.open_overlay(div().min_w(500.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    for (window, width) in [(800., 500.), (300., 284.), (800., 500.)] {
        ui.set_viewport(size(window, 600.), 1.);
        ui.prepare();
        assert_eq!((bounds_of(&ui, o).x, bounds_of(&ui, o).w), (8., width), "in a window {window} wide");
    }
}

#[test]
fn it_follows_its_anchor_when_the_anchor_moves() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    ui.set_style(a.get().unwrap(), |s| s.position = style::Position::Absolute);
    ui.set_style(a.get().unwrap(), |s| s.inset.left = style::LengthPercentageAuto::Length(300.));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), Rect::new(300., 134., 50., 40.));
}

#[test]
fn it_follows_its_anchor_when_the_anchor_is_resized() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    ui.set_style(a.get().unwrap(), |s| s.size.height = style::Dimension::Length(60.));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).y, 164.);
}

#[test]
fn it_follows_its_anchor_when_the_anchor_scrolls() {
    let (list, a) = (Slot::default(), Slot::default());
    let root = div().size_full().child(
        div()
            .absolute()
            .left(0.)
            .top(0.)
            .w(200.)
            .h(100.)
            .overflow_y_scroll()
            .slot(&list)
            .child(div().h(300.).child(div().absolute().left(0.).top(200.).w(80.).h(30.).slot(&a))),
    );
    let mut ui = ui_of(root);
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let before = bounds_of(&ui, o).y;
    ui.scroll_to(list.get().unwrap(), 50.);
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).y, before - 50.);
}

#[test]
fn it_follows_the_window_when_the_window_is_resized() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 560., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).y, 516.);
    ui.set_viewport(size(800., 800.), 1.);
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).y, 594., "now it fits below");
}

#[test]
fn it_follows_its_own_content_when_that_changes_size() {
    let (a, inner) = (Slot::default(), Slot::default());
    let mut ui = ui_of(page_with_anchor(100., 560., &a));
    let o = ui.open_overlay(
        div().w(50.).child(div().w(10.).h(20.).slot(&inner)),
        anchored(a.get().unwrap(), AnchorAlign::Start, false),
    );
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).y, 560. - GAP - 20.);
    ui.set_style(inner.get().unwrap(), |s| s.size.height = style::Dimension::Length(60.));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).y, 560. - GAP - 60., "the bottom stays gap px above the anchor");
}

#[test]
fn a_still_frame_runs_no_layout_for_the_overlay() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 0);
}

#[test]
fn a_move_is_placed_in_at_most_three_layouts() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    ui.set_style(a.get().unwrap(), |s| s.inset.left = style::LengthPercentageAuto::Length(300.));
    ui.prepare();
    assert!(ui.stats().layout_runs <= 3, "{:?}", ui.stats());
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 0);
}

#[test]
fn a_window_too_small_for_any_room_gives_a_zero_height_and_no_panic() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(10., 10., &a));
    ui.set_viewport(size(100., 16.), 1.);
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).h, 0.);
}

#[test]
fn an_anchor_that_is_gone_leaves_the_overlay_where_it_is() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let before = bounds_of(&ui, o);
    ui.remove(a.get().unwrap());
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), before);
}

#[test]
fn an_overlay_without_an_anchor_is_placed_where_its_style_puts_it() {
    let mut ui = ui_of(div().size_full());
    let o = ui.open_overlay(div().absolute().left(10.).top(20.).w(50.).h(30.), Overlay::default());
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), Rect::new(10., 20., 50., 30.));
}

// Overlays anchored to a node inside another anchored overlay.

struct Nested {
    ui: Ui,
    list: Slot,
    inner: Slot,
    b: NodeId,
}

/// A list holding a button at `y`. Overlay A hangs from the button and holds
/// `inner`; overlay B hangs from `inner`. One `layout()` call places them.
fn nested(y: f32, window_h: f32) -> Nested {
    let (list, button, inner) = (Slot::default(), Slot::default(), Slot::default());
    let page = div().size_full().child(
        div()
            .absolute()
            .left(0.)
            .top(0.)
            .w(800.)
            .h(600.)
            .overflow_y_scroll()
            .slot(&list)
            .child(div().h(1000.).child(div().absolute().left(100.).top(y).w(80.).h(30.).slot(&button))),
    );
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., window_h), 1., page);
    ui.prepare();
    let panel = div().w(120.).h(200.).flex_col().child(div().h(20.)).child(div().h(30.).slot(&inner));
    ui.open_overlay(panel, anchored(button.get().unwrap(), AnchorAlign::Start, false));
    let b = ui.open_overlay(div().w(40.).h(20.), anchored(inner.get().unwrap(), AnchorAlign::Start, false));
    ui.layout();
    Nested { ui, list, inner, b }
}

fn assert_b_under_inner(n: &Nested) {
    let i = bounds_of(&n.ui, n.inner.get().unwrap());
    let r = bounds_of(&n.ui, n.b);
    assert_eq!((r.x, r.y), (i.x, i.bottom() + GAP), "B sits under its anchor inside A: {r:?} under {i:?}");
}

#[test]
fn a_nested_anchor_is_in_place_after_one_layout_on_open() {
    let n = nested(100., 600.);
    assert_b_under_inner(&n);
}

#[test]
fn a_nested_anchor_is_in_place_after_one_layout_when_its_anchor_scrolls() {
    let mut n = nested(100., 600.);
    n.ui.scroll_to(n.list.get().unwrap(), 50.);
    n.ui.layout();
    assert_b_under_inner(&n);
}

#[test]
fn a_nested_anchor_is_in_place_after_one_layout_when_the_window_is_resized() {
    let mut n = nested(100., 600.);
    n.ui.set_viewport(size(800., 250.), 1.);
    n.ui.layout();
    assert_b_under_inner(&n);
}

#[test]
fn a_nested_anchor_is_in_place_after_one_layout_when_its_anchor_flips_above() {
    let mut n = nested(250., 600.);
    assert_eq!(bounds_of(&n.ui, n.inner.get().unwrap()).y, 284. + 20., "A starts below the button");
    n.ui.set_viewport(size(800., 300.), 1.);
    n.ui.layout();
    let a_top = bounds_of(&n.ui, n.inner.get().unwrap()).y - 20.;
    assert!(a_top < 250., "A flipped above the button: {a_top}");
    assert_b_under_inner(&n);
}

#[test]
fn a_settled_nested_pair_runs_no_layout() {
    let mut n = nested(100., 600.);
    n.ui.prepare();
    n.ui.prepare();
    assert_eq!(n.ui.stats().layout_runs, 0, "the frame after the settled one runs no layout");
    assert_b_under_inner(&n);
}

#[test]
fn an_anchor_that_dies_while_measuring_leaves_the_overlay_at_its_last_place() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let before = bounds_of(&ui, o);
    ui.set_style(a.get().unwrap(), |s| s.inset.left = style::LengthPercentageAuto::Length(300.));
    ui.remove(a.get().unwrap());
    ui.layout();
    assert_eq!(bounds_of(&ui, o), before, "the anchor is gone, so the overlay stays where it was");
}

#[test]
fn an_anchor_that_dies_before_the_first_placement_leaves_the_overlay_where_its_style_puts_it() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let id = a.get().unwrap();
    let o = ui.open_overlay(div().absolute().left(10.).top(20.).w(50.).h(40.), anchored(id, AnchorAlign::Start, false));
    ui.remove(id);
    ui.layout();
    assert_eq!(bounds_of(&ui, o), Rect::new(10., 20., 50., 40.));
}

#[test]
fn an_overlay_is_placed_from_the_drawn_box_of_a_scaled_anchor() {
    let a = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().absolute().left(100.).top(100.).w(80.).h(30.).scale(2.).slot(&a)));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), Rect::new(60., 149., 50., 40.), "the anchor is drawn at 60, 85 by 160 by 60");
}

#[test]
fn an_anchor_partly_outside_the_window_counts_only_its_part_inside() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(-50., 100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Center, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).x, 8., "the anchor counts as x 0 to 30, so the overlay is held at the 8 px edge");
}

#[test]
fn an_anchor_fully_outside_the_window_counts_as_a_line_on_the_nearest_edge() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(900., -100., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(
        bounds_of(&ui, o),
        Rect::new(742., 8., 50., 40.),
        "a line at x 800, y 0: the overlay keeps 8 px from the right and top edges"
    );
}

#[test]
fn an_anchor_fully_below_the_window_puts_the_overlay_above_it_inside_the_window() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 600., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(
        bounds_of(&ui, o),
        Rect::new(100., 552., 50., 40.),
        "a line at y 600: the overlay ends 8 px above the window's bottom"
    );
}

#[test]
fn a_placed_overlay_keeps_its_place_while_its_anchor_is_hidden_and_follows_it_when_shown_again() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 100., &a));
    let anchor = a.get().unwrap();
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(anchor, AnchorAlign::Start, false));
    ui.prepare();
    let placed = bounds_of(&ui, o);
    ui.set_style(anchor, |s| s.display = style::Display::None);
    ui.prepare();
    ui.set_style(anchor, |s| s.inset.left = style::LengthPercentageAuto::Length(300.));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), placed, "kept while the anchor is hidden");
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 0, "a still frame runs no layout");
    ui.set_style(anchor, |s| s.display = style::Display::Flex);
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), Rect::new(300., 134., 50., 40.), "follows the anchor again");
}

#[test]
fn a_third_nested_anchor_is_in_place_after_prepare() {
    let (button, inner, deep) = (Slot::default(), Slot::default(), Slot::default());
    let mut ui = ui_of(div().size_full().child(div().absolute().left(100.).top(100.).w(80.).h(30.).slot(&button)));
    let panel = div().w(120.).h(200.).flex_col().child(div().h(20.)).child(div().h(30.).slot(&inner));
    ui.open_overlay(panel, anchored(button.get().unwrap(), AnchorAlign::Start, false));
    let inner_panel = div().w(40.).h(20.).flex_col().child(div().h(10.).slot(&deep));
    ui.open_overlay(inner_panel, anchored(inner.get().unwrap(), AnchorAlign::Start, false));
    let c = ui.open_overlay(div().w(30.).h(10.), anchored(deep.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    let d = bounds_of(&ui, deep.get().unwrap());
    assert_eq!((bounds_of(&ui, c).x, bounds_of(&ui, c).y), (d.x, d.bottom() + GAP));
}

#[test]
fn an_anchor_at_or_past_the_bottom_edge_keeps_the_overlay_8_px_from_it() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., 350., &a));
    ui.set_viewport(size(800., 300.), 1.);
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), Rect::new(100., 252., 50., 40.), "its bottom is 8 px above the window's bottom");
}

#[test]
fn an_anchor_above_the_top_edge_keeps_the_overlay_8_px_from_it() {
    let a = Slot::default();
    let mut ui = ui_of(page_with_anchor(100., -50., &a));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o).y, 8., "its top is 8 px below the window's top");
}

#[test]
fn a_menu_on_an_anchor_with_no_room_on_either_side_lies_over_it_without_ignoring_the_pointer() {
    let a = Slot::default();
    let mut ui = ui_of(div().size_full().slot(&a));
    let menu = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, menu), Rect::new(8., 552., 50., 40.), "over the anchor, 8 px above the window's bottom");
}

#[test]
fn a_tall_menu_on_an_anchor_as_large_as_the_window_is_cut_to_the_window_less_16_px() {
    let a = Slot::default();
    let mut ui = ui_of(div().size_full().slot(&a));
    let menu = ui.open_overlay(div().w(50.).h(900.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, menu), Rect::new(8., 8., 50., 584.));
}

#[test]
fn a_pointer_ignoring_overlay_lies_over_an_anchor_with_room_on_neither_side_at_full_height() {
    let a = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().absolute().left(20.).top(20.).w(100.).h(60.).slot(&a)));
    ui.set_viewport(size(300., 100.), 1.);
    let tip =
        ui.open_overlay(div().w(50.).h(40.).ignore_pointer(), anchored(a.get().unwrap(), AnchorAlign::Start, false));
    ui.prepare();
    assert_eq!(
        bounds_of(&ui, tip),
        Rect::new(20., 52., 50., 40.),
        "whole, over the anchor, 8 px above the window's bottom"
    );
}

#[test]
fn a_menu_with_32_px_of_room_is_cut_to_it_and_one_with_less_lies_over_its_anchor() {
    for (window_h, expect) in [(124., Rect::new(20., 84., 50., 32.)), (123., Rect::new(20., 65., 50., 50.))] {
        let a = Slot::default();
        let mut ui = ui_of(div().size_full().child(div().absolute().left(20.).top(20.).w(100.).h(60.).slot(&a)));
        ui.set_viewport(size(300., window_h), 1.);
        let menu = ui.open_overlay(div().w(50.).h(50.), anchored(a.get().unwrap(), AnchorAlign::Start, false));
        ui.prepare();
        assert_eq!(bounds_of(&ui, menu), expect, "window {window_h} px high");
    }
}

#[test]
fn an_overlay_beside_its_anchor_is_at_the_right_or_at_the_left_when_it_fits_only_there() {
    let beside = |x: f32, y: f32, h: f32| {
        let a = Slot::default();
        let mut ui = ui_of(page_with_anchor(x, y, &a));
        let o = ui.open_overlay(div().w(50.).h(h), anchored(a.get().unwrap(), AnchorAlign::Beside, false));
        ui.prepare();
        bounds_of(&ui, o)
    };
    assert_eq!(beside(100., 100., 40.), Rect::new(184., 100., 50., 40.));
    assert_eq!(beside(700., 100., 40.), Rect::new(646., 100., 50., 40.), "at the left of the anchor");
    assert_eq!(beside(100., 580., 40.), Rect::new(184., 552., 50., 40.), "up, to be in the window");
    assert_eq!(beside(100., 100., 900.), Rect::new(184., 8., 50., 584.), "cut to the window");
}

#[test]
fn an_overlay_beside_an_anchor_as_wide_as_the_window_lies_over_it_in_the_window() {
    let a = Slot::default();
    let mut ui = ui_of(div().size_full().child(div().w(800.).h(30.).slot(&a)));
    let o = ui.open_overlay(div().w(50.).h(40.), anchored(a.get().unwrap(), AnchorAlign::Beside, false));
    ui.prepare();
    assert_eq!(bounds_of(&ui, o), Rect::new(742., 8., 50., 40.));
}
