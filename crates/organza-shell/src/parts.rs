//! The words, sentences and lines of a text, by which a screen reader walks it.

use std::ops::Range;

/// A part that a text is read by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// One letter, with the marks on it.
    Letter,
    /// A word with what follows it, up to the next.
    Word,
    /// A sentence with the space after it.
    Sentence,
    /// What stands between two ends of lines. Where the page wraps a line, it does not say.
    Line,
}

impl Unit {
    /// Whether a part starts at `at`, which is in the text and not its start.
    pub fn starts(self, text: &[char], at: usize) -> bool {
        let is_in_word = |letter: char| letter.is_alphanumeric() || letter == '_';
        match self {
            Unit::Letter => true,
            Unit::Word => is_in_word(text[at]) && !is_in_word(text[at - 1]),
            Unit::Sentence => {
                let before = text[..at].iter().rposition(|letter| !letter.is_whitespace());
                let is_end = |end: usize| matches!(text[end], '.' | '!' | '?' | '\u{2026}' | '\u{3002}');
                !text[at].is_whitespace() && before.is_none_or(|end| end + 1 < at && is_end(end))
            }
            Unit::Line => text[at - 1] == '\n',
        }
    }

    /// The part that the character at `at` is in. At the end of the text it is the last one.
    pub fn around(self, text: &[char], at: usize) -> Range<usize> {
        let end = text.len();
        let start = match self {
            Unit::Letter => at,
            Unit::Line if at == end && text.last() == Some(&'\n') => end,
            _ => (1..=at.min(end.saturating_sub(1))).rev().find(|&at| self.starts(text, at)).unwrap_or(0),
        };
        start..(at + 1..end).find(|&at| self.starts(text, at)).unwrap_or(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn parts(unit: Unit, text: &str, expected: &[&str]) {
        let letters: Vec<char> = text.chars().collect();
        let (mut at, mut found) = (0, Vec::new());
        while at < letters.len() {
            let range = unit.around(&letters, at);
            assert_eq!(range.start, at, "{unit:?} of {text:?}");
            for inside in range.clone() {
                assert_eq!(unit.around(&letters, inside), range, "{unit:?} of {text:?} at {inside}");
            }
            found.push(letters[range.clone()].iter().collect::<String>());
            at = range.end;
        }
        assert_eq!(found, expected, "{unit:?}");
    }

    #[test]
    fn a_text_is_cut_into_its_parts() {
        parts(Unit::Letter, "a\u{44f}\n", &["a", "\u{44f}", "\n"]);
        parts(Unit::Word, "Two words, \u{434}\u{430}_1!", &["Two ", "words, ", "\u{434}\u{430}_1!"]);
        parts(Unit::Word, "  on", &["  ", "on"]);
        parts(Unit::Sentence, "One. Two 1.5?  Three", &["One. ", "Two 1.5?  ", "Three"]);
        parts(Unit::Line, "a b\n\nc", &["a b\n", "\n", "c"]);
    }

    #[test]
    fn the_end_of_a_text_is_in_its_last_part_but_for_a_letter() {
        let at_end = |unit: Unit, text: &str| {
            let letters: Vec<char> = text.chars().collect();
            unit.around(&letters, letters.len())
        };
        assert_eq!(at_end(Unit::Letter, "ab"), 2..2);
        assert_eq!((at_end(Unit::Word, "a bc"), at_end(Unit::Line, "a\nbc")), (2..4, 2..4));
        assert_eq!(at_end(Unit::Line, "a\n"), 2..2, "the caret is on a line without letters");
        for unit in [Unit::Letter, Unit::Word, Unit::Sentence, Unit::Line] {
            assert_eq!(at_end(unit, ""), 0..0);
        }
    }
}
