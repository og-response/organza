//! Text inputs on the headless `FakeText` backend: every character is 8
//! logical pixels wide at the default size of 16, and a line is 25.9 high.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use crate::edit::{Clipboard, EditCommand, Motion};
use crate::geom::Point;
use crate::scene::{KIND_COLOR_GLYPH, KIND_QUAD, NO_CLIP};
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
        ui.edit(EditCommand::Newline);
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
    assert!((last - first - (bounds.h - LINE)).abs() < 1., "the last line is at the bottom: first {first}, last {last}");
}

#[test]
fn a_wheel_over_an_input_that_fits_scrolls_its_ancestor() {
    let (scroller, slot) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().h(100.).overflow_y_scroll().slot(&scroller).child(boxed("one line", 60.).slot(&slot)).child(div().h(300.)));
    let (id, container) = (slot.get().unwrap(), scroller.get().unwrap());
    let bounds = ui.bounds(id).unwrap();
    ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 30.) });
    assert_eq!(ui.scroll_y(container), Some(30.));
}

#[test]
fn a_wheel_over_an_input_that_does_not_fit_leaves_its_ancestor_alone() {
    let (scroller, slot) = (Slot::default(), Slot::default());
    let mut ui = ui_with(div().h(100.).overflow_y_scroll().slot(&scroller).child(boxed(&lines(10), 60.).slot(&slot)).child(div().h(300.)));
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
    ui.set_style(id, |s| s.size.width = taffy::Dimension::length(150.));
    ui.prepare();
    assert!(caret_in(&ui, id));
}

#[test]
fn a_focused_input_that_gets_shorter_keeps_its_caret_line_in_view() {
    let (mut ui, id) = input(boxed(&lines(10), 124.));
    ui.focus(id);
    ui.set_style(id, |s| s.size.height = taffy::Dimension::length(70.));
    ui.prepare();
    assert!(caret_in(&ui, id));
}

#[test]
fn an_unfocused_input_that_gets_shorter_only_clamps_its_scroll() {
    let (mut ui, id) = input(boxed(&lines(10), 124.));
    let bounds = ui.bounds(id).unwrap();
    let first = field_layer(&ui, id)[0].rect[1];
    ui.dispatch(Event::Scroll { pos: point(bounds.x + 5., bounds.y + 5.), delta: point(0., 1e6) });
    ui.set_style(id, |s| s.size.height = taffy::Dimension::length(70.));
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
    let mut ui = ui_with(div().h(100.).overflow_y_scroll().slot(&scroller).child(boxed(&lines(10), 60.).slot(&slot)).child(div().h(300.)));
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
    let mut ui = ui_with(div().flex_col().child(div().h(10.3)).child(text_input("aaaa\nbbbb").multiline().w(200.).slot(&Slot::default())));
    let id = ui.children(ui.root())[0];
    let id = ui.children(id)[1];
    ui.set_input_selection(id, 0..9);
    ui.prepare();
    let rows: Vec<Rect> = field_layer(&ui, id).iter().filter(|i| i.kind == KIND_QUAD).map(|i| Rect::new(i.rect[0], i.rect[1], i.rect[2], i.rect[3])).collect();
    assert_eq!(rows.len(), 2, "one selection row per line");
    for r in &rows {
        assert!((r.y - r.y.round()).abs() < 1e-4 && (r.bottom() - r.bottom().round()).abs() < 1e-4, "edges on pixels: {r:?}");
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
