use organza::text_input;

use super::super::tests::{TestPage, got, of};
use super::*;

/// A text of letters of one unit each, wrapped at `lines`.
fn words(text: &str, lines: &[usize]) -> Words {
    let stops = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
    Words { text: text.into(), stops, lines: lines.to_vec() }
}

/// The parts of `unit`, as a client walks them from the start of the text to its end.
#[track_caller]
fn walked(words: &Words, unit: i32) -> Vec<&str> {
    let mut at = words.around(0, unit).unwrap();
    let mut parts = vec![&words.text[at.clone()]];
    while let (next, 1) = words.moved(at.clone(), unit, 1).unwrap() {
        assert_eq!(next.start, at.end, "no letter is left out");
        let (back, moved) = words.moved(next.clone(), unit, -1).unwrap();
        assert_eq!((back.start, moved), (at.start, -1), "and back");
        parts.push(&words.text[next.clone()]);
        at = next;
    }
    assert_eq!(at.end, words.end());
    parts
}

#[test]
fn a_text_is_walked_by_each_part() {
    let text = words("Two w\u{f6}rds\nand more.\n", &[0, 4, 11, 21]);
    assert_eq!(walked(&text, unit::CHARACTER).concat(), text.text);
    assert_eq!(walked(&text, unit::CHARACTER)[5], "\u{f6}");
    assert_eq!(walked(&text, unit::WORD), ["Two ", "w\u{f6}rds\n", "and ", "more.\n"]);
    assert_eq!(walked(&text, unit::LINE), ["Two ", "w\u{f6}rds\n", "and more.\n", ""], "as the box wraps it");
    assert_eq!(walked(&text, unit::PARAGRAPH), ["Two w\u{f6}rds\n", "and more.\n", ""]);
    for unit in [unit::FORMAT, unit::PAGE, unit::DOCUMENT] {
        assert_eq!(walked(&text, unit), [&text.text]);
    }
    assert_eq!(text.around(0, 7), Err(INVALID_ARGUMENT));
}

#[test]
fn a_text_without_letters_has_one_part_of_each_kind() {
    for unit in unit::CHARACTER..=unit::DOCUMENT {
        assert_eq!(walked(&words("", &[0]), unit), [""], "{unit}");
        assert_eq!(words("", &[0]).step(0, unit, 3), Ok((0, 0)));
    }
}

#[test]
fn at_the_end_of_the_text_is_no_letter_but_the_last_word() {
    let text = words("one two", &[0]);
    assert_eq!(text.around(7, unit::CHARACTER), Ok(7..7));
    assert_eq!(text.around(7, unit::WORD), Ok(4..7));
    assert_eq!(words("a\n", &[0, 2]).around(2, unit::LINE), Ok(2..2), "the caret is on a line without letters");
}

#[test]
fn a_caret_moves_by_parts_and_stays_one() {
    let text = words("one two three", &[0]);
    assert_eq!(text.moved(0..0, unit::WORD, 2), Ok((8..8, 2)));
    assert_eq!(text.moved(0..0, unit::WORD, 9), Ok((13..13, 3)), "the end of the text is a place for it");
    assert_eq!(text.moved(5..5, unit::WORD, -1), Ok((4..4, -1)), "first to the start of its own word");
    assert_eq!(text.moved(5..5, unit::CHARACTER, -9), Ok((0..0, -5)));
    assert_eq!(text.moved(5..9, unit::WORD, 0), Ok((5..9, 0)));
    assert_eq!(text.moved(5..9, unit::WORD, 9), Ok((8..13, 1)), "one with letters is a part, not a place");
    assert_eq!(text.moved(5..9, unit::WORD, i32::MIN), Ok((0..4, -1)));
}

#[test]
fn a_text_is_found_from_either_side_in_any_case() {
    let text = words("One \u{434}\u{41e}m one", &[0]);
    let all = 0..text.end();
    assert_eq!(text.find(all.clone(), "one", false, false), Some(10..13));
    assert_eq!(text.find(all.clone(), "one", false, true), Some(0..3));
    assert_eq!(text.find(all.clone(), "ONE", true, true), Some(10..13));
    assert_eq!(text.find(all.clone(), "\u{414}\u{43e}M", false, true), Some(4..9));
    assert_eq!(text.find(1..12, "one", false, true), None, "only inside of the range");
    assert_eq!((text.find(all.clone(), "", false, true), text.find(all, "ones", false, true)), (None, None));
    // The small letter of this capital one is two characters.
    assert_eq!(words("\u{130}s", &[0]).find(0..3, "i", false, true), None, "a part of a letter is not found");
}

#[test]
fn no_more_letters_are_given_than_asked_for() {
    let text = "a\u{1f600}b";
    let given = [-1, 0, 1, 2, 3, 4, 9].map(|most| at_most(text, most).unwrap());
    assert_eq!(given, [text, "", "a", "a", "a\u{1f600}", text, text], "an emoji is two units and is not cut");
    assert_eq!(at_most(text, -2), Err(INVALID_ARGUMENT));
}

/// An input with `text` in a window, as a client gets it.
fn input(text: &str, multiline: bool, scale: f32) -> (Rc<TestPage>, Element) {
    let input = text_input(text).w(80.);
    let input = if multiline { input.multiline().h(60.) } else { input };
    let page = TestPage::new(scale, organza::div().items_start().child(input));
    let element = of(page.known_as(1), if multiline { Role::TextArea } else { Role::TextField });
    (page, element)
}

fn text_of(range: &ITextRangeProvider) -> String {
    let mut text = ptr::null_mut();
    // SAFETY: the method writes a text that the caller owns.
    unsafe {
        range.GetText(-1, &mut text).ok("GetText").unwrap();
        let read = read_text(text);
        SysFreeString(text);
        read
    }
}

/// The range that a method writes.
fn range(call: impl FnOnce(*mut *mut ITextRangeProvider) -> HResult) -> Com<ITextRangeProvider> {
    // SAFETY: a method that succeeds writes a range that the caller owns.
    unsafe { Com::made("a range", call) }.expect("a range")
}

#[test]
fn a_range_is_moved_compared_and_selected() {
    let (page, element) = input("one two three", false, 1.);
    let text = pattern_of(element);
    // SAFETY: every method gets live ranges and places for its answer.
    unsafe {
        let all = range(|out| text.get_DocumentRange(out));
        assert_eq!(text_of(&all), "one two three");
        let word = range(|out| all.Clone(out));
        assert_eq!(got(|out| all.Compare(word.as_ptr(), out)), 1);
        word.ExpandToEnclosingUnit(unit::WORD).ok("ExpandToEnclosingUnit").unwrap();
        assert_eq!((text_of(&word), got(|out| word.Move(unit::WORD, 1, out))), ("one ".into(), 1));
        assert_eq!((text_of(&word), got(|out| all.Compare(word.as_ptr(), out))), ("two ".into(), 0));
        let order = |end, of_all| got(|out| word.CompareEndpoints(end, all.as_ptr(), of_all, out)).signum();
        assert_eq!((order(endpoint::START, endpoint::START), order(endpoint::END, endpoint::END)), (1, -1));
        assert_eq!(got(|out| word.MoveEndpointByUnit(endpoint::END, unit::CHARACTER, -1, out)), -1);
        assert_eq!(text_of(&word), "two");
        assert_eq!(word.Select(), HResult::OK);
        assert_eq!(page.ui.borrow().input_selection(element.node.unwrap()), Some(4..7));
        // An end that is moved over the other one takes it with it.
        assert_eq!(word.MoveEndpointByRange(endpoint::START, all.as_ptr(), endpoint::END), HResult::OK);
        assert_eq!((text_of(&word), word.Select()), (String::new(), HResult::OK));
        assert_eq!(page.ui.borrow().input_selection(element.node.unwrap()), Some(13..13), "the caret stands there");
        assert_eq!([word.AddToSelection(), word.RemoveFromSelection()], [INVALID_OPERATION; 2]);
        let what = system_text("TWO");
        let found = range(|out| all.FindText(what, 0, 1, out));
        SysFreeString(what);
        assert_eq!(text_of(&found), "two");
    }
}

#[test]
fn a_range_of_a_text_that_got_shorter_ends_with_it() {
    let (page, element) = input("one two", false, 1.);
    // SAFETY: the method writes a range.
    let all = range(|out| unsafe { pattern_of(element).get_DocumentRange(out) });
    page.ui.borrow_mut().set_input_text(element.node.unwrap(), "\u{e9}");
    page.turn();
    assert_eq!(text_of(&all), "\u{e9}");
    let start = TextRange::make(element, 1..1);
    // SAFETY: the method takes numbers and a place for the answer.
    let moved = got(|out| unsafe { start.Move(unit::CHARACTER, 1, out) });
    assert_eq!(moved, 1, "from the start of the letter that it was in the middle of");
}

#[test]
fn a_range_of_another_input_or_of_another_program_is_refused() {
    let (_page, element) = input("one", false, 1.);
    let (own, other) = (TextRange::make(element, 0..3), TextRange::make(Element { window: 2, ..element }, 0..3));
    let mut answer = 7;
    // SAFETY: the ranges are alive, and null is none. The table of the last one is not Organza's.
    unsafe {
        for stranger in [other.as_ptr().cast_const(), ptr::null()] {
            assert_eq!(own.CompareEndpoints(0, stranger, 0, &mut answer), INVALID_ARGUMENT);
            assert_eq!(answer, 0, "nothing that was there stays");
            assert_eq!(own.MoveEndpointByRange(0, stranger, 0), INVALID_ARGUMENT);
            assert_eq!(got(|out| own.Compare(stranger, out)), 0);
        }
        let foreign = pattern_of(element);
        assert_eq!(own.CompareEndpoints(0, foreign.as_ptr().cast(), 0, &mut answer), INVALID_ARGUMENT);
        assert_eq!(own.CompareEndpoints(2, own.as_ptr(), 0, &mut answer), INVALID_ARGUMENT);
    }
}

#[test]
fn the_letters_are_where_they_are_drawn_and_are_found_there() {
    let (_page, element) = input("ab cd ef", true, 2.);
    // A letter is 8 points wide, and the box holds ten.
    let sides = element.sides(3..5).unwrap();
    assert_eq!((sides.len(), sides[0], sides[2]), (4, 48., 32.), "in device pixels: {sides:?}");
    // SAFETY: the method takes a place and writes a range.
    let at = range(|out| unsafe {
        pattern_of(element).RangeFromPoint(UiaPoint { x: sides[0] + 18., y: sides[1] + 4. }, out)
    });
    // SAFETY: the method takes a number.
    unsafe { at.ExpandToEnclosingUnit(unit::CHARACTER) }.ok("ExpandToEnclosingUnit").unwrap();
    assert_eq!(text_of(&at), "d");
    assert_eq!(element.sides(3..3), Ok(vec![]), "a caret has no letters");
}

#[test]
fn only_an_input_has_a_text_and_one_that_is_gone_has_none() {
    let (page, element) = input("one", false, 1.);
    let text = pattern_of(element);
    // SAFETY: the method writes a range.
    let all = range(|out| unsafe { text.get_DocumentRange(out) });
    page.ui.borrow_mut().remove(element.node.unwrap());
    element.bridge().unwrap().stale.set(true);
    let mut out = ptr::dangling_mut::<ITextRangeProvider>();
    let mut text_out = ptr::dangling_mut::<u16>();
    // SAFETY: the methods write their answers to places of their types.
    let codes = unsafe { [text.get_DocumentRange(&mut out), all.GetText(-1, &mut text_out), all.Select()] };
    assert_eq!(codes, [ELEMENT_NOT_AVAILABLE; 3]);
    assert!(out.is_null() && text_out.is_null());
}
