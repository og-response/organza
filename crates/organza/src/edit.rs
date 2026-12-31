//! The pure editing model of a text input: its text, selection and marked
//! (composing) text, changed by commands. It has no layout: the caller passes
//! the caret stops, and resolves vertical and line motions itself.

use std::ops::Range;
use std::path::PathBuf;

/// Where the caret moves to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// One caret stop left or right: one user-visible character.
    Left,
    /// One caret stop to the right.
    Right,
    /// The start of the previous word, or the end of the next one.
    WordLeft,
    /// The end of the next word.
    WordRight,
    /// One visual line up or down, keeping the column.
    Up,
    /// One visual line down, keeping the column.
    Down,
    /// The ends of the visual (wrapped) line.
    LineStart,
    /// The end of the visual (wrapped) line.
    LineEnd,
    /// The ends of the text.
    Start,
    /// The end of the text.
    End,
    /// The ends of the paragraph the caret is in: the line between newlines.
    ParagraphStart,
    /// The end of the paragraph.
    ParagraphEnd,
}

/// A change to the focused input.
#[derive(Clone, Debug, PartialEq)]
pub enum EditCommand {
    /// Replaces the selection or the marked text. Newlines become spaces in a single-line input.
    Insert(String),
    /// Enter: inserts a newline in a multi-line input. In a single-line input,
    /// and in one with [`El::enter_submits`](crate::El::enter_submits), it submits.
    Enter,
    /// Shift-Enter, and Option-Enter on macOS: inserts a newline in every
    /// multi-line input. In a single-line input it submits.
    LineBreak,
    /// Moves the caret. With `extend`, the selection grows from its anchor.
    Move(Motion, bool),
    /// Deletes the selection, or the text from the caret to the motion's target.
    Delete(Motion),
    /// Selects all the text.
    SelectAll,
    /// Copies the selection to the clipboard. The text does not change.
    Copy,
    /// Copies the selection to the clipboard, then deletes it.
    Cut,
    /// Replaces the selection with the clipboard's text.
    Paste,
    /// Replaces the marked text, or the selection, with composing text. The
    /// selection of `selected` becomes the caret or selection.
    Mark {
        /// The composing text.
        text: String,
        /// The part of `text` that is selected, as byte offsets in it.
        selected: Range<usize>,
    },
    /// Ends the composition: the marked text stays.
    Unmark,
    /// Takes the last change of the text back. Does nothing while text is marked.
    Undo,
    /// Makes the last undone change again.
    Redo,
}

/// The clipboard an input copies from and pastes to, and that an app puts files and pictures on.
pub trait Clipboard {
    /// The clipboard's text, or None when it holds none.
    fn read(&mut self) -> Option<String>;
    /// Replaces what the clipboard holds with `text`.
    fn write(&mut self, text: &str);
    /// The files the clipboard holds. None when it holds something else, or can hold no files.
    fn read_files(&mut self) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Replaces what the clipboard holds with `files`. One that can hold no files stays as it is.
    fn write_files(&mut self, _files: &[PathBuf]) {}
    /// The picture the clipboard holds, as the bytes of a file. None when it holds something else, or can hold no pictures.
    fn read_picture(&mut self) -> Option<Vec<u8>> {
        None
    }
    /// Replaces what the clipboard holds with a picture, the bytes of a PNG file. One that can hold no pictures stays
    /// as it is.
    fn write_picture(&mut self, _png: &[u8]) {}
}

/// A clipboard kept in memory. The default.
#[derive(Default)]
pub struct MemoryClipboard {
    text: Option<String>,
    files: Vec<PathBuf>,
    picture: Option<Vec<u8>>,
}

impl Clipboard for MemoryClipboard {
    fn read(&mut self) -> Option<String> {
        self.text.clone()
    }

    fn write(&mut self, text: &str) {
        *self = MemoryClipboard { text: Some(text.to_string()), ..MemoryClipboard::default() };
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        self.files.clone()
    }

    fn write_files(&mut self, files: &[PathBuf]) {
        *self = MemoryClipboard { files: files.to_vec(), ..MemoryClipboard::default() };
    }

    fn read_picture(&mut self) -> Option<Vec<u8>> {
        self.picture.clone()
    }

    fn write_picture(&mut self, png: &[u8]) {
        *self = MemoryClipboard { picture: Some(png.to_vec()), ..MemoryClipboard::default() };
    }
}

/// The text of one input, with its caret and selection. Offsets are byte
/// offsets on character boundaries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextEdit {
    pub text: String,
    /// The end of the selection that stays put. Equal to `head` without one.
    pub anchor: usize,
    /// The caret.
    pub head: usize,
    /// The composing text, if any.
    pub marked: Option<Range<usize>>,
}

impl TextEdit {
    /// The text with the caret at its end and nothing selected.
    pub fn new(text: &str) -> TextEdit {
        let end = text.len();
        TextEdit { text: text.to_string(), anchor: end, head: end, marked: None }
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_selecting(&self) -> bool {
        self.anchor != self.head
    }

    /// Moves the caret to `to`. With `extend`, the anchor stays where it is.
    pub fn move_head(&mut self, to: usize, extend: bool) {
        self.head = to;
        if !extend {
            self.anchor = to;
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.head = self.text.len();
    }

    /// Replaces `range` with `with` and puts the caret after it. A marked
    /// range after `range` moves with the edit; one that overlaps it is dropped.
    pub fn replace(&mut self, range: Range<usize>, with: &str) {
        let removed = range.len();
        self.marked = self.marked.take().and_then(|m| {
            if range.end <= m.start {
                let shift = |i: usize| i + with.len() - removed;
                Some(shift(m.start)..shift(m.end))
            } else if range.start >= m.end {
                Some(m)
            } else {
                None
            }
        });
        self.text.replace_range(range.clone(), with);
        let caret = range.start + with.len();
        self.anchor = caret;
        self.head = caret;
    }

    /// Replaces the marked text, or else the selection, with `text`. Returns
    /// the range of the old text that was replaced.
    pub fn insert(&mut self, text: &str) -> Range<usize> {
        let range = self.marked.take().unwrap_or_else(|| self.selection());
        self.replace(range.clone(), text);
        range
    }

    /// Deletes the selection, or else the text between the caret and `target`.
    /// Returns the range of the old text that was deleted.
    pub fn delete_to(&mut self, target: usize) -> Range<usize> {
        let range = if self.is_selecting() { self.selection() } else { self.head.min(target)..self.head.max(target) };
        self.replace(range.clone(), "");
        range
    }

    /// Sets the composing text to `text`, with its selection at `selected`
    /// (offsets in `text`). Empty `text` ends the composition with nothing marked.
    /// Returns the range of the old text that was replaced.
    pub fn mark(&mut self, text: &str, selected: Range<usize>) -> Range<usize> {
        let range = self.marked.take().unwrap_or_else(|| self.selection());
        let start = range.start;
        self.replace(range.clone(), text);
        if !text.is_empty() {
            self.marked = Some(start..start + text.len());
        }
        let at = |i: usize| start + snap(text, i);
        self.anchor = at(selected.start);
        self.head = at(selected.end);
        range
    }

    pub fn unmark(&mut self) {
        self.marked = None;
    }
}

/// `i` clamped to `text` and moved back to a character boundary.
pub(crate) fn snap(text: &str, i: usize) -> usize {
    let mut i = i.min(text.len());
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Whether a character is part of a word: a letter, a digit or `_`.
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The end of the word after `from`: skips other characters, then the word.
pub fn word_end_after(text: &str, from: usize) -> usize {
    let rest = &text[from..];
    let start = rest.find(is_word).unwrap_or(rest.len());
    let word = &rest[start..];
    let len = word.find(|c| !is_word(c)).unwrap_or(word.len());
    from + start + len
}

/// The start of the word before `from`: skips other characters back, then the word.
pub fn word_start_before(text: &str, from: usize) -> usize {
    let head = text[..from].trim_end_matches(|c| !is_word(c));
    start_of_run(head)
}

/// The byte where the word run at the end of `text` starts.
fn start_of_run(text: &str) -> usize {
    text.char_indices().rev().find(|&(_, c)| !is_word(c)).map_or(0, |(i, c)| i + c.len_utf8())
}

/// The word that `at` touches: the one it is in, or the one before it.
/// Empty when neither side is a word character.
pub fn word_around(text: &str, at: usize) -> Range<usize> {
    let on_word = |c: Option<char>| c.is_some_and(is_word);
    let inside = text[at..].chars().next();
    let anchor = if on_word(inside) {
        at
    } else if on_word(text[..at].chars().next_back()) {
        at - text[..at].chars().next_back().map_or(0, char::len_utf8)
    } else {
        return at..at;
    };
    start_of_run(&text[..anchor])..word_end_after(text, anchor)
}

/// The line that `at` is on, between newlines. Its end excludes the newline.
pub fn paragraph_around(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    start..end
}

/// The caret target of a motion that needs only the text and its caret
/// stops: `stops` are the sorted byte offsets where the caret can stand,
/// from 0 to the text's length. `None` for the motions that need the layout.
pub fn text_target(text: &str, stops: &[usize], from: usize, motion: Motion) -> Option<usize> {
    let len = text.len();
    Some(match motion {
        Motion::Left => stops[..stops.partition_point(|&s| s < from)].last().copied().unwrap_or(0),
        Motion::Right => stops.get(stops.partition_point(|&s| s <= from)).copied().unwrap_or(len),
        Motion::WordLeft => word_start_before(text, from),
        Motion::WordRight => word_end_after(text, from),
        Motion::Start => 0,
        Motion::End => len,
        Motion::ParagraphStart => paragraph_around(text, from).start,
        Motion::ParagraphEnd => paragraph_around(text, from).end,
        Motion::Up | Motion::Down | Motion::LineStart | Motion::LineEnd => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str, caret: usize) -> TextEdit {
        TextEdit { text: text.into(), anchor: caret, head: caret, marked: None }
    }

    /// Every char boundary: the stops a one-glyph-per-character run has.
    fn stops(text: &str) -> Vec<usize> {
        let mut s: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        s.push(text.len());
        s
    }

    #[test]
    fn insert_puts_the_caret_after_the_text() {
        let mut e = edit("ac", 1);
        e.insert("b");
        assert_eq!((e.text.as_str(), e.head, e.anchor), ("abc", 2, 2));
    }

    #[test]
    fn insert_replaces_the_selection() {
        let mut e = TextEdit { text: "hello world".into(), anchor: 6, head: 11, marked: None };
        e.insert("there");
        assert_eq!(e.text, "hello there");
        assert!(!e.is_selecting());
    }

    #[test]
    fn delete_removes_the_selection_or_the_text_to_the_target() {
        let mut e = edit("abcdef", 3);
        e.delete_to(1);
        assert_eq!((e.text.as_str(), e.head), ("adef", 1));
        let mut e = TextEdit { text: "abcdef".into(), anchor: 1, head: 4, marked: None };
        e.delete_to(0);
        assert_eq!(e.text, "aef");
    }

    #[test]
    fn move_head_with_extend_keeps_the_anchor() {
        let mut e = edit("abc", 1);
        e.move_head(3, true);
        assert_eq!((e.anchor, e.head), (1, 3));
        e.move_head(0, false);
        assert_eq!((e.anchor, e.head), (0, 0));
    }

    #[test]
    fn select_all_covers_the_text() {
        let mut e = edit("abc", 1);
        e.select_all();
        assert_eq!(e.selection(), 0..3);
    }

    #[test]
    fn left_and_right_step_over_whole_characters() {
        let text = "héllo";
        let s = stops(text);
        assert_eq!(text_target(text, &s, 0, Motion::Right), Some(1));
        assert_eq!(text_target(text, &s, 1, Motion::Right), Some(3));
        assert_eq!(text_target(text, &s, 3, Motion::Left), Some(1));
        assert_eq!(text_target(text, &s, 0, Motion::Left), Some(0));
        assert_eq!(text_target(text, &s, 6, Motion::Right), Some(6));
    }

    #[test]
    fn a_cluster_is_one_step_even_when_it_has_several_bytes() {
        let text = "ab";
        assert_eq!(text_target(text, &[0, 1, 2], 1, Motion::Left), Some(0));
    }

    #[test]
    fn word_right_goes_to_the_end_of_the_next_word() {
        assert_eq!(word_end_after("foo bar  baz", 0), 3);
        assert_eq!(word_end_after("foo bar  baz", 3), 7);
        assert_eq!(word_end_after("foo bar  baz", 5), 7);
        assert_eq!(word_end_after("foo bar", 7), 7);
    }

    #[test]
    fn word_left_goes_to_the_start_of_the_previous_word() {
        assert_eq!(word_start_before("foo bar  baz", 12), 9);
        assert_eq!(word_start_before("foo bar  baz", 9), 4);
        assert_eq!(word_start_before("foo bar  baz", 6), 4);
        assert_eq!(word_start_before("foo", 0), 0);
    }

    #[test]
    fn letters_digits_and_underscores_are_word_characters() {
        assert_eq!(word_end_after("a_1-b", 0), 3);
        assert_eq!(word_start_before("x-y_2", 5), 2);
    }

    #[test]
    fn word_motions_treat_unicode_letters_as_word_characters() {
        assert_eq!(word_end_after("héllo wörld", 0), "héllo".len());
    }

    #[test]
    fn word_around_picks_the_word_the_position_is_in_or_after() {
        assert_eq!(word_around("hello world", 7), 6..11);
        assert_eq!(word_around("hello world", 5), 0..5);
        assert_eq!(word_around("hello  world", 6), 6..6);
    }

    #[test]
    fn paragraph_motions_go_to_the_ends_of_the_paragraph_the_caret_is_in() {
        let text = "one\ntwo three\nfour";
        let s = stops(text);
        assert_eq!(text_target(text, &s, 5, Motion::ParagraphStart), Some(4));
        assert_eq!(text_target(text, &s, 5, Motion::ParagraphEnd), Some(13));
        assert_eq!(text_target(text, &s, 17, Motion::ParagraphStart), Some(14));
    }

    #[test]
    fn paragraph_around_stops_at_the_newlines() {
        let text = "one\ntwo three\nfour";
        assert_eq!(paragraph_around(text, 5), 4..13);
        assert_eq!(paragraph_around(text, 0), 0..3);
        assert_eq!(paragraph_around(text, 17), 14..18);
    }

    #[test]
    fn marked_text_is_replaced_by_the_next_mark_and_underlined() {
        let mut e = edit("ab", 1);
        e.mark("xy", 1..2);
        assert_eq!((e.text.as_str(), e.marked.clone()), ("axyb", Some(1..3)));
        assert_eq!((e.anchor, e.head), (2, 3));
        e.mark("z", 1..1);
        assert_eq!((e.text.as_str(), e.marked.clone()), ("azb", Some(1..2)));
    }

    #[test]
    fn insert_replaces_the_marked_text() {
        let mut e = edit("ab", 1);
        e.mark("xy", 2..2);
        e.insert("Q");
        assert_eq!((e.text.as_str(), e.marked.clone(), e.head), ("aQb", None, 2));
    }

    #[test]
    fn an_empty_mark_removes_the_marked_text() {
        let mut e = edit("ab", 1);
        e.mark("xy", 2..2);
        e.mark("", 0..0);
        assert_eq!((e.text.as_str(), e.marked.clone()), ("ab", None));
    }

    #[test]
    fn unmark_keeps_the_text() {
        let mut e = edit("ab", 1);
        e.mark("xy", 2..2);
        e.unmark();
        assert_eq!((e.text.as_str(), e.marked.clone()), ("axyb", None));
    }

    #[test]
    fn a_mark_selection_outside_the_text_is_cut_to_it_on_a_boundary() {
        let mut e = edit("", 0);
        e.mark("é", 0..9);
        assert_eq!((e.anchor, e.head), (0, 2));
    }

    #[test]
    fn an_edit_before_the_marked_text_moves_it() {
        let mut e = TextEdit { text: "abcd".into(), anchor: 0, head: 0, marked: Some(2..4) };
        e.replace(0..1, "");
        assert_eq!((e.text.as_str(), e.marked.clone()), ("bcd", Some(1..3)));
    }

    #[test]
    fn an_edit_over_the_marked_text_drops_the_mark() {
        let mut e = TextEdit { text: "abcd".into(), anchor: 0, head: 0, marked: Some(1..3) };
        e.replace(2..4, "");
        assert_eq!(e.marked, None);
    }

    #[test]
    fn an_edit_after_the_marked_text_keeps_it() {
        let mut e = TextEdit { text: "abcd".into(), anchor: 0, head: 0, marked: Some(0..2) };
        e.replace(3..4, "x");
        assert_eq!(e.marked, Some(0..2));
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Up to `most` characters drawn from 1-, 2-, 3- and 4-byte characters, a word character, a space and a
    /// newline, encoded in a buffer without an allocation. The set is the bound of the harnesses below.
    fn any_text(buf: &mut [u8; 12], most: usize) -> &str {
        const CHARS: [char; 7] = ['a', '_', ' ', '\n', '\u{e9}', '\u{20ac}', '\u{1f600}'];
        let count: usize = kani::any();
        kani::assume(count <= most);
        let mut len = 0;
        for _ in 0..count {
            let pick: usize = kani::any();
            kani::assume(pick < CHARS.len());
            len += CHARS[pick].encode_utf8(&mut buf[len..]).len();
        }
        std::str::from_utf8(&buf[..len]).unwrap()
    }

    /// EDIT-1: for any `i`, `snap` gives a boundary of the text, inside it, not after `i`, and no
    /// boundary lies between it and `i`; and `snap` of a boundary is that boundary.
    #[kani::proof]
    #[kani::unwind(14)]
    fn snap_lands_on_the_nearest_boundary_below() {
        let mut buf = [0; 12];
        let text = any_text(&mut buf, 3);
        let i: usize = kani::any();
        let at = snap(text, i);
        assert!(at <= text.len() && text.is_char_boundary(at) && at <= i);
        let probe: usize = kani::any();
        kani::assume(probe > at && probe <= i.min(text.len()));
        assert!(!text.is_char_boundary(probe));
        if text.is_char_boundary(i.min(text.len())) {
            assert_eq!(at, i.min(text.len()));
        }
    }
}
