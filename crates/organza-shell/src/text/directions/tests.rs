//! The levels against another implementation of the algorithm, and the places where the two of them are easy to read.

use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

use super::*;

fn levels_of(text: &str, rtl: bool) -> Vec<u8> {
    let codes: Vec<u32> = text.chars().map(u32::from).collect();
    Directions::default().levels(&codes, rtl).to_vec()
}

/// The levels that the other implementation gives. A character that shows nothing has that of the one before it there
/// too, but for one at the end, which is made so here: a joiner stays with the letter that it changes.
fn theirs(text: &str, rtl: bool) -> Vec<u8> {
    let info = BidiInfo::new(text, Some(if rtl { Level::rtl() } else { Level::ltr() }));
    assert_eq!(info.paragraphs.len(), 1, "{text:?}");
    let all = info.reordered_levels_per_char(&info.paragraphs[0], 0..text.len());
    let mut before = info.paragraphs[0].level.number();
    let level = |(c, level): (char, &Level)| {
        before = if Class::of(c.into()).is_left_out() { before } else { level.number() };
        before
    };
    text.chars().zip(&all).map(level).collect()
}

#[test]
fn every_character_has_the_class_that_unicode_gives_it() {
    let name = |class: BidiClass| format!("{class:?}");
    let pairs = ('\0'..=char::MAX).map(|c| (c, format!("{:?}", Class::of(c.into())), name(bidi_class(c))));
    let (mut left, mut hidden) = (0, 0);
    for (c, own, theirs) in pairs.filter(|(_, own, theirs)| own != theirs) {
        // The other one does not have the classes that Unicode keeps for characters to come.
        match (own.as_str(), theirs.as_str()) {
            ("AL", "R") => left += 1,
            ("BN", "L") => hidden += 1,
            _ => panic!("{:x} is {own} here and {theirs} there", u32::from(c)),
        }
    }
    assert_eq!((left, hidden), (135, 3835));
}

#[test]
fn letters_numbers_and_what_is_between_them_have_their_levels() {
    // Hebrew in a text to the right, with the space between the two words.
    assert_eq!(levels_of("a \u{5d0} \u{5d1} b", false), [0, 0, 1, 1, 1, 0, 0]);
    // A number after an Arabic letter runs to the right in what runs to the left.
    assert_eq!(levels_of("\u{627} 12.5%", true), [1, 1, 2, 2, 2, 2, 1]);
    // Brackets go with what is before them when what is in them does.
    assert_eq!(levels_of("\u{5d0} (\u{5d1}) c", false), [1, 1, 1, 1, 1, 0, 0]);
    assert_eq!(levels_of("a (\u{5d1}) c", false), [0, 0, 0, 1, 0, 0, 0]);
    // What is set apart does not change the text around it.
    assert_eq!(levels_of("a\u{2067}b\u{2069}c", false), [0, 0, 2, 0, 0]);
    // Brackets with letters to the right in a text to the left go with the last letter before them, over what is set
    // apart in between: the brackets here follow the "a", not the letter before that.
    assert_eq!(levels_of("\u{5d0}a\u{2067}\u{5d1}\u{2069}(b)", true), [1, 2, 2, 3, 2, 2, 2, 2]);
    // The space at the end is in the direction of the paragraph.
    assert_eq!(levels_of("\u{5d0} ", false), [1, 0]);
    assert!(levels_of("", true).is_empty());
}

/// Characters of every class but brackets and what sets a part of a text apart.
const LETTERS: &str = "ab\u{5d0}\u{5d1}\u{627}\u{628}12\u{661}\u{662}+-$%.,:/ \t!&\u{301}\u{5b0}\u{ad}\u{200b}\u{200d}\
    \u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{200e}\u{200f}\u{61c}\u{20ac}\u{1f600}";

/// Those two, of which a text here has only one kind: the other implementation looks for the letter before a bracket
/// from the wrong end of what comes before a part that is set apart.
const OTHERS: [&str; 2] =
    ["()[]{}\u{2329}\u{232a}\u{3008}\u{3009}()[]", "\u{2066}\u{2067}\u{2068}\u{2069}\u{2069}\u{2069}"];

#[test]
fn any_text_has_the_levels_that_another_implementation_gives() {
    // One memory for all of the texts: what is left of one changes nothing in the next.
    let mut directions = Directions::default();
    let all = OTHERS.map(|others| LETTERS.chars().chain(others.chars()).collect::<Vec<char>>());
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for round in 0..200_000 {
        let letters = &all[round / 2 % 2];
        // Some texts are of few letters, so that the same ones meet often.
        let few: Vec<char> = (0..2 + next(8)).map(|_| letters[next(letters.len())]).collect();
        let from = if round % 2 == 0 { letters } else { &few };
        let text: String = (0..1 + next(24)).map(|_| from[next(from.len())]).collect();
        for rtl in [false, true] {
            let codes: Vec<u32> = text.chars().map(u32::from).collect();
            assert_eq!(directions.levels(&codes, rtl), theirs(&text, rtl), "{text:?} {rtl}");
        }
    }
}

#[test]
fn more_marks_and_brackets_than_there_are_levels_change_nothing_more() {
    for (open, close) in [("\u{202b}", "\u{202c}"), ("\u{2067}", "\u{2069}"), ("\u{202e}", "\u{202c}"), ("(", ")")] {
        for count in [60, 63, 64, 125, 130] {
            let text = format!("a{}\u{5d0}{} b", open.repeat(count), close.repeat(count));
            for rtl in [false, true] {
                assert_eq!(levels_of(&text, rtl), theirs(&text, rtl), "{count} of {open:?}");
            }
        }
    }
}
