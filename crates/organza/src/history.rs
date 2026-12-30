//! Undo and redo for one text input. A step is one change of the text, kept
//! as the text it removed and the text it put in, with the caret and the
//! selection before and after. The Ui reports every change with the range of
//! the old text it replaced, and this file decides which changes merge into
//! one step.

use std::collections::VecDeque;
use std::ops::Range;

use crate::edit::TextEdit;

/// The most steps an input keeps. The oldest go first.
pub(crate) const LIMIT: usize = 100;

/// What a change was, for merging: typing, backspace, forward delete, or
/// anything else, which always makes a step of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Typing,
    Backspace,
    Forward,
    Other,
}

/// One change of the text. Undo puts `removed` back in place of `inserted`,
/// redo does the reverse.
#[derive(Clone, Debug, PartialEq)]
struct Step {
    at: usize,
    removed: String,
    inserted: String,
    /// The anchor and the caret before the step, and after it.
    before: (usize, usize),
    after: (usize, usize),
    kind: Kind,
    /// Whether a later change of this kind may join the step.
    open: bool,
}

/// A composition in progress: where its marked text starts, the text it
/// replaced there, and the length of the text after its marked text.
#[derive(Clone, Debug, PartialEq)]
struct Composition {
    at: usize,
    removed: String,
    tail: usize,
    before: (usize, usize),
}

/// The steps of one input: the ones undo takes back and the ones redo makes
/// again, and the composition in progress.
#[derive(Debug, Default)]
pub(crate) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    composing: Option<Composition>,
    /// Whether typing goes on in the same step after a space. The steps of a password must not tell where its words end.
    joins_words: bool,
}

impl History {
    pub(crate) fn new(joins_words: bool) -> History {
        History { joins_words, ..History::default() }
    }

    /// Records one change of an input's edit, from `before` to `after`.
    /// `replaced` is the range of the old text the change replaced, or `None`
    /// when it replaced none (a move, a selection, an unmark, a lost focus).
    pub(crate) fn record(&mut self, before: &TextEdit, after: &TextEdit, replaced: Option<Range<usize>>, kind: Kind) {
        if self.composing.is_some() {
            let inside = replaced.is_some() && replaced == before.marked;
            let outside = replaced.is_some() && !inside && before.text != after.text;
            if outside {
                self.finish_composition(before);
            } else if after.marked.is_none() {
                self.finish_composition(after);
                return;
            } else {
                return;
            }
        }
        let Some(r) = replaced else {
            self.end_if_moved(before, after);
            return;
        };
        let inserted_len = after.text.len() + r.len() - before.text.len();
        if let Some(m) = &after.marked
            && !m.is_empty()
            && *m == (r.start..r.start + inserted_len)
        {
            self.end_step();
            self.composing = Some(Composition {
                at: r.start,
                removed: before.text[r.clone()].to_string(),
                tail: before.text.len() - r.end,
                before: (before.anchor, before.head),
            });
            return;
        }
        let removed = before.text[r.clone()].to_string();
        let inserted = after.text[r.start..r.start + inserted_len].to_string();
        if removed == inserted {
            self.end_if_moved(before, after);
            return;
        }
        let kind = if kind == Kind::Typing && inserted.contains('\n') { Kind::Other } else { kind };
        let caret = (after.anchor, after.head);
        if let Some(last) = self.undo.back_mut()
            && last.open
            && last.kind == kind
            && joins(last, before, r.start, &removed, &inserted)
            && (kind != Kind::Typing || self.joins_words || !word_after_space(before, r.start, &inserted))
        {
            match kind {
                Kind::Typing => last.inserted.push_str(&inserted),
                Kind::Backspace => {
                    last.at = r.start;
                    last.removed.insert_str(0, &removed);
                }
                Kind::Forward => last.removed.push_str(&removed),
                Kind::Other => {}
            }
            last.after = caret;
            return;
        }
        self.push(Step {
            at: r.start,
            removed,
            inserted,
            before: (before.anchor, before.head),
            after: caret,
            kind,
            open: kind != Kind::Other,
        });
    }

    /// Ends the open step: the next change starts a new one.
    pub(crate) fn end_step(&mut self) {
        if let Some(last) = self.undo.back_mut() {
            last.open = false;
        }
    }

    /// Whether there is a step to take back.
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is an undone step to make again.
    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes the last step back. Returns whether there was one.
    pub(crate) fn undo(&mut self, edit: &mut TextEdit) -> bool {
        let Some(mut step) = self.undo.pop_back() else { return false };
        edit.text.replace_range(step.at..step.at + step.inserted.len(), &step.removed);
        (edit.anchor, edit.head) = step.before;
        edit.marked = None;
        step.open = false;
        self.redo.push(step);
        self.end_step();
        true
    }

    /// Makes the last undone step again. Returns whether there was one.
    pub(crate) fn redo(&mut self, edit: &mut TextEdit) -> bool {
        let Some(mut step) = self.redo.pop() else { return false };
        edit.text.replace_range(step.at..step.at + step.removed.len(), &step.inserted);
        (edit.anchor, edit.head) = step.after;
        edit.marked = None;
        step.open = false;
        self.end_step();
        self.undo.push_back(step);
        true
    }

    /// Forgets every step and any composition.
    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.composing = None;
    }

    /// Adds a step. A new step drops the steps that could be redone.
    fn push(&mut self, step: Step) {
        self.redo.clear();
        self.undo.push_back(step);
        if self.undo.len() > LIMIT {
            self.undo.pop_front();
        }
    }

    /// Ends the composition with the text `state`. The text from where the
    /// composition started to the end of its marked text is one step, unless
    /// the text is as it was.
    fn finish_composition(&mut self, state: &TextEdit) {
        let Some(c) = self.composing.take() else { return };
        self.end_step();
        let inserted_len = state.text.len() - c.at - c.tail;
        let inserted = state.text[c.at..c.at + inserted_len].to_string();
        if inserted == c.removed {
            return;
        }
        self.push(Step {
            at: c.at,
            removed: c.removed,
            inserted,
            before: c.before,
            after: (state.anchor, state.head),
            kind: Kind::Other,
            open: false,
        });
    }

    /// A change that replaced nothing ends the step when it moved the caret or the selection.
    fn end_if_moved(&mut self, before: &TextEdit, after: &TextEdit) {
        if (before.anchor, before.head) != (after.anchor, after.head) {
            self.end_step();
        }
    }
}

/// Whether a change of `kind` at `from`, which removed `removed` and put in
/// `inserted`, continues the open step `last`. The caret must be where that
/// step left it, and nothing may be selected.
fn joins(last: &Step, before: &TextEdit, from: usize, removed: &str, inserted: &str) -> bool {
    let caret_kept = !before.is_selecting() && before.head == last.after.1;
    caret_kept
        && match last.kind {
            Kind::Typing => removed.is_empty() && from == last.at + last.inserted.len(),
            Kind::Backspace => inserted.is_empty() && from + removed.len() == last.at,
            Kind::Forward => inserted.is_empty() && from == last.at,
            Kind::Other => false,
        }
}

/// Whether a non-white-space character typed at `from` follows a white space,
/// which starts a new step.
fn word_after_space(before: &TextEdit, from: usize, inserted: &str) -> bool {
    let typed_word = inserted.chars().next().is_some_and(|c| !c.is_whitespace());
    typed_word && before.text[..from].chars().next_back().is_some_and(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit;

    /// Applies `f` to `e`, which returns the range it replaced, and records the change as `kind`.
    fn change(h: &mut History, e: &mut TextEdit, kind: Kind, f: impl FnOnce(&mut TextEdit) -> Option<Range<usize>>) {
        let before = e.clone();
        let replaced = f(e);
        h.record(&before, e, replaced, kind);
    }

    fn type_text(h: &mut History, e: &mut TextEdit, s: &str) {
        change(h, e, Kind::Typing, |e| Some(e.insert(s)));
    }

    fn prev_stop(e: &TextEdit) -> usize {
        e.text[..e.head].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn next_stop(e: &TextEdit) -> usize {
        e.text[e.head..].chars().next().map_or(e.head, |c| e.head + c.len_utf8())
    }

    /// A delete as the Ui makes it: a Backspace or a Forward delete without a
    /// selection, and an other delete with one.
    fn delete(h: &mut History, e: &mut TextEdit, backward: bool) {
        let kind = match (e.is_selecting(), backward) {
            (true, _) => Kind::Other,
            (false, true) => Kind::Backspace,
            (false, false) => Kind::Forward,
        };
        change(h, e, kind, |e| {
            let to = if backward { prev_stop(e) } else { next_stop(e) };
            Some(e.delete_to(to))
        });
    }

    fn move_to(h: &mut History, e: &mut TextEdit, at: usize) {
        let before = e.clone();
        e.move_head(at, false);
        h.record(&before, e, None, Kind::Other);
    }

    fn typed(s: &str) -> TextEdit {
        TextEdit::new(s)
    }

    fn snapshot(e: &TextEdit) -> (String, usize, usize) {
        (e.text.clone(), e.anchor, e.head)
    }

    #[test]
    fn undo_takes_back_one_word_with_the_spaces_after_it() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        for c in "foo bar".chars() {
            type_text(&mut h, &mut e, &c.to_string());
        }
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "foo ");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "");
        assert!(!h.undo(&mut e));
    }

    #[test]
    fn typing_joins_one_step_until_a_move_ends_it() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        type_text(&mut h, &mut e, "a");
        type_text(&mut h, &mut e, "b");
        move_to(&mut h, &mut e, 0);
        type_text(&mut h, &mut e, "c");
        assert_eq!(e.text, "cab");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "ab");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "");
    }

    #[test]
    fn a_newline_and_enter_are_steps_of_their_own() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        type_text(&mut h, &mut e, "a");
        type_text(&mut h, &mut e, "b\nc");
        type_text(&mut h, &mut e, "d");
        change(&mut h, &mut e, Kind::Other, |e| Some(e.insert("\n")));
        assert_eq!(e.text, "ab\ncd\n");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "ab\ncd", "the Enter is undone alone");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "ab\nc", "the d is undone alone");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "a", "the newline insert is undone alone");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "");
    }

    #[test]
    fn typing_over_a_selection_is_a_step_and_typing_after_it_joins_it() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        type_text(&mut h, &mut e, "abc");
        h.end_step();
        move_to(&mut h, &mut e, 3);
        e.select_all();
        h.record(&TextEdit { text: "abc".into(), anchor: 3, head: 3, marked: None }, &e, None, Kind::Other);
        type_text(&mut h, &mut e, "x");
        type_text(&mut h, &mut e, "y");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "abc");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "");
    }

    #[test]
    fn a_typed_replacement_that_shares_letters_with_the_old_text_undoes_to_the_text_before() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        type_text(&mut h, &mut e, "ab");
        e.anchor = 0;
        e.head = 2;
        h.record(&TextEdit { text: "ab".into(), anchor: 2, head: 2, marked: None }, &e, None, Kind::Other);
        type_text(&mut h, &mut e, "b");
        type_text(&mut h, &mut e, "d");
        assert_eq!(e.text, "bd");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "ab");
    }

    #[test]
    fn backspaces_merge_and_undo_brings_back_all_of_them() {
        let (mut h, mut e) = (History::default(), typed("abcd"));
        delete(&mut h, &mut e, true);
        delete(&mut h, &mut e, true);
        assert_eq!(e.text, "ab");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "abcd");
        assert!(!h.can_undo());
    }

    #[test]
    fn forward_deletes_merge_and_undo_brings_back_all_of_them() {
        let (mut h, mut e) = (History::default(), typed("abcd"));
        move_to(&mut h, &mut e, 0);
        delete(&mut h, &mut e, false);
        delete(&mut h, &mut e, false);
        assert_eq!(e.text, "cd");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "abcd");
        assert_eq!(e.head, 0);
    }

    #[test]
    fn a_backspace_and_a_forward_delete_do_not_merge() {
        let (mut h, mut e) = (History::default(), typed("abcd"));
        move_to(&mut h, &mut e, 2);
        delete(&mut h, &mut e, true);
        delete(&mut h, &mut e, false);
        assert_eq!(e.text, "ad");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "acd");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "abcd");
    }

    #[test]
    fn a_delete_of_a_selection_is_a_step_of_its_own() {
        let (mut h, mut e) = (History::default(), typed("abcde"));
        delete(&mut h, &mut e, true);
        move_to(&mut h, &mut e, 3);
        let before = e.clone();
        e.anchor = 1;
        h.record(&before, &e, None, Kind::Other);
        delete(&mut h, &mut e, true);
        delete(&mut h, &mut e, true);
        assert_eq!(e.text, "d");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "ad");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "abcd");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "abcde");
    }

    #[test]
    fn cut_and_paste_are_steps_of_their_own_and_typing_does_not_join_a_paste() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        type_text(&mut h, &mut e, "a");
        change(&mut h, &mut e, Kind::Other, |e| Some(e.insert("xy")));
        type_text(&mut h, &mut e, "b");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "axy");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "a");
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "");
    }

    #[test]
    fn undo_and_redo_give_back_the_text_and_the_caret_after_the_step() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        type_text(&mut h, &mut e, "ab");
        assert!(h.undo(&mut e));
        assert_eq!(snapshot(&e), (String::new(), 0, 0));
        assert!(h.redo(&mut e));
        assert_eq!(snapshot(&e), ("ab".to_string(), 2, 2));
        assert!(!h.redo(&mut e));
    }

    #[test]
    fn a_new_step_drops_the_steps_that_could_be_redone() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        type_text(&mut h, &mut e, "a");
        h.end_step();
        type_text(&mut h, &mut e, "b");
        assert!(h.undo(&mut e));
        type_text(&mut h, &mut e, "c");
        assert!(!h.can_redo());
        assert!(!h.redo(&mut e));
        assert_eq!(e.text, "ac");
    }

    #[test]
    fn the_history_keeps_at_most_100_steps_and_drops_the_oldest() {
        let (mut h, mut e) = (History::default(), TextEdit::default());
        for _ in 0..150 {
            type_text(&mut h, &mut e, "a");
            h.end_step();
        }
        let mut undone = 0;
        while h.undo(&mut e) {
            undone += 1;
        }
        assert_eq!((undone, e.text.len()), (LIMIT, 50));
    }

    #[test]
    fn a_step_keeps_only_the_text_it_changed() {
        let mut e = TextEdit::new(&"x".repeat(10_000));
        let mut h = History::default();
        type_text(&mut h, &mut e, "y");
        let step = h.undo.back().unwrap();
        assert_eq!((step.removed.as_str(), step.inserted.as_str()), ("", "y"));
        h.end_step();
        delete(&mut h, &mut e, true);
        let step = h.undo.back().unwrap();
        assert_eq!((step.removed.as_str(), step.inserted.as_str()), ("y", ""));
    }

    /// Marks `text` as the Ui does: it replaces the marked text, or else the selection.
    fn mark(h: &mut History, e: &mut TextEdit, text: &str, selected: Range<usize>) {
        change(h, e, Kind::Other, |e| Some(e.mark(text, selected)));
    }

    #[test]
    fn a_composition_is_one_step_from_its_first_mark_to_its_insert() {
        let (mut h, mut e) = (History::default(), TextEdit { text: "ab".into(), anchor: 1, head: 1, marked: None });
        mark(&mut h, &mut e, "k", 1..1);
        mark(&mut h, &mut e, "ka", 2..2);
        mark(&mut h, &mut e, "\u{43a}", 2..2);
        change(&mut h, &mut e, Kind::Typing, |e| Some(e.insert("\u{43a}\u{438}")));
        assert_eq!(e.text, "a\u{43a}\u{438}b");
        assert!(h.undo(&mut e));
        assert_eq!(snapshot(&e), ("ab".to_string(), 1, 1));
        assert!(!h.can_undo());
    }

    #[test]
    fn an_empty_mark_ends_a_composition_and_one_that_leaves_the_text_leaves_no_step() {
        let (mut h, mut e) = (History::default(), TextEdit { text: "ab".into(), anchor: 1, head: 1, marked: None });
        mark(&mut h, &mut e, "x", 1..1);
        mark(&mut h, &mut e, "", 0..0);
        assert_eq!(e.text, "ab");
        assert_eq!(e.marked, None);
        assert!(!h.can_undo());
    }

    #[test]
    fn a_composition_ended_by_a_selection_is_one_step() {
        let (mut h, mut e) = (History::default(), TextEdit { text: "ab".into(), anchor: 1, head: 1, marked: None });
        mark(&mut h, &mut e, "xy", 2..2);
        let before = e.clone();
        e.marked = None;
        h.record(&before, &e, None, Kind::Other);
        assert!(h.undo(&mut e));
        assert_eq!(e.text, "ab");
    }

    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    /// The text, anchor and head of an edit.
    type Snap = (String, usize, usize);

    #[test]
    fn random_edits_undo_and_redo_through_the_states_the_test_passed() {
        for seed in 1..=300u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let (mut h, mut e) = (History::default(), TextEdit::new("start"));
            // The state after each command. A step begins at one of these states.
            let mut states: Vec<Snap> = vec![snapshot(&e)];
            for _ in 0..80 {
                let before = e.clone();
                let (replaced, kind) = match rng.below(12) {
                    0..=2 => (Some(e.insert(["a", " ", "b", "\u{e9}"][rng.below(4)])), Kind::Typing),
                    3 => (Some(e.insert("\n")), Kind::Other),
                    4 => {
                        let kind = if e.is_selecting() { Kind::Other } else { Kind::Backspace };
                        let to = prev_stop(&e);
                        (Some(e.delete_to(to)), kind)
                    }
                    5 => {
                        let kind = if e.is_selecting() { Kind::Other } else { Kind::Forward };
                        let to = next_stop(&e);
                        (Some(e.delete_to(to)), kind)
                    }
                    6 => (Some(e.insert("pasted")), Kind::Other),
                    7 => {
                        let text = ["", "k", "ka", "\u{43a}"][rng.below(4)];
                        let at = edit::snap(text, rng.below(text.len() + 1));
                        (Some(e.mark(text, at..at)), Kind::Other)
                    }
                    8 => {
                        e.unmark();
                        (None, Kind::Other)
                    }
                    9 => {
                        e.select_all();
                        (None, Kind::Other)
                    }
                    10 => {
                        // A selection that may change nothing.
                        let at = edit::snap(&e.text, rng.below(e.text.len() + 1));
                        e.move_head(at, rng.below(2) == 0);
                        (None, Kind::Other)
                    }
                    _ => {
                        let at = edit::snap(&e.text, rng.below(e.text.len() + 1));
                        e.move_head(at, false);
                        (None, Kind::Other)
                    }
                };
                h.record(&before, &e, replaced, kind);
                states.push(snapshot(&e));
            }
            if e.marked.is_some() {
                let before = e.clone();
                e.unmark();
                h.record(&before, &e, None, Kind::Other);
                states.push(snapshot(&e));
            }
            // Each undo goes to a state the test passed, further back than the one it left.
            // Each redo restores the state the step left: the text the undo left, with
            // the caret and selection the step recorded after it, which must be one of
            // the states the test passed.
            let mut at = states.len() - 1;
            let mut left: Vec<Snap> = Vec::new();
            loop {
                let from = snapshot(&e);
                let Some(after) = h.undo.back().map(|step| step.after) else { break };
                assert!(h.undo(&mut e), "seed {seed}: undo");
                let now = snapshot(&e);
                let back = (0..at).rev().find(|&j| states[j] == now);
                let back = back.unwrap_or_else(|| panic!("seed {seed}: undo gave {now:?}, no state before {at}"));
                assert!(
                    states.iter().any(|s| s.0 == from.0 && (s.1, s.2) == after),
                    "seed {seed}: recorded caret {after:?} is no state"
                );
                left.push((from.0, after.0, after.1));
                at = back;
            }
            while let Some(to) = left.pop() {
                assert!(h.redo(&mut e), "seed {seed}: redo");
                assert_eq!(snapshot(&e), to, "seed {seed}: redo gave a different state");
            }
            assert!(!h.redo(&mut e));
        }
    }
}
