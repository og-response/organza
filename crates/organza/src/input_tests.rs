//! Text inputs on the headless `FakeText` backend: every character is 8
//! logical pixels wide at the default size of 16, and a line is 25.9 high.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use crate::edit::{Clipboard, EditCommand, Motion};
use crate::geom::Point;
use crate::scene::{Instance, KIND_COLOR_GLYPH, KIND_QUAD, NO_CLIP};
use crate::style;
use crate::text::FakeText;
use crate::*;

const CHAR: f32 = 8.;
const LINE: f32 = 16. * 1.618_034;

fn ui_with(el: El) -> Ui {
    let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full().child(el));
    ui.prepare();
    ui
}

/// Builds an input in a window and returns the window and the input's id.
fn input(el: El) -> (Ui, NodeId) {
    let slot = Slot::default();
    let ui = ui_with(el.slot(&slot));
    let id = slot.get().expect("mounted");
    (ui, id)
}

fn text_of(ui: &Ui, id: NodeId) -> String {
    ui.input_text(id).expect("an input").to_string()
}

fn insert(ui: &mut Ui, s: &str) -> bool {
    ui.edit(EditCommand::Insert(s.into()))
}

fn mv(ui: &mut Ui, m: Motion, extend: bool) -> bool {
    ui.edit(EditCommand::Move(m, extend))
}

fn counter() -> (Rc<Cell<u32>>, impl FnMut(&mut Ui, NodeId) + 'static) {
    let count = Rc::new(Cell::new(0));
    let c = count.clone();
    (count, move |_: &mut Ui, _: NodeId| c.set(c.get() + 1))
}

fn press(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseDown { pos });
    ui.prepare();
}

fn release(ui: &mut Ui, pos: Point) {
    ui.dispatch(Event::MouseUp { pos });
    ui.prepare();
}

fn click(ui: &mut Ui, pos: Point) {
    press(ui, pos);
    release(ui, pos);
}

/// The field of an input: its only child, which holds the text.
fn field(ui: &Ui, id: NodeId) -> NodeId {
    ui.children(id)[0]
}

/// The instances of the layer the input's field is painted in.
fn field_layer(ui: &Ui, id: NodeId) -> Vec<Instance> {
    let f = ui.resolve(field(ui, id)).unwrap();
    ui.layer_instances(ui.nodes[f as usize].layer).0.to_vec()
}

struct Shared(Rc<RefCell<Option<String>>>);

impl Clipboard for Shared {
    fn read(&mut self) -> Option<String> {
        self.0.borrow().clone()
    }
    fn write(&mut self, text: &str) {
        *self.0.borrow_mut() = Some(text.to_string());
    }
}

// Text and the commands.

#[test]
fn starts_with_the_initial_text_and_the_caret_at_its_end() {
    let (mut ui, id) = input(text_input("abc"));
    assert_eq!(ui.input_text(id), Some("abc"));
    ui.focus(id);
    insert(&mut ui, "d");
    assert_eq!(text_of(&ui, id), "abcd");
}

#[test]
fn typing_into_an_input_that_is_not_focused_does_nothing() {
    let (mut ui, id) = input(text_input("abc"));
    assert!(!insert(&mut ui, "x"));
    assert_eq!(text_of(&ui, id), "abc");
}

#[test]
fn set_input_text_moves_the_caret_to_the_end_clears_the_selection_and_does_not_call_on_change() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("abc").on_change(handler));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::End, true);
    ui.set_input_text(id, "xy");
    assert_eq!(count.get(), 0);
    insert(&mut ui, "z");
    assert_eq!(text_of(&ui, id), "xyz");
    assert_eq!(count.get(), 1);
}

#[test]
fn on_change_is_called_once_per_change_and_not_for_moves() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("").on_change(handler));
    ui.focus(id);
    insert(&mut ui, "ab");
    assert_eq!(count.get(), 1);
    mv(&mut ui, Motion::Left, false);
    assert_eq!(count.get(), 1);
    ui.edit(EditCommand::Delete(Motion::Right));
    assert_eq!(count.get(), 2);
    ui.edit(EditCommand::Delete(Motion::Right));
    assert_eq!(count.get(), 2, "nothing left to delete: no change");
}

#[test]
fn newline_submits_a_single_line_input_and_inserts_nothing() {
    let (submits, submit) = counter();
    let (changes, change) = counter();
    let (mut ui, id) = input(text_input("ab").on_submit(submit).on_change(change));
    ui.focus(id);
    assert!(ui.edit(EditCommand::Enter));
    assert_eq!((submits.get(), changes.get(), text_of(&ui, id).as_str()), (1, 0, "ab"));
}

#[test]
fn newline_inserts_a_line_break_in_a_multi_line_input() {
    let (submits, submit) = counter();
    let (mut ui, id) = input(text_input("ab").multiline().on_submit(submit));
    ui.focus(id);
    ui.edit(EditCommand::Enter);
    assert_eq!(text_of(&ui, id), "ab\n");
    assert_eq!(submits.get(), 0);
}

#[test]
fn enter_submits_a_multi_line_input_that_asks_for_it_and_a_line_break_does_not() {
    let (submits, submit) = counter();
    let (mut ui, id) = input(text_input("ab").multiline().enter_submits().on_submit(submit));
    ui.focus(id);
    ui.edit(EditCommand::Enter);
    assert_eq!((submits.get(), text_of(&ui, id).as_str()), (1, "ab"));
    ui.edit(EditCommand::LineBreak);
    assert_eq!((submits.get(), text_of(&ui, id).as_str()), (1, "ab\n"));
}

#[test]
fn a_line_break_submits_a_single_line_input() {
    let (submits, submit) = counter();
    let (mut ui, id) = input(text_input("ab").on_submit(submit));
    ui.focus(id);
    ui.edit(EditCommand::LineBreak);
    assert_eq!((submits.get(), text_of(&ui, id).as_str()), (1, "ab"));
}

#[test]
fn a_newline_in_inserted_text_becomes_a_space_in_a_single_line_input() {
    let (mut ui, id) = input(text_input("ab"));
    ui.focus(id);
    insert(&mut ui, "x\ny");
    assert_eq!(text_of(&ui, id), "abx y");
}

#[test]
fn left_and_right_step_by_character_and_collapse_a_selection_to_its_end() {
    let (mut ui, id) = input(text_input("abc"));
    ui.focus(id);
    assert!(mv(&mut ui, Motion::Left, false));
    assert!(mv(&mut ui, Motion::Left, true));
    assert!(mv(&mut ui, Motion::Right, false));
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "abXc", "the selection 1..2 collapsed to its end at 2");
}

#[test]
fn left_on_a_selection_collapses_to_its_start_instead_of_moving() {
    let (mut ui, id) = input(text_input("abcd"));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::Right, true);
    mv(&mut ui, Motion::Right, true);
    mv(&mut ui, Motion::Left, false);
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "Xabcd");
}

#[test]
fn delete_removes_the_selection_or_the_text_to_the_motion_target() {
    let (mut ui, id) = input(text_input("hello world"));
    ui.focus(id);
    assert!(ui.edit(EditCommand::Delete(Motion::WordLeft)));
    assert_eq!(text_of(&ui, id), "hello ");
    ui.edit(EditCommand::Move(Motion::Start, false));
    ui.edit(EditCommand::Delete(Motion::Right));
    assert_eq!(text_of(&ui, id), "ello ");
}

#[test]
fn select_all_then_insert_replaces_everything() {
    let (mut ui, id) = input(text_input("abc"));
    ui.focus(id);
    ui.edit(EditCommand::SelectAll);
    insert(&mut ui, "z");
    assert_eq!(text_of(&ui, id), "z");
}

#[test]
fn word_motions_move_between_words() {
    let (mut ui, id) = input(text_input("one two"));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::WordRight, false);
    insert(&mut ui, "|");
    assert_eq!(text_of(&ui, id), "one| two");
    mv(&mut ui, Motion::WordLeft, false);
    insert(&mut ui, "^");
    assert_eq!(text_of(&ui, id), "^one| two");
}

#[test]
fn copy_cut_and_paste_use_the_clipboard() {
    let store = Rc::new(RefCell::new(None));
    let (mut ui, id) = input(text_input("hello"));
    ui.set_clipboard(Box::new(Shared(store.clone())));
    ui.focus(id);
    ui.edit(EditCommand::SelectAll);
    assert!(!ui.edit(EditCommand::Copy), "copy changes nothing");
    assert_eq!(store.borrow().as_deref(), Some("hello"));
    mv(&mut ui, Motion::End, false);
    assert!(ui.edit(EditCommand::Paste));
    assert_eq!(text_of(&ui, id), "hellohello");
    ui.edit(EditCommand::SelectAll);
    assert!(ui.edit(EditCommand::Cut));
    assert_eq!((text_of(&ui, id).as_str(), store.borrow().as_deref()), ("", Some("hellohello")));
}

#[test]
fn copy_and_cut_with_nothing_selected_do_nothing() {
    let store = Rc::new(RefCell::new(Some("kept".to_string())));
    let (mut ui, id) = input(text_input("abc"));
    ui.set_clipboard(Box::new(Shared(store.clone())));
    ui.focus(id);
    assert!(!ui.edit(EditCommand::Copy));
    assert!(!ui.edit(EditCommand::Cut));
    assert_eq!((text_of(&ui, id).as_str(), store.borrow().as_deref()), ("abc", Some("kept")));
}

#[test]
fn the_default_clipboard_is_in_memory() {
    let (mut ui, id) = input(text_input("ab"));
    ui.focus(id);
    ui.edit(EditCommand::SelectAll);
    ui.edit(EditCommand::Copy);
    mv(&mut ui, Motion::End, false);
    ui.edit(EditCommand::Paste);
    assert_eq!(text_of(&ui, id), "abab");
}

#[test]
fn the_clipboard_in_memory_holds_one_thing_at_a_time() {
    let mut ui = input(text_input("")).0;
    let file = PathBuf::from("/tmp/a");
    let held = |ui: &mut Ui| (ui.copied_text(), ui.copied_files(), ui.copied_picture());
    ui.copy_picture(b"png");
    assert_eq!(held(&mut ui), (None, Vec::new(), Some(b"png".to_vec())));
    ui.copy_files(std::slice::from_ref(&file));
    assert_eq!(held(&mut ui), (None, vec![file], None));
    ui.copy_picture(b"png");
    ui.copy_text("text");
    assert_eq!(held(&mut ui), (Some("text".into()), Vec::new(), None));
}

#[test]
fn a_clipboard_for_text_alone_takes_no_picture() {
    let store = Rc::new(RefCell::new(Some("kept".to_string())));
    let mut ui = input(text_input("")).0;
    ui.set_clipboard(Box::new(Shared(store)));
    ui.copy_picture(b"png");
    assert_eq!((ui.copied_picture(), ui.copied_text().as_deref()), (None, Some("kept")));
}

#[test]
fn paste_follows_the_newline_rule_of_insert() {
    let store = Rc::new(RefCell::new(Some("a\nb".to_string())));
    let (mut ui, id) = input(text_input(""));
    ui.set_clipboard(Box::new(Shared(store)));
    ui.focus(id);
    ui.edit(EditCommand::Paste);
    assert_eq!(text_of(&ui, id), "a b");
}

#[test]
fn marked_text_is_replaced_by_insert_and_an_empty_insert_removes_it() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("ab").on_change(handler));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    ui.edit(EditCommand::Mark { text: "xy".into(), selected: 2..2 });
    assert_eq!(text_of(&ui, id), "xyab");
    insert(&mut ui, "Q");
    assert_eq!(text_of(&ui, id), "Qab", "insert replaced the marked text");
    ui.edit(EditCommand::Mark { text: "zz".into(), selected: 0..0 });
    assert_eq!(text_of(&ui, id), "Qzzab");
    ui.edit(EditCommand::Insert(String::new()));
    assert_eq!(text_of(&ui, id), "Qab", "an empty insert removed the marked text");
    assert_eq!(count.get(), 4, "one call for each change of text");
}

#[test]
fn an_unmark_keeps_the_text() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 2..2 });
    ui.edit(EditCommand::Unmark);
    assert_eq!(text_of(&ui, id), "ni");
}

// Vertical and line motions.

#[test]
fn down_and_up_keep_the_column_across_lines() {
    let (mut ui, id) = input(text_input("abcdefgh\nij").multiline());
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    for _ in 0..5 {
        mv(&mut ui, Motion::Right, false);
    }
    assert!(mv(&mut ui, Motion::Down, false));
    assert!(mv(&mut ui, Motion::Up, false));
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "abcdeXfgh\nij", "the column 5 survived the short line");
}

#[test]
fn down_past_a_short_line_lands_at_its_end_and_up_on_the_first_line_goes_to_the_start() {
    let (mut ui, id) = input(text_input("abcdefgh\nij").multiline());
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    for _ in 0..5 {
        mv(&mut ui, Motion::Right, false);
    }
    mv(&mut ui, Motion::Down, false);
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "abcdefgh\nijX");
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::Right, false);
    mv(&mut ui, Motion::Up, false);
    insert(&mut ui, "Y");
    assert_eq!(text_of(&ui, id), "Yabcdefgh\nijX");
}

#[test]
fn down_on_the_last_line_goes_to_the_end_of_the_text() {
    let (mut ui, id) = input(text_input("ab\ncd").multiline());
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::Down, false);
    mv(&mut ui, Motion::Down, false);
    insert(&mut ui, "!");
    assert_eq!(text_of(&ui, id), "ab\ncd!");
}

#[test]
fn line_start_and_line_end_are_the_ends_of_the_current_line() {
    let (mut ui, id) = input(text_input("abc\ndef").multiline());
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::Down, false);
    mv(&mut ui, Motion::Right, false);
    ui.edit(EditCommand::Move(Motion::LineEnd, false));
    insert(&mut ui, "|");
    assert_eq!(text_of(&ui, id), "abc\ndef|");
    ui.edit(EditCommand::Move(Motion::LineStart, false));
    insert(&mut ui, ">");
    assert_eq!(text_of(&ui, id), "abc\n>def|");
}

#[test]
fn a_wrapped_line_ends_before_the_next_visual_line_and_the_last_line_ends_at_the_text_end() {
    let (mut ui, id) = input(text_input("abcdef").multiline().w(24.));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    ui.edit(EditCommand::Move(Motion::LineEnd, false));
    insert(&mut ui, "|");
    assert_eq!(text_of(&ui, id), "abc|def");

    let (mut ui, id) = input(text_input("abcdef").multiline().w(24.));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::Down, false);
    ui.edit(EditCommand::Move(Motion::LineStart, false));
    insert(&mut ui, "^");
    assert_eq!(text_of(&ui, id), "abc^def", "the second visual line starts after the first");
    ui.edit(EditCommand::Move(Motion::LineEnd, false));
    insert(&mut ui, "|");
    assert_eq!(text_of(&ui, id), "abc^de|f", "the wrapped middle line is \"^de\"");
}

#[test]
fn a_multi_line_input_grows_with_its_lines_and_a_single_line_one_does_not() {
    let (ui, id) = input(text_input("a\nb\nc").multiline());
    assert!((ui.layout_size(id).unwrap().h - 3. * LINE).abs() < 0.01);
    let (ui, id) = input(text_input("a\nb\nc"));
    assert!((ui.layout_size(id).unwrap().h - LINE).abs() < 0.01);
    assert_eq!(ui.input_text(id), Some("a b c"), "newlines in a single line become spaces");
}

// Mouse.

#[test]
fn a_press_focuses_the_input_and_puts_the_caret_at_the_nearest_stop() {
    let (mut ui, id) = input(text_input("abcdef").w(200.));
    press(&mut ui, point(18., 5.));
    release(&mut ui, point(18., 5.));
    assert_eq!(ui.focused(), Some(id));
    insert(&mut ui, "|");
    assert_eq!(text_of(&ui, id), "ab|cdef");
}

#[test]
fn a_press_on_a_scaled_input_puts_the_caret_where_the_drawn_text_is() {
    let (mut ui, id) = input(text_input("abcdef").absolute().left(300.).top(100.).w(200.).scale(2.));
    let b = ui.bounds(id).unwrap();
    let c = b.center();
    let at = point(c.x + (b.x + 18. - c.x) * 2., c.y);
    press(&mut ui, at);
    release(&mut ui, at);
    assert_eq!(ui.focused(), Some(id));
    insert(&mut ui, "|");
    assert_eq!(text_of(&ui, id), "ab|cdef");
}

#[test]
fn a_press_elsewhere_blurs() {
    let (mut ui, id) = input(text_input("abc").w(100.));
    ui.focus(id);
    click(&mut ui, point(700., 500.));
    assert_eq!(ui.focused(), None);
}

#[test]
fn dragging_selects_from_the_press_point_to_the_pointer() {
    let (mut ui, id) = input(text_input("abcdefgh").w(200.));
    press(&mut ui, point(0., 5.));
    ui.dispatch(Event::MouseMove { pos: point(40., 5.) });
    ui.prepare();
    release(&mut ui, point(40., 5.));
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "Xfgh");
}

#[test]
fn a_double_press_selects_the_word_under_it() {
    let (mut ui, id) = input(text_input("one two three").w(300.));
    let start = ui.now;
    ui.advance_to(start);
    click(&mut ui, point(34., 5.));
    ui.advance_to(start + Duration::from_millis(100));
    click(&mut ui, point(34., 5.));
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "one X three");
}

#[test]
fn a_triple_press_selects_all_of_a_single_line_and_the_paragraph_of_a_multi_line_input() {
    let (mut ui, id) = input(text_input("one two").w(300.));
    let start = ui.now;
    for k in 0..3 {
        ui.advance_to(start + Duration::from_millis(100 * k));
        click(&mut ui, point(10., 5.));
    }
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "X");

    let (mut ui, id) = input(text_input("ab\ncd\nef").multiline().w(300.));
    let start = ui.now;
    for k in 0..3 {
        ui.advance_to(start + Duration::from_millis(100 * k));
        click(&mut ui, point(12., LINE + 5.));
    }
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "ab\nX\nef");
}

#[test]
fn presses_more_than_four_pixels_apart_are_not_a_double_click() {
    let (mut ui, id) = input(text_input("one two").w(300.));
    click(&mut ui, point(34., 5.));
    click(&mut ui, point(39., 5.));
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "one tXwo", "the second press placed the caret: no word");
}

#[test]
fn presses_more_than_half_a_second_apart_are_not_a_double_click() {
    let (mut ui, id) = input(text_input("one two").w(300.));
    let start = ui.now;
    ui.advance_to(start);
    click(&mut ui, point(34., 5.));
    ui.advance_to(start + Duration::from_millis(600));
    click(&mut ui, point(34., 5.));
    insert(&mut ui, "X");
    assert_eq!(text_of(&ui, id), "one Xtwo");
}

// Scrolling and the caret.

#[test]
fn a_long_single_line_scrolls_so_the_caret_at_its_end_is_in_view() {
    let (mut ui, id) = input(text_input("").w(80.));
    ui.focus(id);
    insert(&mut ui, "abcdefghijklmnopqrstuvwxyz");
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    assert!(caret.x >= bounds.x && caret.right() <= bounds.right(), "caret {caret:?} in {bounds:?}");
    mv(&mut ui, Motion::Start, false);
    let caret = ui.caret_rect(id).unwrap();
    assert!((caret.x - bounds.x).abs() < 0.01, "back at the start the text is scrolled back");
}

#[test]
fn text_that_fits_is_not_scrolled() {
    let (mut ui, id) = input(text_input("abc").w(200.));
    ui.focus(id);
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    assert!((caret.x - (bounds.x + 3. * CHAR)).abs() < 0.01);
}

#[test]
fn the_caret_is_one_and_a_half_pixels_wide_and_none_unless_the_input_is_focused() {
    let (mut ui, id) = input(text_input("abc").w(200.));
    assert_eq!(ui.caret_rect(id), None);
    ui.focus(id);
    let caret = ui.caret_rect(id).unwrap();
    assert!((caret.w - 1.5).abs() < 0.01 && (caret.h - LINE).abs() < 0.01, "{caret:?}");
}

#[test]
fn an_input_says_where_its_letters_are_and_which_one_is_at_a_place() {
    // Four letters fit on a line.
    let (ui, id) = input(text_input("ab cd\nef").multiline().w(4. * CHAR + 2.).h(5. * LINE));
    assert_eq!(ui.input_lines(id), [0..3, 3..6, 6..8], "a line ends with the space or the newline that breaks it");
    assert_eq!(ui.input_stops(id), (0..=8).collect::<Vec<_>>());
    let Rect { x, y, .. } = ui.bounds(id).unwrap();
    let rects = ui.input_rects(id, 1..7);
    assert_eq!(rects.len(), 3, "one for each line: {rects:?}");
    for (line, (rect, left)) in rects.iter().zip([CHAR, 0., 0.]).enumerate() {
        assert!((rect.x - x - left).abs() < 0.01 && (rect.y - y - line as f32 * LINE).abs() < 0.01, "{rect:?}");
    }
    assert!((rects[2].w - CHAR).abs() < 0.01, "{rects:?}");
    for at in [0, 1, 3, 4, 6, 7] {
        let letter = ui.input_rects(id, at..at + 1)[0];
        assert_eq!(ui.input_offset_at(id, point(letter.x + 1., letter.y + 1.)), Some(at));
    }
    assert_eq!(ui.input_rects(id, 3..3), [], "a caret has no letters");
    let page = ui.root();
    assert_eq!((ui.input_rects(page, 0..1), ui.input_offset_at(page, point(0., 0.))), (vec![], None));
    assert_eq!((ui.input_lines(page), ui.input_stops(page)), (vec![], vec![]));
}

#[test]
fn the_letters_that_an_input_scrolled_away_are_nowhere() {
    let (mut ui, id) = input(text_input("abcdefghijklmnopqrstuvwxyz").w(10. * CHAR));
    let bounds = ui.bounds(id).unwrap();
    let all = ui.input_rects(id, 0..26);
    assert_eq!((all.len(), all[0].x, all[0].w), (1, bounds.x, bounds.w), "cut to the box");
    assert_eq!(ui.input_rects(id, 20..26), []);
    ui.set_input_selection(id, 26..26);
    ui.prepare();
    assert_eq!((ui.input_rects(id, 0..6).len(), ui.input_rects(id, 20..26).len()), (0, 1));
}

#[test]
fn an_input_says_what_of_its_text_its_box_shows() {
    let (mut ui, id) = input(text_input("abcdefghijklmnopqrstuvwxyz").w(10. * CHAR));
    assert_eq!(ui.input_seen(id), Some(0..10));
    ui.set_input_selection(id, 26..26);
    let seen = ui.input_seen(id).unwrap();
    assert!(seen.start >= 16 && seen.end == 26, "{seen:?}");
    let (mut ui, id) = input(text_input("a\nb\nc\nd\ne\nf").multiline().w(80.).h(2.5 * LINE));
    assert_eq!(ui.input_seen(id), Some(0..6), "three lines, the last one cut");
    ui.set_input_selection(id, 11..11);
    let seen = ui.input_seen(id).unwrap();
    assert!(seen.start >= 6 && seen.end == 11, "{seen:?}");
    assert_eq!(input(text_input("").w(80.)).0.input_seen(id), Some(0..0));
    assert_eq!(ui.input_seen(ui.root()), None);
}

#[test]
fn focusing_a_removed_input_or_a_node_that_is_not_an_input_does_nothing() {
    let (mut ui, id) = input(text_input("abc"));
    let plain = ui.append(ui.root(), div()).unwrap();
    ui.focus(plain);
    assert_eq!(ui.focused(), None);
    ui.remove(id);
    ui.focus(id);
    assert_eq!(ui.focused(), None);
}

#[test]
fn removing_the_focused_input_clears_the_focus() {
    let (mut ui, id) = input(text_input("abc"));
    ui.focus(id);
    ui.remove(id);
    assert_eq!(ui.focused(), None);
}

#[test]
fn focus_moves_to_the_input_that_is_focused_next() {
    let slot_a = Slot::default();
    let slot_b = Slot::default();
    let mut ui = ui_with(div().child(text_input("a").slot(&slot_a)).child(text_input("b").slot(&slot_b)));
    let (a, b) = (slot_a.get().unwrap(), slot_b.get().unwrap());
    ui.focus(a);
    ui.focus(b);
    assert_eq!(ui.focused(), Some(b));
    ui.blur();
    assert_eq!(ui.focused(), None);
}

#[test]
fn a_multi_line_caret_wraps_onto_a_later_line() {
    let (mut ui, id) = input(text_input("").multiline().w(40.));
    ui.focus(id);
    insert(&mut ui, "abcdefghijklmnop");
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    assert!(
        (caret.y - (bounds.y + 3. * LINE)).abs() < 0.01,
        "16 characters, 5 to a line: caret on line 4 at {caret:?}"
    );
}

// Painting.

#[test]
fn the_input_is_mounted_on_its_own_layer_and_the_field_is_painted_in_it() {
    let (ui, id) = input(text_input("abc"));
    let host = ui.resolve(id).unwrap();
    let f = ui.resolve(field(&ui, id)).unwrap();
    let own = ui.nodes[host as usize].own_layer;
    assert_ne!(own, crate::tree::NONE);
    assert_eq!(ui.nodes[f as usize].layer, own);
    assert_ne!(own, ui.nodes[ui.root as usize].own_layer);
}

#[test]
fn a_focused_caret_is_in_the_text_colour_and_blinks_without_encoding() {
    let (mut ui, id) = input(text_input("abc").w(100.));
    ui.focus(id);
    ui.prepare();
    let caret = |ui: &Ui| *field_layer(ui, id).last().unwrap();
    assert_eq!(caret(&ui).kind, KIND_QUAD);
    assert_eq!(caret(&ui).color, Color::BLACK.pack_premul());
    let start = ui.now;
    ui.advance_to(start + Duration::from_millis(500));
    ui.prepare();
    assert_eq!(caret(&ui).color, 0, "hidden on the off half");
    assert_eq!(ui.stats().layers_encoded, 0);
    assert_eq!(ui.stats().patches, 1);
    ui.advance_to(start + Duration::from_millis(1000));
    ui.prepare();
    assert_eq!(caret(&ui).color, Color::BLACK.pack_premul(), "shown again");
}

#[test]
fn an_edit_shows_the_caret_and_asks_for_a_wake_at_the_next_blink() {
    let (mut ui, id) = input(text_input("abc").w(100.));
    ui.focus(id);
    let edit_at = ui.now + Duration::from_millis(600);
    ui.advance_to(edit_at);
    ui.prepare();
    insert(&mut ui, "d");
    ui.prepare();
    assert_eq!(field_layer(&ui, id).last().unwrap().color, Color::BLACK.pack_premul());
    assert_eq!(ui.next_wake(), Some(edit_at + Duration::from_millis(500)));
}

#[test]
fn a_caret_left_alone_stops_blinking_shown_and_an_edit_starts_it_again() {
    let (mut ui, id) = input(text_input("abc").w(100.));
    ui.focus(id);
    ui.prepare();
    let start = ui.now;
    let mut wakes = 0;
    while let Some(at) = ui.next_wake() {
        assert!(!ui.wants_frame());
        ui.start_frame(at);
        assert!(ui.wants_frame(), "a blink is drawn although nothing else changed");
        ui.prepare();
        wakes += 1;
        assert!(wakes <= 20, "the caret still blinks");
    }
    assert_eq!(ui.now, start + Duration::from_secs(10));
    assert_eq!(field_layer(&ui, id).last().unwrap().color, Color::BLACK.pack_premul());
    assert!(!ui.wants_frame());
    insert(&mut ui, "d");
    ui.prepare();
    assert_eq!(ui.next_wake(), Some(start + Duration::from_millis(10_500)));
}

#[test]
fn typing_re_encodes_only_the_inputs_own_layer() {
    let slot = Slot::default();
    let mut ui = ui_with(div().flex_col().child(text("static text")).child(text_input("abc").slot(&slot)));
    let id = slot.get().unwrap();
    ui.focus(id);
    ui.prepare();
    insert(&mut ui, "d");
    ui.prepare();
    assert_eq!(ui.stats().layers_encoded, 1);
    assert_eq!(text_of(&ui, id), "abcd");
}

#[test]
fn a_selection_is_a_blue_rectangle_behind_the_text_even_when_not_focused() {
    let (mut ui, id) = input(text_input("abc").w(100.));
    ui.focus(id);
    ui.edit(EditCommand::SelectAll);
    ui.blur();
    ui.prepare();
    let first = field_layer(&ui, id)[0];
    assert_eq!(first.kind, KIND_QUAD);
    assert_eq!(first.color, crate::rgb(0x3b82f6).opacity(0.3).pack_premul());
    assert!((first.rect[2] - 3. * CHAR).abs() < 0.01);
}

#[test]
fn marked_text_is_underlined_by_a_one_pixel_line() {
    let (mut ui, id) = input(text_input("").w(100.));
    ui.focus(id);
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 2..2 });
    ui.prepare();
    let underline = field_layer(&ui, id).into_iter().find(|i| i.kind == KIND_QUAD && (i.rect[3] - 1.).abs() < 0.01);
    assert!(underline.is_some(), "a 1 px underline");
}

#[test]
fn the_placeholder_is_drawn_at_half_opacity_only_while_the_text_is_empty() {
    let (mut ui, id) = input(text_input("").placeholder("Name").w(100.));
    ui.prepare();
    let glyphs = field_layer(&ui, id);
    assert_eq!(glyphs.len(), 4);
    assert!(glyphs.iter().all(|g| g.color == Color::BLACK.opacity(0.5).pack_premul()));
    ui.focus(id);
    insert(&mut ui, "x");
    ui.prepare();
    assert_eq!(field_layer(&ui, id).len(), 2, "one letter and the caret, no placeholder");
}

#[test]
fn an_emoji_in_an_input_is_a_colour_glyph_and_in_a_placeholder_it_is_at_half_opacity() {
    let (mut ui, id) = input(text_input("a\u{1F600}").w(100.));
    ui.prepare();
    let kinds: Vec<u32> = field_layer(&ui, id).iter().map(|g| g.kind).collect();
    assert!(kinds.contains(&KIND_COLOR_GLYPH));
    let (ui, id) = input(text_input("").placeholder("\u{1F600}").w(100.));
    let emoji: Vec<u32> = field_layer(&ui, id).iter().filter(|g| g.kind == KIND_COLOR_GLYPH).map(|g| g.color).collect();
    assert_eq!(emoji, vec![Color::WHITE.opacity(0.5).pack_premul()]);
}

#[test]
fn marked_text_with_an_emoji_is_drawn_in_colour() {
    let (mut ui, id) = input(text_input("").w(100.));
    ui.focus(id);
    ui.edit(EditCommand::Mark { text: "\u{1F642}".into(), selected: 4..4 });
    ui.prepare();
    assert!(field_layer(&ui, id).iter().any(|g| g.kind == KIND_COLOR_GLYPH));
}

#[test]
fn the_text_is_clipped_to_the_input_box() {
    let (mut ui, id) = input(text_input("abcdefghijklmnopqrstuvwxyz").w(40.));
    ui.prepare();
    let f = field_layer(&ui, id);
    assert!(!f.is_empty());
    assert!(f.iter().all(|i| i.clip[2] <= 40. + 0.01 && i.clip[3] <= LINE + 0.01 && i.clip != NO_CLIP));
}

#[test]
fn a_text_input_has_the_text_cursor() {
    let (mut ui, id) = input(text_input("abc").w(100.));
    let bounds = ui.bounds(id).unwrap();
    ui.dispatch(Event::MouseMove { pos: point(bounds.x + 5., bounds.y + 5.) });
    assert_eq!(ui.cursor(), Cursor::Text);
}

#[test]
fn a_multi_line_text_is_drawn_on_a_second_line_below_the_first() {
    let (mut ui, id) = input(text_input("ab\ncd").multiline().w(100.));
    ui.prepare();
    let glyphs = field_layer(&ui, id);
    assert_eq!(glyphs.len(), 4);
    assert!((glyphs[2].rect[1] - glyphs[0].rect[1] - LINE).abs() < 1., "the second line is one line lower");
}

#[test]
fn the_field_is_as_wide_as_the_input_box() {
    let (ui, id) = input(text_input("abc").w(120.));
    let f = ui.resolve(field(&ui, id)).unwrap();
    assert!((ui.nodes[f as usize].layout.size.width - 120.).abs() < 0.01);
}

// Vertical scrolling of a multi-line input with a fixed height.

fn lines(n: usize) -> String {
    (0..n).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n")
}

fn boxed(text: &str, h: f32) -> El {
    text_input(text).multiline().w(200.).h(h)
}

#[test]
fn the_caret_line_is_scrolled_into_a_fixed_height_box_after_each_move() {
    let (mut ui, id) = input(boxed(&lines(10), 60.));
    ui.focus(id);
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    assert!(caret.y >= bounds.y - 0.01 && caret.bottom() <= bounds.bottom() + 0.01, "{caret:?} in {bounds:?}");
    mv(&mut ui, Motion::Start, false);
    let caret = ui.caret_rect(id).unwrap();
    assert!((caret.y - bounds.y).abs() < 0.01, "back at the start the text is scrolled back");
}

#[test]
fn typing_lines_below_the_box_keeps_the_caret_in_it() {
    let (mut ui, id) = input(boxed("", 60.));
    ui.focus(id);
    for _ in 0..8 {
        ui.edit(EditCommand::Enter);
    }
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    assert!(caret.y >= bounds.y - 0.01 && caret.bottom() <= bounds.bottom() + 0.01, "{caret:?} in {bounds:?}");
}

#[test]
fn dragging_past_the_last_visible_line_keeps_the_caret_in_the_box() {
    let (mut ui, id) = input(boxed(&lines(10), 60.));
    let bounds = ui.bounds(id).unwrap();
    press(&mut ui, point(bounds.x + 5., bounds.y + 5.));
    ui.dispatch(Event::MouseMove { pos: point(bounds.x + 5., bounds.bottom() + 40.) });
    ui.prepare();
    let caret = ui.caret_rect(id).unwrap();
    assert!(caret.y >= bounds.y - 0.01 && caret.bottom() <= bounds.bottom() + 0.01, "{caret:?} in {bounds:?}");
}

#[test]
fn the_wheel_scrolls_a_multi_line_input_whose_text_does_not_fit() {
    let (mut ui, id) = input(boxed(&lines(10), 60.));
    let bounds = ui.bounds(id).unwrap();
    let before = field_layer(&ui, id)[0].rect[1];
    ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 40.) });
    ui.prepare();
    let after = field_layer(&ui, id)[0].rect[1];
    assert!((after - (before - 40.)).abs() < 0.01, "the text moved up by the wheel: {before} -> {after}");
}

#[test]
fn the_wheel_stops_at_the_text_end_with_the_last_line_at_the_box_bottom() {
    let (mut ui, id) = input(boxed(&lines(10), 60.));
    let bounds = ui.bounds(id).unwrap();
    let first = field_layer(&ui, id)[0].rect[1];
    ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 1e6) });
    ui.prepare();
    let last = field_layer(&ui, id).last().unwrap().rect[1];
    // The text is 10 lines and the box 60 high: the last line's top is 9 lines
    // down from the first, less the 10 lines minus the box that scrolled away.
    assert!(
        (last - first - (bounds.h - LINE)).abs() < 1.,
        "the last line is at the bottom: first {first}, last {last}"
    );
}

#[test]
fn a_wheel_over_an_input_that_fits_scrolls_its_ancestor() {
    let (scroller, slot) = (Slot::default(), Slot::default());
    let mut ui = ui_with(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&scroller)
            .child(boxed("one line", 60.).slot(&slot))
            .child(div().h(300.)),
    );
    let (id, container) = (slot.get().unwrap(), scroller.get().unwrap());
    let bounds = ui.bounds(id).unwrap();
    ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) });
    assert_eq!(ui.scroll_y(container), Some(30.));
}

#[test]
fn a_wheel_over_an_input_that_does_not_fit_leaves_its_ancestor_alone() {
    let (scroller, slot) = (Slot::default(), Slot::default());
    let mut ui = ui_with(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&scroller)
            .child(boxed(&lines(10), 60.).slot(&slot))
            .child(div().h(300.)),
    );
    let (id, container) = (slot.get().unwrap(), scroller.get().unwrap());
    let bounds = ui.bounds(id).unwrap();
    ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) });
    assert_eq!(ui.scroll_y(container), Some(0.));
}

// The selection, the marked text and the focus.

#[test]
fn the_selection_and_the_marked_text_are_read_from_any_input() {
    let (mut ui, id) = input(text_input("hello"));
    assert_eq!(ui.input_selection(id), Some(5..5));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::Right, true);
    assert_eq!(ui.input_selection(id), Some(0..1));
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 2..2 });
    assert_eq!((ui.input_marked(id), ui.input_selection(id)), (Some(0..2), Some(2..2)));
    assert_eq!(text_of(&ui, id), "niello");
}

#[test]
fn blurring_ends_the_composition_and_keeps_its_text() {
    let (mut ui, id) = input(text_input("ab"));
    ui.focus(id);
    ui.edit(EditCommand::Mark { text: "xy".into(), selected: 2..2 });
    ui.blur();
    assert_eq!(ui.input_marked(id), None);
    assert_eq!(text_of(&ui, id), "abxy");
}

// Selecting a range, as an input system does when it replaces text.

#[test]
fn set_input_selection_selects_the_range_with_the_caret_at_its_end() {
    let (mut ui, id) = input(text_input("h\u{e9}llo"));
    ui.focus(id);
    ui.set_input_selection(id, 0..3);
    assert_eq!((ui.input_selection(id), text_of(&ui, id).as_str()), (Some(0..3), "h\u{e9}llo"));
    assert!(ui.edit(EditCommand::Insert("x".into())));
    assert_eq!(text_of(&ui, id), "xllo");
}

#[test]
fn set_input_selection_clamps_to_the_text_and_to_character_boundaries() {
    let (mut ui, id) = input(text_input("h\u{e9}llo"));
    ui.set_input_selection(id, 2..99);
    assert_eq!(ui.input_selection(id), Some(1..6));
}

#[test]
fn set_input_selection_ends_a_composition_and_keeps_the_text() {
    let (mut ui, id) = input(text_input("ab"));
    ui.focus(id);
    ui.edit(EditCommand::Mark { text: "xy".into(), selected: 2..2 });
    ui.set_input_selection(id, 0..0);
    assert_eq!((ui.input_marked(id), text_of(&ui, id).as_str()), (None, "abxy"));
}

#[test]
fn set_input_marked_marks_text_that_is_there_for_the_next_step_of_a_composition() {
    let (mut ui, id) = input(text_input("h\u{e9}llo"));
    ui.focus(id);
    ui.prepare();
    ui.set_input_marked(id, 2..4);
    ui.prepare();
    let is_line = |i: &Instance| i.kind == KIND_QUAD && (i.rect[3] - 1.).abs() < 0.01;
    assert!(field_layer(&ui, id).iter().any(is_line), "the line under it is drawn");
    assert_eq!((ui.input_marked(id), ui.input_selection(id)), (Some(1..4), Some(6..6)));
    ui.edit(EditCommand::Mark { text: "xy".into(), selected: 2..2 });
    assert_eq!((text_of(&ui, id).as_str(), ui.input_marked(id)), ("hxylo", Some(1..3)));
    ui.set_input_marked(id, 9..99);
    assert_eq!((text_of(&ui, id).as_str(), ui.input_marked(id)), ("hxylo", None));
}

#[test]
fn restyle_input_draws_an_input_as_one_made_so_and_keeps_what_is_composed_in_it() {
    let made = |look: usize| {
        let el = || text_input("").w(200.);
        let red = |el: El| el.text_size(20.).line_height(30.).font_family("Other").caret_color(crate::rgb(0xff0000));
        match look {
            0 => el(),
            1 => red(el()),
            // Only the caret is another one.
            _ => red(el()).caret_color(crate::rgb(0x00ff00)),
        }
    };
    let open = |look: usize| {
        let (mut ui, id) = input(made(look));
        ui.focus(id);
        ui.edit(EditCommand::Mark { text: "abc".into(), selected: 1..2 });
        ui.prepare();
        (ui, id)
    };
    let shown = |(ui, id): &(Ui, NodeId)| {
        let styles = [*id, field(ui, *id)].map(|id| ui.nodes[ui.resolve(id).unwrap() as usize].ts.clone());
        (format!("{:?}", field_layer(ui, *id)), ui.bounds(*id), ui.caret_rect(*id), styles)
    };
    let mut page = open(0);
    for look in [1, 2, 0, 2, 1] {
        page.0.restyle_input(page.1, made(look));
        page.0.prepare();
        assert_eq!(shown(&page), shown(&open(look)), "look {look}");
        assert_eq!((page.0.input_marked(page.1), page.0.input_selection(page.1)), (Some(0..3), Some(1..2)));
    }
    // Neither another node nor another element changes anything.
    let (before, root) = (shown(&page), page.0.root());
    page.0.restyle_input(root, made(0));
    page.0.restyle_input(page.1, div().text_size(9.));
    page.0.prepare();
    assert_eq!(shown(&page), before);
}

#[test]
fn set_input_selection_does_not_call_on_change_and_works_without_focus() {
    let (count, on_change) = counter();
    let (mut ui, id) = input(text_input("ab").on_change(on_change));
    ui.set_input_selection(id, 0..2);
    assert_eq!((count.get(), ui.focused(), ui.input_selection(id)), (0, None, Some(0..2)));
}

#[test]
fn set_input_selection_does_nothing_for_a_node_that_is_not_an_input() {
    let (mut ui, _) = input(text_input("ab"));
    let root = ui.root();
    ui.set_input_selection(root, 0..1);
    assert_eq!(ui.input_selection(root), None);
}

#[test]
fn set_input_selection_reveals_the_caret_of_a_long_line() {
    let (mut ui, id) = input(text_input("").w(80.));
    ui.focus(id);
    insert(&mut ui, "abcdefghijklmnopqrstuvwxyz");
    mv(&mut ui, Motion::Start, false);
    ui.set_input_selection(id, 0..26);
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    assert!(caret.x >= bounds.x && caret.right() <= bounds.right(), "caret {caret:?} in {bounds:?}");
}

// A focused input whose box changes keeps its caret in view.

fn caret_in(ui: &Ui, id: NodeId) -> bool {
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    caret.y >= bounds.y - 0.01 && caret.bottom() <= bounds.bottom() + 0.01
}

#[test]
fn a_focused_input_that_narrows_keeps_its_caret_line_in_view() {
    // At 240 wide each paragraph is two lines; at 150 it is three or four, so the caret moves down.
    let paragraphs = ["the quick brown fox jumps over the lazy dog"; 3].join("\n");
    let (mut ui, id) = input(boxed(&paragraphs, 100.).w(240.));
    ui.focus(id);
    ui.set_style(id, |s| s.size.width = style::Dimension::Length(150.));
    ui.prepare();
    assert!(caret_in(&ui, id));
}

#[test]
fn a_focused_input_that_gets_shorter_keeps_its_caret_line_in_view() {
    let (mut ui, id) = input(boxed(&lines(10), 124.));
    ui.focus(id);
    ui.set_style(id, |s| s.size.height = style::Dimension::Length(70.));
    ui.prepare();
    assert!(caret_in(&ui, id));
}

#[test]
fn an_unfocused_input_that_gets_shorter_only_clamps_its_scroll() {
    let (mut ui, id) = input(boxed(&lines(10), 124.));
    let bounds = ui.bounds(id).unwrap();
    let first = field_layer(&ui, id)[0].rect[1];
    ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 1e6) });
    ui.set_style(id, |s| s.size.height = style::Dimension::Length(70.));
    ui.prepare();
    // The wheel put the text 10 lines less the 124 of the box up. That is still in range
    // for the 70 box, so it stays: nothing is revealed for an input without the focus.
    let last = field_layer(&ui, id).last().unwrap().rect[1];
    let scroll = first + 9. * LINE - last;
    assert!((scroll - (10. * LINE - 124.)).abs() < 1., "the offset is kept: {scroll}");
}

// The wheel moves an input only while its text can move.

#[test]
fn the_wheel_goes_to_the_ancestor_once_the_input_is_at_its_end() {
    let (scroller, slot) = (Slot::default(), Slot::default());
    let mut ui = ui_with(
        div()
            .h(100.)
            .overflow_y_scroll()
            .slot(&scroller)
            .child(boxed(&lines(10), 60.).slot(&slot))
            .child(div().h(300.)),
    );
    let (id, container) = (slot.get().unwrap(), scroller.get().unwrap());
    let bounds = ui.bounds(id).unwrap();
    let pos = point(bounds.x + 5., bounds.y + 5.);
    ui.dispatch(Event::Scroll { pos, delta: point(0., 1e6) });
    assert_eq!(ui.scroll_y(container), Some(0.), "the first wheel moves the input");
    ui.dispatch(Event::Scroll { pos, delta: point(0., 30.) });
    assert_eq!(ui.scroll_y(container), Some(30.), "at its end the input leaves the wheel to its ancestor");
}

// Selection rows share their edges on device pixels.

#[test]
fn selection_rows_meet_on_device_pixels_at_a_fractional_origin() {
    let mut ui = ui_with(
        div()
            .flex_col()
            .child(div().h(10.3))
            .child(text_input("aaaa\nbbbb").multiline().w(200.).slot(&Slot::default())),
    );
    let id = ui.children(ui.root())[0];
    let id = ui.children(id)[1];
    ui.set_input_selection(id, 0..9);
    ui.prepare();
    let rows: Vec<Rect> = field_layer(&ui, id)
        .iter()
        .filter(|i| i.kind == KIND_QUAD)
        .map(|i| Rect::new(i.rect[0], i.rect[1], i.rect[2], i.rect[3]))
        .collect();
    assert_eq!(rows.len(), 2, "one selection row per line");
    for r in &rows {
        assert!(
            (r.y - r.y.round()).abs() < 1e-4 && (r.bottom() - r.bottom().round()).abs() < 1e-4,
            "edges on pixels: {r:?}"
        );
    }
    assert_eq!(rows[0].bottom(), rows[1].y, "the first row ends where the second starts");
}

#[test]
fn the_caret_after_a_space_that_hangs_past_a_wrapped_line_stays_in_the_box() {
    let (mut ui, id) = input(text_input("aaaa ").multiline().w(4. * CHAR + 2.));
    ui.focus(id);
    ui.prepare();
    let (caret, bounds) = (ui.caret_rect(id).unwrap(), ui.bounds(id).unwrap());
    assert!(caret.right() <= bounds.right(), "{caret:?} in {bounds:?}");
    let drawn = field_layer(&ui, id).iter().rfind(|i| i.kind == KIND_QUAD).unwrap().rect;
    assert_eq!(drawn[0], caret.x - bounds.x, "the caret is drawn where it is reported");
}

#[test]
fn a_blank_line_inside_a_selection_shows_a_row() {
    let (mut ui, id) = input(text_input("aa\n\nbb").multiline().w(200.));
    ui.set_input_selection(id, 0..6);
    ui.prepare();
    let rows: Vec<[f32; 4]> = field_layer(&ui, id).iter().filter(|i| i.kind == KIND_QUAD).map(|i| i.rect).collect();
    assert_eq!(rows.len(), 3, "one row per line, the blank one too");
    assert!(rows[1][2] > 0. && rows[1][2] < CHAR, "a narrow row: {:?}", rows[1]);
}

// Focus, keys and drags.

/// A window with `el` in it, and the id of `el`.
fn node(el: El) -> (Ui, NodeId) {
    input(el)
}

fn key(name: &str) -> Key {
    Key { name: name.into(), ..Default::default() }
}

fn shift_tab() -> Key {
    Key { name: "tab".into(), shift: true, ..Default::default() }
}

fn ids(slots: &[Slot]) -> Vec<NodeId> {
    slots.iter().map(|s| s.get().expect("mounted")).collect()
}

/// The background the node shows now, after its state paints.
fn shown_bg(ui: &Ui, id: NodeId) -> Color {
    ui.nodes[ui.resolve(id).expect("live") as usize].paint().bg
}

#[test]
fn only_a_focusable_node_takes_the_focus() {
    let (mut ui, plain) = node(div().h(20.));
    ui.focus(plain);
    assert_eq!(ui.focused(), None);

    let (mut ui, button) = node(div().h(20.).focusable());
    ui.focus(button);
    assert_eq!((ui.focused(), ui.focused_input()), (Some(button), None));
    ui.blur();
    assert_eq!(ui.focused(), None);
}

#[test]
fn a_text_input_is_focusable_and_is_the_focused_input_when_focused() {
    let (mut ui, id) = node(text_input("ab"));
    ui.focus(id);
    assert_eq!((ui.focused(), ui.focused_input()), (Some(id), Some(id)));
    ui.blur();
    assert_eq!((ui.focused(), ui.focused_input()), (None, None));
}

#[test]
fn focus_moves_through_the_focusable_nodes_in_tree_order_and_wraps() {
    let slots: Vec<Slot> = (0..4).map(|_| Slot::default()).collect();
    let root = div()
        .flex_col()
        .child(div().focusable().slot(&slots[0]))
        .child(
            div()
                .child(div().focusable().slot(&slots[1]))
                .child(text("plain"))
                .child(div().focusable().slot(&slots[2])),
        )
        .child(div().focusable().slot(&slots[3]));
    let mut ui = ui_with(root);
    let [a, b, c, d]: [NodeId; 4] = ids(&slots).try_into().unwrap();

    ui.focus_next();
    assert_eq!(ui.focused(), Some(a));
    ui.focus_next();
    assert_eq!(ui.focused(), Some(b));
    ui.focus_next();
    assert_eq!(ui.focused(), Some(c));
    ui.focus_next();
    assert_eq!(ui.focused(), Some(d));
    ui.focus_next();
    assert_eq!(ui.focused(), Some(a), "wraps to the first");
    ui.focus_previous();
    assert_eq!(ui.focused(), Some(d), "wraps to the last");
    ui.focus_previous();
    assert_eq!(ui.focused(), Some(c));
}

#[test]
fn focus_moves_from_nothing_go_to_the_first_or_the_last() {
    let slots: Vec<Slot> = (0..2).map(|_| Slot::default()).collect();
    let mut ui =
        ui_with(div().flex_col().child(div().focusable().slot(&slots[0])).child(div().focusable().slot(&slots[1])));
    let [first, last]: [NodeId; 2] = ids(&slots).try_into().unwrap();
    ui.focus_previous();
    assert_eq!(ui.focused(), Some(last));
    ui.blur();
    ui.focus_next();
    assert_eq!(ui.focused(), Some(first));
}

#[test]
fn focus_moves_skip_the_nodes_inside_a_hidden_subtree() {
    let slots: Vec<Slot> = (0..3).map(|_| Slot::default()).collect();
    let mut ui = ui_with(
        div()
            .flex_col()
            .child(div().focusable().slot(&slots[0]))
            .child(div().hidden().child(div().focusable().slot(&slots[1])))
            .child(div().focusable().slot(&slots[2])),
    );
    let [a, _hidden, c]: [NodeId; 3] = ids(&slots).try_into().unwrap();
    ui.focus_next();
    assert_eq!(ui.focused(), Some(a));
    ui.focus_next();
    assert_eq!(ui.focused(), Some(c));
    ui.focus_next();
    assert_eq!(ui.focused(), Some(a));
}

#[test]
fn a_node_focused_by_the_keyboard_is_scrolled_into_view_in_its_scroll_container() {
    let (list_slot, item_slot) = (Slot::default(), Slot::default());
    let mut list = div().h(100.).flex_col().overflow_y_scroll().slot(&list_slot);
    for i in 0..10 {
        let row = if i == 7 {
            div().h(30.).flex_shrink_0().focusable().slot(&item_slot)
        } else {
            div().h(30.).flex_shrink_0()
        };
        list = list.child(row);
    }
    let mut ui = ui_with(list);
    let (list, item) = (list_slot.get().unwrap(), item_slot.get().unwrap());
    ui.focus_next();
    assert_eq!(ui.focused(), Some(item));
    assert!(ui.scroll_y(list).unwrap() > 0., "the list scrolled");
    let (b, c) = (ui.bounds(item).unwrap(), ui.bounds(list).unwrap());
    assert!(b.y >= c.y && b.y + b.h <= c.y + c.h, "item {b:?} inside list {c:?}");
}

#[test]
fn a_press_focuses_the_nearest_focusable_node_under_the_pointer_and_a_press_elsewhere_blurs() {
    let outer = Slot::default();
    let mut ui = ui_with(
        div()
            .flex_col()
            .child(div().w(100.).h(40.).focusable().slot(&outer).child(div().w(50.).h(20.)))
            .child(div().w(100.).h(40.)),
    );
    let outer = outer.get().unwrap();
    press(&mut ui, point(10., 10.));
    release(&mut ui, point(10., 10.));
    assert_eq!(ui.focused(), Some(outer), "the plain child gives the press to its focusable parent");

    press(&mut ui, point(10., 60.));
    release(&mut ui, point(10., 60.));
    assert_eq!(ui.focused(), None, "a press on a plain node blurs");
}

#[test]
fn a_key_goes_to_the_focused_node_then_up_the_tree_until_a_handler_takes_it() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (child_log, parent_log, grand_log) = (log.clone(), log.clone(), log.clone());
    let child = Slot::default();
    let root = div().child(
        div()
            .on_key(move |_, _, _| {
                grand_log.borrow_mut().push("grand");
                false
            })
            .child(
                div()
                    .on_key(move |_, _, _| {
                        parent_log.borrow_mut().push("parent");
                        true
                    })
                    .child(div().focusable().slot(&child).on_key(move |_, _, _| {
                        child_log.borrow_mut().push("child");
                        false
                    })),
            ),
    );
    let mut ui = ui_with(root);
    ui.focus(child.get().unwrap());
    assert!(ui.key(&key("a")));
    assert_eq!(*log.borrow(), ["child", "parent"]);
}

#[test]
fn a_key_with_nothing_focused_reaches_no_handler_and_reacts_to_nothing_but_tab() {
    let (count, on_click) = counter();
    let (mut ui, _) = node(div().focusable().on_click(on_click));
    assert!(!ui.key(&key("a")));
    assert!(!ui.key(&key("enter")));
    assert!(!ui.key(&key("escape")));
    assert_eq!(count.get(), 0);
    assert!(ui.key(&key("tab")), "Tab moves the focus from nothing");
    assert!(ui.focused().is_some());
}

#[test]
fn enter_and_space_click_the_focused_node_and_escape_blurs() {
    let (count, on_click) = counter();
    let (mut ui, id) = node(div().focusable().on_click(on_click));
    ui.focus(id);
    assert!(ui.key(&key("enter")));
    assert!(ui.key(&key("space")));
    assert_eq!(count.get(), 2);
    assert!(ui.key(&key("escape")));
    assert_eq!(ui.focused(), None);
}

#[test]
fn enter_on_a_focused_node_without_a_click_handler_does_nothing() {
    let (mut ui, id) = node(div().focusable());
    ui.focus(id);
    assert!(!ui.key(&key("enter")));
    assert_eq!(ui.focused(), Some(id));
}

#[test]
fn tab_and_shift_tab_move_the_focus_unless_a_handler_takes_the_key() {
    let slots: Vec<Slot> = (0..2).map(|_| Slot::default()).collect();
    let mut ui =
        ui_with(div().flex_col().child(div().focusable().slot(&slots[0])).child(div().focusable().slot(&slots[1])));
    let [a, b]: [NodeId; 2] = ids(&slots).try_into().unwrap();
    ui.focus(a);
    assert!(ui.key(&key("tab")));
    assert_eq!(ui.focused(), Some(b));
    assert!(ui.key(&shift_tab()));
    assert_eq!(ui.focused(), Some(a));

    let taker = Slot::default();
    let mut ui = ui_with(
        div()
            .flex_col()
            .child(div().focusable().slot(&taker).on_key(|_, _, k| k.name == "tab"))
            .child(div().focusable()),
    );
    let t = taker.get().unwrap();
    ui.focus(t);
    assert!(ui.key(&key("tab")));
    assert_eq!(ui.focused(), Some(t), "the handler took Tab, so the focus stays");
}

#[test]
fn tab_in_a_single_line_input_moves_the_focus_to_the_next_node() {
    let slots: Vec<Slot> = (0..2).map(|_| Slot::default()).collect();
    let mut ui =
        ui_with(div().flex_col().child(text_input("ab").slot(&slots[0])).child(div().focusable().slot(&slots[1])));
    let [field, button]: [NodeId; 2] = ids(&slots).try_into().unwrap();
    ui.focus(field);
    assert!(ui.key(&key("tab")));
    assert_eq!((ui.focused(), ui.focused_input()), (Some(button), None));
}

#[test]
fn a_key_handler_can_use_the_ui_it_is_given() {
    let slots: Vec<Slot> = (0..2).map(|_| Slot::default()).collect();
    let mut ui = ui_with(
        div()
            .flex_col()
            .child(div().focusable().slot(&slots[0]).on_key(|ui, _, k| {
                if k.name == "down" {
                    ui.focus_next();
                    return true;
                }
                false
            }))
            .child(div().focusable().slot(&slots[1])),
    );
    let [a, b]: [NodeId; 2] = ids(&slots).try_into().unwrap();
    ui.focus(a);
    assert!(ui.key(&key("down")));
    assert_eq!(ui.focused(), Some(b));
}

#[test]
fn focus_paint_shows_only_for_keyboard_focus_and_patches_under_pressed_and_hover() {
    let (mut ui, id) = node(
        div()
            .w(40.)
            .h(40.)
            .focusable()
            .bg(rgb(0x000000))
            .hover_bg(rgb(0x222222))
            .active_bg(rgb(0x333333))
            .focus_bg(rgb(0x111111)),
    );
    ui.focus(id);
    assert_eq!(shown_bg(&ui, id), rgb(0x000000), "a focus from code does not show the focus paint");
    ui.blur();

    ui.focus_next();
    assert_eq!(shown_bg(&ui, id), rgb(0x111111), "a keyboard focus shows it");
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    assert_eq!(shown_bg(&ui, id), rgb(0x111111), "focus wins over hover");
    ui.prepare();
    ui.dispatch(Event::MouseDown { pos: point(5., 5.) });
    assert_eq!(shown_bg(&ui, id), rgb(0x333333), "a press wins over the focus");
    ui.dispatch(Event::MouseUp { pos: point(5., 5.) });
    assert_eq!(shown_bg(&ui, id), rgb(0x222222), "a press by the mouse took the focus, so hover shows");
}

#[test]
fn a_press_that_focuses_a_node_does_not_show_the_focus_paint() {
    let (mut ui, id) = node(div().w(40.).h(40.).focusable().bg(rgb(0x000000)).focus_bg(rgb(0x111111)));
    ui.dispatch(Event::MouseMove { pos: point(5., 5.) });
    press(&mut ui, point(5., 5.));
    release(&mut ui, point(5., 5.));
    assert_eq!(ui.focused(), Some(id));
    assert_eq!(shown_bg(&ui, id), rgb(0x000000));
}

#[test]
fn focus_paint_sets_the_border_and_the_shadow_too() {
    let (mut ui, id) =
        node(div().focusable().border_color(Color::BLACK).focus_border_color(rgb(0x0000ff)).focus_shadow(
            Color::BLACK,
            point(0., 2.),
            4.,
            0.,
        ));
    ui.focus_next();
    let paint = ui.nodes[ui.resolve(id).unwrap() as usize].paint().clone();
    assert_eq!(paint.border_color, rgb(0x0000ff));
    assert_eq!(paint.shadows.iter().map(|s| s.blur).collect::<Vec<_>>(), [4.]);
}

#[test]
fn focus_paint_eases_with_the_transition() {
    let (mut ui, id) = node(div().focusable().focus_bg(rgb(0x111111)).transition(Duration::from_millis(200)));
    ui.focus_next();
    assert!(ui.nodes[ui.resolve(id).unwrap() as usize].rare.anim.is_some());
}

#[test]
fn a_drag_gets_start_move_and_one_end_with_window_and_local_points() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let slot = Slot::default();
    let mut ui = ui_with(
        div()
            .flex_col()
            .child(div().h(30.))
            .child(div().w(100.).h(50.).slot(&slot).on_drag(move |_, _, e| l.borrow_mut().push(e))),
    );
    press(&mut ui, point(10., 40.));
    ui.dispatch(Event::MouseMove { pos: point(150., 90.) });
    ui.dispatch(Event::MouseUp { pos: point(150., 90.) });
    ui.dispatch(Event::MouseMove { pos: point(160., 90.) });
    let at = |phase, pos: Point, local: Point| DragEvent { phase, pos, local };
    assert_eq!(
        *log.borrow(),
        [
            at(DragPhase::Start, point(10., 40.), point(10., 10.)),
            at(DragPhase::Move, point(150., 90.), point(150., 60.)),
            at(DragPhase::End, point(150., 90.), point(150., 60.)),
        ]
    );
}

#[test]
fn a_drag_that_leaves_the_window_ends_once() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let (mut ui, _) = node(div().w(100.).h(50.).on_drag(move |_, _, e| l.borrow_mut().push(e.phase)));
    press(&mut ui, point(10., 10.));
    ui.dispatch(Event::MouseExit);
    ui.dispatch(Event::MouseExit);
    assert_eq!(*log.borrow(), [DragPhase::Start, DragPhase::End]);
}

#[test]
fn a_drag_from_a_descendant_goes_to_the_nearest_drag_handler_above_it() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let l = log.clone();
    let (mut ui, id) = node(
        div()
            .w(100.)
            .h(100.)
            .on_drag(move |_, _, e| l.borrow_mut().push((e.phase, e.local)))
            .child(div().w(20.).h(20.)),
    );
    press(&mut ui, point(5., 5.));
    release(&mut ui, point(5., 5.));
    assert_eq!(ui.bounds(id).map(|b| (b.x, b.y)), Some((0., 0.)));
    assert_eq!(*log.borrow(), [(DragPhase::Start, point(5., 5.)), (DragPhase::End, point(5., 5.))]);
}

#[test]
fn a_press_dragged_off_the_node_does_not_click_but_one_released_on_it_does() {
    let (count, on_click) = counter();
    let (mut ui, _) = node(div().w(100.).h(50.).on_click(on_click).on_drag(|_, _, _| {}));
    press(&mut ui, point(10., 10.));
    ui.dispatch(Event::MouseMove { pos: point(300., 300.) });
    release(&mut ui, point(300., 300.));
    assert_eq!(count.get(), 0);

    press(&mut ui, point(10., 10.));
    release(&mut ui, point(10., 10.));
    assert_eq!(count.get(), 1);
}

#[test]
fn removing_the_focused_or_the_dragged_node_ends_its_focus_and_drag_without_a_panic() {
    let log = Rc::new(RefCell::new(0));
    let l = log.clone();
    let slot = Slot::default();
    let mut ui = ui_with(
        div()
            .flex_col()
            .child(div().w(100.).h(50.).focusable().slot(&slot).on_drag(move |_, _, _| *l.borrow_mut() += 1)),
    );
    let id = slot.get().unwrap();
    press(&mut ui, point(10., 10.));
    assert_eq!((ui.focused(), *log.borrow()), (Some(id), 1));
    ui.remove(id);
    ui.prepare();
    assert_eq!(ui.focused(), None);
    ui.dispatch(Event::MouseMove { pos: point(20., 20.) });
    release(&mut ui, point(20., 20.));
    assert_eq!(*log.borrow(), 1, "no more drag events after the node is gone");
}

#[test]
fn tab_in_a_multi_line_input_is_left_to_the_input_but_shift_tab_still_moves_the_focus() {
    let slots: Vec<Slot> = (0..2).map(|_| Slot::default()).collect();
    let mut ui = ui_with(
        div().flex_col().child(text_input("ab").multiline().slot(&slots[0])).child(div().focusable().slot(&slots[1])),
    );
    let [field, button]: [NodeId; 2] = ids(&slots).try_into().unwrap();
    ui.focus(field);
    assert!(!ui.key(&key("tab")), "Tab is for the input, which inserts a tab");
    assert_eq!(ui.focused(), Some(field));
    assert!(ui.key(&shift_tab()));
    assert_eq!(ui.focused(), Some(button));
}

#[test]
fn a_handler_that_removes_its_ancestors_does_not_pass_the_key_to_a_node_that_reuses_their_slots() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (grand, parent, child, fresh) = (Slot::default(), Slot::default(), Slot::default(), Slot::default());
    let grand_of_parent = grand.clone();
    let parent_log = log.clone();
    let fresh_log = log.clone();
    let root = div().child(
        div().slot(&grand).child(
            div()
                .slot(&parent)
                .on_key(move |ui, _, _| {
                    parent_log.borrow_mut().push("parent");
                    ui.remove(grand_of_parent.get().expect("mounted"));
                    let fresh_log = fresh_log.clone();
                    ui.append(
                        ui.root(),
                        div().slot(&fresh).on_key(move |_, _, _| {
                            fresh_log.borrow_mut().push("fresh");
                            true
                        }),
                    );
                    false
                })
                .child(div().focusable().slot(&child)),
        ),
    );
    let mut ui = ui_with(root);
    ui.focus(child.get().unwrap());
    assert!(!ui.key(&key("a")));
    assert_eq!(*log.borrow(), ["parent"], "the fresh node reuses a freed slot and must not get the key");
}

#[test]
fn an_ancestor_that_takes_escape_keeps_the_focus_of_an_input_inside_it() {
    let (dialog, field) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().slot(&dialog).on_key(|_, _, k| k.name == "escape").child(text_input("ab").slot(&field)));
    let field = field.get().unwrap();
    ui.focus(field);
    assert!(ui.key(&key("escape")));
    assert_eq!(ui.focused_input(), Some(field), "the dialog took Escape, so the input keeps the focus");

    let (mut plain, id) = node(text_input("ab"));
    plain.focus(id);
    assert!(plain.key(&key("escape")));
    assert_eq!(plain.focused(), None, "with no handler Escape blurs");
}

#[test]
fn scroll_to_a_nan_or_infinite_offset_changes_nothing() {
    let scroller = Slot::default();
    let mut ui = ui_with(div().h(100.).overflow_y_scroll().slot(&scroller).child(div().h(300.)));
    let container = scroller.get().unwrap();
    ui.scroll_to(container, 20.);
    ui.scroll_to(container, f32::NAN);
    assert_eq!(ui.scroll_y(container), Some(20.));
    ui.scroll_to(container, f32::INFINITY);
    assert_eq!(ui.scroll_y(container), Some(20.));
}

#[test]
fn a_wheel_with_a_nan_or_infinite_delta_changes_nothing() {
    let scroller = Slot::default();
    let mut ui = ui_with(div().h(100.).overflow_y_scroll().slot(&scroller).child(div().h(300.)));
    let container = scroller.get().unwrap();
    ui.dispatch(Event::Scroll { pos: point(5., 5.), delta: point(0., f32::NAN) });
    ui.dispatch(Event::Scroll { pos: point(5., 5.), delta: point(0., f32::INFINITY) });
    assert_eq!(ui.scroll_y(container), Some(0.));
}

// Focus paint and hidden nodes.

#[test]
fn a_text_input_shows_its_focus_paint_by_a_press_from_code_and_with_tab() {
    let focus = rgb(0x111111);
    let (mut ui, id) = input(text_input("abc").w(100.).focus_bg(focus));
    assert_ne!(shown_bg(&ui, id), focus);
    press(&mut ui, point(5., 5.));
    release(&mut ui, point(5., 5.));
    assert_eq!(shown_bg(&ui, id), focus, "a press shows it");
    ui.blur();
    ui.prepare();
    ui.focus(id);
    ui.prepare();
    assert_eq!(shown_bg(&ui, id), focus, "a focus from code shows it");
    ui.blur();
    ui.prepare();
    ui.focus_next();
    ui.prepare();
    assert_eq!(shown_bg(&ui, id), focus, "Tab shows it");
}

#[test]
fn a_plain_focusable_node_still_shows_its_focus_paint_only_after_tab() {
    let focus = rgb(0x222222);
    let slot = Slot::default();
    let mut ui = ui_with(div().w(50.).h(20.).focusable().focus_bg(focus).slot(&slot));
    let id = slot.get().unwrap();
    ui.dispatch(Event::MouseDown { pos: point(5., 5.) });
    ui.dispatch(Event::MouseUp { pos: point(5., 5.) });
    ui.prepare();
    assert_eq!(ui.focused(), Some(id));
    assert_ne!(shown_bg(&ui, id), focus, "a press does not show it");
    ui.focus_next();
    ui.prepare();
    assert_eq!(shown_bg(&ui, id), focus);
}

#[test]
fn a_hidden_node_does_not_take_the_focus_from_code() {
    let slot = Slot::default();
    let mut ui = ui_with(div().hidden().child(div().focusable().slot(&slot)));
    ui.focus(slot.get().unwrap());
    assert_eq!(ui.focused(), None);
}

#[test]
fn a_node_under_a_hidden_ancestor_does_not_take_the_focus_either_when_the_ancestor_is_hidden_later() {
    let (outer, inner) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().child(div().slot(&outer).child(div().focusable().slot(&inner))));
    ui.set_style(outer.get().unwrap(), |s| s.display = style::Display::None);
    ui.prepare();
    ui.focus(inner.get().unwrap());
    assert_eq!(ui.focused(), None);
}

#[test]
fn focus_visible_shows_the_focus_paint_and_reveals_the_node() {
    let focus = rgb(0x333333);
    let (list, item) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().w(100.).h(50.).overflow_y_scroll().slot(&list).child(
        div().h(200.).child(div().absolute().left(0.).top(150.).w(20.).h(20.).focusable().focus_bg(focus).slot(&item)),
    ));
    let id = item.get().unwrap();
    ui.focus_visible(id);
    ui.prepare();
    assert_eq!(ui.focused(), Some(id));
    assert_eq!(shown_bg(&ui, id), focus, "it shows the focus paint, as Tab does");
    let view = ui.bounds(list.get().unwrap()).unwrap();
    let r = ui.bounds(id).unwrap();
    assert!(r.y >= view.y && r.bottom() <= view.y + 50., "revealed: {r:?} in {view:?}");
}

#[test]
fn focus_visible_does_nothing_for_a_node_that_cannot_take_the_focus() {
    let slot = Slot::default();
    let mut ui = ui_with(div().child(div().hidden().child(div().focusable().slot(&slot))));
    ui.focus_visible(slot.get().unwrap());
    assert_eq!(ui.focused(), None);
    let plain = Slot::default();
    let mut ui = ui_with(div().child(div().slot(&plain)));
    ui.focus_visible(plain.get().unwrap());
    assert_eq!(ui.focused(), None);
}

#[test]
fn the_caret_is_reported_where_a_base_transform_draws_it() {
    let (plain, id) = input(text_input("abc").w(100.));
    let (mut scaled, sid) = input(text_input("abc").w(100.).scale(2.));
    let mut plain = plain;
    plain.focus(id);
    scaled.focus(sid);
    plain.prepare();
    scaled.prepare();
    let (caret, centre) = (plain.caret_rect(id).unwrap(), plain.bounds(id).unwrap().center());
    let drawn = scaled.caret_rect(sid).unwrap();
    let expected = Rect::new(
        centre.x + (caret.x - centre.x) * 2.,
        centre.y + (caret.y - centre.y) * 2.,
        caret.w * 2.,
        caret.h * 2.,
    );
    assert!(
        (drawn.x - expected.x).abs() < 1e-3
            && (drawn.y - expected.y).abs() < 1e-3
            && (drawn.h - expected.h).abs() < 1e-3,
        "{drawn:?} vs {expected:?}"
    );
}

// The wheel handlers of `on_wheel`.

/// A 100 by 100 scroll box of 300 px content, holding `inner` as its first child.
fn scroll_box_with(inner: El) -> (Ui, NodeId, NodeId) {
    let (scroller, slot) = (Slot::default(), Slot::default());
    let ui = ui_with(
        div().w(100.).h(100.).overflow_y_scroll().slot(&scroller).child(inner.slot(&slot)).child(div().h(300.)),
    );
    (ui, slot.get().unwrap(), scroller.get().unwrap())
}

#[test]
fn an_on_wheel_handler_gets_the_node_and_the_delta_and_its_true_stops_the_scroll() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let (mut ui, id, container) = scroll_box_with(div().h(40.).on_wheel(move |_, n, d| {
        s.borrow_mut().push((n, d));
        true
    }));
    let bounds = ui.bounds(id).unwrap();
    assert!(ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) }));
    assert_eq!(*seen.borrow(), vec![(id, point(0., 30.))]);
    assert_eq!(ui.scroll_y(container), Some(0.), "the handler took the wheel before the scroll box");
}

#[test]
fn an_on_wheel_handler_that_returns_false_lets_the_scroll_box_scroll() {
    let (mut ui, id, container) = scroll_box_with(div().h(40.).on_wheel(|_, _, _| false));
    let bounds = ui.bounds(id).unwrap();
    assert!(ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) }));
    assert_eq!(ui.scroll_y(container), Some(30.));
}

#[test]
fn every_on_wheel_handler_of_a_node_runs_even_after_one_takes_the_wheel() {
    let calls = Rc::new(Cell::new(0));
    let (a, b) = (calls.clone(), calls.clone());
    let (mut ui, id, container) = scroll_box_with(
        div()
            .h(40.)
            .on_wheel(move |_, _, _| {
                a.set(a.get() + 1);
                true
            })
            .on_wheel(move |_, _, _| {
                b.set(b.get() + 1);
                false
            }),
    );
    let bounds = ui.bounds(id).unwrap();
    assert!(ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) }));
    assert_eq!(calls.get(), 2);
    assert_eq!(ui.scroll_y(container), Some(0.));
}

#[test]
fn the_wheel_walks_up_to_an_ancestor_handler_when_nothing_below_takes_it() {
    let seen = Rc::new(Cell::new(None));
    let s = seen.clone();
    let outer = Slot::default();
    let (mut ui, id) = {
        let slot = Slot::default();
        let ui = ui_with(
            div()
                .w(100.)
                .h(100.)
                .on_wheel(move |_, n, _| {
                    s.set(Some(n));
                    true
                })
                .slot(&outer)
                .child(div().w(100.).h(40.).slot(&slot)),
        );
        (ui, slot.get().unwrap())
    };
    let bounds = ui.bounds(id).unwrap();
    assert!(ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) }));
    assert_eq!(seen.get(), outer.get());
}

#[test]
fn an_inner_scroll_box_that_moves_ends_the_walk_before_an_outer_handler() {
    let outer_called = Rc::new(Cell::new(false));
    let o = outer_called.clone();
    let (scroller, slot) = (Slot::default(), Slot::default());
    let mut ui = ui_with(
        div()
            .w(200.)
            .h(200.)
            .on_wheel(move |_, _, _| {
                o.set(true);
                true
            })
            .child(div().w(100.).h(100.).overflow_y_scroll().slot(&scroller).child(div().h(300.).slot(&slot))),
    );
    let id = slot.get().unwrap();
    let bounds = ui.bounds(id).unwrap();
    assert!(ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) }));
    assert_eq!(ui.scroll_y(scroller.get().unwrap()), Some(30.));
    assert!(!outer_called.get());
}

#[test]
fn an_on_wheel_handler_may_remove_its_own_node() {
    let seen = Rc::new(Cell::new(false));
    let (s, slot) = (seen.clone(), Slot::default());
    let (mut ui, _) = {
        let outer = Slot::default();
        let ui = ui_with(
            div()
                .w(100.)
                .h(100.)
                .on_wheel(move |_, _, _| {
                    s.set(true);
                    true
                })
                .slot(&outer)
                .child(div().w(100.).h(40.).slot(&slot).on_wheel(|ui, id, _| {
                    ui.remove(id);
                    false
                })),
        );
        (ui, outer.get().unwrap())
    };
    let id = slot.get().unwrap();
    let bounds = ui.bounds(id).unwrap();
    assert!(ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) }));
    assert!(seen.get(), "the walk goes on to the parent after the node is removed");
}

#[test]
fn a_wheel_with_a_delta_that_is_not_finite_calls_no_handler() {
    let calls = Rc::new(Cell::new(0));
    let c = calls.clone();
    let (mut ui, id, _) = scroll_box_with(div().h(40.).on_wheel(move |_, _, _| {
        c.set(c.get() + 1);
        true
    }));
    let bounds = ui.bounds(id).unwrap();
    assert!(!ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(f32::NAN, 1.) }));
    assert_eq!(calls.get(), 0);
}

// Undo and redo.

#[test]
fn undo_and_redo_give_back_the_text_the_caret_and_the_selection() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "abc");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!((text_of(&ui, id), ui.input_selection(id)), (String::new(), Some(0..0)));
    assert!(ui.edit(EditCommand::Redo));
    assert_eq!((text_of(&ui, id), ui.input_selection(id)), ("abc".to_string(), Some(3..3)));
    assert!(!ui.edit(EditCommand::Redo));
}

#[test]
fn undo_restores_the_selection_that_the_step_replaced() {
    let (mut ui, id) = input(text_input("abc"));
    ui.focus(id);
    ui.set_input_selection(id, 0..3);
    assert!(insert(&mut ui, "x"));
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!((text_of(&ui, id), ui.input_selection(id)), ("abc".to_string(), Some(0..3)));
}

#[test]
fn undo_and_redo_call_on_change_once_each_and_nothing_to_undo_does_nothing() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("").on_change(handler));
    ui.focus(id);
    assert!(!ui.edit(EditCommand::Undo));
    assert_eq!(count.get(), 0);
    insert(&mut ui, "ab");
    ui.edit(EditCommand::Undo);
    ui.edit(EditCommand::Redo);
    assert_eq!(count.get(), 3);
}

#[test]
fn can_undo_and_can_redo_are_false_for_a_node_that_is_not_an_input() {
    let (field, plain) = (Slot::default(), Slot::default());
    let mut ui =
        ui_with(div().size_full().flex_col().child(text_input("").slot(&field)).child(text("label").slot(&plain)));
    let (id, other) = (field.get().unwrap(), plain.get().unwrap());
    ui.focus(id);
    insert(&mut ui, "a");
    assert!(ui.can_undo(id));
    assert!(!ui.can_redo(id));
    assert!(!ui.can_undo(other) && !ui.can_redo(other));
}

#[test]
fn a_move_ends_a_typed_step() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    mv(&mut ui, Motion::Left, false);
    insert(&mut ui, "c");
    assert_eq!(text_of(&ui, id), "acb");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "ab");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "");
}

#[test]
fn a_composition_is_one_step_and_nothing_undoes_while_text_is_marked() {
    let (mut ui, id) = input(text_input("ab"));
    ui.focus(id);
    ui.edit(EditCommand::Mark { text: "xy".into(), selected: 2..2 });
    assert!(!ui.can_undo(id) && !ui.can_redo(id));
    assert!(!ui.edit(EditCommand::Undo));
    insert(&mut ui, "z");
    assert_eq!(text_of(&ui, id), "abz");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "ab");
    assert!(!ui.can_undo(id));
}

#[test]
fn a_paste_is_a_step_of_its_own_and_typing_does_not_join_it() {
    let clip = Rc::new(RefCell::new(Some("xy".to_string())));
    let (mut ui, id) = input(text_input(""));
    ui.set_clipboard(Box::new(Shared(clip)));
    ui.focus(id);
    insert(&mut ui, "a");
    ui.edit(EditCommand::Paste);
    insert(&mut ui, "b");
    assert_eq!(text_of(&ui, id), "axyb");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "axy");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "a");
}

#[test]
fn copy_makes_no_step() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    mv(&mut ui, Motion::Start, true);
    assert!(!ui.edit(EditCommand::Copy));
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "");
    assert!(!ui.can_undo(id));
}

#[test]
fn set_input_text_forgets_the_steps() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    ui.set_input_text(id, "x");
    assert!(!ui.can_undo(id));
}

#[test]
fn the_steps_stay_when_the_focus_leaves_and_go_with_the_input() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().size_full().flex_col().child(text_input("").slot(&a)).child(text_input("").slot(&b)));
    let (first, second) = (a.get().unwrap(), b.get().unwrap());
    ui.focus(first);
    insert(&mut ui, "ab");
    ui.focus(second);
    ui.focus(first);
    assert!(ui.can_undo(first));
    ui.remove(first);
    assert!(!ui.can_undo(first));
}

#[test]
fn an_access_set_text_is_one_step_that_undo_takes_back() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("abc").on_change(handler));
    ui.focus(id);
    insert(&mut ui, "d");
    assert!(ui.access_set_text(id, "xyz"));
    assert_eq!(text_of(&ui, id), "xyz");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "abcd");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "abc");
    assert_eq!(count.get(), 4);
}

#[test]
fn undo_brings_the_caret_into_view() {
    let (mut ui, id) = input(text_input("").w(80.));
    ui.focus(id);
    insert(&mut ui, "abcdefghijklmnopqrstuvwxyz");
    mv(&mut ui, Motion::Start, false);
    insert(&mut ui, "Z");
    mv(&mut ui, Motion::End, false);
    assert!(ui.edit(EditCommand::Undo));
    let bounds = ui.bounds(id).unwrap();
    let caret = ui.caret_rect(id).unwrap();
    assert!(caret.x >= bounds.x && caret.right() <= bounds.right(), "caret {caret:?} in {bounds:?}");
    assert_eq!(ui.input_selection(id), Some(0..0));
}

#[test]
fn a_typed_replacement_that_shares_letters_with_the_old_text_undoes_to_the_text_before() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    ui.set_input_selection(id, 0..2);
    insert(&mut ui, "b");
    insert(&mut ui, "d");
    assert_eq!(text_of(&ui, id), "bd");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "ab");
}

#[test]
fn a_selection_that_changes_nothing_does_not_end_the_step() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    ui.set_input_selection(id, 2..2);
    insert(&mut ui, "c");
    assert_eq!(text_of(&ui, id), "abc");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "");
}

#[test]
fn deleting_a_selection_is_a_step_of_its_own_that_a_backspace_does_not_join() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "abcde");
    ui.edit(EditCommand::Delete(Motion::Left));
    assert_eq!(text_of(&ui, id), "abcd");
    ui.set_input_selection(id, 1..3);
    ui.edit(EditCommand::Delete(Motion::Left));
    assert_eq!(text_of(&ui, id), "ad");
    ui.edit(EditCommand::Delete(Motion::Left));
    assert_eq!(text_of(&ui, id), "d");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "ad");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "abcd");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "abcde");
}

#[test]
fn an_empty_mark_ends_the_composition_so_undo_works_after_it() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    ui.edit(EditCommand::Mark { text: "xy".into(), selected: 2..2 });
    ui.edit(EditCommand::Mark { text: String::new(), selected: 0..0 });
    assert_eq!(text_of(&ui, id), "ab");
    assert!(ui.can_undo(id));
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "");
}

#[test]
fn undo_and_redo_do_nothing_while_text_is_marked() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    ui.edit(EditCommand::Mark { text: "x".into(), selected: 1..1 });
    assert!(!ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "abx");
    assert!(!ui.edit(EditCommand::Redo));
    assert_eq!(text_of(&ui, id), "abx");
}

#[test]
fn a_delete_that_changes_nothing_does_not_end_a_composition() {
    let (mut ui, id) = input(text_input("ab"));
    ui.focus(id);
    ui.edit(EditCommand::Mark { text: "x".into(), selected: 1..1 });
    assert!(!ui.edit(EditCommand::Delete(Motion::Right)));
    ui.edit(EditCommand::Mark { text: "xy".into(), selected: 2..2 });
    insert(&mut ui, "z");
    assert_eq!(text_of(&ui, id), "abz");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "ab");
    assert!(!ui.can_undo(id));
}

#[test]
fn a_lost_focus_ends_the_step_even_when_the_focus_comes_back_at_once() {
    let (mut ui, id) = input(text_input(""));
    ui.focus(id);
    insert(&mut ui, "ab");
    ui.blur();
    ui.focus(id);
    insert(&mut ui, "c");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, id), "ab");
}

#[test]
fn a_focus_that_moves_to_another_input_and_back_ends_the_step() {
    let (a, b) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().size_full().flex_col().child(text_input("").slot(&a)).child(text_input("").slot(&b)));
    let (first, second) = (a.get().unwrap(), b.get().unwrap());
    ui.focus(first);
    insert(&mut ui, "ab");
    ui.focus(second);
    ui.focus(first);
    insert(&mut ui, "c");
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!(text_of(&ui, first), "ab");
}

#[test]
fn undo_and_redo_do_not_call_on_change_when_the_text_is_the_same() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("ab").on_change(handler));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::End, true);
    insert(&mut ui, "a");
    insert(&mut ui, "b");
    assert_eq!((text_of(&ui, id), count.get()), ("ab".to_string(), 2));
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!((text_of(&ui, id), ui.input_selection(id), count.get()), ("ab".to_string(), Some(0..2), 2));
    assert!(ui.edit(EditCommand::Redo));
    assert_eq!((text_of(&ui, id), count.get()), ("ab".to_string(), 2));
}

#[test]
fn redo_returns_false_when_the_step_leaves_the_text_caret_and_selection_as_they_are() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("ab").on_change(handler));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::End, true);
    insert(&mut ui, "a");
    insert(&mut ui, "b");
    assert_eq!((text_of(&ui, id), count.get()), ("ab".to_string(), 2));
    assert!(ui.edit(EditCommand::Undo));
    assert_eq!((text_of(&ui, id), count.get()), ("ab".to_string(), 2), "undo: same text, no on_change");
    mv(&mut ui, Motion::End, false);
    assert!(!ui.edit(EditCommand::Redo));
    assert_eq!((text_of(&ui, id), count.get()), ("ab".to_string(), 2));
    assert!(ui.can_undo(id) && !ui.can_redo(id));
}

#[test]
fn undo_returns_false_when_the_step_leaves_the_text_caret_and_selection_as_they_are() {
    let (count, handler) = counter();
    let (mut ui, id) = input(text_input("ab").on_change(handler));
    ui.focus(id);
    mv(&mut ui, Motion::Start, false);
    mv(&mut ui, Motion::End, true);
    insert(&mut ui, "a");
    insert(&mut ui, "b");
    ui.set_input_selection(id, 0..2);
    assert!(!ui.edit(EditCommand::Undo));
    assert_eq!((text_of(&ui, id), count.get()), ("ab".to_string(), 2));
    assert!(!ui.can_undo(id) && ui.can_redo(id));
}

// Sideways scrolling: the wheel's x and y go apart, and each goes to the nearest container that can move that way.

#[test]
fn a_horizontal_wheel_moves_an_x_scroll_container_and_calls_on_scroll_once() {
    let (calls, slot) = (Rc::new(Cell::new(0)), Slot::default());
    let k = calls.clone();
    let mut ui = ui_with(
        div()
            .w(100.)
            .h(50.)
            .overflow_x_scroll()
            .slot(&slot)
            .on_scroll(move |_, _| k.set(k.get() + 1))
            .child(div().w(300.).h(20.)),
    );
    let id = slot.get().unwrap();
    let b = ui.bounds(id).unwrap();
    ui.dispatch(Event::Scroll { pos: point(b.x + 5., b.y + 5.), delta: point(30., 0.) });
    assert_eq!(ui.scroll_x(id), Some(30.));
    assert_eq!(calls.get(), 1);
}

#[test]
fn one_wheel_event_moves_an_inner_container_sideways_and_an_outer_one_down() {
    let (inner, outer) = (Slot::default(), Slot::default());
    let mut ui =
        ui_with(div().w(200.).h(100.).overflow_y_scroll().slot(&outer).child(
            div().h(400.).child(div().w(200.).h(50.).overflow_x_scroll().slot(&inner).child(div().w(400.).h(20.))),
        ));
    let (x, y) = (inner.get().unwrap(), outer.get().unwrap());
    let b = ui.bounds(x).unwrap();
    ui.dispatch(Event::Scroll { pos: point(b.x + 5., b.y + 5.), delta: point(30., 30.) });
    assert_eq!(ui.scroll_x(x), Some(30.), "the inner container takes the x");
    assert_eq!(ui.scroll_y(y), Some(30.), "the outer one takes the y the inner one cannot move");
}

#[test]
fn at_its_sideways_end_a_container_leaves_the_x_to_the_next_one_out() {
    let (inner, outer) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().w(200.).h(100.).overflow_scroll().slot(&outer).child(
        div().w(400.).h(300.).child(div().w(200.).h(50.).overflow_x_scroll().slot(&inner).child(div().w(400.).h(20.))),
    ));
    let (x, y) = (inner.get().unwrap(), outer.get().unwrap());
    ui.scroll_to_x(x, 1e9);
    let b = ui.bounds(x).unwrap();
    ui.dispatch(Event::Scroll { pos: point(b.x + 5., b.y + 5.), delta: point(30., 0.) });
    assert_eq!(ui.scroll_x(x), Some(200.), "the inner container is at its end");
    assert_eq!(ui.scroll_metrics(y).unwrap().offset.x, 30., "the outer one moves sideways");
}

#[test]
fn a_container_that_moves_both_ways_for_one_event_calls_on_scroll_once() {
    let (calls, slot) = (Rc::new(Cell::new(0)), Slot::default());
    let k = calls.clone();
    let mut ui = ui_with(
        div()
            .w(100.)
            .h(50.)
            .overflow_scroll()
            .slot(&slot)
            .on_scroll(move |_, _| k.set(k.get() + 1))
            .child(div().w(300.).h(200.)),
    );
    let id = slot.get().unwrap();
    let b = ui.bounds(id).unwrap();
    ui.dispatch(Event::Scroll { pos: point(b.x + 5., b.y + 5.), delta: point(20., 20.) });
    assert_eq!(ui.scroll_metrics(id).unwrap().offset, point(20., 20.));
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_vertical_container_takes_no_sideways_wheel() {
    let slot = Slot::default();
    let mut ui = ui_with(div().w(100.).h(50.).overflow_y_scroll().slot(&slot).child(div().w(300.).h(200.)));
    let id = slot.get().unwrap();
    let b = ui.bounds(id).unwrap();
    ui.dispatch(Event::Scroll { pos: point(b.x + 5., b.y + 5.), delta: point(30., 0.) });
    assert_eq!(ui.scroll_metrics(id).unwrap().offset, point(0., 0.));
}

#[test]
fn scroll_to_x_clamps_and_ignores_nan_infinity_a_stale_id_and_a_node_without_a_layer() {
    let (slot, plain) = (Slot::default(), Slot::default());
    let mut ui = ui_with(
        div()
            .w(100.)
            .h(50.)
            .overflow_x_scroll()
            .slot(&slot)
            .child(div().w(300.).h(20.))
            .child(div().w(10.).h(10.).slot(&plain)),
    );
    let id = slot.get().unwrap();
    ui.scroll_to_x(id, 20.);
    ui.scroll_to_x(id, f32::NAN);
    ui.scroll_to_x(id, f32::INFINITY);
    assert_eq!(ui.scroll_x(id), Some(20.));
    ui.scroll_to_x(id, -5.);
    assert_eq!(ui.scroll_x(id), Some(0.));
    ui.scroll_to_x(id, 1e9);
    assert_eq!(ui.scroll_x(id), Some(200.));
    ui.scroll_to_x(plain.get().unwrap(), 5.);
    assert_eq!(ui.scroll_x(plain.get().unwrap()), None);
    ui.remove(id);
    ui.scroll_to_x(id, 10.);
}

#[test]
fn scroll_to_leaves_x_alone_and_scroll_to_x_leaves_y_alone() {
    let slot = Slot::default();
    let mut ui = ui_with(div().w(100.).h(50.).overflow_scroll().slot(&slot).child(div().w(300.).h(200.)));
    let id = slot.get().unwrap();
    ui.scroll_to_x(id, 50.);
    ui.scroll_to(id, 60.);
    assert_eq!(ui.scroll_metrics(id).unwrap().offset, point(50., 60.));
    ui.scroll_to_x(id, 70.);
    assert_eq!(ui.scroll_y(id), Some(60.));
}

#[test]
fn a_layout_that_shortens_the_content_clamps_x_and_calls_on_scroll_once() {
    let (calls, slot, child) = (Rc::new(Cell::new(0)), Slot::default(), Slot::default());
    let k = calls.clone();
    let mut ui = ui_with(
        div()
            .w(100.)
            .h(50.)
            .overflow_x_scroll()
            .slot(&slot)
            .on_scroll(move |_, _| k.set(k.get() + 1))
            .child(div().w(300.).h(20.).slot(&child)),
    );
    let id = slot.get().unwrap();
    ui.scroll_to_x(id, 200.);
    ui.set_style(child.get().unwrap(), |s| s.size.width = style::Dimension::Length(150.));
    ui.prepare();
    assert_eq!(ui.scroll_x(id), Some(50.));
    assert_eq!(calls.get(), 2, "one call for the scroll and one for the clamp");
}

#[test]
fn a_node_is_hit_and_placed_where_the_sideways_offset_draws_it() {
    let (slot, second) = (Slot::default(), Slot::default());
    let mut ui = ui_with(
        div().w(100.).h(50.).overflow_x_scroll().slot(&slot).child(
            div()
                .w(300.)
                .h(20.)
                .child(div().absolute().left(0.).top(0.).w(100.).h(20.))
                .child(div().absolute().left(200.).top(0.).w(100.).h(20.).slot(&second)),
        ),
    );
    let (container, b) = (slot.get().unwrap(), second.get().unwrap());
    ui.scroll_to_x(container, 150.);
    let view = ui.bounds(container).unwrap();
    assert_eq!(ui.bounds(b).unwrap().x, view.x + 50.);
    assert_eq!(ui.hit_test(point(view.x + 60., view.y + 5.)), Some(b));
}

#[test]
fn the_pointer_shapes_are_shown_as_the_node_sets_them() {
    let shapes =
        [Cursor::Crosshair, Cursor::Grab, Cursor::Grabbing, Cursor::NotAllowed, Cursor::ResizeX, Cursor::ResizeY];
    for shape in shapes {
        let mut ui = ui_with(div().w(100.).h(100.).cursor(shape));
        ui.dispatch(Event::MouseMove { pos: point(50., 50.) });
        assert_eq!(ui.cursor(), shape);
    }
}

// Passwords.

/// What the field of the input holds, which is all that is shaped and drawn.
fn drawn_text(ui: &Ui, id: NodeId) -> String {
    ui.nodes[ui.resolve(field(ui, id)).unwrap() as usize].text.as_ref().unwrap().text.to_string()
}

#[test]
fn a_password_draws_a_dot_for_each_char_and_edits_the_text() {
    // The last letter is two chars.
    let (mut ui, id) = input(text_input("h\u{e9}\u{1f600}e\u{301}").password().w(300.));
    assert_eq!((drawn_text(&ui, id).as_str(), text_of(&ui, id).as_str()), ("•••••", "h\u{e9}\u{1f600}e\u{301}"));
    assert_eq!(ui.input_stops(id), [0, 1, 3, 7, 8, 10]);
    click(&mut ui, point(2. * CHAR + 1., 5.));
    assert_eq!(ui.input_selection(id), Some(3..3));
    assert_eq!(ui.caret_rect(id).map(|r| r.x), Some(2. * CHAR));
    insert(&mut ui, "x");
    mv(&mut ui, Motion::Right, true);
    assert_eq!(ui.input_selection(id), Some(4..8));
    assert_eq!(ui.input_rects(id, 4..8).iter().map(|r| (r.x, r.w)).collect::<Vec<_>>(), [(3. * CHAR, CHAR)]);
    ui.edit(EditCommand::Delete(Motion::Left));
    assert_eq!((drawn_text(&ui, id).as_str(), text_of(&ui, id).as_str()), ("•••••", "h\u{e9}xe\u{301}"));
    ui.edit(EditCommand::Undo);
    assert_eq!(drawn_text(&ui, id), "••••••");
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 1..1 });
    assert_eq!(drawn_text(&ui, id), "•••••••", "a composed text is hidden too");
    ui.set_input_text(id, "");
    assert_eq!(drawn_text(&ui, id), "");
}

#[test]
fn a_password_is_pasted_and_never_copied_or_cut() {
    let store = Rc::new(RefCell::new(Some("pasted".to_string())));
    let (changes, change) = counter();
    let (mut ui, id) = input(text_input("").password().on_change(change));
    ui.set_clipboard(Box::new(Shared(store.clone())));
    ui.focus(id);
    assert!(ui.edit(EditCommand::Paste));
    *store.borrow_mut() = Some("before".into());
    for shown in [false, true] {
        ui.set_password_shown(id, shown);
        ui.edit(EditCommand::SelectAll);
        assert!(!ui.edit(EditCommand::Copy) && !ui.edit(EditCommand::Cut));
        assert_eq!((store.borrow().as_deref(), text_of(&ui, id).as_str()), (Some("before"), "pasted"));
    }
    assert_eq!(changes.get(), 1);
}

#[test]
fn nothing_goes_by_the_words_of_a_password() {
    for shown in [false, true] {
        let (mut ui, id) = input(text_input("one two three").password().w(300.));
        ui.set_password_shown(id, shown);
        let start = ui.now;
        for k in 0..2 {
            ui.advance_to(start + Duration::from_millis(100 * k));
            click(&mut ui, point(34., 5.));
        }
        assert_eq!(ui.input_selection(id), Some(0..13), "a double click selects all of it");
        ui.set_input_selection(id, 5..5);
        mv(&mut ui, Motion::WordRight, false);
        assert_eq!(ui.input_selection(id), Some(13..13));
        ui.set_input_selection(id, 5..5);
        mv(&mut ui, Motion::WordLeft, true);
        assert_eq!(ui.input_selection(id), Some(0..5));
        ui.set_input_selection(id, 5..5);
        ui.edit(EditCommand::Delete(Motion::WordRight));
        assert_eq!(text_of(&ui, id), "one t");
        ui.edit(EditCommand::Delete(Motion::WordLeft));
        assert_eq!(text_of(&ui, id), "");
    }
}

#[test]
fn undo_takes_back_all_that_was_typed_of_a_password_and_not_a_word() {
    for shown in [false, true] {
        let (mut ui, id) = input(text_input("").password().w(300.));
        ui.set_password_shown(id, shown);
        ui.focus(id);
        for letter in "one two three".chars() {
            insert(&mut ui, &letter.to_string());
        }
        assert!(ui.edit(EditCommand::Undo));
        assert_eq!(text_of(&ui, id), "");
        assert!(ui.edit(EditCommand::Redo));
        assert_eq!(text_of(&ui, id), "one two three");
    }
}

#[test]
fn a_password_is_one_line_in_whatever_order_it_is_said() {
    for el in [text_input("a\nb").password().multiline(), text_input("a\nb").multiline().password()] {
        let (submits, submit) = counter();
        let (mut ui, id) = input(el.on_submit(submit));
        ui.focus(id);
        ui.edit(EditCommand::LineBreak);
        assert_eq!((text_of(&ui, id).as_str(), submits.get()), ("a b", 1));
        assert_eq!(ui.input_lines(id).len(), 1);
    }
}

#[test]
fn a_password_that_is_shown_draws_its_text_until_it_is_hidden_again() {
    let (mut ui, id) = input(text_input("a\u{e9}b").password().w(300.));
    ui.focus(id);
    ui.set_input_selection(id, 1..3);
    let caret = ui.caret_rect(id);
    ui.set_password_shown(id, true);
    ui.prepare();
    assert_eq!((drawn_text(&ui, id).as_str(), ui.input_selection(id)), ("a\u{e9}b", Some(1..3)));
    assert_eq!(ui.caret_rect(id), caret);
    ui.blur();
    insert(&mut ui, "x");
    ui.set_input_text(id, "other");
    assert_eq!(drawn_text(&ui, id), "other", "it stays shown without the focus and with another text");
    ui.set_password_shown(id, false);
    assert_eq!(drawn_text(&ui, id), "•••••");
    ui.prepare();
    ui.set_password_shown(id, false);
    assert!(!ui.wants_frame(), "it was hidden already");
}

#[test]
fn only_a_password_input_is_one() {
    let (mut ui, id) = input(text_input("ab"));
    ui.set_password_shown(id, false);
    let page = ui.root();
    ui.set_password_shown(page, true);
    assert_eq!(drawn_text(&ui, id), "ab");
    assert!(!ui.is_password(id) && !ui.is_password(page));
    let (ui, id) = input(text_input("ab").password());
    assert!(ui.is_password(id));
}

#[test]
fn an_empty_password_shows_its_placeholder() {
    let (ui, id) = input(text_input("").password().placeholder("Password").w(300.));
    let letters = field_layer(&ui, id).iter().filter(|i| i.kind != KIND_QUAD).count();
    assert_eq!(letters, "Password".len());
}

#[test]
fn an_edit_that_the_app_uses_does_not_reach_the_input() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let el = text_input("ab").on_edit(move |_, _, command| {
        s.borrow_mut().push(command.clone());
        matches!(command, EditCommand::Insert(t) if t == "x") || *command == EditCommand::Undo
    });
    let (mut ui, id) = input(el);
    ui.focus(id);
    assert!(insert(&mut ui, "x"), "it counts as used");
    assert_eq!(text_of(&ui, id), "ab");
    insert(&mut ui, "y");
    assert_eq!(text_of(&ui, id), "aby", "one that the app leaves is made");
    ui.edit(EditCommand::Undo);
    assert_eq!(text_of(&ui, id), "aby");
    assert_eq!(seen.borrow().len(), 3);
}

#[test]
fn the_app_may_change_the_input_or_remove_it_while_it_takes_an_edit() {
    let el = text_input("").on_edit(|ui, id, command| {
        let EditCommand::Insert(text) = command else { return false };
        ui.set_input_text(id, &text.to_uppercase());
        true
    });
    let (mut ui, id) = input(el);
    ui.focus(id);
    insert(&mut ui, "ab");
    insert(&mut ui, "cd");
    assert_eq!(text_of(&ui, id), "CD");
    let el = text_input("").on_edit(|ui, id, _| {
        ui.remove(id);
        false
    });
    let (mut ui, id) = input(el);
    ui.focus(id);
    insert(&mut ui, "ab");
    assert!(!ui.is_live(id));
}

#[test]
fn an_input_with_keys_first_gives_a_key_to_its_handler_before_it_types_it() {
    let keys = Rc::new(RefCell::new(Vec::new()));
    let build = |first: bool| {
        let k = keys.clone();
        let el = text_input("").on_key(move |_, _, key| {
            k.borrow_mut().push(key.name.clone());
            key.name == "up"
        });
        input(if first { el.keys_first() } else { el })
    };
    let key = |name: &str| Key { name: name.into(), ..Default::default() };
    let (mut ui, id) = build(false);
    ui.focus(id);
    assert!(!ui.key_first(&key("up")));
    assert!(keys.borrow().is_empty());
    let (mut ui, id) = build(true);
    assert!(!ui.key_first(&key("up")), "without the focus it gets none");
    ui.focus(id);
    assert!(ui.key_first(&key("up")));
    assert!(!ui.key_first(&key("a")), "a key that the handler leaves is typed");
    ui.edit(EditCommand::Mark { text: "ni".into(), selected: 2..2 });
    assert!(!ui.key_first(&key("up")), "the input method has the keys while it composes");
    assert_eq!(*keys.borrow(), ["up", "a"]);
}

#[test]
fn the_caret_has_its_own_colour_when_it_is_given_one() {
    let red = rgb(0xff0000);
    let (mut ui, id) = input(text_input("a").text_color(Color::TRANSPARENT).caret_color(red));
    ui.focus(id);
    ui.prepare();
    let layer = field_layer(&ui, id);
    assert!(layer.iter().any(|i| i.kind == KIND_QUAD && i.color == red.pack_premul()));
}

#[test]
fn the_app_says_what_can_be_undone_when_it_makes_the_edits() {
    let (mut ui, id) = input(text_input(""));
    assert!(!ui.can_undo(id) && !ui.can_redo(id));
    ui.set_input_steps(id, true, false);
    assert!(ui.can_undo(id) && !ui.can_redo(id));
}

#[test]
fn a_point_of_the_window_gives_the_byte_of_a_text() {
    let slot = Slot::default();
    let mut ui = ui_with(div().pl(10.).pt(20.).child(text("a\u{e9}b").slot(&slot)));
    let id = slot.get().unwrap();
    let at = |ui: &mut Ui, x: f32| ui.text_offset_at(id, point(x, 25.));
    assert_eq!(at(&mut ui, 0.), Some(0));
    assert_eq!(at(&mut ui, 10. + CHAR + 1.), Some(1));
    assert_eq!(at(&mut ui, 10. + 2. * CHAR), Some(3));
    assert_eq!(at(&mut ui, 500.), Some(4));
    let root = ui.root();
    assert_eq!(ui.text_offset_at(root, point(0., 0.)), None);
}

#[test]
fn a_text_is_as_wide_without_a_node_as_with_one() {
    let slot = Slot::default();
    let mut ui = ui_with(div().flex_row().child(text("some words").text_size(20.).slot(&slot)));
    let node = slot.get().unwrap();
    let style = crate::text::TextStyle { size: 20., ..Default::default() };
    let nodes = ui.node_count();
    assert_eq!(ui.text_width("some words", &style), ui.bounds(node).unwrap().w);
    assert_eq!((ui.text_width("", &style), ui.node_count()), (0., nodes));
}
