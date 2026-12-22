//! A layout pass over a page that was laid out before allocates nothing: the working memory of the layout belongs to
//! the `Ui` and is used again. The test counts every allocation of its thread, so it needs a global allocator. That
//! takes `unsafe`, which the core crate forbids, so the test is here.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use organza::style::{Contain, Dimension, Display, LengthPercentageAuto, Position};
use organza::text::FakeText;
use organza::{El, NodeId, Slot, Track, Ui, div, size, text};

thread_local! {
    /// Blocks made or made larger.
    static TAKEN: Cell<usize> = const { Cell::new(0) };
    /// Blocks made smaller in place of keeping room that is not needed.
    static GIVEN_BACK: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

fn count(counter: &'static std::thread::LocalKey<Cell<usize>>) {
    let _ = counter.try_with(|c| c.set(c.get() + 1));
}

// SAFETY: each call goes to the system allocator unchanged. The count is a plain cell of the thread and allocates
// nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(&TAKEN);
        // SAFETY: the caller keeps the rules of `alloc`.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(&TAKEN);
        // SAFETY: the caller keeps the rules of `alloc_zeroed`.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(if size > layout.size() { &TAKEN } else { &GIVEN_BACK });
        // SAFETY: the caller keeps the rules of `realloc`.
        unsafe { System.realloc(at, layout, size) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller keeps the rules of `dealloc`.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The blocks one layout pass took, and those it made smaller.
fn allocations(ui: &mut Ui) -> (usize, usize) {
    let before = (TAKEN.get(), GIVEN_BACK.get());
    ui.layout();
    (TAKEN.get() - before.0, GIVEN_BACK.get() - before.1)
}

fn ui(root: El) -> Ui {
    Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root)
}

/// The passes after which the layout gives back room that none of them needed.
const QUIET: usize = 64;

/// Changes the page in turn to each of three states, and lays it out. When every state was there twice, the page is
/// warm, and no pass takes memory any more. What an earlier, larger pass left may be given back once, in the next
/// [`QUIET`] passes or so. After that no pass calls the allocator at all.
fn assert_warm_passes_allocate_nothing(ui: &mut Ui, what: &str, change: impl Fn(&mut Ui, usize)) {
    ui.prepare();
    for i in 0..5 * QUIET {
        change(ui, i % 3);
        let (taken, given_back) = allocations(ui);
        assert!(i < 6 || taken == 0, "{what}: pass {i} allocated {taken} times");
        assert!(i <= 2 * QUIET || given_back == 0, "{what}: pass {i} made {given_back} blocks smaller");
        if i % 5 == 0 {
            ui.prepare();
        }
    }
}

fn width(ui: &mut Ui, node: NodeId, v: f32) {
    ui.set_style(node, |s| s.size.width = Dimension::Length(v));
}

/// Every kind of container inside every other, `depth` deep, with texts and boxes out of the flow in each.
fn nested(depth: usize, leaf: &Slot) -> El {
    if depth == 0 {
        return text("some words that wrap at some of the widths of the page").slot(leaf);
    }
    let out = |p: Position| div().w(7.).h(7.).style(move |s| s.position = p).child(div().absolute().w(3.).h(3.));
    let fill = |el: El, i: usize| {
        let inner = if i == 0 { nested(depth - 1, leaf) } else { text("a b c d e f") };
        el.child(inner).child(text("more words")).child(out(Position::Absolute)).child(out(Position::Fixed))
    };
    let kinds = [
        div().flex_row().flex_wrap().gap(3.).items_baseline(),
        div().grid_columns([Track::Fr(1.), Track::Auto, Track::Px(20.)]).gap(2.),
        div().style(|s| s.margin.top = LengthPercentageAuto::Length(4.)),
        div().flex_col().style(|s| s.display = Display::Flex).relative(),
    ];
    let n = depth % 4;
    div().children(kinds.into_iter().enumerate().map(|(i, el)| fill(el, (i + 4 - n) % 4)).collect::<Vec<_>>())
}

#[test]
fn a_change_at_the_bottom_of_nested_containers() {
    let leaf = Slot::default();
    let mut ui = ui(div().size_full().child(nested(6, &leaf)));
    let leaf = leaf.get().unwrap();
    assert_warm_passes_allocate_nothing(&mut ui, "leaf", |ui, i| width(ui, leaf, 40. + i as f32 * 60.));
}

#[test]
fn a_whole_page_at_another_width() {
    let leaf = Slot::default();
    let mut ui = ui(div().size_full().child(nested(6, &leaf)));
    let page = ui.children(ui.root())[0];
    assert_warm_passes_allocate_nothing(&mut ui, "page", |ui, i| width(ui, page, 300. + i as f32 * 100.));
    assert_warm_passes_allocate_nothing(&mut ui, "window", |ui, i| {
        ui.set_viewport(size(700. + i as f32 * 50., 600.), 1.)
    });
}

#[test]
fn boxes_out_of_the_flow_that_an_ancestor_far_up_places() {
    let moved = Slot::default();
    let fixed = div().w(9.).h(9.).style(|s| s.position = Position::Fixed).slot(&moved);
    let deep = (0..12).fold(div().child(fixed), |el, i| {
        let around = if i % 2 == 0 { div().flex_row() } else { div().grid_cols(2) };
        around.child(div().absolute().w(i as f32).h(2.)).child(el)
    });
    let mut ui = ui(div().size_full().child(deep));
    let moved = moved.get().unwrap();
    assert_warm_passes_allocate_nothing(&mut ui, "fixed", |ui, i| width(ui, moved, 10. + i as f32));
}

#[test]
fn a_table_where_many_rows_change_at_once() {
    let row = |i: usize| {
        div()
            .flex_row()
            .h(20.)
            .children((0..8).map(|c| div().flex_1().child(text(format!("{i} {c}")))).collect::<Vec<_>>())
    };
    let mut ui = ui(div().size_full().overflow_y_scroll().child(div().flex_col().children((0..200).map(row))));
    let body = ui.children(ui.root())[0];
    let rows = ui.children(body);
    assert_warm_passes_allocate_nothing(&mut ui, "rows", |ui, i| {
        rows.iter().step_by(3).for_each(|&r| ui.set_style(r, |s| s.size.height = Dimension::Length(20. + i as f32)));
    });
    assert_warm_passes_allocate_nothing(&mut ui, "places", |ui, i| {
        rows.iter().for_each(|&r| ui.set_style(r, |s| s.inset.top = LengthPercentageAuto::Length(i as f32)));
    });
}

/// Grids next to each other use the same lists, and so do grids at the same depth inside others. The last one of a
/// pass may be far smaller than the largest.
#[test]
fn grids_of_many_sizes_next_to_each_other() {
    let grid = |cells: usize| {
        let cell = |i: usize| div().h(3. + (i % 5) as f32).child(text("ab cd"));
        div().grid_columns([Track::Auto, Track::Auto, Track::Fr(1.), Track::Px(9.)]).children((0..cells).map(cell))
    };
    let spans =
        |cols: usize| div().grid_columns(vec![Track::Auto; cols]).child(div().col_span(cols).child(text("a b")));
    let around = |el: El| div().grid_cols(1).child(el);
    let grids = [grid(400), grid(40), around(grid(90)), around(grid(1)), spans(70), spans(2), grid(2)];
    let mut ui = ui(div().size_full().child(div().flex_col().children(grids)));
    let page = ui.children(ui.root())[0];
    assert_warm_passes_allocate_nothing(&mut ui, "grids", |ui, i| width(ui, page, 300. + i as f32 * 50.));
}

/// A container makes room for all its children, also for those that are not shown and take no place in its list.
#[test]
fn containers_with_many_hidden_children() {
    let hidden = || (0..50).map(|_| div().h(5.).style(|s| s.display = Display::None));
    let block = div().child(text("a b c")).children(hidden());
    let flex = div().flex_row().child(text("a b c")).children(hidden());
    let grid = div().grid_cols(2).child(text("a b c")).children(hidden());
    let mut ui = ui(div().size_full().child(div().children([block, flex, grid])));
    let page = ui.children(ui.root())[0];
    assert_warm_passes_allocate_nothing(&mut ui, "hidden", |ui, i| width(ui, page, 300. + i as f32 * 50.));
}

#[test]
fn boxes_that_are_hidden_shown_and_contained() {
    let leaf = Slot::default();
    let mut ui = ui(div().size_full().child(nested(5, &leaf)));
    let first = ui.children(ui.root())[0];
    let kinds = ui.children(first);
    assert_warm_passes_allocate_nothing(&mut ui, "kinds", |ui, i| {
        ui.set_style(kinds[1], |s| s.display = if i == 0 { Display::None } else { Display::Block });
        ui.set_style(kinds[2], |s| s.contain = if i == 1 { Contain::PAINT } else { Contain::NONE });
        ui.set_style(kinds[3], |s| s.flex_direction = organza::style::FlexDirection::RowReverse);
    });
}
