//! Tests of CSS grid: the cells children take, the sizes of the tracks, and
//! the boxes of a grid on the page.

use crate::grid::{Span, place};
use crate::text::FakeText;
use crate::*;

fn span(cols: usize, rows: usize, start: usize) -> Span {
    Span { cols, rows, start }
}

fn auto() -> Span {
    span(1, 1, 0)
}

fn cells(spans: &[Span], ncols: usize) -> Vec<(usize, usize, usize, usize)> {
    place(spans, ncols).0.iter().map(|c| (c.col, c.row, c.cols, c.rows)).collect()
}

#[test]
fn children_fill_a_row_then_go_to_the_next_row() {
    let got = cells(&[auto(), auto(), auto(), auto(), auto()], 2);
    assert_eq!(got, vec![(0, 0, 1, 1), (1, 0, 1, 1), (0, 1, 1, 1), (1, 1, 1, 1), (0, 2, 1, 1)]);
}

#[test]
fn a_span_that_does_not_fit_the_rest_of_the_row_goes_to_the_next_row() {
    let got = cells(&[auto(), auto(), span(2, 1, 0), auto()], 3);
    assert_eq!(got, vec![(0, 0, 1, 1), (1, 0, 1, 1), (0, 1, 2, 1), (2, 1, 1, 1)]);
}

#[test]
fn a_span_larger_than_the_columns_counts_as_the_columns() {
    assert_eq!(cells(&[span(9, 1, 0)], 3), vec![(0, 0, 3, 1)]);
}

#[test]
fn a_span_of_zero_counts_as_one() {
    assert_eq!(cells(&[span(0, 0, 0)], 2), vec![(0, 0, 1, 1)]);
}

#[test]
fn a_column_start_is_counted_from_one_and_never_goes_back() {
    let got = cells(&[span(1, 1, 3), auto(), span(1, 1, 1)], 3);
    assert_eq!(got, vec![(2, 0, 1, 1), (0, 1, 1, 1), (0, 2, 1, 1)]);
}

#[test]
fn a_column_start_beyond_the_columns_counts_as_the_last_column_that_fits() {
    assert_eq!(cells(&[span(2, 1, 9)], 3), vec![(1, 0, 2, 1)]);
}

#[test]
fn a_row_span_takes_the_cells_below_it() {
    let got = cells(&[span(1, 2, 0), auto(), auto()], 2);
    assert_eq!(got, vec![(0, 0, 1, 2), (1, 0, 1, 1), (1, 1, 1, 1)]);
}

fn page(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui.layout();
    ui
}

/// The box of the `i`th child of the root, as `x y w h`.
fn box_of(ui: &Ui, i: usize) -> [f32; 4] {
    let child = ui.children(ui.root())[i];
    let b = ui.bounds(child).expect("laid out");
    [b.x, b.y, b.w, b.h]
}

/// Whether two boxes are the same up to the last digits of a float.
fn near(got: [f32; 4], want: [f32; 4]) {
    assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-3), "{got:?} is not {want:?}");
}

/// Every node's box, so that an incremental layout can be compared with a layout from scratch.
fn boxes(ui: &Ui) -> Vec<Option<Rect>> {
    (0..ui.nodes.len() as u32).map(|i| ui.bounds(ui.id(i))).collect()
}

#[test]
fn fixed_columns_split_the_width_and_children_stack_in_rows() {
    let root = div().grid_cols(2).children((0..3).map(|_| div().h(10.)));
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [0., 0., 400., 10.]);
    assert_eq!(box_of(&ui, 1), [400., 0., 400., 10.]);
    assert_eq!(box_of(&ui, 2), [0., 10., 400., 10.]);
}

#[test]
fn gaps_sit_between_the_tracks() {
    let root = div().grid_cols(2).gap(10.).children((0..2).map(|_| div().h(10.)));
    let ui = page(root);
    assert_eq!(box_of(&ui, 1), [405., 0., 395., 10.]);
}

#[test]
fn a_column_span_takes_both_columns() {
    let root = div().grid_cols(2).children([div().h(10.).col_span(2), div().h(10.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [0., 0., 800., 10.]);
    assert_eq!(box_of(&ui, 1), [0., 10., 400., 10.]);
}

#[test]
fn a_px_and_an_auto_column_size_to_their_tracks() {
    let root = div().grid_columns([Track::Px(100.), Track::Auto]).children([div().w(30.).h(10.), div().w(50.).h(10.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [0., 0., 30., 10.]);
    assert_eq!(box_of(&ui, 1), [100., 0., 50., 10.]);
}

#[test]
fn a_column_start_places_a_child_in_its_column() {
    let root = div().grid_cols(3).children([div().h(10.).col_start(3), div().h(10.)]);
    let ui = page(root);
    near(box_of(&ui, 0), [800. * 2. / 3., 0., 800. / 3., 10.]);
    near(box_of(&ui, 1), [0., 10., 800. / 3., 10.]);
}

#[test]
fn changing_the_columns_lays_out_what_a_layout_from_scratch_gives() {
    let mut ui = page(div().grid_cols(3).children((0..6).map(|_| div().h(10.).w(20.))));
    let root = ui.root();
    ui.set_grid_columns(root, [Track::Px(100.), Track::Auto]);
    ui.layout();
    let incremental = boxes(&ui);
    ui.invalidate_all_layout();
    ui.layout();
    assert_eq!(incremental, boxes(&ui));
}

#[test]
fn set_grid_columns_does_nothing_on_a_node_that_is_not_a_grid() {
    let mut ui = page(div().children([div().h(10.)]));
    let before = boxes(&ui);
    let child = ui.children(ui.root())[0];
    ui.set_grid_columns(child, [Track::Fr(1.)]);
    ui.layout();
    assert_eq!(before, boxes(&ui));
}

#[test]
fn a_row_span_takes_the_rows_it_spans_and_the_last_row_stretches_to_fit() {
    let root = div().grid_columns([Track::Px(40.), Track::Px(60.), Track::Px(40.), Track::Px(60.)]).children([
        div().w(40.).h(120.).row_span(2),
        div().w(60.).h(20.),
        div().w(40.).h(20.),
        div().w(100.).h(100.).col_span(2),
    ]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [0., 0., 40., 120.]);
    assert_eq!(box_of(&ui, 1), [40., 0., 60., 20.]);
    assert_eq!(box_of(&ui, 2), [100., 0., 40., 20.]);
    assert_eq!(box_of(&ui, 3), [40., 20., 100., 100.]);
}

#[test]
fn a_text_change_in_a_cell_lays_out_the_cell_and_not_the_other_cells() {
    let laid_out = |rows: usize| {
        let mut ui = page(div().grid_cols(4).children((0..rows * 4).map(|i| div().h(10.).w(20.).overflow_hidden().children([text(format!("c{i}"))]))));
        ui.prepare();
        let first_text = ui.children(ui.children(ui.root())[0])[0];
        ui.set_text(first_text, "changed");
        ui.layout();
        ui.work.nodes_laid_out
    };
    assert_eq!(laid_out(10), laid_out(100));
    assert!(laid_out(100) <= 3, "the text, its cell and the grid");
}

#[test]
fn hidden_stays_hidden_and_the_last_display_call_wins() {
    let hidden_first = page(div().hidden().grid_cols(2).children([div().h(10.)]));
    assert_eq!(hidden_first.layout_size(hidden_first.children(hidden_first.root())[0]), Some(size(0., 0.)));
    let flex_again = page(div().grid_cols(2).flex_col().children([div().h(10.), div().h(10.)]));
    assert_eq!(box_of(&flex_again, 1)[..2], [0., 10.], "the second child stacks under the first");
    let grid_again = page(div().flex_col().grid_cols(2).children([div().h(10.), div().h(10.)]));
    assert_eq!(box_of(&grid_again, 1), [400., 0., 400., 10.]);
}

fn margin(left: f32, top: f32, right: f32, bottom: f32) -> taffy::Rect<taffy::LengthPercentageAuto> {
    use taffy::LengthPercentageAuto as L;
    taffy::Rect { left: L::length(left), right: L::length(right), top: L::length(top), bottom: L::length(bottom) }
}

fn auto_margins() -> taffy::Rect<taffy::LengthPercentageAuto> {
    taffy::Rect {
        left: taffy::LengthPercentageAuto::auto(),
        right: taffy::LengthPercentageAuto::auto(),
        top: taffy::LengthPercentageAuto::auto(),
        bottom: taffy::LengthPercentageAuto::auto(),
    }
}

fn one_cell(cell: El) -> Ui {
    page(div().grid_columns([Track::Px(40.)]).grid_rows([Track::Px(30.)]).children([cell]))
}

#[test]
fn a_stretched_child_grows_to_its_minimum_size_and_stops_at_its_maximum_size() {
    assert_eq!(box_of(&one_cell(div().min_w(60.).min_h(50.)), 0), [0., 0., 60., 50.]);
    assert_eq!(box_of(&one_cell(div().max_w(25.).max_h(12.)), 0), [0., 0., 25., 12.]);
}

#[test]
fn a_child_with_a_size_of_its_own_is_clamped_by_its_minimum_and_maximum_sizes() {
    assert_eq!(box_of(&one_cell(div().w(10.).h(10.).min_w(60.).min_h(50.)), 0), [0., 0., 60., 50.]);
    assert_eq!(box_of(&one_cell(div().w(90.).h(90.).max_w(25.).max_h(12.)), 0), [0., 0., 25., 12.]);
}

#[test]
fn percent_sizes_of_a_child_are_of_its_cell() {
    assert_eq!(box_of(&one_cell(div().w_frac(0.5).style(|s| s.size.height = taffy::Dimension::percent(0.5))), 0), [0., 0., 20., 15.]);
}

#[test]
fn an_aspect_ratio_gives_the_height_from_the_stretched_width() {
    let cell = div().style(|s| s.aspect_ratio = Some(2.));
    assert_eq!(box_of(&one_cell(cell), 0), [0., 0., 40., 20.]);
}

#[test]
fn a_relative_child_moves_by_its_insets() {
    assert_eq!(box_of(&one_cell(div().w(20.).h(10.).left(5.).top(7.)), 0), [5., 7., 20., 10.]);
}

#[test]
fn margins_take_room_in_the_cell() {
    let cell = div().style(|s| s.margin = margin(5., 2., 3., 4.));
    assert_eq!(box_of(&one_cell(cell), 0), [5., 2., 32., 24.]);
}

#[test]
fn auto_margins_center_a_child_and_win_over_alignment() {
    let cell = div().w(20.).h(10.).items_end().style(|s| {
        s.margin = auto_margins();
        s.justify_self = Some(taffy::AlignItems::END);
        s.align_self = Some(taffy::AlignItems::END);
    });
    assert_eq!(box_of(&one_cell(cell), 0), [10., 10., 20., 10.]);
}

#[test]
fn one_auto_margin_pushes_a_child_to_the_other_side() {
    let cell = div().w(20.).h(10.).style(|s| {
        s.margin = margin(0., 0., 0., 0.);
        s.margin.left = taffy::LengthPercentageAuto::auto();
    });
    assert_eq!(box_of(&one_cell(cell), 0), [20., 0., 20., 10.]);
}

#[test]
fn margins_count_in_what_a_child_asks_of_an_auto_column() {
    let cell = div().w(20.).h(10.).style(|s| s.margin = margin(5., 0., 7., 0.));
    let root = div().grid_columns([Track::Auto, Track::Px(10.)]).children([cell, div().h(10.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [5., 0., 20., 10.]);
    assert_eq!(box_of(&ui, 1), [32., 0., 10., 10.]);
}

#[test]
fn an_absolute_child_is_placed_against_the_padding_box_and_takes_no_cell() {
    let root = div().grid_cols(2).p(10.).border(3.).children([div().absolute().w(20.).h(20.), div().h(10.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [13., 13., 20., 20.]);
    assert_eq!(box_of(&ui, 1), [13., 13., 387., 10.]);
}

#[test]
fn an_absolute_child_with_insets_is_placed_by_them() {
    let root = div().grid_cols(2).p(10.).border(3.).h(200.).children([div().absolute().w(20.).h(20.).right(4.).bottom(6.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [800. - 3. - 4. - 20., 200. - 3. - 6. - 20., 20., 20.]);
}

fn extent(ui: &Ui, i: Option<usize>) -> taffy::Rect<f32> {
    let id = i.map_or(ui.root(), |i| ui.children(ui.root())[i]);
    ui.nodes[ui.resolve(id).unwrap() as usize].layout.scrollable_overflow_rect
}

#[test]
fn a_scrolling_grid_has_the_tracks_and_the_padding_in_its_content_extent() {
    let root = div().grid_columns([Track::Px(250.), Track::Px(250.)]).gap_x(40.).p(6.).w(300.).h(100.).overflow_hidden().children([div().h(10.)]);
    let ui = page(root);
    let e = extent(&ui, None);
    assert_eq!((e.right, e.bottom), (552., 22.));
}

#[test]
fn a_child_that_overflows_its_cell_counts_in_the_content_extent() {
    let root = div().grid_columns([Track::Px(50.)]).w(30.).h(30.).overflow_hidden().children([div().w(90.).h(70.)]);
    let ui = page(root);
    let e = extent(&ui, None);
    assert_eq!((e.right, e.bottom), (90., 70.));
}

#[test]
fn the_first_baseline_of_a_grid_is_that_of_the_first_child_of_the_first_row() {
    let grid = div().grid_cols(1).pt(10.).children([text("a"), text("b")]);
    let root = div().flex().items_baseline().children([grid, text("c")]);
    let ui = page(root);
    near([0., box_of(&ui, 1)[1], 0., 0.], [0., 10., 0., 0.]);
}

#[test]
fn two_auto_columns_share_what_a_spanning_child_needs_in_equal_parts() {
    let root = div().grid_columns([Track::Auto, Track::Auto]).children([div().w(50.).h(10.).col_span(2), div().h(10.), div().h(10.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 1)[..3], [0., 10., 25.]);
    assert_eq!(box_of(&ui, 2)[..3], [25., 10., 25.]);
}

#[test]
fn a_spanning_child_gives_its_extra_to_the_track_that_can_still_grow() {
    let root = div().grid_columns([Track::Auto, Track::Auto]).children([div().w(40.).h(10.), div().h(10.), div().w(50.).h(10.).col_span(2), div().h(10.), div().h(10.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 3)[..3], [0., 20., 40.]);
    assert_eq!(box_of(&ui, 4)[..3], [40., 20., 10.]);
}

#[test]
fn a_spanning_child_does_not_widen_a_fraction_track() {
    let root = div().grid_columns([Track::Fr(1.), Track::Fr(1.)]).w(100.).children([div().w(300.).h(10.).col_span(2).min_w_0(), div().h(10.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 1)[..3], [0., 10., 50.]);
}

#[test]
fn a_grid_asked_for_its_min_content_answers_with_it() {
    let wrapping = || div().grid_columns([Track::Auto]).children([text("aaaa bbbb")]);
    let squeezed = page(div().flex().w(20.).children([wrapping()]));
    assert_eq!(box_of(&squeezed, 0)[2], 32., "the width of the longest word");
    let roomy = page(div().flex().w(500.).children([wrapping()]));
    assert_eq!(box_of(&roomy, 0)[2], 72., "the width of the whole text");
}

#[test]
fn a_grid_of_unknown_width_is_as_wide_as_its_content_wants() {
    let root = div().flex().children([div().grid_columns([Track::Fr(1.), Track::Fr(2.)]).children([div().w(30.).h(10.), div().w(30.).h(10.)])]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0)[2], 90., "two fractions of the biggest content per fraction");
}

fn laid_out_after_a_text_change(cells: usize) -> u32 {
    let cell = |i: usize| div().h(10.).overflow_hidden().children([text(format!("c{i}"))]);
    let mut ui = page(div().grid_columns([Track::Fr(1.); 100]).grid_rows([Track::Px(10.); 100]).children((0..cells).map(cell)));
    ui.prepare();
    let first_text = ui.children(ui.children(ui.root())[0])[0];
    ui.set_text(first_text, "changed and long");
    ui.layout();
    ui.work.nodes_laid_out
}

#[test]
fn a_text_change_costs_the_same_in_a_grid_of_100_cells_and_of_10000() {
    assert_eq!(laid_out_after_a_text_change(100), laid_out_after_a_text_change(10_000));
}

#[test]
fn placing_ten_thousand_children_with_starts_and_long_spans_is_quick() {
    let spans: Vec<Span> = (0..10_000).map(|i| span(1 + i % 3, 1 + i % 7 * 50, if i % 2 == 0 { 1 + i % 100 } else { 0 })).collect();
    let started = std::time::Instant::now();
    let (cells, rows) = place(&spans, 100);
    assert_eq!(cells.len(), 10_000);
    assert!(rows > 100);
    assert!(started.elapsed() < std::time::Duration::from_secs(1), "placing took {:?}", started.elapsed());
}

#[test]
fn a_node_that_is_no_grid_pays_one_pointer_for_the_grid_part() {
    assert!(std::mem::size_of::<crate::tree::Node>() <= 936, "a node is {} bytes", std::mem::size_of::<crate::tree::Node>());
    assert_eq!(std::mem::size_of::<Option<Box<crate::grid::Grid>>>(), 8);
}

#[test]
fn the_dashboard_of_the_guide_places_its_cells() {
    let dashboard = div()
        .size_full()
        .gap(12.)
        .grid_columns([Track::Px(200.), Track::Fr(1.), Track::Fr(1.)])
        .grid_rows([Track::Px(80.)])
        .child(div().row_span(3).bg(rgb(0xf1f5f9)).child(text("Menu")))
        .child(div().col_span(2).bg(rgb(0xe2e8f0)).child(text("Totals")))
        .child(div().bg(rgb(0xdbeafe)).child(text("Sales")))
        .child(div().bg(rgb(0xdcfce7)).child(text("Stock")))
        .child(div().col_span(2).bg(rgb(0xfef3c7)).child(text("Orders")));
    let ui = page(dashboard);
    assert_eq!(box_of(&ui, 0)[..3], [0., 0., 200.]);
    assert_eq!(box_of(&ui, 1), [212., 0., 588., 80.]);
    assert_eq!(box_of(&ui, 2)[..3], [212., 92., 288.]);
    assert_eq!(box_of(&ui, 3)[..3], [512., 92., 288.]);
    near(box_of(&ui, 4), [212., 92. + 25.888544 + 12., 588., 25.888544]);
}
