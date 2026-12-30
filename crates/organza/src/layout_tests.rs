//! Tests of incremental layout: each rule of the pass, and the layout cache
//! on its own. Each rule is checked against a layout from scratch of the same tree.

use crate::layout::keyed;
use crate::layout_cache::{Kept, Key, LayoutCache};
use crate::layout_types::{
    AvailableSpace, Candidate, LayoutInput, LayoutOutput, Line, MarginSet, RequestedAxis, RunMode, SizingMode,
    StaticEdge, StaticPosition,
};
use crate::style;
use crate::text::FakeText;
use crate::*;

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
        known_dimensions: style::Size { width, height: None },
        known_dimensions_are_definite: style::Size { width: true, height: true },
        parent_size: style::Size::NONE,
        available_space: style::Size { width: AvailableSpace::MaxContent, height: AvailableSpace::MaxContent },
        vertical_margins_are_collapsible: Line::FALSE,
    }
}

fn final_in(width: f32) -> LayoutInput {
    LayoutInput {
        run_mode: RunMode::PerformLayout,
        known_dimensions: style::Size { width: Some(width), height: Some(10.) },
        parent_size: style::Size { width: Some(width), height: Some(10.) },
        ..measure_in(Some(width), RequestedAxis::Both)
    }
}

fn plain(w: f32, h: f32) -> LayoutOutput {
    LayoutOutput::from_outer_size(style::Size { width: w, height: h })
}

/// A cache of a node that has no boxes out of the flow to hand up.
impl LayoutCache {
    fn keep(&mut self, input: &LayoutInput, output: LayoutOutput) {
        self.store(Key::new(input), output, true, &[]);
    }

    fn answer(&mut self, input: &LayoutInput) -> Option<LayoutOutput> {
        self.get(&Key::new(input), false, &mut Vec::new()).map(|kept| kept.output)
    }
}

#[test]
fn a_measure_answers_its_axis_and_the_parent_size_only() {
    let mut cache = LayoutCache::new();
    let mut made = measure_in(Some(5.), RequestedAxis::Horizontal);
    made.parent_size = style::Size { width: Some(100.), height: None };
    cache.keep(&made, plain(10., 3.));

    let mut other_height = made;
    other_height.parent_size = style::Size { width: Some(100.), height: Some(7.) };
    assert_eq!(cache.answer(&other_height), None, "another parent height is another question");

    let mut other_width = made;
    other_width.parent_size = style::Size { width: Some(200.), height: None };
    assert_eq!(cache.answer(&other_width), None, "another parent width is another question");

    assert_eq!(
        cache.answer(&measure_in(Some(5.), RequestedAxis::Vertical)),
        None,
        "an answer for one axis does not answer the other"
    );
}

#[test]
fn a_measure_made_for_both_axes_answers_either() {
    let mut cache = LayoutCache::new();
    cache.keep(&measure_in(None, RequestedAxis::Both), plain(4., 6.));
    assert_eq!(cache.answer(&measure_in(None, RequestedAxis::Vertical)), Some(plain(4., 6.)));
    assert_eq!(cache.answer(&measure_in(None, RequestedAxis::Horizontal)), Some(plain(4., 6.)));
}

#[test]
fn an_offered_width_counts_only_while_it_is_known() {
    let mut cache = LayoutCache::new();
    let mut known = measure_in(Some(5.), RequestedAxis::Both);
    known.available_space.width = AvailableSpace::Definite(30.);
    cache.keep(&known, plain(5., 1.));
    let mut other_space = known;
    other_space.available_space.width = AvailableSpace::Definite(90.);
    assert_eq!(cache.answer(&other_space), Some(plain(5., 1.)), "a known width ignores the space offered");
    let mut unknown = measure_in(None, RequestedAxis::Both);
    unknown.available_space.width = AvailableSpace::Definite(30.);
    assert_eq!(cache.answer(&unknown), None, "without a known width the space offered is the question");
}

#[test]
fn a_measure_with_margin_collapse_data_is_not_kept_and_the_cache_forgets_it() {
    let mut cache = LayoutCache::new();
    let mut with_margin = plain(2., 2.);
    with_margin.top_margin = MarginSet::from_margin(3.);
    cache.keep(&measure_in(Some(1.), RequestedAxis::Both), with_margin);
    assert_eq!(cache.answer(&measure_in(Some(1.), RequestedAxis::Both)), None);
    assert!(cache.forgot());
}

#[test]
fn a_measure_with_a_baseline_is_kept_as_its_size() {
    let mut cache = LayoutCache::new();
    let mut with_baseline = plain(2., 2.);
    with_baseline.baseline = Some(1.);
    cache.keep(&measure_in(Some(1.), RequestedAxis::Both), with_baseline);
    assert_eq!(cache.answer(&measure_in(Some(1.), RequestedAxis::Both)), Some(plain(2., 2.)));
    assert!(!cache.forgot());
}

#[test]
fn the_ninth_measure_is_evicted_in_turn_and_one_used_since_gets_a_second_chance() {
    // The same pattern as Taffy's own test of its measurement cache.
    let mut cache = LayoutCache::new();
    for width in 0..9 {
        cache.keep(&measure_in(Some(width as f32), RequestedAxis::Both), plain(width as f32, 0.));
    }
    cache.keep(&measure_in(Some(9.), RequestedAxis::Both), plain(9., 0.));
    assert!(cache.forgot());
    assert_eq!(cache.answer(&measure_in(Some(0.), RequestedAxis::Both)), None, "the first one went");
    assert_eq!(cache.answer(&measure_in(Some(1.), RequestedAxis::Both)), Some(plain(1., 0.)));
    cache.keep(&measure_in(Some(10.), RequestedAxis::Both), plain(10., 0.));
    assert_eq!(
        cache.answer(&measure_in(Some(1.), RequestedAxis::Both)),
        Some(plain(1., 0.)),
        "used since, so it stays"
    );
    assert_eq!(cache.answer(&measure_in(Some(2.), RequestedAxis::Both)), None, "the next one unused went");
}

#[test]
fn a_measure_for_the_same_question_is_replaced_in_place() {
    let mut cache = LayoutCache::new();
    cache.keep(&measure_in(Some(1.), RequestedAxis::Both), plain(1., 1.));
    cache.keep(&measure_in(Some(2.), RequestedAxis::Both), plain(2., 2.));
    cache.keep(&measure_in(Some(1.), RequestedAxis::Both), plain(3., 3.));
    assert_eq!(cache.answer(&measure_in(Some(1.), RequestedAxis::Both)), Some(plain(3., 3.)));
    assert!(!cache.forgot(), "a replaced answer is not a lost one");
}

#[test]
fn only_the_last_final_layout_answers() {
    let mut cache = LayoutCache::new();
    cache.keep(&final_in(1.), plain(1., 10.));
    cache.keep(&final_in(2.), plain(2., 10.));
    assert_eq!(cache.answer(&final_in(1.)), None, "an older final layout only records its answer");
    assert_eq!(cache.answer(&final_in(2.)), Some(plain(2., 10.)));
    assert!(!cache.forgot());
}

#[test]
fn a_final_layout_for_the_same_question_replaces_it_and_becomes_the_last() {
    let mut cache = LayoutCache::new();
    cache.keep(&final_in(1.), plain(1., 10.));
    cache.keep(&final_in(2.), plain(2., 10.));
    cache.keep(&final_in(1.), plain(7., 10.));
    assert_eq!(cache.answer(&final_in(1.)), Some(plain(7., 10.)));
    assert_eq!(cache.answer(&final_in(2.)), None);
}

#[test]
fn the_fifth_final_layout_forgets_the_oldest() {
    let mut cache = LayoutCache::new();
    for w in 1..=4 {
        cache.keep(&final_in(w as f32), plain(w as f32, 10.));
    }
    assert!(!cache.forgot());
    cache.keep(&final_in(5.), plain(5., 10.));
    assert!(cache.forgot());
    cache.keep(&final_in(5.), plain(5., 10.));
    let mut asked = Vec::new();
    cache.take(&mut asked, &mut Vec::new());
    let finals = asked.iter().filter(|a| matches!(a.answer, crate::layout_cache::Answer::Output(_))).count();
    assert_eq!(finals, 4, "at most four final layouts are kept");
}

#[test]
fn a_change_of_sizing_mode_drops_the_entries_and_forgets_them() {
    let mut cache = LayoutCache::new();
    cache.keep(&measure_in(Some(1.), RequestedAxis::Both), plain(1., 1.));
    let content = LayoutInput { sizing_mode: SizingMode::ContentSize, ..measure_in(Some(1.), RequestedAxis::Both) };
    cache.keep(&content, plain(2., 2.));
    assert_eq!(cache.answer(&measure_in(Some(1.), RequestedAxis::Both)), None);
    assert_eq!(cache.answer(&content), Some(plain(2., 2.)));
    assert!(cache.forgot());
}

#[test]
fn take_gives_the_measures_then_the_finals_in_the_order_kept_and_empties_the_cache() {
    let mut cache = LayoutCache::new();
    cache.keep(&measure_in(Some(1.), RequestedAxis::Both), plain(1., 1.));
    cache.keep(&final_in(4.), plain(4., 10.));
    cache.keep(&measure_in(Some(2.), RequestedAxis::Both), plain(2., 2.));
    cache.forget();
    let mut asked = Vec::new();
    cache.take(&mut asked, &mut Vec::new());
    let inputs: Vec<LayoutInput> = asked.iter().map(|a| a.input).collect();
    assert_eq!(
        inputs,
        vec![measure_in(Some(1.), RequestedAxis::Both), measure_in(Some(2.), RequestedAxis::Both), final_in(4.)]
    );
    assert!(!cache.has_final());
    assert_eq!(cache.answer(&measure_in(Some(1.), RequestedAxis::Both)), None);
    assert!(!cache.forgot(), "a new round of questions starts with nothing forgotten");
}

#[test]
fn a_question_comes_back_exactly_as_it_was_asked() {
    let mut cache = LayoutCache::new();
    let mut odd = measure_in(Some(-0.0), RequestedAxis::Vertical);
    odd.known_dimensions_are_definite = style::Size { width: false, height: true };
    odd.parent_size = style::Size { width: Some(12.5), height: None };
    odd.available_space.height = AvailableSpace::MinContent;
    odd.vertical_margins_are_collapsible = Line { start: true, end: false };
    cache.keep(&odd, plain(1., 1.));
    let mut asked = Vec::new();
    cache.take(&mut asked, &mut Vec::new());
    assert_eq!(asked[0].input, odd);
}

#[test]
fn a_node_keeps_128_bytes_itself_and_at_most_408_for_three_questions() {
    assert_eq!(size_of::<LayoutCache>(), 128);
    let mut cache = LayoutCache::new();
    cache.keep(&final_in(1.), plain(1., 10.));
    cache.keep(&measure_in(Some(2.), RequestedAxis::Both), plain(2., 2.));
    cache.keep(&measure_in(Some(3.), RequestedAxis::Both), plain(3., 3.));
    let bytes = size_of::<LayoutCache>() + cache.heap_bytes();
    assert!(bytes <= 408, "{bytes} bytes for three questions");

    // The box for older final layouts is made with the first of them.
    let mut same = LayoutCache::new();
    same.keep(&final_in(1.), plain(1., 10.));
    same.keep(&final_in(1.), plain(1., 20.));
    assert_eq!(same.heap_bytes(), 0);

    let mut finals = LayoutCache::new();
    finals.keep(&final_in(1.), plain(1., 10.));
    finals.keep(&final_in(2.), plain(2., 10.));
    finals.keep(&measure_in(Some(3.), RequestedAxis::Both), plain(3., 3.));
    let bytes = size_of::<LayoutCache>() + finals.heap_bytes();
    assert!(bytes <= 408, "{bytes} bytes for two final layouts and a measurement");
}

#[test]
fn a_hidden_question_is_not_kept() {
    let mut cache = LayoutCache::new();
    cache.keep(&LayoutInput::HIDDEN, plain(1., 1.));
    assert_eq!(cache.answer(&LayoutInput::HIDDEN), None);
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
        let mut r = div()
            .flex_row()
            .gap(8.)
            .child(text(format!("row number {i}")))
            .child(cell().child(text(format!("value {i}")).whitespace_nowrap()));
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
    ui.set_style(second, |s| s.margin.top = style::LengthPercentageAuto::Length(20.));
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
        s.position = style::Position::Fixed;
        s.inset.top = style::LengthPercentageAuto::Length(40.);
        s.inset.left = style::LengthPercentageAuto::Length(12.);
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
    ui.set_style(column, |s| s.display = style::Display::None);
    ui.layout();
    let t = cell_text(&ui, 20);
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, "longer value"));
    assert_eq!(laid, 0, "a change inside a hidden subtree lays out nothing");
    ui.set_style(column, |s| s.display = style::Display::Block);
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

/// A row lays out the insides of baseline-aligned items to measure itself.
#[test]
fn measuring_a_baseline_row_at_another_width_does_not_leave_its_insides_there() {
    let item = || div().w(100.).child(div().w_full().child(text("label")));
    let mut ui = ui(div().child(div().flex_row().items_baseline().child(item()).child(item())));
    let row = ui.children(ui.root())[0];
    let laid_out = final_in(200.);
    ui.layout_child(row.idx, &laid_out);
    let before = snapshot(&ui);
    ui.layout_child(row.idx, &measure_in(Some(60.), RequestedAxis::Both));
    assert_ne!(before, snapshot(&ui), "the measure moved the insides");
    ui.layout_child(row.idx, &laid_out);
    assert_eq!(before, snapshot(&ui), "the insides are back where the final layout puts them");
}

/// How far below the top of the page the first baseline of the text `id` is drawn, with the metrics of `FakeText`.
fn baseline_of(ui: &Ui, id: NodeId) -> f32 {
    let node = &ui.nodes[id.idx as usize];
    let (t, l) = (node.text.as_ref().unwrap(), &node.layout);
    let (size, line) = (t.style.size, t.style.line_height_px());
    ui.bounds(id).unwrap().y + l.border.top + l.padding.top + (line - size) / 2. + size * 0.8
}

#[test]
fn a_line_height_in_times_is_a_share_of_each_text_s_own_size() {
    let (small, big) = (Slot::default(), Slot::default());
    let page = div()
        .line_height_times(1.5)
        .child(text("a").text_size(10.).slot(&small))
        .child(text("b").text_size(30.).line_height_times(f32::NAN).slot(&big));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 200.), 1., page);
    ui.prepare();
    let high = |slot: &Slot| ui.bounds(slot.get().unwrap()).unwrap().h;
    assert_eq!((high(&small), high(&big)), (15., 45.));
}

#[test]
fn texts_of_two_sizes_stand_on_one_baseline() {
    let (big, small) = (Slot::default(), Slot::default());
    let row = div()
        .flex_row()
        .items_baseline()
        .child(text("Title").text_size(20.).line_height(30.).slot(&big))
        .child(text("about").text_size(10.).line_height(12.).slot(&small));
    let mut ui = ui(div().child(row));
    let (big, small) = (big.get().unwrap(), small.get().unwrap());
    // The big line is 30 high with its baseline at 21, the small one 12 high with its baseline at 9.
    assert_eq!((ui.bounds(big).unwrap().y, ui.bounds(small).unwrap().y), (0., 12.));
    assert_eq!(baseline_of(&ui, big), baseline_of(&ui, small));
    assert_eq!(ui.bounds(ui.children(ui.root())[0]).unwrap().h, 30., "the row is no higher than its big text");
    ui.set_style(small, |s| s.padding.top = style::LengthPercentage::Length(15.));
    assert_full(&mut ui, "more room above the small text");
    assert_eq!(ui.bounds(big).unwrap().y, 3., "the big text goes down with it");
    assert!((baseline_of(&ui, big) - baseline_of(&ui, small)).abs() < 1e-3);
}

/// Each text is in a box with borders and paddings of its own, some of them deep, and some texts have several lines.
#[test]
fn the_first_lines_of_random_boxes_stand_on_one_baseline() {
    for seed in 0..300u64 {
        let rng = &mut crate::tests::Rng(0x2545_f491_4f6c_dd1d ^ seed);
        (0..8).for_each(|_| _ = rng.next());
        let slots: Vec<Slot> = (0..2 + rng.below(4)).map(|_| Slot::default()).collect();
        let items: Vec<El> = slots
            .iter()
            .map(|slot| {
                let words = ["one", "one two three four", "a\nb"][rng.below(3)];
                let label = text(words).text_size(8. + rng.below(20) as f32).line_height(8. + rng.below(30) as f32);
                let label = label.pt(rng.below(9) as f32).border(rng.below(3) as f32).slot(slot);
                let boxed = match rng.below(4) {
                    0 => label,
                    1 => div().child(label),
                    2 => div().flex_row().child(label).child(text("next")),
                    _ => div().grid_cols(1).child(label),
                };
                div().pt(rng.below(12) as f32).max_w(40. + rng.below(90) as f32).child(boxed)
            })
            .collect();
        let ui = ui(div().flex_row().items_baseline().children(items));
        let at: Vec<f32> = slots.iter().map(|slot| baseline_of(&ui, slot.get().unwrap())).collect();
        assert!(at.iter().all(|y| (y - at[0]).abs() < 1e-3), "seed {seed}: {at:?}");
    }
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
        s.position = style::Position::Fixed;
        s.inset.top = style::LengthPercentageAuto::Length(10.);
        s.inset.left = style::LengthPercentageAuto::Length(10.);
    });
    let mut ui = ui(div().flex_col().child(div().child(text("a"))).child(div().child(fixed.w(3.).h(3.))));
    let fixed_id = ui.children(ui.children(ui.root())[1])[0];
    let before = ui.bounds(fixed_id).unwrap().y;
    ui.set_style(fixed_id, |s| s.inset.top = style::LengthPercentageAuto::Length(50.));
    assert_full(&mut ui, "a fixed node whose inset changes");
    assert_eq!(ui.bounds(fixed_id).unwrap().y - before, 40., "the node moved by the change of its inset");
}

#[test]
fn a_fixed_node_in_a_hidden_subtree_lays_out_nothing() {
    let fixed = div().style(|s| {
        s.position = style::Position::Fixed;
        s.inset.top = style::LengthPercentageAuto::Length(4.);
    });
    let mut ui = ui(div().flex_col().child(div().child(fixed.child(text("inside")).w(3.).h(3.))));
    let hidden = ui.children(ui.root())[0];
    ui.set_style(hidden, |s| s.display = style::Display::None);
    ui.layout();
    let t = ui.children(ui.children(hidden)[0])[0];
    let laid = laid_out_by(&mut ui, |ui| ui.set_text(t, "a much longer text"));
    assert_eq!(laid, 0, "a fixed node inside a hidden subtree lays out nothing");
    ui.set_style(hidden, |s| s.display = style::Display::Block);
    assert_full(&mut ui, "a hidden fixed node shown again");
}

fn fixed_or_absolute(position: style::Position) -> El {
    div().style(move |s| s.position = position).w(50.).h(20.)
}

/// A node takes the slot of the one removed before the layout. Its answers
/// look the same to the parent, so the parent has to tell the two apart.
#[test]
fn an_out_of_flow_node_that_takes_the_slot_of_a_removed_one_is_laid_out() {
    for (position, parent_position) in
        [(style::Position::Fixed, style::Position::Relative), (style::Position::Absolute, style::Position::Static)]
    {
        for clear in [false, true] {
            let holder = div().style(move |s| s.position = parent_position).child(fixed_or_absolute(position));
            let mut ui = ui(div().child(holder));
            let holder = ui.children(ui.root())[0];
            if clear {
                ui.clear_children(holder);
            } else {
                let old = ui.children(holder)[0];
                ui.remove(old);
            }
            let new = ui.append(holder, fixed_or_absolute(position)).unwrap();
            assert_full(&mut ui, "an out-of-flow node swapped in one frame");
            let size = ui.layout_size(new).unwrap();
            assert_eq!((size.w, size.h), (50., 20.), "{position:?}, clear {clear}");
        }
    }
}

#[test]
fn a_one_character_text_with_a_line_limit_that_turns_into_a_space_has_no_width() {
    let mut ui = ui(div().flex_row().child(text("a").line_clamp(1).absolute()));
    let t = ui.children(ui.root())[0];
    ui.set_text(t, " ");
    assert_full(&mut ui, "an absolute limited text");
    assert_eq!(ui.layout_size(t).unwrap().w, 0.);

    let mut narrow =
        Ui::new(Box::new(FakeText::default()), size(1., 300.), 1., div().flex_col().child(text("a").line_clamp(1)));
    narrow.prepare();
    let t = narrow.children(narrow.root())[0];
    narrow.set_text(t, " ");
    assert_full(&mut narrow, "a limited text in a window one pixel wide");
    assert_eq!(narrow.layout_size(t).unwrap().w, 0.);
}

type StyleChange = fn(&mut style::Style);

fn sized_in(width: f32, height: f32, root: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(width, height), 1., root);
    ui.prepare();
    ui
}

#[test]
fn a_percent_height_follows_the_window_height() {
    let cases: [(&str, StyleChange); 2] = [
        ("height", |s| s.size.height = style::Dimension::Percent(0.5)),
        ("min height", |s| s.min_size.height = style::LengthPercentageAuto::Percent(0.5)),
    ];
    for (name, set) in cases {
        let mut ui = sized_in(400., 300., div().size_full().child(div().style(set).child(text("c"))));
        let child = ui.children(ui.root())[0];
        assert_eq!(ui.layout_size(child).unwrap().h, 150., "{name}");
        ui.set_viewport(size(400., 600.), 1.);
        assert_full(&mut ui, name);
        assert_eq!(ui.layout_size(child).unwrap().h, 300., "{name}, after the window grew");
    }
}

#[test]
fn a_percent_max_height_follows_the_window_height_with_the_style_set_in_the_same_frame() {
    let mut ui = sized_in(
        150.,
        300.,
        div().size_full().child(div().absolute().child(text("bbb daafacfe  adeeaa adeeaa adeeaa adeeaa"))),
    );
    let child = ui.children(ui.root())[0];
    ui.set_style(child, |s| s.max_size.height = style::LengthPercentageAuto::Percent(0.5));
    ui.set_viewport(size(0., 600.), 1.);
    assert_full(&mut ui, "a max height set with the window");
    assert!(ui.layout_size(child).unwrap().h <= 300.);
    ui.set_viewport(size(150., 100.), 1.);
    assert_full(&mut ui, "a smaller window");
}

#[test]
fn a_percent_min_height_reads_an_indefinite_parent_height_as_none() {
    let mut ui = sized_in(
        150.,
        300.,
        div()
            .size_full()
            .items_center()
            .child(div().style(|s| s.min_size.height = style::LengthPercentageAuto::Percent(1.))),
    );
    let root = ui.root();
    ui.set_style(root, |s| s.size.height = style::Dimension::Auto);
    assert_full(&mut ui, "the parent's height turns to auto");
    assert_eq!(ui.layout_size(ui.children(root)[0]).unwrap().h, 0.);
    assert_eq!(ui.layout_size(root).unwrap().h, 0.);
}

#[test]
fn a_style_that_starts_to_read_the_parent_height_is_laid_out_with_it() {
    let mut ui = sized_in(200., 300., div().size_full().child(div().child(text("c"))));
    let child = ui.children(ui.root())[0];
    ui.set_style(child, |s| s.size.height = style::Dimension::Percent(0.5));
    assert_full(&mut ui, "a height turned to a percent");
    assert_eq!(ui.layout_size(child).unwrap().h, 150.);
    ui.set_viewport(size(200., 100.), 1.);
    assert_full(&mut ui, "the window shrinks");
    assert_eq!(ui.layout_size(child).unwrap().h, 50.);
    ui.set_style(child, |s| s.size.height = style::Dimension::Auto);
    ui.set_viewport(size(200., 500.), 1.);
    assert_full(&mut ui, "the height turns back to auto");
}

#[test]
fn a_percent_max_height_and_an_aspect_ratio_on_an_input_follow_the_row() {
    let mut ui = sized_in(800., 300., div().child(div().child(text_input("b")).child(text("bcbe ").line_clamp(2))));
    let input = ui.children(ui.children(ui.root())[0])[0];
    ui.set_style(input, |s| {
        s.max_size.height = style::LengthPercentageAuto::Percent(0.25);
        s.aspect_ratio = Some(2.);
    });
    assert_full(&mut ui, "a percent max height with an aspect ratio");
}

#[test]
fn a_max_height_of_zero_percent_in_a_baseline_row_follows_the_window() {
    let mut ui = sized_in(
        800.,
        300.,
        div().child(
            div()
                .items_baseline()
                .child(div().style(|s| s.max_size.height = style::LengthPercentageAuto::Percent(0.)).child(text("c"))),
        ),
    );
    ui.set_viewport(size(401.5, 0.), 1.);
    assert_full(&mut ui, "a baseline row");
}

#[test]
fn an_appended_row_lays_out_the_new_row_and_each_old_row_once() {
    for n in [100, 10000] {
        let mut ui = ui(rows(n, false));
        let column = ui.children(ui.root())[0];
        let new_row = div().flex_row().gap(8.).child(text("row number new")).child(div().child(text("value new")));
        let laid = laid_out_by(&mut ui, |ui| {
            ui.append(column, new_row);
        });
        assert!(laid as usize <= n + 4 + 20, "{laid} nodes laid out for a page of {n} rows");
    }
}

#[test]
fn the_parent_height_is_in_the_key_of_a_node_only_when_its_style_reads_it() {
    let styles: [(bool, StyleChange); 5] = [
        (false, |_| ()),
        (false, |s| s.size.height = style::Dimension::Length(10.)),
        (true, |s| s.size.height = style::Dimension::Percent(1.)),
        (true, |s| s.min_size.height = style::LengthPercentageAuto::Percent(1.)),
        (true, |s| s.max_size.height = style::LengthPercentageAuto::Percent(1.)),
    ];
    for (reads, set) in styles {
        let mut ui = ui(div().child(div().style(set)));
        let node = ui.children(ui.root())[0];
        let at = |height: f32| LayoutInput {
            parent_size: style::Size { width: None, height: Some(height) },
            ..measure_in(None, RequestedAxis::Both)
        };
        let node = &mut ui.nodes[node.idx as usize];
        let key = |height| keyed(node, &at(height));
        let (stored, asked) = (key(100.), key(200.));
        node.cache.clear();
        node.cache.keep(&stored, plain(1., 1.));
        let hit = node.cache.answer(&asked).is_some();
        assert_eq!(hit, !reads, "a node that reads the parent's height: {reads}");
    }
}

/// The key of a question to the only child of a page.
fn key_of(el: El, change: impl Fn(&mut LayoutInput)) -> LayoutInput {
    let ui = ui(div().child(el));
    let mut input = LayoutInput {
        known_dimensions: style::Size { width: Some(50.), height: Some(20.) },
        parent_size: style::Size { width: Some(100.), height: Some(90.) },
        ..measure_in(None, RequestedAxis::Both)
    };
    change(&mut input);
    keyed(&ui.nodes[ui.children(ui.root())[0].idx as usize], &input)
}

#[test]
fn the_offered_height_is_in_the_key_of_a_node_only_when_it_reads_it() {
    let pages: [(bool, fn() -> El); 4] = [
        (false, || text("a b")),
        (false, || div().child(text("a b"))),
        (true, || div().flex_col()),
        (true, || div().grid_cols(2)),
    ];
    for (reads, el) in pages {
        let offered = |height| key_of(el(), |q| q.available_space.height = height);
        let any = offered(AvailableSpace::MaxContent);
        assert_eq!(offered(AvailableSpace::Definite(5.)) != any, reads);
        assert_eq!(offered(AvailableSpace::MinContent) != any, reads);
    }
}

#[test]
fn a_question_to_a_text_has_only_what_makes_a_difference_on_its_axis() {
    let line = || text("a b").whitespace_nowrap();
    let of = |el: El, axis| key_of(el, |q| q.axis = axis);
    let (width, height, both) = (RequestedAxis::Horizontal, RequestedAxis::Vertical, RequestedAxis::Both);
    let known = |key: LayoutInput| (key.known_dimensions.width.is_some(), key.known_dimensions.height.is_some());

    assert_eq!(known(of(line(), width)), (true, false));
    assert_eq!(known(of(line(), height)), (false, true));
    assert_eq!(known(of(line(), both)), (true, true));
    for axis in [width, height, both] {
        assert_eq!(known(of(text("a b"), axis)), (true, true), "a text that wraps is higher when it is narrow");
    }
    assert_eq!(known(of(line().line_clamp(1), height)), (true, true), "a text that is cut has a width");
    assert_eq!(known(of(line().style(|s| s.aspect_ratio = Some(2.)), height)), (true, true));

    let narrow = |el: El| key_of(el, |q| q.available_space.width = AvailableSpace::MinContent).available_space.width;
    assert_eq!(narrow(line()), AvailableSpace::MaxContent);
    assert_eq!(narrow(text("a b")), AvailableSpace::MinContent);

    let percent = style::LengthPercentage::Percent(0.1);
    let reads_parent_width: [(bool, StyleChange); 9] = [
        (false, |_| ()),
        (false, |s| s.size.height = style::Dimension::Percent(0.1)),
        (true, |s| s.size.width = style::Dimension::Percent(0.1)),
        (true, |s| s.min_size.width = style::LengthPercentageAuto::Percent(0.1)),
        (true, |s| s.max_size.width = style::LengthPercentageAuto::Percent(0.1)),
        (true, |s| s.padding.left = style::LengthPercentage::Percent(0.1)),
        (true, |s| s.padding.bottom = style::LengthPercentage::Percent(0.1)),
        (true, |s| s.border.right = style::LengthPercentage::Percent(0.1)),
        (true, |s| s.border.top = style::LengthPercentage::Percent(0.1)),
    ];
    for (reads, set) in reads_parent_width {
        assert_eq!(of(line().style(set), both).parent_size.width.is_some(), reads);
    }
    let block = div().style(|s| s.padding.left = percent);
    assert!(of(block, both).parent_size.width.is_some());
}

#[test]
fn an_answer_for_both_axes_is_kept_as_one_for_the_axes_the_parent_asked() {
    let (width, height) = (measure_in(None, RequestedAxis::Horizontal), measure_in(None, RequestedAxis::Vertical));
    let mut cache = LayoutCache::new();
    let axis_kept = |cache: &mut LayoutCache| {
        let mut asked = Vec::new();
        cache.take(&mut asked, &mut Vec::new());
        assert_eq!(asked.len(), 1);
        asked[0].input.axis
    };
    cache.keep(&width, plain(4., 6.));
    assert_eq!(cache.get(&Key::new(&height), false, &mut Vec::new()), None);
    assert!(cache.get(&Key::new(&width), true, &mut Vec::new()).is_some());
    assert_eq!(axis_kept(&mut cache), RequestedAxis::Horizontal, "nobody relies on the height");

    cache.keep(&width, plain(4., 6.));
    assert_eq!(cache.get(&Key::new(&height), true, &mut Vec::new()).map(|kept| kept.output), Some(plain(4., 6.)));
    assert_eq!(axis_kept(&mut cache), RequestedAxis::Both);
}

#[test]
fn an_answer_that_does_not_tell_the_open_heights_apart_answers_both() {
    let offered = |height| {
        let mut input = measure_in(Some(5.), RequestedAxis::Vertical);
        input.available_space.height = height;
        input
    };
    let (min, max) = (offered(AvailableSpace::MinContent), offered(AvailableSpace::MaxContent));
    let kept = |tells_open| Some(Kept { output: plain(5., 3.), tells_open });
    for tells in [false, true] {
        let mut cache = LayoutCache::new();
        assert_eq!(cache.store(Key::new(&min), plain(5., 3.), tells, &[]), tells);
        assert_eq!(cache.get(&Key::new(&min), false, &mut Vec::new()), kept(tells));
        assert_eq!(cache.get(&Key::new(&max), false, &mut Vec::new()), kept(false).filter(|_| !tells));
        assert_eq!(cache.get(&Key::new(&offered(AvailableSpace::Definite(9.))), false, &mut Vec::new()), None);
        let mut asked = Vec::new();
        cache.take(&mut asked, &mut Vec::new());
        assert_eq!(asked[0].any_open, !tells);
    }
}

/// A column that wraps, of two boxes 10 high. It is 10 high at min-content and 20 at max-content.
fn wrapping_column() -> El {
    let item = || div().w(10.).h(10.);
    div().flex_col().style(|s| s.flex_wrap = style::FlexWrap::Wrap).child(item()).child(item())
}

#[test]
fn a_column_that_wraps_tells_the_open_heights_apart_also_from_the_cache() {
    let mut ui = ui(div().flex_col().h(12.).child(div().flex_col().child(wrapping_column())));
    let inner = ui.children(ui.root())[0];
    assert_eq!(ui.nodes[inner.idx as usize].layout.size.height, 12., "from 20 it shrinks, but not below 10");

    let wrapping = ui.children(inner)[0].idx;
    for (height, high) in [(AvailableSpace::MinContent, 10.), (AvailableSpace::MaxContent, 20.)] {
        let mut input = measure_in(Some(5.), RequestedAxis::Vertical);
        input.available_space.height = height;
        for asked in ["first", "again"] {
            ui.layout_scratch.tells_open = false;
            assert_eq!(ui.layout_child(wrapping, &input).size.height, high);
            assert!(ui.layout_scratch.tells_open, "{height:?} {asked}");
        }
    }
}

#[test]
fn a_box_that_begins_to_tell_the_open_heights_apart_asks_its_parent_again() {
    // The parent takes one answer of the column for both open heights. It is the same for max-content after the change.
    // It hands up no baseline, so its size is all there is to compare.
    let inner = div().flex_col().style(|s| s.contain = style::Contain::LAYOUT).child(div().w(10.).h(20.));
    let mut ui = ui(div().flex_col().h(12.).child(inner));
    let inner = ui.children(ui.root())[0];
    assert_eq!(ui.nodes[inner.idx as usize].layout.size.height, 20.);
    ui.remove(ui.children(inner)[0]);
    ui.append(inner, wrapping_column());
    assert_full(&mut ui, "a column that wraps in the place of a box");
    assert_eq!(ui.nodes[inner.idx as usize].layout.size.height, 12.);
}

#[test]
fn a_measure_at_another_parent_height_gives_the_size_for_that_height() {
    let styles: [(StyleChange, f32, f32, f32); 3] = [
        (|s| s.size.height = style::Dimension::Percent(1.), 10., 100., 200.),
        (|s| s.min_size.height = style::LengthPercentageAuto::Percent(1.), 10., 100., 200.),
        (|s| s.max_size.height = style::LengthPercentageAuto::Percent(0.5), 150., 50., 100.),
    ];
    for (set, content, at_100, at_200) in styles {
        let mut ui = ui(div().child(div().style(set).child(div().h(content))));
        let node = ui.children(ui.root())[0];
        let mut height_at = |height: f32| {
            let input = LayoutInput {
                parent_size: style::Size { width: Some(800.), height: Some(height) },
                ..measure_in(None, RequestedAxis::Both)
            };
            ui.layout_child(node.idx, &input).size.height
        };
        assert_eq!((height_at(100.), height_at(200.)), (at_100, at_200));
    }
}

#[test]
fn a_cut_text_whose_spaces_move_is_cut_again_at_a_width_it_was_cut_at_before() {
    let page = div().size_full().child(text("da cae").whitespace_nowrap().line_clamp(1).absolute());
    let mut ui = sized_in(25., 100., page);
    let t = ui.children(ui.root())[0];
    assert_eq!(ui.layout_size(t).unwrap().w, 24., "cut after \"da\"");
    ui.set_viewport(size(400., 100.), 1.);
    ui.prepare();
    ui.set_text(t, "d  cae");
    ui.set_viewport(size(25., 100.), 1.);
    assert_full(&mut ui, "the window narrow again");
    assert_eq!(ui.layout_size(t).unwrap().w, 16., "cut after \"d\"");
}

#[test]
fn a_text_that_wraps_or_is_limited_is_patched_only_when_its_spaces_stay() {
    for t in [text("ab cd"), text("ab cd").line_clamp(2), text("ab cd").whitespace_nowrap().line_clamp(1)] {
        let mut ui = ui(div().child(t));
        let t = ui.children(ui.root())[0];
        ui.set_text(t, "ef gh");
        ui.prepare();
        assert_eq!((ui.stats().layout_runs, ui.stats().patches), (0, 1), "the spaces stay");
        ui.set_text(t, "efg h");
        ui.prepare();
        assert_eq!(ui.stats().layout_runs, 1, "a space moved");
    }
    let mut ui = ui(div().child(text("ab cd").whitespace_nowrap()));
    let t = ui.children(ui.root())[0];
    ui.set_text(t, "efg h");
    ui.prepare();
    assert_eq!(
        (ui.stats().layout_runs, ui.stats().patches),
        (0, 1),
        "a text that never breaks does not care where its spaces are"
    );
}

/// Runs `f` on a thread with room for the recursion of a deep tree in a debug build.
fn on_deep_stack(f: impl FnOnce() -> u32 + Send + 'static) -> u32 {
    std::thread::Builder::new().stack_size(64 << 20).spawn(f).unwrap().join().unwrap()
}

/// A chain of `depth` scroll containers. Each holds a box and the next container.
fn nested_scrolls(depth: usize) -> El {
    if depth == 0 {
        return div();
    }
    div().overflow_y_scroll().w(200.).h(200.).child(div().h(10.)).child(nested_scrolls(depth - 1))
}

/// Layouts computed by one frame, not taken from a cache.
fn computed_by(ui: &mut Ui, change: impl FnOnce(&mut Ui)) -> u32 {
    ui.prepare();
    ui.computed = 0;
    change(ui);
    ui.layout();
    ui.computed
}

/// A page of `filler` boxes that never change, next to `page`.
fn beside_filler(page: El, filler: usize) -> El {
    div().child(page).child(div().flex_col().children((0..filler).map(|_| div().h(4.))))
}

/// Layouts computed by one frame in which every container of a chain of `depth` changes
/// width, in a page with `filler` other nodes.
fn computed_by_chain_change(depth: usize, filler: usize) -> u32 {
    let mut ui = ui(beside_filler(nested_scrolls(depth), filler));
    let mut containers = Vec::new();
    let mut n = ui.children(ui.root())[0];
    for _ in 0..depth {
        containers.push(n);
        n = ui.children(n)[1];
    }
    computed_by(&mut ui, |ui| {
        for &c in &containers {
            ui.set_style(c, |s| s.size.width = style::Dimension::Length(210.));
        }
    })
}

/// A chain of `depth` columns that ends in a column of `leaves` boxes.
fn chain_of_columns(depth: usize, leaves: usize) -> El {
    if depth == 0 {
        return div().flex_col().children((0..leaves).map(|_| div().w(20.).h(10.)));
    }
    div().flex_col().child(chain_of_columns(depth - 1, leaves))
}

/// Layouts computed by one frame in which every leaf of a chain of `depth` columns changes
/// width, in a page with `filler` other nodes.
fn computed_by_leaf_change(depth: usize, leaves: usize, filler: usize) -> u32 {
    let mut ui = ui(beside_filler(chain_of_columns(depth, leaves), filler));
    let mut column = ui.children(ui.root())[0];
    for _ in 0..depth {
        column = ui.children(column)[0];
    }
    let leaf_ids = ui.children(column);
    computed_by(&mut ui, |ui| {
        for &leaf in &leaf_ids {
            ui.set_style(leaf, |s| s.size.width = style::Dimension::Length(30.));
        }
    })
}

#[test]
fn a_frame_that_changes_every_container_of_a_deep_chain_computes_each_container_a_bounded_number_of_times() {
    let (short, deep) =
        (on_deep_stack(|| computed_by_chain_change(200, 0)), on_deep_stack(|| computed_by_chain_change(400, 0)));
    assert!(deep <= 2 * (400 + 2), "{deep} layouts computed for 400 levels: a container is computed more than twice");
    assert!(
        deep <= 3 * short,
        "{deep} layouts computed for 400 levels and {short} for 200: the cost grows with the square of the depth"
    );
}

#[test]
fn changes_deep_in_the_tree_cost_linearly_in_the_depth() {
    let (short, deep) = (
        on_deep_stack(|| computed_by_leaf_change(200, 200, 0)),
        on_deep_stack(|| computed_by_leaf_change(400, 400, 0)),
    );
    assert!(
        deep <= 3 * short,
        "{deep} layouts computed at depth 400 and {short} at depth 200: the cost grows with the square of the depth"
    );
}

#[test]
fn a_frame_that_changes_most_of_the_tree_lays_out_the_same_as_a_layout_from_scratch() {
    let mut ui = ui(rows(60, false));
    let column = ui.children(ui.root())[0];
    let rows_of_page = ui.children(column);
    ui.prepare();
    for (i, &row) in rows_of_page.iter().enumerate() {
        ui.set_style(row, |s| s.size.height = style::Dimension::Length(if i % 2 == 0 { 30. } else { 25. }));
        ui.set_text(ui.children(ui.children(row)[1])[0], &format!("a much longer value {i}"));
    }
    assert_full(&mut ui, "most rows changed in one frame");
}

#[test]
fn changes_in_a_big_page_cost_what_they_cost_in_a_small_one() {
    let (small_chain, big_chain) =
        (on_deep_stack(|| computed_by_chain_change(200, 0)), on_deep_stack(|| computed_by_chain_change(200, 9000)));
    assert!(
        big_chain <= small_chain + 2,
        "{big_chain} layouts computed for a chain of changed containers in a big page, {small_chain} in a small one"
    );
    let (small_leaves, big_leaves) = (
        on_deep_stack(|| computed_by_leaf_change(200, 200, 0)),
        on_deep_stack(|| computed_by_leaf_change(200, 200, 9000)),
    );
    assert!(
        big_leaves <= small_leaves + 2,
        "{big_leaves} layouts computed for leaves deep in a big page, {small_leaves} in a small one"
    );
}

#[test]
fn many_changes_to_one_node_cost_what_one_change_costs() {
    let laid_by = |changes: usize| {
        let mut ui = ui(rows(50, true));
        let cell = ui.children(row_of(&ui, 25))[1];
        let width = |i: usize| if (changes - 1 - i).is_multiple_of(2) { 170. } else { 190. };
        laid_out_by(&mut ui, |ui| {
            (0..changes).for_each(|i| ui.set_style(cell, |s| s.size.width = style::Dimension::Length(width(i))))
        })
    };
    assert_eq!(laid_by(501), laid_by(1), "501 changes of one node lay out the nodes that one change lays out");
}

#[test]
fn texts_that_grow_inside_fixed_cells_lay_out_only_themselves() {
    let mut ui = ui(rows(40, true));
    let laid = laid_out_by(&mut ui, |ui| {
        (0..40).for_each(|i| ui.set_text(cell_text(ui, i), &format!("a much longer value {i}")))
    });
    assert!(laid <= 40, "{laid} nodes laid out for 40 texts that grow in cells that keep their size");
}

#[test]
fn a_change_in_a_small_tree_lays_out_only_what_it_changes() {
    let cell = div().w(100.).h(20.).overflow_hidden().child(div().w(10.).h(10.));
    let mut ui = ui(div().flex_col().child(cell).child(div().w(10.).h(10.)).child(text("a")));
    let inner = ui.children(ui.children(ui.root())[0])[0];
    let laid = laid_out_by(&mut ui, |ui| ui.set_style(inner, |s| s.size.width = style::Dimension::Length(12.)));
    assert!(laid <= 2, "{laid} nodes laid out for one box in a cell that keeps its size, in a tree of five nodes");
}

#[test]
fn the_boxes_out_of_the_flow_stay_with_the_final_layout_that_handed_them_up() {
    let page = ui(div().child(div().absolute().w(1.)).child(div().absolute().w(2.)).child(div().absolute().w(3.)));
    let start = StaticPosition::at(Line { start: 0., end: 10. }, StaticEdge::Start);
    let place = style::Point { x: start, y: start };
    let boxes: Vec<Candidate> = page
        .children(page.root())
        .into_iter()
        .map(|node| Candidate { node, position: style::Position::Absolute, place })
        .collect();
    let answer = |n: u32| LayoutOutput { candidates: n, ..plain(1., 10.) };
    let mut cache = LayoutCache::new();
    cache.store(Key::new(&final_in(1.)), answer(2), true, &boxes[..2]);
    cache.store(Key::new(&final_in(2.)), answer(1), true, &boxes[2..]);

    let mut up = vec![boxes[0]];
    assert_eq!(cache.get(&Key::new(&final_in(2.)), false, &mut up).map(|kept| kept.output), Some(answer(1)));
    assert_eq!(up, [boxes[0], boxes[2]], "they go on top of those that are there");

    cache.store(Key::new(&final_in(2.)), answer(2), true, &boxes[1..]);
    up.clear();
    cache.get(&Key::new(&final_in(2.)), false, &mut up);
    assert_eq!(up, boxes[1..], "a replaced answer takes its boxes with it");

    up.clear();
    let mut asked = Vec::new();
    cache.take(&mut asked, &mut up);
    assert_eq!(asked.len(), 2);
    assert_eq!(up, [boxes[0], boxes[1], boxes[1], boxes[2]], "those of the oldest answer first");
}

/// A measurement is kept as its size only. When the node gets a margin that collapses with its own, the size stays
/// and the answer is another one all the same.
#[test]
fn a_measured_block_that_gets_a_margin_to_hand_up_asks_its_parent_again() {
    let last = Slot::default();
    let tall = div().style(|s| s.min_size.height = style::LengthPercentageAuto::Percent(1.)).slot(&last);
    let square = div().style(|s| s.aspect_ratio = Some(1.));
    let cell = div().child(div()).child(square).child(tall);
    let page = div().child(div().child(div().grid_cols(1).child(cell)));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., page);
    ui.layout();
    let last = last.get().unwrap();
    assert_eq!(ui.nodes[last.idx as usize].layout.size.height, 100.);
    ui.append(last, div().style(|s| s.margin.bottom = style::LengthPercentageAuto::Length(1.)));
    assert_full(&mut ui, "an empty block with a margin below it");
    assert_eq!(ui.nodes[last.idx as usize].layout.size.height, 101.);
}

/// What places a box out of the flow keeps its size between its own limits, so the size can be another one than the
/// box answered. The overflow that reaches out of the box counts from the size it was given.
#[test]
fn the_overflow_of_a_box_out_of_the_flow_counts_from_the_size_it_was_given() {
    let holder = Slot::default();
    let odd = div().flex().absolute().slot(&holder).style(|s| {
        s.padding.top = style::LengthPercentage::Percent(1.);
        s.padding.left = style::LengthPercentage::Length(-1e30);
        s.min_size.width = style::LengthPercentageAuto::Length(1.);
    });
    let page = div().child(div()).child(div().children([div(), div(), div(), odd]));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., page);
    ui.layout();
    let inner = div().absolute().style(|s| {
        s.min_size.height = style::LengthPercentageAuto::Percent(1.);
        s.aspect_ratio = Some(1.);
    });
    ui.append(holder.get().unwrap(), inner);
    assert_full(&mut ui, "a box far to the left");
}

/// Sums of huge sizes can be NaN. Such a size is a known one, and not the mark for one that is not.
#[test]
fn a_size_that_is_nan_is_not_taken_for_one_that_is_not_known() {
    // The bits that a computation gives on one processor or another, and those the cache uses as marks.
    for bits in [0x7fc0_0000, 0xffc0_0000, 0x7fc0_0001, 0x7fc0_0002, 0x7fff_fffd, 0x7fff_fffe, 0x7fff_ffff] {
        let nan = f32::from_bits(bits);
        let unknown = measure_in(None, RequestedAxis::Both);
        let known = measure_in(Some(nan), RequestedAxis::Both);
        let mut offered = unknown;
        offered.available_space.width = AvailableSpace::Definite(nan);
        let mut least = unknown;
        least.available_space.width = AvailableSpace::MinContent;
        let questions = [unknown, known, offered, least];
        let mut cache = LayoutCache::new();
        for (i, q) in questions.iter().enumerate() {
            assert_eq!(cache.answer(q), None, "{bits:x}: question {i} is new");
            cache.keep(q, plain(i as f32, 1.));
        }
        for (i, q) in questions.iter().enumerate() {
            assert_eq!(cache.answer(q), Some(plain(i as f32, 1.)), "{bits:x}: question {i}");
        }
        let mut asked = Vec::new();
        cache.take(&mut asked, &mut Vec::new());
        assert!(asked[0].input.known_dimensions.width.is_none());
        assert!(asked[1].input.known_dimensions.width.is_some_and(f32::is_nan), "{bits:x}");
        assert!(matches!(asked[2].input.available_space.width, AvailableSpace::Definite(v) if v.is_nan()), "{bits:x}");
        assert_eq!(asked[3].input.available_space.width, AvailableSpace::MinContent);
    }
}
