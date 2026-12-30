//! The text of a code editor: its lines, the selection, the steps that can be
//! undone, and what the keys do with them. It knows nothing of the page.

use std::ops::Range;

use organza::Motion;

use super::highlight::{Open, Part, Syntax};

/// How many steps can be undone.
const STEPS: usize = 1000;
/// How many lines the search for the other bracket of a pair looks at.
const PAIR_LINES: usize = 1000;

/// A place in code: a line, and a byte in it, both counted from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CodePlace {
    /// The line, from 0.
    pub line: usize,
    /// The byte in the line, from 0. At the line's length the place is the end of the line.
    pub column: usize,
}

impl CodePlace {
    /// The place at the byte `column` of the line `line`, both from 0.
    pub fn new(line: usize, column: usize) -> CodePlace {
        CodePlace { line, column }
    }
}

/// The part of the code that is selected: it starts at `anchor`, and the caret is at `head`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    pub anchor: CodePlace,
    pub head: CodePlace,
}

impl Selection {
    pub fn at(place: CodePlace) -> Selection {
        Selection { anchor: place, head: place }
    }

    pub fn range(&self) -> Range<CodePlace> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
}

/// `removed` stood at `at`, and `inserted` stands there now.
#[derive(Debug)]
struct Change {
    at: CodePlace,
    removed: String,
    inserted: String,
}

/// What a step is, so that typed letters join to one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Type,
    Delete,
    Other,
}

#[derive(Debug)]
struct Step {
    kind: Kind,
    changes: Vec<Change>,
    before: Selection,
    after: Selection,
}

/// How the keys treat the code.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Habits {
    pub syntax: Syntax,
    /// How many columns a tab is wide, and how many spaces one step to the right has.
    pub tab: usize,
    /// Whether the Tab key types a tab, and not spaces.
    pub tabs: bool,
}

#[derive(Debug)]
pub(crate) struct Buffer {
    lines: Vec<String>,
    /// How many columns each line is wide.
    widths: Vec<u32>,
    /// What each line starts in. Those from `known` on are out of date.
    open: Vec<Open>,
    known: usize,
    pub habits: Habits,
    pub selection: Selection,
    /// The column that Up and Down keep to.
    goal: Option<usize>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Whether the next change can join the last step.
    joins: bool,
    /// The text that an input method composes.
    pub composing: Option<Range<CodePlace>>,
}

/// The width of a character in columns: East Asian ones and emoji take two.
pub(crate) fn columns_of(c: char) -> usize {
    match c as u32 {
        0..0x300 => 1,
        // Marks that stand on the letter before them, joiners and variation selectors.
        0x300..0x370 | 0x200b..0x2010 | 0xfe00..0xfe10 | 0xe0100..0xe01f0 => 0,
        0x1100..0x1160
        | 0x2e80..0x303f
        | 0x3041..0xa4d0
        | 0xac00..0xd7a4
        | 0xf900..0xfb00
        | 0xfe30..0xfe70
        | 0xff00..0xff61
        | 0xffe0..0xffe7
        | 0x1f300..0x1f650
        | 0x1f680..0x1f700
        | 0x1f900..0x1fb00
        | 0x20000..0x3fffe => 2,
        _ => 1,
    }
}

/// The byte of `line` that stands in the column `goal` or just before it, and the column that it is in.
fn at_column(line: &str, goal: usize, tab: usize) -> usize {
    let mut column = 0;
    for (i, c) in line.char_indices() {
        let next = column + if c == '\t' { tab - column % tab } else { columns_of(c) };
        // The nearer edge of a wide character.
        if next > goal {
            return if goal - column > next - goal { i + c.len_utf8() } else { i };
        }
        column = next;
    }
    line.len()
}

/// The column of the byte `at` of `line`.
pub(crate) fn column_at(line: &str, at: usize, tab: usize) -> usize {
    line[..at].chars().fold(0, |column, c| column + if c == '\t' { tab - column % tab } else { columns_of(c) })
}

/// The number of bytes of white space that `line` starts with.
fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// What a word consists of: letters, or signs.
fn class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

/// The end of the word after `at`, or of the signs there.
fn word_end(line: &str, at: usize) -> usize {
    let start = at + (line[at..].len() - line[at..].trim_start().len());
    let Some(first) = line[start..].chars().next() else { return line.len() };
    line[start..].find(|c| class(c) != class(first)).map_or(line.len(), |i| start + i)
}

/// The start of the word before `at`, or of the signs there.
fn word_start(line: &str, at: usize) -> usize {
    let head = line[..at].trim_end();
    let Some(last) = head.chars().next_back() else { return 0 };
    head.char_indices().rev().find(|&(_, c)| class(c) != class(last)).map_or(0, |(i, c)| i + c.len_utf8())
}

fn closer(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        _ => return None,
    })
}

fn opener(close: char) -> Option<char> {
    ['(', '[', '{'].into_iter().find(|&open| closer(open) == Some(close))
}

/// The lines of `text`, whichever way they end.
fn split(text: &str) -> Vec<String> {
    text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect()
}

impl Buffer {
    pub fn new(text: &str, habits: Habits) -> Buffer {
        let lines = split(text);
        let mut buffer = Buffer {
            widths: Vec::with_capacity(lines.len()),
            open: vec![Open::Nothing; lines.len()],
            lines,
            known: 1,
            habits,
            selection: Selection::default(),
            goal: None,
            undo: Vec::new(),
            redo: Vec::new(),
            joins: false,
            composing: None,
        };
        buffer.measure();
        buffer
    }

    /// Counts the columns of every line again.
    fn measure(&mut self) {
        let tab = self.habits.tab;
        self.widths.clear();
        self.widths.extend(self.lines.iter().map(|line| column_at(line, line.len(), tab) as u32));
    }

    pub fn set_habits(&mut self, habits: Habits) {
        self.habits = habits;
        self.known = 1;
        self.measure();
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Whether the text is `text`, without putting it together.
    pub fn is(&self, text: &str) -> bool {
        let mut lines = self.lines.iter();
        let same =
            text.split('\n').all(|line| lines.next().is_some_and(|l| l == line.strip_suffix('\r').unwrap_or(line)));
        same && lines.next().is_none()
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, line: usize) -> &str {
        self.lines.get(line).map_or("", String::as_str)
    }

    /// The columns of the widest line.
    pub fn columns(&self) -> usize {
        self.widths.iter().copied().max().unwrap_or(0) as usize
    }

    /// The nearest place there is to `place`.
    pub fn clamp(&self, place: CodePlace) -> CodePlace {
        let line = place.line.min(self.lines.len() - 1);
        if line < place.line {
            return self.end();
        }
        let text = &self.lines[line];
        let mut column = place.column.min(text.len());
        while !text.is_char_boundary(column) {
            column -= 1;
        }
        CodePlace { line, column }
    }

    pub fn end(&self) -> CodePlace {
        let line = self.lines.len() - 1;
        CodePlace { line, column: self.lines[line].len() }
    }

    pub fn slice(&self, range: Range<CodePlace>) -> String {
        let Range { start, end } = range;
        if start.line == end.line {
            return self.lines[start.line][start.column..end.column].to_string();
        }
        let mut out = self.lines[start.line][start.column..].to_string();
        for line in &self.lines[start.line + 1..end.line] {
            out.push('\n');
            out.push_str(line);
        }
        out.push('\n');
        out.push_str(&self.lines[end.line][..end.column]);
        out
    }

    /// What the line `line` starts in.
    pub fn open(&mut self, line: usize) -> Open {
        let line = line.min(self.lines.len() - 1);
        let mut parts = Vec::new();
        while self.known <= line {
            let before = self.known - 1;
            parts.clear();
            self.open[self.known] = self.habits.syntax.line(&self.lines[before], self.open[before], &mut parts);
            self.known += 1;
        }
        self.open[line]
    }

    /// The coloured parts of the line `line`.
    pub fn parts(&mut self, line: usize, out: &mut Vec<(Range<usize>, Part)>) {
        let open = self.open(line);
        self.habits.syntax.line(&self.lines[line], open, out);
    }

    /// Puts `text` in the place of `range`. Returns where it ends.
    fn put(&mut self, range: Range<CodePlace>, text: &str) -> CodePlace {
        let Range { start, end } = range;
        let tail = self.lines[end.line].split_off(end.column);
        self.lines[start.line].truncate(start.column);
        let mut new = split(text);
        let last = new.len() - 1;
        let column = if last == 0 { start.column } else { 0 } + new[last].len();
        self.lines[start.line].push_str(&new[0]);
        // Most edits are in one line, and those need no list to be moved.
        if last > 0 || end.line > start.line {
            self.lines.splice(start.line + 1..end.line + 1, new.drain(1..));
            self.widths.splice(start.line + 1..end.line + 1, std::iter::repeat_n(0, last));
            self.open.splice(start.line + 1..end.line + 1, std::iter::repeat_n(Open::Nothing, last));
        }
        self.lines[start.line + last].push_str(&tail);
        let tab = self.habits.tab;
        for line in start.line..=start.line + last {
            self.widths[line] = column_at(&self.lines[line], self.lines[line].len(), tab) as u32;
        }
        self.reopen(start.line, end.line - start.line, last);
        CodePlace { line: start.line + last, column }
    }

    /// `removed` lines after `first` gave way to `added` ones. Reads the changed lines again, and leaves what is below
    /// them as it is when they end in the same way as before.
    fn reopen(&mut self, first: usize, removed: usize, added: usize) {
        if self.known <= first + 1 {
            return;
        }
        let below = first + added + 1;
        if self.known <= first + removed + 1 || below >= self.lines.len() {
            self.known = first + 1;
            return;
        }
        let (before, known) = (self.open[below], self.known + added - removed);
        self.known = first + 1;
        if self.open(below) == before {
            self.known = known;
        }
    }

    /// Makes `changes`, which follow one another, as one step or as a part of the last one.
    fn edit(&mut self, kind: Kind, changes: Vec<(Range<CodePlace>, String)>) {
        let before = self.selection;
        let mut done = Vec::with_capacity(changes.len());
        for (range, inserted) in changes {
            let removed = self.slice(range.clone());
            let at = range.start;
            let end = self.put(range, &inserted);
            self.selection = Selection::at(end);
            done.push(Change { at, removed, inserted });
        }
        self.goal = None;
        self.redo.clear();
        let joins = std::mem::replace(&mut self.joins, kind != Kind::Other);
        match self.undo.last_mut().filter(|last| joins && last.kind == kind) {
            Some(last) => last.changes.extend(done),
            None => self.undo.push(Step { kind, changes: done, before, after: before }),
        }
        if self.undo.len() > STEPS {
            self.undo.remove(0);
        }
    }

    /// The step is done, with this selection after it.
    fn land(&mut self, selection: Selection) {
        self.selection = selection;
        if let Some(step) = self.undo.last_mut() {
            step.after = selection;
        }
    }

    /// Puts `text` in the place of the selection.
    pub fn insert(&mut self, text: &str, kind: Kind) {
        let text = if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text.to_string() };
        self.edit(kind, vec![(self.selection.range(), text)]);
        self.land(self.selection);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes the last step back. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else { return false };
        for change in step.changes.iter().rev() {
            let end = end_of(change.at, &change.inserted);
            self.put(change.at..end, &change.removed);
        }
        (self.selection, self.goal, self.joins) = (step.before, None, false);
        self.redo.push(step);
        true
    }

    /// Makes the last undone step again. Returns whether there was one.
    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else { return false };
        for change in &step.changes {
            let end = end_of(change.at, &change.removed);
            self.put(change.at..end, &change.inserted);
        }
        (self.selection, self.goal, self.joins) = (step.after, None, false);
        self.undo.push(step);
        true
    }

    /// Shows what an input method composes in the place of what it composed before, or of the selection.
    pub fn compose(&mut self, text: &str, selected: Range<usize>) {
        if self.composing.take().is_some() {
            // Each state of the composition replaces the step of the last one.
            self.undo();
            self.redo.clear();
        }
        self.joins = false;
        if text.is_empty() {
            return;
        }
        let start = self.selection.range().start;
        self.insert(text, Kind::Other);
        self.composing = Some(start..self.selection.head);
        let at = |i: usize| self.clamp(CodePlace { line: start.line, column: start.column + i });
        self.selection = Selection { anchor: at(selected.start), head: at(selected.end) };
    }

    /// Moves the caret to `place`, and leaves the other end of the selection with `extend`.
    pub fn go(&mut self, place: CodePlace, extend: bool) {
        self.selection.head = self.clamp(place);
        if !extend {
            self.selection.anchor = self.selection.head;
        }
        (self.goal, self.joins) = (None, false);
    }

    /// Where `motion` takes the caret. `beside` says where the next stop in the line is, to the left or to the right.
    pub fn target(&self, motion: Motion, beside: impl FnOnce() -> usize) -> CodePlace {
        let head = self.selection.head;
        let CodePlace { line, column } = head;
        let text = self.line(line);
        let (first, last) = (line == 0, line + 1 == self.lines.len());
        let at = |column| CodePlace { line, column };
        let before = || CodePlace { line: line - 1, column: self.lines[line - 1].len() };
        let after = CodePlace { line: line + 1, column: 0 };
        match motion {
            Motion::Left | Motion::WordLeft if column == 0 => {
                if first {
                    head
                } else {
                    before()
                }
            }
            Motion::Right | Motion::WordRight if column == text.len() => {
                if last {
                    head
                } else {
                    after
                }
            }
            Motion::Left | Motion::Right => at(beside()),
            Motion::WordLeft => at(word_start(text, column)),
            Motion::WordRight => at(word_end(text, column)),
            Motion::Up => self.lines_away(-1),
            Motion::Down => self.lines_away(1),
            // First to the start of the code in the line, and from there to that of the line.
            Motion::LineStart | Motion::ParagraphStart => {
                let indent = indent_of(text);
                at(if column == indent { 0 } else { indent })
            }
            Motion::LineEnd | Motion::ParagraphEnd => at(text.len()),
            Motion::Start => CodePlace::default(),
            Motion::End => self.end(),
        }
    }

    /// The place `by` lines below the caret, in the same column. Past the first and the last line it is their end.
    pub fn lines_away(&self, by: isize) -> CodePlace {
        let head = self.selection.head;
        let Some(line) = head.line.checked_add_signed(by) else { return CodePlace::default() };
        if line >= self.lines.len() {
            return self.end();
        }
        CodePlace { line, column: at_column(&self.lines[line], self.goal(), self.habits.tab) }
    }

    /// The column that Up and Down keep to.
    fn goal(&self) -> usize {
        let head = self.selection.head;
        self.goal.unwrap_or_else(|| column_at(self.line(head.line), head.column, self.habits.tab))
    }

    /// Moves the caret as `motion` does. Without `extend` a selection ends at the side the motion goes to.
    pub fn go_by(&mut self, motion: Motion, extend: bool, beside: impl FnOnce() -> usize) {
        let upright = matches!(motion, Motion::Up | Motion::Down);
        let goal = upright.then(|| self.goal());
        let range = self.selection.range();
        let to = match motion {
            Motion::Left if !extend && !self.selection.is_empty() => range.start,
            Motion::Right if !extend && !self.selection.is_empty() => range.end,
            _ => self.target(motion, beside),
        };
        self.go(to, extend);
        self.goal = goal;
    }

    /// Moves the caret `by` lines, in its column.
    pub fn go_lines(&mut self, by: isize, extend: bool) {
        let goal = Some(self.goal());
        self.go(self.lines_away(by), extend);
        self.goal = goal;
    }

    /// The word at `place`, or the signs or the space there.
    pub fn word_at(&self, place: CodePlace) -> Range<CodePlace> {
        let CodePlace { line, column } = self.clamp(place);
        let text = self.line(line);
        let here = text[column..].chars().next();
        let before = text[..column].chars().next_back();
        // At the end of a word that word counts, and not the space or the sign after it.
        let of = match (before, here) {
            (Some(b), Some(h)) if class(b) == 1 && class(h) != 1 => class(b),
            (_, Some(h)) => class(h),
            (Some(b), None) => class(b),
            (None, None) => return CodePlace { line, column }..CodePlace { line, column },
        };
        let start = text[..column].char_indices().rev().find(|&(_, c)| class(c) != of);
        let start = start.map_or(0, |(i, c)| i + c.len_utf8());
        let end = text[column..].find(|c| class(c) != of).map_or(text.len(), |i| column + i);
        CodePlace { line, column: start }..CodePlace { line, column: end }
    }

    /// The line `line` with its end, up to the start of the next one.
    pub fn whole_line(&self, line: usize) -> Range<CodePlace> {
        let line = line.min(self.lines.len() - 1);
        let next = CodePlace { line: line + 1, column: 0 };
        CodePlace { line, column: 0 }..if next.line < self.lines.len() { next } else { self.end() }
    }

    /// Types `text`. A bracket or a quote gets its other half, takes the selection between the two, or steps over the
    /// half that is there already.
    pub fn type_text(&mut self, text: &str) {
        let mut chars = text.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else { return self.insert(text, Kind::Other) };
        let quote = c == '"' || c == '`' || (c == '\'' && self.habits.syntax.single_quotes());
        let other = if quote { Some(c) } else { closer(c) };
        let head = self.selection.head;
        if let Some(other) = other.filter(|_| !self.selection.is_empty()) {
            let Range { start, end } = self.selection.range();
            let inside = self.slice(start..end);
            self.joins = false;
            self.edit(Kind::Other, vec![(start..end, format!("{c}{inside}{other}"))]);
            let shift = |p: CodePlace| if p.line == start.line { CodePlace { column: p.column + 1, ..p } } else { p };
            return self.land(Selection { anchor: shift(start), head: shift(end) });
        }
        let line = &self.lines[head.line];
        let (before, after) = (line[..head.column].chars().next_back(), line[head.column..].chars().next());
        let is_closed = |line: &str| match opener(c) {
            Some(open) => line.matches(open).count() <= line.matches(c).count(),
            None => line.matches(c).count().is_multiple_of(2),
        };
        if self.selection.is_empty() && after == Some(c) && (quote || opener(c).is_some()) && is_closed(line) {
            return self.go(CodePlace { column: head.column + c.len_utf8(), ..head }, false);
        }
        // Before a word the user means the bracket alone, and after one a quote is an apostrophe.
        let room = after.is_none_or(|a| a.is_whitespace() || opener(a).is_some() || matches!(a, ',' | ';' | ':'));
        let fits = room && !(quote && before.is_some_and(|b| class(b) == 1 || b == c));
        let indent = line[..head.column].to_string();
        if let Some(other) = other.filter(|_| fits)
            && self.selection.is_empty()
            && !self.in_words(head)
        {
            self.edit(Kind::Type, vec![(head..head, format!("{c}{other}"))]);
            return self.land(Selection::at(CodePlace { column: head.column + c.len_utf8(), ..head }));
        }
        // A closing bracket alone in its line goes back to where its pair stands.
        if opener(c).is_some() && self.selection.is_empty() && indent.trim().is_empty() {
            self.insert(text, Kind::Type);
            let at = CodePlace { column: head.column, ..head };
            if let Some(pair) = self.pair_of(at).filter(|pair| pair.line < head.line) {
                let line = &self.lines[pair.line];
                let wanted = line[..indent_of(line)].to_string();
                if wanted != indent {
                    self.edit(Kind::Type, vec![(CodePlace { column: 0, ..head }..at, wanted.clone())]);
                    self.land(Selection::at(CodePlace { column: wanted.len() + 1, ..head }));
                }
            }
            return;
        }
        // A new word is a new step.
        if c.is_whitespace() && before.is_some_and(|b| !b.is_whitespace()) {
            self.joins = false;
        }
        self.insert(text, Kind::Type);
    }

    /// Whether `place` is in a comment or in a string.
    fn in_words(&mut self, place: CodePlace) -> bool {
        let mut parts = Vec::new();
        self.parts(place.line, &mut parts);
        let end = self.lines[place.line].len();
        parts.iter().any(|(range, part)| match part {
            Part::Comment => range.start < place.column && (place.column < range.end || range.end == end),
            Part::String => range.start < place.column && place.column < range.end,
            _ => false,
        })
    }

    /// One step to the right.
    fn step(&self) -> String {
        if self.habits.tabs { "\t".into() } else { " ".repeat(self.habits.tab) }
    }

    /// Starts a new line that is as far to the right as this one, and further after an open bracket.
    pub fn new_line(&mut self) {
        let Range { start, end } = self.selection.range();
        let line = &self.lines[start.line];
        let head = &line[..start.column];
        let indent = head[..indent_of(head)].to_string();
        let last = head.trim_end().chars().next_back();
        let next = self.lines[end.line][end.column..].trim_start().chars().next();
        let deeper = last.is_some_and(|c| closer(c).is_some() || (c == ':' && self.habits.syntax.ends_with_colon()));
        self.joins = false;
        let mut text = format!("\n{indent}");
        if deeper {
            text += &self.step();
        }
        let caret = CodePlace { line: start.line + 1, column: text.len() - 1 };
        // Between two brackets the closing one gets a line of its own.
        if deeper && last.and_then(closer).is_some_and(|c| next == Some(c)) {
            text += &format!("\n{indent}");
        }
        self.edit(Kind::Other, vec![(start..end, text)]);
        self.land(Selection::at(caret));
    }

    /// Deletes the selection, or what lies between the caret and `to`.
    pub fn delete_to(&mut self, to: CodePlace) {
        let head = self.selection.head;
        let mut range = if self.selection.is_empty() { head.min(to)..head.max(to) } else { self.selection.range() };
        if range.is_empty() {
            return;
        }
        // Backspace between two halves that stand side by side takes both.
        if self.selection.is_empty() && to.line == head.line && to < head {
            let line = &self.lines[head.line];
            let after = line[head.column..].chars().next();
            let gone = &line[to.column..head.column];
            let pair = gone.chars().next().filter(|c| gone.len() == c.len_utf8());
            if let Some((c, after)) = pair.zip(after)
                && (closer(c) == Some(after) || (matches!(c, '"' | '`' | '\'') && c == after))
            {
                range.end.column += after.len_utf8();
            }
        }
        let kind = if self.selection.is_empty() { Kind::Delete } else { Kind::Other };
        self.edit(kind, vec![(range, String::new())]);
        self.land(self.selection);
    }

    /// Where Backspace goes in the white space at the start of a line: a whole step to the left.
    pub fn step_back(&self) -> Option<CodePlace> {
        let CodePlace { line, column } = self.selection.head;
        let head = &self.line(line)[..column];
        let spaces = head.bytes().all(|b| b == b' ') && column > 0;
        spaces.then(|| CodePlace { line, column: (column - 1) / self.habits.tab * self.habits.tab })
    }

    /// The lines that the selection touches. One that it only reaches the start of does not count.
    fn touched(&self) -> Range<usize> {
        let Range { start, end } = self.selection.range();
        let last = if end.column == 0 && end.line > start.line { end.line - 1 } else { end.line };
        start.line..last + 1
    }

    /// Changes the start of each touched line: `f` gives the bytes to take away at a byte, and what to put there.
    fn at_starts(&mut self, mut f: impl FnMut(&str) -> Option<(Range<usize>, String)>) {
        let selection = self.selection;
        let (mut changes, mut ends) = (Vec::new(), [selection.anchor, selection.head]);
        for line in self.touched() {
            let Some((range, text)) = f(&self.lines[line]) else { continue };
            for end in ends.iter_mut().filter(|end| end.line == line) {
                if end.column >= range.end {
                    end.column = end.column + text.len() - range.len();
                } else {
                    end.column = end.column.min(range.start);
                }
            }
            let place = |column| CodePlace { line, column };
            changes.push((place(range.start)..place(range.end), text));
        }
        if changes.is_empty() {
            return;
        }
        self.joins = false;
        self.edit(Kind::Other, changes);
        self.land(Selection { anchor: ends[0], head: ends[1] });
    }

    /// Tab: moves the touched lines a step to the right, or types one step when the selection is in one line.
    pub fn indent(&mut self) {
        let Range { start, end } = self.selection.range();
        if start.line == end.line {
            let column = column_at(&self.lines[start.line], start.column, self.habits.tab);
            let spaces = self.habits.tab - column % self.habits.tab;
            let text = if self.habits.tabs { "\t".to_string() } else { " ".repeat(spaces) };
            return self.insert(&text, Kind::Other);
        }
        self.shift();
    }

    /// Moves the touched lines a step to the right.
    pub fn shift(&mut self) {
        let step = self.step();
        self.at_starts(|line| (!line.is_empty()).then(|| (0..0, step.clone())));
    }

    /// Shift-Tab: moves the touched lines a step to the left.
    pub fn outdent(&mut self) {
        let tab = self.habits.tab;
        self.at_starts(|line| {
            let spaces = line.bytes().take(tab).take_while(|&b| b == b' ').count();
            let gone = if line.starts_with('\t') { 1 } else { spaces };
            (gone > 0).then(|| (0..gone, String::new()))
        });
    }

    /// Makes the touched lines comments, or code again when all of them are comments.
    pub fn comment(&mut self) {
        let Some(sign) = self.habits.syntax.line_comment() else { return };
        let code = |line: &str| !line.trim().is_empty();
        let touched = &self.lines[self.touched()];
        let off = touched.iter().any(|l| code(l))
            && touched.iter().filter(|l| code(l)).all(|l| l.trim_start().starts_with(sign));
        let at = touched.iter().filter(|l| code(l)).map(|l| indent_of(l)).min().unwrap_or(0);
        self.at_starts(|line| {
            if !code(line) {
                return None;
            }
            if !off {
                return Some((at..at, format!("{sign} ")));
            }
            let start = indent_of(line);
            let space = line[start + sign.len()..].starts_with(' ') as usize;
            Some((start..start + sign.len() + space, String::new()))
        });
    }

    /// Moves the touched lines past the one above or below them.
    pub fn move_lines(&mut self, down: bool) {
        let Range { start, end } = self.touched();
        if (down && end >= self.lines.len()) || (!down && start == 0) {
            return;
        }
        let (first, last) = if down { (start, end) } else { (start - 1, end - 1) };
        let mut lines = self.lines[first..=last].to_vec();
        if down {
            lines.rotate_right(1)
        } else {
            lines.rotate_left(1)
        }
        let range = CodePlace { line: first, column: 0 }..CodePlace { line: last, column: self.lines[last].len() };
        let selection = self.selection;
        self.joins = false;
        self.edit(Kind::Other, vec![(range, lines.join("\n"))]);
        let moved = |p: CodePlace| {
            let line = if down { p.line + 1 } else { p.line - 1 };
            self.clamp(CodePlace { line, ..p })
        };
        self.land(Selection { anchor: moved(selection.anchor), head: moved(selection.head) });
    }

    /// Deletes the touched lines.
    pub fn delete_lines(&mut self) {
        let Range { start, end } = self.touched();
        let column = self.selection.head.column;
        let whole = CodePlace { line: start, column: 0 }..self.whole_line(end - 1).end;
        // The last line takes the end of the one before it with it.
        let range = if end == self.lines.len() && start > 0 {
            CodePlace { line: start - 1, column: self.lines[start - 1].len() }..self.end()
        } else {
            whole
        };
        self.joins = false;
        self.edit(Kind::Other, vec![(range, String::new())]);
        self.land(Selection::at(self.clamp(CodePlace { line: start.min(self.lines.len() - 1), column })));
    }

    /// The bracket beside the caret and its other half.
    pub fn pair(&mut self) -> Option<[CodePlace; 2]> {
        let CodePlace { line, column } = self.selection.head;
        let text = self.line(line);
        let is_bracket = |c: &char| closer(*c).or(opener(*c)).is_some();
        let before = text[..column].chars().next_back().filter(is_bracket).map(|c| column - c.len_utf8());
        let after = text[column..].chars().next().filter(is_bracket).map(|_| column);
        [before, after].into_iter().flatten().find_map(|column| {
            let at = CodePlace { line, column };
            Some([at, self.pair_of(at)?])
        })
    }

    /// The other half of the bracket at `at`. Those in strings and in comments do not count.
    fn pair_of(&mut self, at: CodePlace) -> Option<CodePlace> {
        let c = self.line(at.line)[at.column..].chars().next()?;
        let (other, down) = match (closer(c), opener(c)) {
            (Some(other), _) => (other, true),
            (_, Some(other)) => (other, false),
            _ => return None,
        };
        let (mut depth, mut parts) = (0, Vec::new());
        for away in 0..PAIR_LINES {
            let line = if down { at.line + away } else { at.line.checked_sub(away)? };
            if line >= self.lines.len() {
                return None;
            }
            parts.clear();
            self.parts(line, &mut parts);
            let is_code = |i: usize| {
                let part = parts.iter().find(|(range, _)| range.contains(&i));
                !part.is_some_and(|(_, part)| matches!(part, Part::String | Part::Comment))
            };
            if away == 0 && !is_code(at.column) {
                return None;
            }
            let text = &self.lines[line];
            let mut found = |i: usize, b: char| {
                if (b != c && b != other) || !is_code(i) {
                    return false;
                }
                depth += if b == c { 1 } else { -1 };
                depth == 0
            };
            let hit = if down {
                let from = if away == 0 { at.column } else { 0 };
                text[from..].char_indices().map(|(i, b)| (from + i, b)).find(|&(i, b)| found(i, b))
            } else {
                let to = if away == 0 { at.column + c.len_utf8() } else { text.len() };
                text[..to].char_indices().rev().find(|&(i, b)| found(i, b))
            };
            if let Some((column, _)) = hit {
                return Some(CodePlace { line, column });
            }
        }
        None
    }
}

/// Where `text` ends that starts at `at`.
fn end_of(at: CodePlace, text: &str) -> CodePlace {
    match text.rfind('\n') {
        Some(i) => CodePlace { line: at.line + text.matches('\n').count(), column: text.len() - i - 1 },
        None => CodePlace { line: at.line, column: at.column + text.len() },
    }
}

#[cfg(test)]
#[path = "buffer_tests.rs"]
mod tests;
