//! Tests of incremental layout: each rule of the pass, and the layout cache
//! on its own. Each rule is checked against a layout from scratch of the same tree.

use crate::layout_cache::LayoutCache;
use crate::text::FakeText;
use crate::*;
use taffy::{AvailableSpace, Line, LayoutInput, LayoutOutput, RequestedAxis, RunMode, SizingMode};

fn ui(root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
    ui.prepare();
    ui
}

/// Every live node's layout, as text, so that a difference in a sign or a NaN shows.
fn snapshot(ui: &Ui) -> Vec<String> {
    ui.nodes.iter().enumerate().filter(|(_, n)| n.live).map(|(i, n)| format!("{i} {:?}", n.layout)).collect()
}

/// Lays out what changed, then checks that the result is the one a layout from scratch gives.
fn assert_full(ui: &mut Ui, what: &str) {
    ui.layout();
    let incremental = snapshot(ui);
    ui.invalidate_all_layout();
    ui.layout();
    assert_eq!(incremental, snapshot(ui), "{what}: the incremental layout differs from a layout from scratch");
}

/// Nodes laid out since the last `prepare`, after one `layout`.
fn laid_out_by(ui: &mut Ui, change: impl FnOnce(&mut Ui)) -> u32 {
    ui.prepare();
    change(ui);
    ui.layout();
    ui.work.nodes_laid_out
}

/// A column of `n` rows. Each row is a label and a cell with a text. The cell
/// has a fixed size and hides what overflows it when `fixed` is set.
fn rows(n: usize, fixed: bool) -> El {
    let row = move |i: usize| {
        let cell = if fixed { div().w(200.).h(20.).overflow_hidden() } else { div() };
        div().flex_row().gap(8.).child(text(format!("row number {i}"))).child(cell.child(text(format!("value {i}"))))
    };
    div().size_full().overflow_y_scroll().child(div().flex_col().children((0..n).map(row)))
}

/// The text of the cell of row `i` in a page made by [`rows`].
fn cell_text(ui: &Ui, i: usize) -> NodeId {
    let column = ui.children(ui.root())[0];
    let row = ui.children(column)[i];
    let cell = ui.children(row)[1];
    ui.children(cell)[0]
}

fn row_of(ui: &Ui, i: usize) -> NodeId {
    let column = ui.children(ui.root())[0];
    ui.children(column)[i]
}

fn measure_in(width: Option<f32>, axis: RequestedAxis) -> LayoutInput {
    LayoutInput {
        run_mode: RunMode::ComputeSize,
        sizing_mode: SizingMode::InherentSize,
        axis,
        known_dimensions: taffy::Size { width, height: None },
        known_dimensions_are_definite: taffy::Size { width: true, height: true },
        parent_size: taffy::Size::NONE,
        available_space: taffy::Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent },
        vertical_margins_are_collapsible: Line::FALSE,
    }
}

fn final_in(width: f32) -> LayoutInput {
    LayoutInput {
        run_mode: RunMode::PerformLayout,
        known_dimensions: taffy::Size { width: Some(width), height: Some(10.) },
        parent_size: taffy::Size { width: Some(width), height: Some(10.) },
        ..measure_in(Some(width), RequestedAxis::Both)
    }
}

fn plain(w: f32, h: f32) -> LayoutOutput {
    LayoutOutput::from_outer_size(taffy::Size { width: w, height: h })
}

#[test]
fn a_measure_answers_its_axis_and_the_parent_width_only() {
    let mut cache = LayoutCache::new();
    let mut made = measure_in(Some(5.), RequestedAxis::Horizontal);
    made.parent_size = taffy::Size { width: Some(100.), height: None };
    cache.store(&made, plain(10., 3.));

    let mut other_height = made;
    other_height.parent_size = taffy::Size { width: Some(100.), height: Some(7.) };
    assert_eq!(cache.get(&other_height), Some(plain(10., 3.)), "the parent's height does not count");

    let mut other_width = made;
    other_width.parent_size = taffy::Size { width: Some(200.), height: None };
    assert_eq!(cache.get(&other_width), None, "another parent width is another question");

    assert_eq!(cache.get(&measure_in(Some(5.), RequestedAxis::Vertical)), None, "an answer for one axis does not answer the other");
}

#[test]
fn a_measure_made_for_both_axes_answers_either() {
    let mut cache = LayoutCache::new();
    cache.store(&measure_in(None, RequestedAxis::Both), plain(4., 6.));
    assert_eq!(cache.get(&measure_in(None, RequestedAxis::Vertical)), Some(plain(4., 6.)));
    assert_eq!(cache.get(&measure_in(None, RequestedAxis::Horizontal)), Some(plain(4., 6.)));
}

#[test]
fn an_offered_width_counts_only_while_it_is_known() {
    let mut cache = LayoutCache::new();
    let mut known = measure_in(Some(5.), RequestedAxis::Both);
    known.available_space.width = AvailableSpace::Definite(30.);
    cache.store(&known, plain(5., 1.));
    let mut other_space = known;
    other_space.available_space.width = AvailableSpace::Definite(90.);
    assert_eq!(cache.get(&other_space), Some(plain(5., 1.)), "a known width ignores the space offered");
    let mut unknown = measure_in(None, RequestedAxis::Both);
    unknown.available_space.width = AvailableSpace::Definite(30.);
    assert_eq!(cache.get(&unknown), None, "without a known width the space offered is the question");
}

#[test]
fn a_measure_with_margin_collapse_data_is_not_kept_and_the_cache_forgets_it() {
    let mut cache = LayoutCache::new();
    let mut with_margin = plain(2., 2.);
    with_margin.top_margin = taffy::CollapsibleMarginSet::from_margin(3.);
    cache.store(&measure_in(Some(1.), RequestedAxis::Both), with_margin);
    assert_eq!(cache.get(&measure_in(Some(1.), RequestedAxis::Both)), None);
    assert!(cache.forgot());
}

#[test]
fn a_measure_with_baselines_is_kept_as_its_size_like_taffy_keeps_it() {
    let mut cache = LayoutCache::new();
    let mut with_baseline = plain(2., 2.);
    with_baseline.baselines.first = Some(1.);
    cache.store(&measure_in(Some(1.), RequestedAxis::Both), with_baseline);
    assert_eq!(cache.get(&measure_in(Some(1.), RequestedAxis::Both)), Some(plain(2., 2.)));
    assert!(!cache.forgot());
}

#[test]
fn the_ninth_measure_is_evicted_in_turn_and_one_used_since_gets_a_second_chance() {
    // The same pattern as Taffy's own test of its measurement cache.
    let mut cache = LayoutCache::new();
    for width in 0..9 {
        cache.store(&measure_in(Some(width as f32), RequestedAxis::Both), plain(width as f32, 0.));
    }
    cache.store(&measure_in(Some(9.), RequestedAxis::Both), plain(9., 0.));
    assert!(cache.forgot());
    assert_eq!(cache.get(&measure_in(Some(0.), RequestedAxis::Both)), None, "the first one went");
    assert_eq!(cache.get(&measure_in(Some(1.), RequestedAxis::Both)), Some(plain(1., 0.)));
    cache.store(&measure_in(Some(10.), RequestedAxis::Both), plain(10., 0.));
    assert_eq!(cache.get(&measure_in(Some(1.), RequestedAxis::Both)), Some(plain(1., 0.)), "used since, so it stays");
    assert_eq!(cache.get(&measure_in(Some(2.), RequestedAxis::Both)), None, "the next one unused went");
}

#[test]
fn a_measure_for_the_same_question_is_replaced_in_place() {
    let mut cache = LayoutCache::new();
    cache.store(&measure_in(Some(1.), RequestedAxis::Both), plain(1., 1.));
    cache.store(&measure_in(Some(2.), RequestedAxis::Both), plain(2., 2.));
    cache.store(&measure_in(Some(1.), RequestedAxis::Both), plain(3., 3.));
    assert_eq!(cache.get(&measure_in(Some(1.), RequestedAxis::Both)), Some(plain(3., 3.)));
    assert!(!cache.forgot(), "a replaced answer is not a lost one");
}

#[test]
fn only_the_last_final_layout_answers() {
    let mut cache = LayoutCache::new();
    cache.store(&final_in(1.), plain(1., 10.));
    cache.store(&final_in(2.), plain(2., 10.));
    assert_eq!(cache.get(&final_in(1.)), None, "an older final layout only records its answer");
    assert_eq!(cache.get(&final_in(2.)), Some(plain(2., 10.)));
    assert!(!cache.forgot());
}

#[test]
fn a_final_layout_for_the_same_question_replaces_it_and_becomes_the_last() {
    let mut cache = LayoutCache::new();
    cache.store(&final_in(1.), plain(1., 10.));
    cache.store(&final_in(2.), plain(2., 10.));
    cache.store(&final_in(1.), plain(7., 10.));
    assert_eq!(cache.get(&final_in(1.)), Some(plain(7., 10.)));
    assert_eq!(cache.get(&final_in(2.)), None);
}

#[test]
fn the_fifth_final_layout_forgets_the_oldest() {
    let mut cache = LayoutCache::new();
    for w in 1..=4 {
        cache.store(&final_in(w as f32), plain(w as f32, 10.));
    }
    assert!(!cache.forgot());
    cache.store(&final_in(5.), plain(5., 10.));
    assert!(cache.forgot());
    cache.store(&final_in(5.), plain(5., 10.));
    let mut asked = Vec::new();
    cache.take(&mut asked);
    let finals = asked.iter().filter(|a| matches!(a.answer, crate::layout_cache::Answer::Output(_))).count();
    assert_eq!(finals, 4, "at most four final layouts are kept");
}

#[test]
fn a_change_of_sizing_mode_drops_the_entries_and_forgets_them() {
    let mut cache = LayoutCache::new();
    cache.store(&measure_in(Some(1.), RequestedAxis::Both), plain(1., 1.));
    let content = LayoutInput { sizing_mode: SizingMode::ContentSize, ..measure_in(Some(1.), RequestedAxis::Both) };
    cache.store(&content, plain(2., 2.));
    assert_eq!(cache.get(&measure_in(Some(1.), RequestedAxis::Both)), None);
    assert_eq!(cache.get(&content), Some(plain(2., 2.)));
    assert!(cache.forgot());
}

#[test]
fn take_gives_the_measures_then_the_finals_in_the_order_kept_and_empties_the_cache() {
    let mut cache = LayoutCache::new();
    cache.store(&measure_in(Some(1.), RequestedAxis::Both), plain(1., 1.));
    cache.store(&final_in(4.), plain(4., 10.));
    cache.store(&measure_in(Some(2.), RequestedAxis::Both), plain(2., 2.));
    cache.forget();
    let mut asked = Vec::new();
    cache.take(&mut asked);
    let inputs: Vec<LayoutInput> = asked.iter().map(|a| a.input).collect();
    assert_eq!(inputs, vec![measure_in(Some(1.), RequestedAxis::Both), measure_in(Some(2.), RequestedAxis::Both), final_in(4.)]);
    assert!(!cache.has_final());
    assert_eq!(cache.get(&measure_in(Some(1.), RequestedAxis::Both)), None);
    assert!(!cache.forgot(), "a new round of questions starts with nothing forgotten");
}

#[test]
fn a_question_comes_back_exactly_as_it_was_asked() {
    let mut cache = LayoutCache::new();
    let mut odd = measure_in(Some(-0.0), RequestedAxis::Vertical);
    odd.known_dimensions_are_definite = taffy::Size { width: false, height: true };
    odd.parent_size = taffy::Size { width: Some(12.5), height: None };
    odd.available_space.height = AvailableSpace::MinContent;
    odd.vertical_margins_are_collapsible = Line { start: true, end: false };
    cache.store(&odd, plain(1., 1.));
    let mut asked = Vec::new();
    cache.take(&mut asked);
    assert_eq!(asked[0].input, odd);
}

#[test]
fn a_node_keeps_at_most_200_bytes_itself_and_408_for_three_questions() {
    assert!(size_of::<LayoutCache>() <= 200, "{} bytes in the node", size_of::<LayoutCache>());
    let mut cache = LayoutCache::new();
    cache.store(&final_in(1.), plain(1., 10.));
    cache.store(&measure_in(Some(2.), RequestedAxis::Both), plain(2., 2.));
    cache.store(&measure_in(Some(3.), RequestedAxis::Both), plain(3., 3.));
    let bytes = size_of::<LayoutCache>() + cache.heap_bytes();
    assert!(bytes <= 408, "{bytes} bytes for three questions");

    let mut finals = LayoutCache::new();
    finals.store(&final_in(1.), plain(1., 10.));
    finals.store(&final_in(2.), plain(2., 10.));
    finals.store(&measure_in(Some(3.), RequestedAxis::Both), plain(3., 3.));
    let bytes = size_of::<LayoutCache>() + finals.heap_bytes();
    assert!(bytes <= 408, "{bytes} bytes for two final layouts and a measurement");
}

#[test]
fn a_hidden_question_is_not_kept() {
    let mut cache = LayoutCache::new();
    cache.store(&LayoutInput::HIDDEN, plain(1., 1.));
    assert_eq!(cache.get(&LayoutInput::HIDDEN), None);
    assert!(!cache.has_final());
}

#[test]
fn a_change_of_text_lays_out_at_most_eight_nodes_for_100_and_10000_fixed_rows() {
    for n in [100, 10_000] {
        let mut ui = ui(rows(n, true));
        let t = cell_text(&ui, n / 2);
        let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, "longer value"));
        assert!(laid <= 8, "{n} rows: {laid} nodes laid out");
    }
    let mut ui = ui(rows(100, true));
    let t = cell_text(&ui, 50);
    ui.set_text(t, "longer value");
    assert_full(&mut ui, "a text in a fixed cell");
}

#[test]
fn a_text_in_a_cell_without_a_fixed_size_lays_out_at_most_eight_nodes_for_100_and_10000_rows() {
    for n in [100, 10_000] {
        let mut ui = ui(rows(n, false));
        let t = cell_text(&ui, n / 2);
        let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, "longer value"));
        assert!(laid <= 8, "{n} rows: {laid} nodes laid out");
    }
    let mut ui = ui(rows(100, false));
    let t = cell_text(&ui, 50);
    ui.set_text(t, "longer value");
    assert_full(&mut ui, "a text in a cell without a fixed size");
}

/// A column of `n` rows, each a label and a cell of `cell` in a row of width `row_width`. The cell's text does not wrap.
fn rows_with_cell(n: usize, row_width: Option<f32>, cell: fn() -> El) -> El {
    let row = move |i: usize| {
        let mut r = div().flex_row().gap(8.).child(text(format!("row number {i}"))).child(cell().child(text(format!("value {i}")).whitespace_nowrap()));
        if let Some(w) = row_width {
            r = r.w(w);
        }
        r
    };
    div().size_full().overflow_y_scroll().child(div().flex_col().children((0..n).map(row)))
}

/// One word, so that it does not wrap: only its width changes.
const LONG: &str = "averylongwordthatdoesnotfitinthecellatallatall";

#[test]
fn a_rect_that_leaves_the_border_box_of_its_row_goes_up_to_the_column() {
    // The cell's text overflows past the fixed width of the row: the row's contribution changes.
    let mut ui = ui(rows_with_cell(100, Some(150.), || div().w(20.)));
    let t = cell_text(&ui, 50);
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, LONG));
    assert!(laid > 100, "{laid} nodes laid out: the column takes the row's new overflow");
    assert_full(&mut ui, "a rect that leaves the row");
}

#[test]
fn a_rect_that_stays_inside_the_border_box_of_its_row_does_not_go_up() {
    // The cell's overflow changes, but it reaches the row and the column as before.
    let mut ui = ui(rows_with_cell(100, None, || div().w(200.).h(20.)));
    let t = cell_text(&ui, 50);
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, LONG));
    assert!(laid <= 8, "{laid} nodes laid out: the overflow stays inside the row");
    assert_full(&mut ui, "a rect that stays inside the row");
}

#[test]
fn an_overflow_hidden_cell_whose_content_grows_keeps_its_own_overflow_and_does_not_go_up() {
    let mut ui = ui(rows_with_cell(100, None, || div().w(200.).h(20.).overflow_hidden()));
    let t = cell_text(&ui, 50);
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, LONG));
    assert!(laid <= 8, "{laid} nodes laid out: a clipping cell does not reach its row");
    assert_full(&mut ui, "a clipped cell whose content grows");
    let cell = ui.resolve(ui.parent(t).unwrap()).unwrap() as usize;
    assert!(ui.nodes[cell].layout.scrollable_overflow_rect.right > 200., "the cell's own overflow follows its content");
}

#[test]
fn a_scroll_container_whose_content_grows_keeps_its_own_overflow_and_does_not_go_up() {
    let mut ui = ui(rows_with_cell(100, None, || div().w(200.).h(20.).overflow_scroll()));
    let t = cell_text(&ui, 50);
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, LONG));
    assert!(laid <= 8, "{laid} nodes laid out: a scroll container does not reach its row");
    assert_full(&mut ui, "a scroll container whose content grows");
    let cell = ui.parent(t).unwrap();
    assert!(ui.max_scroll(cell).unwrap() > 0., "the scroll container's range follows its content");
}

#[test]
fn a_text_that_gets_a_line_more_makes_its_row_taller_and_moves_the_rows_below() {
    let mut ui = ui(rows(10, false));
    let below = row_of(&ui, 9);
    let before = ui.bounds(below).unwrap().y;
    let t = cell_text(&ui, 2);
    ui.set_text(t, "value two\nand a second line");
    assert_full(&mut ui, "a text that gets a line");
    assert!(ui.bounds(below).unwrap().y > before, "the row below moved down");
}

#[test]
fn a_style_change_lays_out_the_children_of_its_parent_again() {
    let mut ui = ui(div().flex_col().child(div().h(10.)).child(div().h(10.)).child(div().h(10.)));
    let col = ui.root();
    let third = ui.children(col)[2];
    let before = ui.bounds(third).unwrap().y;
    let second = ui.children(col)[1];
    ui.set_style(second, |s| s.margin.top = taffy::LengthPercentageAuto::length(20.));
    assert_full(&mut ui, "a margin on the second child");
    assert_eq!(ui.bounds(third).unwrap().y, before + 20.);
}

#[test]
fn adding_removing_and_clearing_children_starts_at_their_container() {
    let mut ui = ui(rows(100, true));
    let column = ui.children(ui.root())[0];
    // Each row sees the column's new height as its parent size, so each row lays out again.
    let laid = laid_out_by(&mut ui, |ui| {
        ui.append(column, div().child(text("a new row"))).unwrap();
    });
    assert!(laid <= 3 * 102, "append: {laid} nodes laid out");
    assert_full(&mut ui, "a row appended");

    let first = row_of(&ui, 0);
    let laid = laid_out_by(&mut ui, |ui| ui.remove(first));
    assert!(laid <= 3 * 102, "remove: {laid} nodes laid out");
    assert_full(&mut ui, "a row removed");

    ui.clear_children(column);
    assert_full(&mut ui, "all rows cleared");
}

#[test]
fn a_thousand_texts_changed_before_one_layout_lay_out_at_most_eight_nodes_each() {
    let mut ui = ui(rows(10_000, true));
    let changed: Vec<NodeId> = (0..1000).map(|k| cell_text(&ui, k * 10)).collect();
    ui.prepare();
    for &t in &changed {
        ui.set_text(t, "longer value");
    }
    ui.layout();
    let laid = ui.work.nodes_laid_out;
    assert!(laid <= 8 * 1000, "{laid} nodes laid out for 1000 texts");
    assert!(laid >= 1000, "{laid} nodes laid out: each text was laid out");
}

#[test]
fn an_absolute_child_is_placed_again_when_its_box_becomes_taller() {
    let mut ui = ui(div().child(text("short")).child(div().absolute().bottom(0.).w(5.).h(5.)));
    let parent = ui.root();
    let marker = ui.children(parent)[1];
    let t = ui.children(parent)[0];
    ui.set_text(t, "two\nlines\nand more");
    assert_full(&mut ui, "an absolute child of a taller box");
    let box_h = ui.layout_size(parent).unwrap().h;
    let at = ui.bounds(marker).unwrap();
    assert_eq!(at.y + at.h, box_h, "the marker sits on the bottom edge");
}

#[test]
fn a_fixed_node_is_right_after_a_change_in_a_static_sibling() {
    let fixed = div().style(|s| {
        s.position = taffy::Position::Fixed;
        s.inset.top = taffy::LengthPercentageAuto::length(40.);
        s.inset.left = taffy::LengthPercentageAuto::length(12.);
    });
    let page = div().flex_col().child(div().child(text("a")).child(text("b"))).child(div().child(fixed.w(3.).h(3.)));
    let mut ui = ui(page);
    let column = ui.root();
    let first = ui.children(column)[0];
    let t = ui.children(first)[0];
    ui.set_text(t, "a much\nlonger static\ntext");
    assert_full(&mut ui, "a fixed node after a static change");
}

#[test]
fn changes_inside_a_hidden_subtree_lay_out_nothing_and_are_there_when_it_is_shown() {
    let mut ui = ui(rows(50, true));
    let column = ui.children(ui.root())[0];
    ui.set_style(column, |s| s.display = taffy::Display::None);
    ui.layout();
    let t = cell_text(&ui, 20);
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, "longer value"));
    assert_eq!(laid, 0, "a change inside a hidden subtree lays out nothing");
    ui.set_style(column, |s| s.display = taffy::Display::Block);
    assert_full(&mut ui, "a subtree shown again");
    assert_eq!(ui.text(t), Some("longer value"));
}

#[test]
fn a_still_page_runs_no_pass_and_a_window_resize_runs_one() {
    let mut ui = ui(rows(20, true));
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 0);
    ui.set_viewport(size(700., 500.), 1.);
    ui.prepare();
    assert_eq!(ui.stats().layout_runs, 1);
    assert_full(&mut ui, "a window resize");
}

#[test]
fn a_node_whose_answers_were_lost_makes_its_parent_lay_out_too() {
    let mut ui = ui(rows(20, true));
    let t = cell_text(&ui, 10);
    let cell = ui.parent(t).unwrap();
    let laid = laid_out_by(&mut ui, |ui| {
        let (cell_i, text_i) = (ui.resolve(cell).unwrap() as usize, ui.resolve(t).unwrap() as usize);
        ui.nodes[cell_i].cache.forget();
        ui.nodes[text_i].cache.forget();
        ui.set_text(t, "longer value");
    });
    assert!(laid >= 2, "{laid} nodes laid out: the row lays its cell and label out again");
    assert_full(&mut ui, "a node that lost its answers");
}

#[test]
fn a_column_of_rows_after_many_resizes_still_lays_out_a_text_change_correctly() {
    let mut ui = ui(rows(100, true));
    for k in 0..100 {
        ui.set_viewport(size(700. + k as f32, 500.), 1.);
        ui.prepare();
    }
    let t = cell_text(&ui, 50);
    ui.set_text(t, "longer value");
    assert_full(&mut ui, "a text after many resizes");
}

/// Taffy lays out the insides of baseline-aligned items to measure their row.
#[test]
fn measuring_a_baseline_row_at_another_width_does_not_leave_its_insides_there() {
    let item = || div().w(100.).child(div().w_full().child(text("label")));
    let mut ui = ui(div().child(div().flex_row().items_baseline().child(item()).child(item())));
    let row = ui.children(ui.root())[0];
    let id = taffy::NodeId::from(row.idx as usize);
    let laid_out = final_in(200.);
    taffy::LayoutPartialTree::compute_child_layout(&mut ui, id, laid_out);
    let before = snapshot(&ui);
    taffy::LayoutPartialTree::compute_child_layout(&mut ui, id, measure_in(Some(60.), RequestedAxis::Both));
    assert_ne!(before, snapshot(&ui), "the measure moved the insides");
    taffy::LayoutPartialTree::compute_child_layout(&mut ui, id, laid_out);
    assert_eq!(before, snapshot(&ui), "the insides are back where the final layout puts them");
}

/// The least width of a text with a line limit is the width of its ellipsis,
/// but a text of spaces only is never cut and can have no width.
#[test]
fn a_text_with_a_line_limit_that_becomes_spaces_changes_how_far_its_row_shrinks() {
    let label = text("abc").whitespace_nowrap().line_clamp(2).flex_shrink_0();
    let shrinking = div().flex_row().child(text("alpha").whitespace_nowrap()).child(label);
    let mut ui = ui(div().child(div().w(40.).flex_row().child(shrinking).child(div().w(40.).flex_shrink_0())));
    let row = ui.children(ui.root())[0];
    let shrinking = ui.children(row)[0];
    let label = ui.children(shrinking)[1];
    let width = |ui: &Ui| ui.bounds(shrinking).unwrap().w;
    let before = width(&ui);
    ui.set_text(label, "   ");
    assert_full(&mut ui, "spaces");
    assert_eq!(width(&ui), before - 8., "narrower by the ellipsis");
}

#[test]
fn a_fixed_node_whose_inset_changes_is_placed_again() {
    let fixed = div().style(|s| {
        s.position = taffy::Position::Fixed;
        s.inset.top = taffy::LengthPercentageAuto::length(10.);
        s.inset.left = taffy::LengthPercentageAuto::length(10.);
    });
    let mut ui = ui(div().flex_col().child(div().child(text("a"))).child(div().child(fixed.w(3.).h(3.))));
    let fixed_id = ui.children(ui.children(ui.root())[1])[0];
    let before = ui.bounds(fixed_id).unwrap().y;
    ui.set_style(fixed_id, |s| s.inset.top = taffy::LengthPercentageAuto::length(50.));
    assert_full(&mut ui, "a fixed node whose inset changes");
    assert_eq!(ui.bounds(fixed_id).unwrap().y - before, 40., "the node moved by the change of its inset");
}

#[test]
fn a_fixed_node_in_a_hidden_subtree_lays_out_nothing() {
    let fixed = div().style(|s| {
        s.position = taffy::Position::Fixed;
        s.inset.top = taffy::LengthPercentageAuto::length(4.);
    });
    let mut ui = ui(div().flex_col().child(div().child(fixed.child(text("inside")).w(3.).h(3.))));
    let hidden = ui.children(ui.root())[0];
    ui.set_style(hidden, |s| s.display = taffy::Display::None);
    ui.layout();
    let t = ui.children(ui.children(hidden)[0])[0];
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, "a much longer text"));
    assert_eq!(laid, 0, "a fixed node inside a hidden subtree lays out nothing");
    ui.set_style(hidden, |s| s.display = taffy::Display::Block);
    assert_full(&mut ui, "a hidden fixed node shown again");
}

