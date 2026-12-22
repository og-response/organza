//! The working memory of the layout: when it gives room back, and that a page that was large once does not keep it.

use crate::layout_scratch::{Keeper, Stack};
use crate::style::{Contain, Dimension};
use crate::text::FakeText;
use crate::*;

/// One pass of a list that had `used` entries.
fn pass(stack: &mut Stack<u32>, used: usize) -> usize {
    stack.extend((0..used).map(|i| i as u32));
    stack.cut(0);
    stack.settle();
    stack.capacity()
}

#[test]
fn a_list_keeps_the_room_that_every_pass_needs() {
    let mut stack = Stack::default();
    let room = pass(&mut stack, 100);
    for _ in 0..1000 {
        assert_eq!(pass(&mut stack, 100), room);
    }
}

#[test]
fn a_list_gives_its_room_back_after_64_passes_that_need_little() {
    let mut stack = Stack::default();
    let room = pass(&mut stack, 1000);
    for i in 0..63 {
        assert_eq!(pass(&mut stack, if i == 20 { 30 } else { 3 }), room, "pass {i}");
    }
    assert_eq!(pass(&mut stack, 3), 32, "the room of the largest of the last passes, in steps of eight");
}

#[test]
fn a_large_pass_starts_the_count_again() {
    let mut stack = Stack::default();
    let room = pass(&mut stack, 1000);
    for _ in 0..10 {
        (0..63).for_each(|_| assert_eq!(pass(&mut stack, 3), room));
        assert_eq!(pass(&mut stack, 1000), room);
    }
}

#[test]
fn a_list_of_a_few_entries_is_never_given_back() {
    let mut stack = Stack::default();
    let room = pass(&mut stack, 8);
    (0..200).for_each(|_| assert_eq!(pass(&mut stack, 0), room));
}

#[test]
fn much_room_is_given_back_at_once_unless_it_is_needed_again() {
    let mut stack = Stack::default();
    assert!(pass(&mut stack, 100_000) <= 8, "a page built once");
    let room = pass(&mut stack, 100_000);
    assert!(room >= 100_000, "needed twice, so it stays");
    assert_eq!(pass(&mut stack, 100_000), room);
}

#[test]
fn the_entries_of_the_lists_around_are_counted_and_kept() {
    let mut stack: Stack<u32> = Stack::default();
    stack.extend(0..50);
    stack.extend(50..100);
    stack.cut(50);
    assert_eq!(stack.len(), 50);
    stack.cut(0);
    assert_eq!(Keeper::default().settle(100, 400, 4), None, "a quarter in use is enough");
    stack.settle();
    assert!(stack.capacity() >= 100);
}

/// The bytes the layout keeps between two passes.
fn kept(ui: &Ui) -> usize {
    let s = &ui.layout_scratch;
    s.flex_items.bytes()
        + s.flex_lines.bytes()
        + s.block_items.bytes()
        + s.candidates.bytes()
        + s.placed.bytes()
        + s.asked.bytes()
        + s.grids.bytes()
        + ui.layout_changes.bytes()
        + ui.layout_queue.capacity() * size_of::<(u32, u32)>()
}

#[test]
fn a_page_that_was_large_once_does_not_keep_the_working_memory() {
    let slot = Slot::default();
    let row = |i: usize| div().flex_row().child(text(format!("row {i}"))).child(div().absolute().w(5.));
    let page = div().size_full().flex_col().slot(&slot).children((0..20_000).map(row));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., page);
    ui.prepare();
    let most = 7 * (64 << 10);
    assert!(kept(&ui) <= most, "{} bytes after the page was built", kept(&ui));
    ui.children(slot.get().unwrap()).into_iter().skip(3).for_each(|child| ui.remove(child));
    for i in 0..70 {
        ui.set_style(slot.get().unwrap(), |s| s.size.width = Dimension::Length(300. + i as f32));
        ui.prepare();
    }
    assert!(kept(&ui) <= 16 << 10, "{} bytes for a page of three rows", kept(&ui));
}

/// Lays the page out once for each of `passes`, each time at another width than the time before.
fn at_other_widths(ui: &mut Ui, page: NodeId, passes: std::ops::Range<usize>) {
    for i in passes {
        ui.set_style(page, |s| s.size.width = Dimension::Length(300. + (i % 3) as f32 * 50.));
        ui.layout();
    }
}

fn grid_of(cells: usize) -> El {
    let cell = |i: usize| div().h(3. + (i % 5) as f32).child(text("ab cd"));
    div().grid_columns([Track::Auto, Track::Auto, Track::Fr(1.), Track::Px(9.)]).children((0..cells).map(cell))
}

/// Grids next to each other use the same lists. The last one is not the one that says how much room they need.
#[test]
fn the_lists_of_a_large_grid_keep_their_room_when_a_small_one_comes_after_it() {
    let slot = Slot::default();
    let page = div().size_full().flex_col().slot(&slot).child(grid_of(40)).child(grid_of(2));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., page);
    at_other_widths(&mut ui, slot.get().unwrap(), 0..200);
    let room = ui.layout_scratch.grids.bytes();
    for i in 200..400 {
        at_other_widths(&mut ui, slot.get().unwrap(), i..i + 1);
        assert_eq!(ui.layout_scratch.grids.bytes(), room, "pass {i}");
    }
}

#[test]
fn the_lists_of_grids_that_are_gone_are_given_back() {
    let slot = Slot::default();
    let deep = (0..40).fold(grid_of(1), |el, _| div().grid_cols(1).child(el));
    let page = div().size_full().flex_col().slot(&slot).child(grid_of(400)).child(deep).child(div().h(3.));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., page);
    at_other_widths(&mut ui, slot.get().unwrap(), 0..70);
    assert_eq!(ui.layout_scratch.grids.sets(), 41, "one set for each grid inside another");
    ui.children(slot.get().unwrap()).into_iter().take(2).for_each(|grid| ui.remove(grid));
    at_other_widths(&mut ui, slot.get().unwrap(), 0..70);
    assert!(ui.layout_scratch.grids.sets() <= 8, "{} sets", ui.layout_scratch.grids.sets());
    assert!(ui.layout_scratch.grids.bytes() <= 16 << 10, "{} bytes", ui.layout_scratch.grids.bytes());
}

/// A grid may give a child another size than the child answered, and takes the overflow of the child whatever its
/// `contain` says. So a change that moves only the overflow of such a child must reach the grid.
#[test]
fn a_contained_child_of_a_grid_hands_its_new_overflow_up() {
    for contain in [Contain::NONE, Contain::LAYOUT, Contain::PAINT, Contain::CONTENT] {
        let wide = Slot::default();
        let child = div().w(40.).h(20.).style(|s| s.contain = contain).child(div().w(90.).h(10.).slot(&wide));
        let grid = div().grid_cols(1).w(50.).h(50.).child(child);
        let root = div().size_full().child(grid);
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        ui.set_style(wide.get().unwrap(), |s| s.size.width = Dimension::Length(300.));
        ui.layout();
        let grid = ui.children(ui.root())[0].idx as usize;
        let after = ui.nodes[grid].layout;
        ui.invalidate_all_layout();
        ui.layout();
        assert_eq!(after, ui.nodes[grid].layout, "{contain:?}");
        assert_eq!(after.scrollable_overflow_rect.right, 300., "{contain:?}");
    }
}
