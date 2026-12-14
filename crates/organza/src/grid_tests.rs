//! Tests of CSS grid: the cells children take, the sizes of the tracks, and
//! the boxes of a grid on the page.

use crate::grid::{Span, place};
use crate::style;
use crate::text::FakeText;
use crate::*;

fn span(cols: usize, rows: usize, start: usize) -> Span {
    Span { cols, rows, start }
}

fn auto() -> Span {
    span(1, 1, 0)
}

fn cells(spans: &[Span], ncols: usize) -> Vec<(usize, usize, usize, usize)> {
    let mut cells = Vec::new();
    place(spans, ncols, &mut Vec::new(), &mut cells);
    cells.iter().map(|c| (c.col, c.row, c.cols, c.rows)).collect()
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
        let mut ui =
            page(div().grid_cols(4).children(
                (0..rows * 4).map(|i| div().h(10.).w(20.).overflow_hidden().children([text(format!("c{i}"))])),
            ));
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

fn margin(left: f32, top: f32, right: f32, bottom: f32) -> style::Rect<style::LengthPercentageAuto> {
    use crate::style::LengthPercentageAuto as L;
    style::Rect { left: L::Length(left), right: L::Length(right), top: L::Length(top), bottom: L::Length(bottom) }
}

fn auto_margins() -> style::Rect<style::LengthPercentageAuto> {
    style::Rect {
        left: style::LengthPercentageAuto::Auto,
        right: style::LengthPercentageAuto::Auto,
        top: style::LengthPercentageAuto::Auto,
        bottom: style::LengthPercentageAuto::Auto,
    }
}

/// Packs the tracks at the start of the grid on both axes, so that auto tracks keep the size of their content.
fn packed_at_start(s: &mut style::Style) {
    s.justify_content = style::AlignContent::START;
    s.align_content = style::AlignContent::START;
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
    assert_eq!(
        box_of(&one_cell(div().w_frac(0.5).style(|s| s.size.height = style::Dimension::Percent(0.5))), 0),
        [0., 0., 20., 15.]
    );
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
        s.justify_self = Some(style::AlignItems::END);
        s.align_self = Some(style::AlignItems::END);
    });
    assert_eq!(box_of(&one_cell(cell), 0), [10., 10., 20., 10.]);
}

#[test]
fn one_auto_margin_pushes_a_child_to_the_other_side() {
    let cell = div().w(20.).h(10.).style(|s| {
        s.margin = margin(0., 0., 0., 0.);
        s.margin.left = style::LengthPercentageAuto::Auto;
    });
    assert_eq!(box_of(&one_cell(cell), 0), [20., 0., 20., 10.]);
}

#[test]
fn margins_count_in_what_a_child_asks_of_an_auto_column() {
    let cell = div().w(20.).h(10.).style(|s| s.margin = margin(5., 0., 7., 0.));
    let root = div().style(packed_at_start).grid_columns([Track::Auto, Track::Px(10.)]).children([cell, div().h(10.)]);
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
    let root =
        div().grid_cols(2).p(10.).border(3.).h(200.).children([div().absolute().w(20.).h(20.).right(4.).bottom(6.)]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0), [800. - 3. - 4. - 20., 200. - 3. - 6. - 20., 20., 20.]);
}

fn extent(ui: &Ui, i: Option<usize>) -> style::Rect<f32> {
    let id = i.map_or(ui.root(), |i| ui.children(ui.root())[i]);
    ui.nodes[ui.resolve(id).unwrap() as usize].layout.scrollable_overflow_rect
}

#[test]
fn a_scrolling_grid_has_the_tracks_and_the_padding_in_its_content_extent() {
    let root = div()
        .grid_columns([Track::Px(250.), Track::Px(250.)])
        .gap_x(40.)
        .p(6.)
        .w(300.)
        .h(100.)
        .overflow_hidden()
        .children([div().h(10.)]);
    let ui = page(root);
    let e = extent(&ui, None);
    assert_eq!((e.right, e.bottom), (552., 100.), "the row stretches to the height of the grid");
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

/// A baseline that a sum of huge sizes made NaN stays NaN in a child that scrolls, as it did with Taffy.
#[test]
fn a_baseline_that_is_nan_is_not_turned_into_a_number() {
    let far = div().style(|s| s.margin.top = style::LengthPercentageAuto::Percent(f32::MIN));
    let inner = div().grid_cols(1).overflow_y_scroll().child(far);
    let grid = div().grid_columns([Track::Px(95.)]).child(inner);
    let ui = page(div().flex().items_baseline().child(grid).child(div()));
    assert!(box_of(&ui, 0)[1].is_nan(), "{:?}", box_of(&ui, 0));
}

#[test]
fn two_auto_columns_share_what_a_spanning_child_needs_in_equal_parts() {
    let root = div().style(packed_at_start).grid_columns([Track::Auto, Track::Auto]).children([
        div().w(50.).h(10.).col_span(2),
        div().h(10.),
        div().h(10.),
    ]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 1)[..3], [0., 10., 25.]);
    assert_eq!(box_of(&ui, 2)[..3], [25., 10., 25.]);
}

#[test]
fn a_spanning_child_shares_its_extra_beyond_the_limits_when_every_column_has_one() {
    let root = div().style(packed_at_start).grid_columns([Track::Auto, Track::Auto]).children([
        div().w(40.).h(10.),
        div().h(10.),
        div().w(50.).h(10.).col_span(2),
        div().h(10.),
        div().h(10.),
    ]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 3)[..3], [0., 20., 45.]);
    assert_eq!(box_of(&ui, 4)[..3], [45., 20., 5.]);
}

#[test]
fn a_spanning_child_does_not_widen_a_fraction_track() {
    let root = div()
        .grid_columns([Track::Fr(1.), Track::Fr(1.)])
        .w(100.)
        .children([div().w(300.).h(10.).col_span(2).min_w_0(), div().h(10.)]);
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
    let root = div().flex().children([div()
        .grid_columns([Track::Fr(1.), Track::Fr(2.)])
        .children([div().w(30.).h(10.), div().w(30.).h(10.)])]);
    let ui = page(root);
    assert_eq!(box_of(&ui, 0)[2], 90., "two fractions of the biggest content per fraction");
}

fn laid_out_after_a_text_change(cells: usize) -> u32 {
    let cell = |i: usize| div().h(10.).overflow_hidden().children([text(format!("c{i}"))]);
    let mut ui =
        page(div().grid_columns([Track::Fr(1.); 100]).grid_rows([Track::Px(10.); 100]).children((0..cells).map(cell)));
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
    let spans: Vec<Span> =
        (0..10_000).map(|i| span(1 + i % 3, 1 + i % 7 * 50, if i % 2 == 0 { 1 + i % 100 } else { 0 })).collect();
    let started = std::time::Instant::now();
    let (mut busy, mut cells) = (Vec::new(), Vec::new());
    let rows = place(&spans, 100, &mut busy, &mut cells);
    assert_eq!(cells.len(), 10_000);
    assert!(rows > 100);
    assert!(started.elapsed() < std::time::Duration::from_secs(1), "placing took {:?}", started.elapsed());
}

#[test]
fn a_node_that_is_no_grid_pays_one_pointer_for_the_grid_part() {
    assert!(
        std::mem::size_of::<crate::tree::Node>() <= 904,
        "a node is {} bytes",
        std::mem::size_of::<crate::tree::Node>()
    );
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
    assert_eq!(box_of(&ui, 2)[3], 248., "the two auto rows share what the row of pixels leaves");
    near(box_of(&ui, 4), [212., 92. + 248. + 12., 588., 248.]);
}

fn column_widths(tracks: Vec<Track>, children: Vec<El>) -> Vec<f32> {
    let n = tracks.len();
    let probes = (0..n).map(|i| if i == 0 { div().h(10.).col_start(1) } else { div().h(10.) });
    let ui = page(div().style(packed_at_start).grid_columns(tracks).children(children.into_iter().chain(probes)));
    let kids = ui.children(ui.root()).len();
    (kids - n..kids).map(|i| box_of(&ui, i)[2]).collect()
}

#[test]
fn a_spanning_child_shares_what_it_needs_over_columns_that_all_have_a_limit() {
    let wide = |w: f32, span: usize| div().w(w).h(10.).col_span(span).col_start(1);
    let got = column_widths(vec![Track::Auto; 3], vec![wide(50., 1), wide(100., 2), wide(180., 3)]);
    assert_eq!(got.len(), 3);
    for (g, w) in got.iter().zip([101.666664, 51.666664, 26.666672]) {
        assert!((g - w).abs() < 1e-3, "{got:?}");
    }
}

#[test]
fn a_column_with_a_child_of_one_track_has_a_finite_limit_even_when_the_child_is_empty() {
    let wide = |w: f32, span: usize| div().w(w).h(10.).col_span(span).col_start(1);
    let ui = page(div().style(packed_at_start).grid_columns([Track::Auto; 3]).children([
        wide(50., 1),
        wide(100., 2),
        wide(180., 3),
        div().h(10.).col_start(2),
    ]));
    assert_eq!(box_of(&ui, 3)[..3], [75., 30., 25.]);
}

/// A tiny xorshift generator, so that a failing grid can be rebuilt from its seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// The widths of columns of pixels (`Some`) and auto columns (`None`) as the CSS text gives them,
/// for children of a known width, in a room of a known width. `items` are `(first column, columns, width)`.
/// Written step by step from "Resolve Intrinsic Track Sizes" and "Distribute Extra Space", not for speed.
fn css_columns(tracks: &[Option<f64>], gap: f64, room: f64, items: &[(usize, usize, f64)]) -> Vec<f64> {
    let n = tracks.len();
    let mut base: Vec<f64> = tracks.iter().map(|t| t.unwrap_or(0.)).collect();
    let mut limit: Vec<f64> = tracks.iter().map(|t| t.unwrap_or(f64::INFINITY)).collect();
    let auto = |t: usize| tracks[t].is_none();
    for &(at, _, w) in items.iter().filter(|i| i.1 == 1 && auto(i.0)) {
        base[at] = f64::max(base[at], w);
        limit[at] = if limit[at].is_infinite() { w } else { f64::max(limit[at], w) };
    }
    (0..n).for_each(|t| limit[t] = limit[t].max(base[t]));
    for span in 2..=items.iter().map(|i| i.1).max().unwrap_or(0) {
        let batch: Vec<&(usize, usize, f64)> =
            items.iter().filter(|i| i.1 == span && (i.0..i.0 + i.1).any(auto)).collect();
        let mut plan = vec![0.; n];
        for &&(at, len, wanted) in &batch {
            let tracks: Vec<usize> = (at..at + len).filter(|&t| auto(t)).collect();
            let have: f64 = (at..at + len).map(|t| base[t]).sum::<f64>() + gap * (len - 1) as f64;
            let mut part = vec![0.; n];
            let left = fill(&mut part, &tracks, (wanted - have).max(0.), |t| limit[t] - base[t]);
            fill(&mut part, &tracks, left, |_| f64::INFINITY);
            tracks.iter().for_each(|&t| plan[t] = f64::max(plan[t], part[t]));
        }
        (0..n).for_each(|t| base[t] += plan[t]);
        (0..n).for_each(|t| limit[t] = limit[t].max(base[t]));
        let mut growable = vec![false; n];
        for _ in 0..2 {
            let mut plan = vec![0.; n];
            let mut touched = vec![false; n];
            for &&(at, len, wanted) in &batch {
                let tracks: Vec<usize> = (at..at + len).filter(|&t| auto(t)).collect();
                let size = |t: usize| if limit[t].is_finite() { limit[t] } else { base[t] };
                let have: f64 = (at..at + len).map(size).sum::<f64>() + gap * (len - 1) as f64;
                let targets: Vec<usize> =
                    tracks.iter().copied().filter(|&t| growable[t] || limit[t].is_infinite()).collect();
                let mut part = vec![0.; n];
                let left = fill(&mut part, &targets, (wanted - have).max(0.), |_| f64::INFINITY);
                fill(&mut part, &tracks, if targets.is_empty() { (wanted - have).max(0.) } else { left }, |_| {
                    f64::INFINITY
                });
                tracks.iter().for_each(|&t| (plan[t], touched[t]) = (f64::max(plan[t], part[t]), true));
            }
            growable = vec![false; n];
            for t in (0..n).filter(|&t| touched[t]) {
                growable[t] = limit[t].is_infinite();
                limit[t] = if limit[t].is_infinite() { base[t] + plan[t] } else { limit[t] + plan[t] };
            }
        }
    }
    (0..n).for_each(|t| limit[t] = if limit[t].is_infinite() { base[t] } else { limit[t] });
    let free = room - base.iter().sum::<f64>() - gap * (n - 1) as f64;
    let all: Vec<usize> = (0..n).collect();
    let mut part = vec![0.; n];
    let left = fill(&mut part, &all, free.max(0.), |t| limit[t] - base[t]);
    let autos = (0..n).filter(|&t| auto(t)).count();
    (0..n).map(|t| base[t] + part[t] + if auto(t) { left / autos as f64 } else { 0. }).collect()
}

/// Gives `space` in equal parts to `tracks`, each up to its `room`, and returns what is left.
fn fill(part: &mut [f64], tracks: &[usize], mut space: f64, room: impl Fn(usize) -> f64) -> f64 {
    let mut open: Vec<usize> = tracks.iter().copied().filter(|&t| room(t) - part[t] > 1e-9).collect();
    while space > 1e-9 && !open.is_empty() {
        let step = open.iter().map(|&t| room(t) - part[t]).fold(space / open.len() as f64, f64::min);
        open.iter().for_each(|&t| part[t] += step);
        space -= step * open.len() as f64;
        open.retain(|&t| room(t) - part[t] > 1e-9);
    }
    space
}

/// A random grid of pixel and auto columns, as `(columns, gap, room, children)`.
type Sample = (Vec<Option<f64>>, f64, f64, Vec<(usize, usize, f64)>);

fn random_grid(seed: u64) -> Sample {
    let mut dice = Dice(seed * 2 + 0x9e37_79b9_7f4a_7c15);
    let n = 1 + dice.below(6) as usize;
    let tracks: Vec<Option<f64>> = (0..n).map(|_| (dice.below(3) == 0).then(|| dice.below(60) as f64)).collect();
    let (gap, room) = (dice.below(3) as f64 * 4., 40. + dice.below(400) as f64);
    let spans: Vec<usize> = (0..1 + dice.below(8)).map(|_| 1 + dice.below(n.min(4) as u64) as usize).collect();
    let mut cells = Vec::new();
    place(&spans.iter().map(|&cols| span(cols, 1, 0)).collect::<Vec<_>>(), n, &mut Vec::new(), &mut cells);
    let items = cells.iter().map(|c| (c.col, c.cols, dice.below(120) as f64)).collect();
    (tracks, gap, room, items)
}

#[test]
fn auto_columns_have_the_widths_the_css_text_gives_on_random_grids() {
    for seed in 0..3000 {
        let (tracks, gap, room, items) = random_grid(seed);
        let with_probes: Vec<(usize, usize, f64)> =
            items.iter().copied().chain((0..tracks.len()).map(|i| (i, 1, 0.))).collect();
        let want = css_columns(&tracks, gap, room, &with_probes);
        let children = items.iter().map(|&(_, cols, w)| div().w(w as f32).h(10.).col_span(cols));
        let template: Vec<Track> = tracks.iter().map(|t| t.map_or(Track::Auto, |px| Track::Px(px as f32))).collect();
        let probes = (0..tracks.len()).map(|i| if i == 0 { div().h(10.).col_start(1) } else { div().h(10.) });
        let ui = page(div().grid_columns(template).gap_x(gap as f32).w(room as f32).children(children.chain(probes)));
        let kids = ui.children(ui.root()).len();
        let got: Vec<f32> = (kids - tracks.len()..kids).map(|i| box_of(&ui, i)[2]).collect();
        assert!(
            got.iter().zip(&want).all(|(g, w)| (f64::from(*g) - w).abs() < 0.01),
            "seed {seed}: {got:?} is not {want:?}, tracks {tracks:?}, gap {gap}, room {room}, items {items:?}"
        );
    }
}

fn height_of(grid: El) -> f32 {
    let ui = page(grid);
    ui.layout_size(ui.root()).expect("laid out").h
}

#[test]
fn many_row_spans_add_up_to_the_height_they_ask_for() {
    assert!((height_of(div().grid_cols(1).children((0..333).map(|_| div().row_span(3).h(10.)))) - 3330.).abs() < 0.01);
    assert!(
        (height_of(div().grid_cols(1).children((0..1000).map(|_| div().row_span(100).h(10.)))) - 10_000.).abs() < 0.1
    );
}

#[test]
fn a_child_that_spans_thousands_of_rows_is_sized_in_linear_time() {
    let rows = 30_000;
    let heights = (0..rows).map(|i| div().h(10. + (i % 17) as f32));
    let started = std::time::Instant::now();
    let h = height_of(
        div()
            .grid_columns([Track::Px(100.), Track::Fr(1.)])
            .children(std::iter::once(div().row_span(rows)).chain(heights)),
    );
    assert!(h > 0.);
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "sizing took {:?}", started.elapsed());
}

#[test]
fn a_row_span_stops_at_a_thousand_rows() {
    assert_eq!(height_of(div().grid_cols(1).gap_y(1.).child(div().row_span(1_000_000))), 999.);
}

#[test]
fn display_in_set_style_turns_a_grid_into_flex_and_back_and_hides_it() {
    let mut ui = page(div().grid_cols(2).children([div().h(10.), div().h(10.)]));
    let root = ui.root();
    assert_eq!(box_of(&ui, 1), [400., 0., 400., 10.]);
    ui.set_style(root, |s| {
        s.display = style::Display::Flex;
        s.flex_direction = style::FlexDirection::Column;
    });
    ui.layout();
    assert_eq!(box_of(&ui, 1)[..2], [0., 10.]);
    ui.set_style(root, |s| s.display = style::Display::Block);
    ui.layout();
    assert_eq!(box_of(&ui, 1), [400., 0., 400., 10.]);
    ui.set_style(root, |s| s.display = style::Display::None);
    ui.layout();
    assert_eq!(ui.layout_size(root), Some(size(0., 0.)));
}

#[test]
fn the_same_tracks_with_a_nan_in_them_change_nothing() {
    let mut ui = page(
        div()
            .grid_columns([Track::Px(f32::NAN), Track::Fr(f32::NAN)])
            .grid_rows([Track::Px(f32::NAN)])
            .children([div().h(10.)]),
    );
    let root = ui.root();
    ui.prepare();
    ui.set_grid_columns(root, [Track::Px(f32::NAN), Track::Fr(f32::NAN)]);
    ui.layout();
    assert_eq!(ui.work.nodes_laid_out, 0);
}

#[test]
fn an_aspect_ratio_keeps_the_size_a_child_states_and_clamps_the_size_it_derives() {
    let ratio = |s: &mut style::Style| s.aspect_ratio = Some(2.);
    assert_eq!(box_of(&one_cell(div().h(20.).max_w(14.).style(ratio)), 0), [0., 0., 14., 20.]);
    assert_eq!(box_of(&one_cell(div().w(13.).max_h(5.).style(ratio)), 0), [0., 0., 13., 5.]);
    assert_eq!(box_of(&one_cell(div().h(30.).max_h(17.).style(ratio)), 0), [0., 0., 34., 17.]);
}

#[test]
fn an_auto_margin_has_no_room_to_take_in_a_cell_that_is_too_small() {
    let cell = div().h(50.).items_end().style(|s| {
        s.margin.top = style::LengthPercentageAuto::Auto;
        s.align_self = Some(style::AlignItems::END);
    });
    assert_eq!(box_of(&one_cell(cell), 0)[1], 0.);
}

/// The boxes of the children of a grid that sits at the start of the page, as `x y w h`.
fn cells_of(grid: El) -> Vec<[f32; 4]> {
    let ui = page(div().child(grid));
    let grid = ui.children(ui.root())[0];
    ui.children(grid)
        .iter()
        .map(|&c| {
            let b = ui.bounds(c).expect("laid out");
            [b.x, b.y, b.w, b.h]
        })
        .collect()
}

fn same(got: &[[f32; 4]], want: &[[f32; 4]]) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        near(*g, *w);
    }
}

#[test]
fn auto_rows_share_the_height_of_a_grid_that_has_one() {
    let ui = page(div().size_full().grid_cols(3).children((0..6).map(|_| div())));
    for i in 0..6 {
        near(box_of(&ui, i), [(i % 3) as f32 * 800. / 3., (i / 3) as f32 * 300., 800. / 3., 300.]);
    }
}

#[test]
fn an_auto_column_takes_the_width_that_is_left() {
    let ui =
        page(div().size_full().grid_columns([Track::Px(200.), Track::Auto]).children([div().h(20.), div().h(20.)]));
    assert_eq!(box_of(&ui, 0), [0., 0., 200., 20.]);
    assert_eq!(box_of(&ui, 1), [200., 0., 600., 20.]);
    let ui = page(div().grid_columns([Track::Auto]).child(div()));
    assert_eq!(box_of(&ui, 0), [0., 0., 800., 0.]);
}

#[test]
fn auto_tracks_share_the_room_in_equal_parts_whatever_they_hold() {
    let ui = page(div().grid_columns([Track::Auto, Track::Auto, Track::Px(100.)]).gap_x(10.).children([
        div().w(50.).h(10.),
        div().w(150.).h(10.),
        div().h(10.),
    ]));
    assert_eq!(box_of(&ui, 0), [0., 0., 50., 10.]);
    assert_eq!(box_of(&ui, 1), [300., 0., 150., 10.]);
    assert_eq!(box_of(&ui, 2), [700., 0., 100., 10.]);
}

#[test]
fn a_fraction_track_leaves_no_room_to_stretch_unless_its_share_is_below_one() {
    let ui = page(div().grid_columns([Track::Fr(1.), Track::Auto]).children([div().h(10.), div().w(30.).h(10.)]));
    assert_eq!(box_of(&ui, 1), [770., 0., 30., 10.]);
    let ui = page(div().grid_columns([Track::Auto, Track::Fr(0.5)]).children([div().w(50.).h(10.), div().h(10.)]));
    near(box_of(&ui, 1), [50. + 375., 0., 375., 10.]);
}

#[test]
fn a_grid_with_no_height_of_its_own_stretches_its_rows_to_its_minimum_height() {
    let grid = div().min_h(100.).grid_cols(1).grid_rows([Track::Px(10.)]).children([div(), div()]);
    same(&cells_of(grid), &[[0., 0., 800., 10.], [0., 10., 800., 90.]]);
}

fn packed(content: impl Fn(&mut style::Style)) -> Vec<f32> {
    let grid = div()
        .w(300.)
        .h(100.)
        .grid_columns([Track::Auto; 3])
        .gap(5.)
        .style(content)
        .children((0..3).map(|_| div().w(50.).h(10.)));
    cells_of(grid).iter().map(|b| b[0]).collect()
}

fn near_all(got: &[f32], want: &[f32]) {
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-3),
        "{got:?} is not {want:?}"
    );
}

#[test]
fn justify_content_places_the_columns_as_css_does() {
    use crate::style::AlignContent as A;
    let stretched = [0., 5. + 290. / 3., 10. + 580. / 3.];
    near_all(&packed(|_| {}), &stretched);
    near_all(&packed(|s| s.justify_content = A::STRETCH), &stretched);
    near_all(&packed(|s| s.justify_content = A::START), &[0., 55., 110.]);
    near_all(&packed(|s| s.justify_content = A::END), &[140., 195., 250.]);
    near_all(&packed(|s| s.justify_content = A::CENTER), &[70., 125., 180.]);
    near_all(&packed(|s| s.justify_content = A::SPACE_BETWEEN), &[0., 125., 250.]);
    near_all(&packed(|s| s.justify_content = A::SPACE_AROUND), &[140. / 6., 125., 300. - 140. / 6. - 50.]);
    near_all(&packed(|s| s.justify_content = A::SPACE_EVENLY), &[35., 125., 215.]);
}

fn overflowing(content: impl Fn(&mut style::Style)) -> Vec<f32> {
    let grid = div()
        .w(300.)
        .h(100.)
        .grid_columns([Track::Px(200.); 2])
        .gap_x(5.)
        .style(content)
        .children((0..2).map(|_| div().h(10.)));
    cells_of(grid).iter().map(|b| b[0]).collect()
}

#[test]
fn columns_wider_than_the_grid_start_at_the_start_unless_they_end_or_center() {
    use crate::style::{AlignContent as A, AlignmentSafety};
    near_all(&overflowing(|s| s.justify_content = A::END), &[-105., 100.]);
    near_all(&overflowing(|s| s.justify_content = A::CENTER), &[-52.5, 152.5]);
    let safe = A { safety: AlignmentSafety::Safe, ..A::END };
    near_all(&overflowing(|s| s.justify_content = safe), &[0., 205.]);
    for spread in [A::SPACE_BETWEEN, A::SPACE_AROUND, A::SPACE_EVENLY] {
        near_all(&overflowing(|s| s.justify_content = spread), &[0., 205.]);
    }
}

#[test]
fn one_column_in_a_grid_that_spreads_its_columns() {
    use crate::style::AlignContent as A;
    let one = |a: A| {
        cells_of(
            div()
                .w(300.)
                .h(100.)
                .grid_columns([Track::Px(50.)])
                .style(move |s| s.justify_content = a)
                .child(div().h(10.)),
        )[0][0]
    };
    assert_eq!(
        [one(A::SPACE_BETWEEN), one(A::SPACE_AROUND), one(A::SPACE_EVENLY), one(A::END)],
        [0., 125., 125., 250.]
    );
}

fn lowered(content: impl Fn(&mut style::Style)) -> Vec<f32> {
    let grid = div()
        .w(300.)
        .h(100.)
        .grid_columns([Track::Px(50.); 2])
        .gap(5.)
        .style(content)
        .children((0..3).map(|_| div().h(10.)));
    cells_of(grid).iter().map(|b| b[1]).collect()
}

#[test]
fn align_content_places_the_rows_as_css_does() {
    use crate::style::AlignContent as A;
    near_all(&lowered(|_| {}), &[0., 0., 52.5]);
    near_all(&lowered(|s| s.align_content = A::START), &[0., 0., 15.]);
    near_all(&lowered(|s| s.align_content = A::END), &[75., 75., 90.]);
    near_all(&lowered(|s| s.align_content = A::CENTER), &[37.5, 37.5, 52.5]);
    near_all(&lowered(|s| s.align_content = A::SPACE_BETWEEN), &[0., 0., 90.]);
    near_all(&lowered(|s| s.align_content = A::SPACE_AROUND), &[18.75, 18.75, 71.25]);
    near_all(&lowered(|s| s.align_content = A::SPACE_EVENLY), &[25., 25., 65.]);
}

#[test]
fn changing_the_content_alignment_lays_out_what_a_layout_from_scratch_gives() {
    let mut ui = page(div().grid_columns([Track::Auto, Track::Auto]).children((0..4).map(|_| div().h(10.).w(20.))));
    let root = ui.root();
    for (justify, align) in [
        (style::AlignContent::END, style::AlignContent::CENTER),
        (style::AlignContent::SPACE_EVENLY, style::AlignContent::START),
        (style::AlignContent::STRETCH, style::AlignContent::STRETCH),
    ] {
        ui.set_style(root, |s| (s.justify_content, s.align_content) = (justify, align));
        ui.layout();
        let incremental = boxes(&ui);
        ui.invalidate_all_layout();
        ui.layout();
        assert_eq!(incremental, boxes(&ui));
    }
    assert_eq!(box_of(&ui, 1)[..3], [400., 0., 20.], "stretched columns of 400, children of 20");
}

#[test]
fn a_child_that_spans_columns_covers_the_space_between_them() {
    let grid = div()
        .w(300.)
        .h(100.)
        .grid_columns([Track::Px(50.); 3])
        .style(|s| s.justify_content = style::AlignContent::SPACE_BETWEEN)
        .children([div().h(10.).col_span(2), div().h(10.)]);
    same(&cells_of(grid), &[[0., 0., 175., 10.], [250., 0., 50., 10.]]);
}

#[test]
fn a_cell_is_never_narrower_than_its_track() {
    let mut wrapped = Vec::new();
    for width in 300..=1199 {
        let row = div().flex_wrap().items_start().children([div().w(60.).h(20.), div().w(55.).h(20.)]);
        let grid = div()
            .w(width as f32)
            .grid_columns([Track::Fr(3.), Track::Auto, Track::Fr(2.)])
            .items_start()
            .children([div(), row, div()]);
        let cell = cells_of(grid)[1];
        if cell[2] < 115. || cell[3] != 20. {
            wrapped.push((width, cell));
        }
    }
    assert!(wrapped.is_empty(), "{} widths wrap the row, the first {:?}", wrapped.len(), wrapped.first());
}

#[test]
fn row_spans_that_all_differ_cost_no_more_than_the_rows_they_cover() {
    let started = std::time::Instant::now();
    let h = height_of(div().grid_cols(1).children((1..=1000).map(|n| div().row_span(n).h(10.))));
    assert!(h > 0.);
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "sizing took {:?}", started.elapsed());
}

#[test]
fn an_infinite_track_counts_as_nothing_like_a_nan() {
    let tracks = |a: f32, b: f32| {
        div().grid_columns([Track::Px(a), Track::Fr(b), Track::Auto]).grid_rows([Track::Px(a)]).children([
            div().h(10.),
            div().h(10.),
            div().w(5.).h(10.),
        ])
    };
    let nan = cells_of(tracks(f32::NAN, f32::NAN));
    same(&cells_of(tracks(f32::INFINITY, f32::INFINITY)), &nan);
    same(&cells_of(tracks(f32::NEG_INFINITY, f32::NEG_INFINITY)), &nan);
    let mut ui = page(div().grid_columns([Track::Px(f32::NAN), Track::Fr(f32::NAN)]).children([div().h(10.)]));
    let root = ui.root();
    ui.prepare();
    ui.set_grid_columns(root, [Track::Px(f32::INFINITY), Track::Fr(f32::NEG_INFINITY)]);
    ui.layout();
    assert_eq!(ui.work.nodes_laid_out, 0);
}
