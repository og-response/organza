//! Text inputs on the headless `FakeText` backend: every character is 8
//! logical pixels wide at the default size of 16, and a line is 25.9 high.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crate::edit::{Clipboard, EditCommand, Motion};
use crate::geom::Point;
use crate::scene::{KIND_QUAD, NO_CLIP};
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
    assert!(ui.edit(EditCommand::Newline));
    assert_eq!((submits.get(), changes.get(), text_of(&ui, id).as_str()), (1, 0, "ab"));
}

#[test]
fn newline_inserts_a_line_break_in_a_multi_line_input() {
    let (submits, submit) = counter();
    let (mut ui, id) = input(text_input("ab").multiline().on_submit(submit));
    ui.focus(id);
    ui.edit(EditCommand::Newline);
    assert_eq!(text_of(&ui, id), "ab\n");
    assert_eq!(submits.get(), 0);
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
    assert!((caret.y - (bounds.y + 3. * LINE)).abs() < 0.01, "16 characters, 5 to a line: caret on line 4 at {caret:?}");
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
    ui.take_wake();
    insert(&mut ui, "d");
    ui.prepare();
    assert_eq!(field_layer(&ui, id).last().unwrap().color, Color::BLACK.pack_premul());
    assert_eq!(ui.take_wake(), Some(edit_at + Duration::from_millis(500)));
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
