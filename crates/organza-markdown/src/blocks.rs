//! The lines of a source as blocks: which of them are paragraphs, lists, quotes, code and tables, and which define
//! the address of a link. The text of the blocks is not read here: a definition can stand below the links that use it.

use std::ops::Range;

use crate::links::Links;
use crate::scan::{
    Bars, Breaks, Finder, HtmlEnd, address, count, count_back, find, html_block, html_tag, is_blank, is_space, label,
    title,
};
use crate::scan::{trim, trim_end, unescape};
use crate::work;

/// Where the text of a table cell goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Align {
    None,
    Left,
    Center,
    Right,
}

/// A text of the source.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Piece {
    start: usize,
    end: usize,
    /// Whether it lies in [`Blocks::joined`]: its lines do not follow each other in the source, as in a quote.
    pub joined: bool,
}

/// Quotes and items in more others than this are none of their own: their text belongs to the one at this depth.
pub(crate) const MAX_DEPTH: usize = 24;

/// The start of a block, the end of one, or a whole one.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Quote,
    /// The number of the first item, or None for bullets.
    List(Option<u64>),
    /// Whether the task of the item is done, if it is one.
    Item(Option<bool>),
    /// Its cells have the alignments between these two in [`Blocks::aligns`].
    Table(usize, usize),
    Row,
    /// The end of a quote, a list, an item, a table or a row.
    End,
    Paragraph(Piece),
    Heading(u8, Piece),
    /// The words after the fence of the code that comes next.
    Words(Piece),
    Code(Piece),
    /// A line of HTML, after this many spaces that are not in the source as such.
    Html(usize, Piece),
    Cell(Piece),
    Rule,
}

/// A top block: where it starts in the source, and its first event.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Top {
    pub start: usize,
    pub event: usize,
}

/// The blocks of a source. It keeps its memory from one source to the next.
#[derive(Default)]
pub(crate) struct Blocks {
    pub events: Vec<Event>,
    pub tops: Vec<Top>,
    pub aligns: Vec<Align>,
    joined: String,
    open: Vec<Open>,
    /// Which of `open` are quotes, and how many are quotes or items.
    quotes: Vec<usize>,
    depth: usize,
}

/// A block that goes on, with blocks in it.
#[derive(Clone, Copy)]
enum Open {
    Quote,
    /// The byte after the numbers of its items, or their bullet.
    List(u8),
    Item {
        /// How far its lines are indented.
        indent: usize,
        /// Whether nothing is in it yet.
        empty: bool,
    },
}

/// A line: its start, its end without the line break, and the start of the next one.
#[derive(Clone, Copy, Default)]
struct Line {
    start: usize,
    end: usize,
    next: usize,
}

/// A place in the white space and the marks that a line starts with. A tab goes up to the next column that is a
/// multiple of four.
#[derive(Clone, Copy)]
struct Cursor {
    at: usize,
    end: usize,
    /// The last place that was at such a column.
    stop: usize,
    /// The columns that are left of the tab before `at`.
    spare: usize,
}

/// The cells that a table gets for rows that are too short, at most: with many columns, rows of one byte would take
/// memory without limit.
const MAX_ADDED_CELLS: usize = 1 << 18;

/// How many of its events and the like a source that grows keeps the memory for.
pub(crate) const KEPT: usize = 256;

impl Blocks {
    /// Reads `text` from `from` on, where a top block starts.
    pub fn read(&mut self, text: &str, from: usize, links: &mut Links) {
        self.events.clear();
        self.tops.clear();
        self.aligns.clear();
        self.joined.clear();
        self.open.clear();
        self.quotes.clear();
        self.depth = 0;
        work::add(text.len() - from);
        // About as many as real texts have: growing by and by would copy them several times.
        self.events.reserve((text.len() - from) / 32);
        let returns = text.as_bytes()[from..].contains(&b'\r');
        let mut pass = Pass {
            text,
            bytes: text.as_bytes(),
            at: from,
            returns,
            breaks: Finder::default(),
            bars: Finder::default(),
            lines: [Line::default(); 2],
            rule_line: from,
            rules: [None; 3],
            out: self,
            links,
        };
        while pass.at < text.len() {
            pass.block();
        }
        pass.close(0);
    }

    /// Gives back the memory that only a large source needs.
    pub fn trim(&mut self) {
        self.events.clear();
        self.events.shrink_to(KEPT);
        self.tops.clear();
        self.tops.shrink_to(KEPT);
        self.aligns.shrink_to(KEPT);
        self.joined.clear();
        self.joined.shrink_to(16 * KEPT);
        self.open.shrink_to(KEPT);
        self.quotes.shrink_to(KEPT);
    }

    pub fn get<'a>(&'a self, text: &'a str, piece: Piece) -> &'a str {
        let (source, range) = self.place(text, piece);
        &source[range]
    }

    /// Where `piece` is: in `text`, or in what the blocks joined.
    pub fn place<'a>(&'a self, text: &'a str, piece: Piece) -> (&'a str, Range<usize>) {
        (if piece.joined { &self.joined } else { text }, piece.start..piece.end)
    }
}

struct Pass<'a> {
    text: &'a str,
    bytes: &'a [u8],
    /// The start of the line that is read next.
    at: usize,
    /// Whether some lines end with a carriage return.
    returns: bool,
    breaks: Finder<Breaks>,
    bars: Finder<Bars>,
    /// The last lines that were looked for.
    lines: [Line; 2],
    /// The start of a line, and from where on it has only one of `RULE_MARKS`, for those that were asked for. A line
    /// can start many lists in each other, and each of their marks could start a rule.
    rule_line: usize,
    rules: [Option<usize>; 3],
    out: &'a mut Blocks,
    links: &'a mut Links,
}

/// What a line starts at a place.
enum Start {
    Nothing,
    /// A block with blocks in it: the line goes on after its mark.
    Outer,
    /// The line is read.
    Whole,
}

impl Pass<'_> {
    fn line(&mut self, start: usize) -> Line {
        if let Some(line) = self.lines.iter().find(|l| l.start == start && l.next > start) {
            return *line;
        }
        let line = self.find_line(start);
        self.lines = [self.lines[1], line];
        line
    }

    fn find_line(&mut self, start: usize) -> Line {
        let len = self.bytes.len();
        if self.returns {
            let end = start + count(self.bytes, start, |b| b != b'\n' && b != b'\r');
            let both = self.bytes[end..].starts_with(b"\r\n");
            return Line { start, end, next: (end + 1 + usize::from(both)).min(len) };
        }
        let end = self.breaks.next(self.bytes, start, len);
        Line { start, end, next: (end + 1).min(len) }
    }

    /// The place in `line` after the marks of the open blocks that go on in it, and how many those are.
    fn inside(&self, line: Line) -> (Cursor, usize) {
        let mut cursor = Cursor { at: line.start, end: line.end, stop: line.start, spare: 0 };
        let mut quotes = 0;
        for (k, open) in self.out.open.iter().enumerate() {
            work::add(1);
            let before = cursor;
            let goes_on = match *open {
                Open::List(_) => true,
                Open::Quote => {
                    quotes += 1;
                    cursor.skip(self.bytes, 3);
                    cursor.quote(self.bytes)
                }
                Open::Item { indent, .. } => cursor.skip(self.bytes, indent) == indent || cursor.at == cursor.end,
            };
            if !goes_on {
                return (before, k);
            }
            if cursor.at == cursor.end && cursor.spare == 0 {
                // An empty line goes on in all items, up to the next quote.
                return (cursor, self.out.quotes.get(quotes).copied().unwrap_or(self.out.open.len()));
            }
        }
        (cursor, self.out.open.len())
    }

    /// Ends all open blocks but the first `keep`.
    fn close(&mut self, keep: usize) {
        while self.out.open.len() > keep {
            match self.out.open.pop() {
                Some(Open::Quote) => {
                    self.out.quotes.pop();
                    self.out.depth -= 1;
                }
                Some(Open::Item { .. }) => self.out.depth -= 1,
                _ => {}
            }
            self.outer_event(Event::End);
        }
    }

    /// Starts or ends a block with blocks in it.
    fn outer_event(&mut self, event: Event) {
        if self.out.depth <= MAX_DEPTH {
            self.out.events.push(event);
        }
    }

    fn open(&mut self, open: Open, event: Event) {
        self.outer_event(event);
        self.out.depth += usize::from(!matches!(open, Open::List(_)));
        self.out.open.push(open);
    }

    /// Makes room for a block that is no item: it ends the list it would be in, and is in the item around it.
    /// `line` is where it starts.
    fn start_block(&mut self, line: Line) {
        if let Some(Open::List(_)) = self.out.open.last() {
            self.close(self.out.open.len() - 1);
        }
        match self.out.open.last_mut() {
            Some(Open::Item { empty, .. }) => *empty = false,
            None => self.out.tops.push(Top { start: line.start, event: self.out.events.len() }),
            _ => {}
        }
    }

    fn block(&mut self) {
        let line = self.line(self.at);
        let (mut cursor, inside) = self.inside(line);
        self.close(inside);
        loop {
            let before = cursor;
            let indent = cursor.skip(self.bytes, 4);
            let start = if indent < 4 { self.outer(line, &mut cursor, indent) } else { Start::Nothing };
            match start {
                Start::Outer => {}
                Start::Whole => return,
                Start::Nothing => {
                    cursor = before;
                    break;
                }
            }
        }
        if is_blank(&self.bytes[cursor.at..line.end]) {
            // An item that starts with an empty line ends at the next one.
            if let Some(Open::Item { empty: true, .. }) = self.out.open.last() {
                self.close(self.out.open.len() - 1);
            }
            self.at = line.next;
            return;
        }
        let indent = cursor.skip(self.bytes, 4);
        self.start_block(line);
        if indent == 4 {
            return self.indented_code(line, cursor);
        }
        let rest = &self.bytes[cursor.at..line.end];
        if let Some(level) = heading(rest) {
            let text = self.heading_text(cursor.at + usize::from(level), line.end);
            self.out.events.push(Event::Heading(level, text));
            self.at = line.next;
        } else if let Some(len) = fence(rest) {
            self.fenced_code(line, cursor.at, indent, len);
        } else if self.is_rule(line, cursor.at) {
            self.out.events.push(Event::Rule);
            self.at = line.next;
        } else if let Some(end) = html_start(rest) {
            self.html(line, cursor, indent, end);
        } else {
            self.paragraph_or_definitions(line, cursor.at);
        }
    }

    /// Whether the text at `at` in `line` is a rule: three or more of `-`, `*` or `_`, with spaces between them.
    fn is_rule(&mut self, line: Line, at: usize) -> bool {
        let mark = self.bytes[at];
        let Some(k) = RULE_MARKS.iter().position(|&m| m == mark) else { return false };
        if self.rule_line != line.start {
            (self.rule_line, self.rules) = (line.start, [None; 3]);
        }
        let from = *self.rules[k]
            .get_or_insert_with(|| line.end - count_back(&self.bytes[line.start..line.end], |b| is_in_rule(b, mark)));
        at >= from && has_three(&self.bytes[at..line.end], mark)
    }

    /// Starts the quote or the item whose mark is at `cursor`, `indent` columns after the last one.
    fn outer(&mut self, line: Line, cursor: &mut Cursor, indent: usize) -> Start {
        if cursor.quote(self.bytes) {
            self.start_block(line);
            self.out.quotes.push(self.out.open.len());
            self.open(Open::Quote, Event::Quote);
            return Start::Outer;
        }
        let rest = &self.bytes[cursor.at..line.end];
        let Some((number, mark)) = list_mark(rest) else { return Start::Nothing };
        let byte = rest[mark - 1];
        if self.is_rule(line, cursor.at) {
            return Start::Nothing;
        }
        cursor.at += mark;
        cursor.skip(self.bytes, 1);
        let mut indent = indent + mark + 1;
        let after = *cursor;
        let blank = is_blank(&self.bytes[cursor.at..line.end]);
        if !blank {
            match cursor.skip(self.bytes, 4) {
                // The item starts with code that is indented.
                4 => *cursor = after,
                more => indent += more,
            }
        }
        if !matches!(self.out.open.last(), Some(&Open::List(b)) if b == byte) {
            self.start_block(line);
            self.open(Open::List(byte), Event::List(number));
        }
        let task = if blank { None } else { self.task(cursor) };
        let blank = is_blank(&self.bytes[cursor.at..line.end]);
        self.open(Open::Item { indent, empty: blank }, Event::Item(task));
        if blank {
            self.at = line.next;
            return Start::Whole;
        }
        if task.is_some() {
            cursor.skip_all(self.bytes);
            self.paragraph(line, cursor.at);
            return Start::Whole;
        }
        Start::Outer
    }

    /// Whether the task is done whose box is at `cursor`, if one is.
    fn task(&self, cursor: &mut Cursor) -> Option<bool> {
        let mut at = *cursor;
        at.skip(self.bytes, 3);
        let done = match self.bytes[at.at..at.end] {
            [b'[', b'x' | b'X', b']', ..] => true,
            [b'[', b, b']', ..] if is_space(b) => false,
            _ => return None,
        };
        at.at += 3;
        // At the very end of the source it can still become a link.
        let is_task = self.bytes.get(at.at).is_some_and(|&b| is_space(b) || matches!(b, b'\n' | b'\r'));
        is_task.then(|| {
            *cursor = at;
            done
        })
    }

    fn indented_code(&mut self, mut line: Line, mut cursor: Cursor) {
        // The empty lines at the end are no part of the code.
        let mut all = self.lines_of(line, cursor);
        let mut code = all;
        self.at = line.next;
        loop {
            line = self.line(line.next);
            let inside;
            (cursor, inside) = self.inside(line);
            let goes_on = cursor.skip(self.bytes, 4) == 4 || cursor.at == cursor.end;
            if inside < self.out.open.len() || !goes_on || cursor.at == self.bytes.len() {
                break;
            }
            self.add_line(&mut all, line, cursor);
            if !is_blank(&self.bytes[cursor.at..line.end]) {
                code = all;
                self.at = line.next;
            }
        }
        self.out.events.push(Event::Code(code));
    }

    fn fenced_code(&mut self, mut line: Line, at: usize, indent: usize, len: usize) {
        let fence = self.bytes[at];
        let words = self.trimmed(at + len, line.end);
        let mut code = None;
        loop {
            self.at = line.next;
            if self.at == self.bytes.len() {
                break;
            }
            line = self.line(line.next);
            let (mut cursor, inside) = self.inside(line);
            if inside < self.out.open.len() {
                break;
            }
            cursor.skip(self.bytes, indent);
            let mut end = cursor;
            if end.skip(self.bytes, 4 - indent) < 4 - indent {
                let rest = &self.bytes[end.at..line.end];
                let marks = count(rest, 0, |b| b == fence);
                // White space at the very end of the source is no line of the code yet.
                let is_unfinished = end.at == self.bytes.len();
                if is_unfinished || marks >= len && count(rest, marks, |b| b == b' ') == rest.len() - marks {
                    self.at = line.next;
                    break;
                }
            }
            match &mut code {
                Some(code) => self.add_line(code, line, cursor),
                None => code = Some(self.lines_of(line, cursor)),
            }
        }
        self.out.events.extend([Event::Words(words), Event::Code(code.unwrap_or_default())]);
    }

    fn html(&mut self, mut line: Line, mut cursor: Cursor, indent: usize, end: HtmlEnd) {
        let mut spaces = indent;
        loop {
            let at = Cursor { spare: 0, ..cursor };
            let text = self.lines_of(line, at);
            self.out.events.push(Event::Html(spaces, text));
            self.at = line.next;
            if matches!(end, HtmlEnd::With(end) if find(&self.text[..line.end], cursor.at, end).is_some()) {
                break;
            }
            line = self.line(line.next);
            let inside;
            (cursor, inside) = self.inside(line);
            let is_end = cursor.at == self.bytes.len()
                || matches!(end, HtmlEnd::Blank) && is_blank(&self.bytes[cursor.at..line.end]);
            if inside < self.out.open.len() || is_end {
                break;
            }
            spaces = cursor.spare;
        }
    }

    /// The text of a heading of one line between two places.
    fn heading_text(&self, start: usize, end: usize) -> Piece {
        let all = self.trimmed(start, end);
        let text = &self.text[all.start..all.end];
        let open = &text[..text.len() - count_back(text.as_bytes(), |b| b == b'#')];
        // The marks at the end belong to the heading when a space is before them.
        let text = if open.is_empty() || open.ends_with(' ') { trim_end(open) } else { text };
        Piece { end: all.start + text.len(), ..all }
    }

    /// The paragraph whose text starts at `at` in `line`, after the definitions it can start with.
    fn paragraph_or_definitions(&mut self, mut line: Line, mut at: usize) {
        let first = &self.text[at..line.end];
        // Most brackets are links in the text, and their first line tells.
        if !first.starts_with('[') || label(first, 0).is_some_and(|end| !first[end..].starts_with(':')) {
            return self.paragraph(line, at);
        }
        let (mut ahead, mut lazy) = self.paragraph_ahead(line, at);
        let mut start = self.out.tops.last().map_or(line.start, |top| top.start);
        while let Some(found) = definition(self.out.get(self.text, ahead), lazy) {
            let text = self.out.get(self.text, ahead);
            self.links.define(&text[found.label], unescape(&text[found.address]).into(), start);
            ahead.start += found.len;
            lazy = lazy.saturating_sub(found.len);
            for _ in 1..found.lines {
                line = self.line(line.next);
            }
            self.at = line.next;
            line = self.line(line.next);
            let (mut cursor, inside) = self.inside(line);
            let is_open = inside == self.out.open.len();
            let indent = cursor.skip(self.bytes, 4);
            if indent < 4 && self.interrupts(line, cursor.at, is_open) {
                return;
            }
            cursor.skip_all(self.bytes);
            at = cursor.at;
            if at == line.end {
                return;
            }
            let spaces = count(self.out.get(self.text, ahead).as_bytes(), 0, is_space);
            ahead.start += spaces;
            lazy = lazy.saturating_sub(spaces);
            if self.out.open.is_empty() && indent < 4 && self.bytes[at] == b'[' {
                // It reads the same as if nothing was above it.
                start = line.start;
                self.out.tops.push(Top { start, event: self.out.events.len() });
            }
        }
        self.paragraph(line, at);
    }

    /// The text from `at` in `line` to the end of the paragraph, and the end of what can be more than the label of a
    /// definition: below that comes a line that would make a heading, but for the blocks it is not in.
    fn paragraph_ahead(&mut self, line: Line, at: usize) -> (Piece, usize) {
        let mut cursor = Cursor { at, end: line.end, stop: at, spare: 0 };
        let mut text = self.lines_of(line, cursor);
        let mut line = line;
        let mut lazy = None;
        while line.next < self.bytes.len() {
            line = self.line(line.next);
            let inside;
            (cursor, inside) = self.inside(line);
            let is_open = inside == self.out.open.len();
            let mut start = cursor;
            if start.skip(self.bytes, 4) < 4 {
                if self.interrupts(line, start.at, is_open) {
                    break;
                }
                if underline(&self.bytes[start.at..line.end]).is_some() {
                    if is_open {
                        break;
                    }
                    lazy = lazy.or(Some(text.end - text.start));
                }
            }
            if is_blank(&self.bytes[start.at..line.end]) {
                break;
            }
            self.add_line(&mut text, line, Cursor { spare: 0, ..cursor });
        }
        (text, lazy.unwrap_or(text.end - text.start))
    }

    /// A paragraph whose text starts at `at` in `line`, or the heading or the table it turns out to be.
    fn paragraph(&mut self, mut line: Line, at: usize) {
        if self.table(line, at) {
            return;
        }
        let mut text = self.lines_of(line, Cursor { at, end: line.end, stop: at, spare: 0 });
        loop {
            self.at = line.next;
            if self.at == self.bytes.len() {
                break;
            }
            line = self.line(line.next);
            let (cursor, inside) = self.inside(line);
            let is_open = inside == self.out.open.len();
            let mut start = cursor;
            if start.skip(self.bytes, 4) < 4 {
                if is_open && let Some(level) = underline(&self.bytes[start.at..line.end]) {
                    self.at = line.next;
                    let text = self.without_line_end(text);
                    self.out.events.push(Event::Heading(level, text));
                    return;
                }
                if self.interrupts(line, start.at, is_open) {
                    break;
                }
            }
            start.skip_all(self.bytes);
            if start.at == line.end {
                break;
            }
            self.add_line(&mut text, line, Cursor { spare: 0, ..cursor });
        }
        let text = self.without_line_end(text);
        self.out.events.push(Event::Paragraph(text));
    }

    /// Whether the text at `at` in `line` ends the paragraph above it. `is_open` tells whether the line is in all
    /// the blocks that the paragraph is in.
    fn interrupts(&mut self, line: Line, at: usize, is_open: bool) -> bool {
        starts_block(&self.bytes[at..line.end], !is_open)
            || self.bytes.get(at) == Some(&b'|') && self.columns(line, at).is_some()
    }

    /// How many columns the table has whose first row is at `at` in `line`, if the next line makes it one, and where
    /// the marks in that line start.
    fn columns(&mut self, line: Line, at: usize) -> Option<(usize, usize)> {
        if line.next == self.bytes.len() {
            return None;
        }
        let below = self.line(line.next);
        let (cursor, inside) = self.inside(below);
        // Few lines start as one of marks does, so this comes before the look for bars.
        let first = self.bytes[cursor.at..below.end].iter().find(|b| **b != b' ');
        if inside < self.out.open.len() || !matches!(first, Some(b'|' | b':' | b'-')) {
            return None;
        }
        let columns = columns_of_row(&self.bytes[at..line.end])?;
        (alignments(&self.bytes[cursor.at..below.end], |_| ())? == columns).then_some((columns, cursor.at))
    }

    /// Reads the table whose first row is at `at` in `line`. Returns false if there is none.
    fn table(&mut self, line: Line, at: usize) -> bool {
        let Some((columns, marks)) = self.columns(line, at) else { return false };
        // A row that ends with a break of the line in its text is none.
        if !count_back(&self.bytes[at..line.end], |b| b == b'\\').is_multiple_of(2) {
            return false;
        }
        let below = self.line(line.next);
        let first = self.out.aligns.len();
        alignments(&self.bytes[marks..below.end], |align| self.out.aligns.push(align));
        self.out.events.push(Event::Table(first, first + columns));
        let mut added = 0;
        self.row(at, line.end, columns, &mut added);
        self.at = below.next;
        while self.at < self.bytes.len() {
            let line = self.line(self.at);
            let (mut cursor, inside) = self.inside(line);
            cursor.skip_all(self.bytes);
            let row = &self.bytes[cursor.at..line.end];
            let is_empty = is_blank(row.strip_prefix(b"|").unwrap_or(row));
            if inside < self.out.open.len() || is_empty || starts_block(row, true) {
                break;
            }
            self.row(cursor.at, line.end, columns, &mut added);
            self.at = line.next;
        }
        self.out.events.push(Event::End);
        true
    }

    /// The cells between `at` and `end`, as many as the table has `columns`.
    fn row(&mut self, mut at: usize, end: usize, columns: usize, added: &mut usize) {
        self.out.events.push(Event::Row);
        for _ in 0..columns {
            at += usize::from(self.bytes[at..end].starts_with(b"|"));
            at += count(&self.bytes[..end], at, is_space);
            if at == end {
                if *added == MAX_ADDED_CELLS {
                    break;
                }
                *added += 1;
            }
            let start = at;
            let mut has_bar = false;
            loop {
                at = self.bars.next(self.bytes, at, end);
                if at == end || self.bytes[at - 1] != b'\\' {
                    break;
                }
                has_bar = true;
                at += 1;
            }
            let cell = self.cell(start, at, has_bar);
            self.out.events.push(Event::Cell(cell));
        }
        self.out.events.push(Event::End);
    }

    /// The text of a cell. A `|` in it, if it `has_bar`, has a `\` before it, which is no part of the text.
    fn cell(&mut self, start: usize, end: usize, has_bar: bool) -> Piece {
        let text = trim_end(&self.text[start..end]);
        work::add(text.len());
        if !has_bar {
            return Piece { start, end: start + text.len(), joined: false };
        }
        let joined = &mut self.out.joined;
        let start = joined.len();
        for (k, part) in text.split("\\|").enumerate() {
            joined.push_str(if k > 0 { "|" } else { "" });
            joined.push_str(part);
        }
        Piece { start, end: joined.len(), joined: true }
    }

    fn trimmed(&self, start: usize, end: usize) -> Piece {
        let text = trim(&self.text[start..end]);
        let start = start + count(&self.bytes[..end], start, is_space);
        Piece { start, end: start + text.len(), joined: false }
    }

    /// The text of `line` from `cursor` on, with its line break. More lines can follow.
    fn lines_of(&mut self, line: Line, cursor: Cursor) -> Piece {
        let mut text = Piece { start: cursor.at, end: cursor.at, joined: false };
        self.add_line(&mut text, line, cursor);
        text
    }

    /// Adds a line to the last text that was made. The text stays a part of the source as long as it is one.
    fn add_line(&mut self, text: &mut Piece, line: Line, cursor: Cursor) {
        let breaks = self.bytes[line.end..line.next].len();
        let is_next = text.end == cursor.at && cursor.spare == 0;
        if !text.joined && is_next && (breaks == 0 || self.bytes[line.end] == b'\n') {
            text.end = line.next;
            return;
        }
        let joined = &mut self.out.joined;
        work::add(cursor.spare + line.next - cursor.at);
        if !text.joined {
            work::add(text.end - text.start);
            let start = joined.len();
            joined.push_str(&self.text[text.start..text.end]);
            *text = Piece { start, end: joined.len(), joined: true };
        }
        joined.extend(std::iter::repeat_n(' ', cursor.spare));
        joined.push_str(&self.text[cursor.at..line.end]);
        joined.push_str(if breaks > 0 { "\n" } else { "" });
        text.end = joined.len();
    }

    fn without_line_end(&self, text: Piece) -> Piece {
        let ends = self.out.get(self.text, text).ends_with('\n');
        Piece { end: text.end - usize::from(ends), ..text }
    }
}

impl Cursor {
    /// Goes over up to `want` columns of white space. Returns how many there were.
    fn skip(&mut self, bytes: &[u8], want: usize) -> usize {
        let mut left = want - self.spare.min(want);
        self.spare -= want - left;
        while left > 0 && self.at < self.end {
            match bytes[self.at] {
                b' ' => {
                    self.at += 1;
                    left -= 1;
                }
                b'\t' => {
                    let columns = 4 - (self.at - self.stop) % 4;
                    self.at += 1;
                    self.stop = self.at;
                    self.spare = columns.saturating_sub(left);
                    left = left.saturating_sub(columns);
                }
                _ => break,
            }
        }
        want - left
    }

    fn skip_all(&mut self, bytes: &[u8]) {
        self.spare = 0;
        self.at += count(&bytes[..self.end], self.at, |b| matches!(b, b' ' | b'\t'));
    }

    /// Goes over the mark of a quote, and the space after it.
    fn quote(&mut self, bytes: &[u8]) -> bool {
        let is_quote = self.at < self.end && bytes[self.at] == b'>';
        if is_quote {
            self.at += 1;
            self.skip(bytes, 1);
        }
        is_quote
    }
}

/// Whether a block starts with `s` that ends the paragraph above it. With `any_list` each list does, and else only
/// one that starts with text and at 1.
fn starts_block(s: &[u8], any_list: bool) -> bool {
    let Some(&first) = s.first() else { return true };
    let list = |s: &[u8]| {
        let after = |mark: usize| !is_blank(&s[mark..]);
        list_mark(s).is_some_and(|(number, mark)| any_list || number.is_none_or(|n| n == 1) && after(mark))
    };
    let is_rule = |s: &[u8]| count_back(s, |b| is_in_rule(b, first)) == s.len() && has_three(s, first);
    match first {
        b'>' => true,
        b'#' => heading(s).is_some(),
        b'`' | b'~' => fence(s).is_some(),
        b'<' => html_block(s).is_some(),
        b'-' | b'*' | b'_' => is_rule(s) || list(s),
        b'+' | b'0'..=b'9' => list(s),
        _ => false,
    }
}

/// The number of the item that `s` starts with, unless it has a bullet, and the length of the mark.
fn list_mark(s: &[u8]) -> Option<(Option<u64>, usize)> {
    let digits = count(s, 0, |b| b.is_ascii_digit());
    let (number, mark) = match s.get(digits)? {
        b'-' | b'+' | b'*' if digits == 0 => (None, 1),
        b'.' | b')' if (1..=9).contains(&digits) => {
            let number = s[..digits].iter().fold(0, |n, d| n * 10 + u64::from(d - b'0'));
            (Some(number), digits + 1)
        }
        _ => return None,
    };
    matches!(s.get(mark), None | Some(b' ' | b'\t')).then_some((number, mark))
}

/// The bytes that rules are made of.
const RULE_MARKS: [u8; 3] = *b"-*_";

fn is_in_rule(b: u8, mark: u8) -> bool {
    b == mark || matches!(b, b' ' | b'\t')
}

fn has_three(s: &[u8], mark: u8) -> bool {
    work::add(s.len());
    s.iter().filter(|&&b| b == mark).nth(2).is_some()
}

/// The level of the heading that the line `s` starts with, as many `#`.
fn heading(s: &[u8]) -> Option<u8> {
    let level = count(s, 0, |b| b == b'#');
    ((1..=6).contains(&level) && s.get(level).is_none_or(|&b| is_space(b))).then_some(level as u8)
}

/// The length of the fence that the line `s` starts with.
fn fence(s: &[u8]) -> Option<usize> {
    let mark = *s.first().filter(|b| matches!(b, b'`' | b'~'))?;
    let len = count(s, 0, |b| b == mark);
    work::add(if len >= 3 { s.len() } else { 0 });
    (len >= 3 && (mark == b'~' || !s[len..].contains(&b'`'))).then_some(len)
}

/// What ends the block of HTML that the line `s` starts, if it does. A tag that can be in a text starts one if nothing
/// comes after it.
fn html_start(s: &[u8]) -> Option<HtmlEnd> {
    let is_alone = || s[0] == b'<' && html_tag(s, 0).is_some_and(|end| is_blank(&s[end..]));
    html_block(s).or_else(|| is_alone().then_some(HtmlEnd::Blank))
}

/// The level of the heading above the line `s`, if that is all `=` or all `-`.
fn underline(s: &[u8]) -> Option<u8> {
    let level = match s.first()? {
        b'=' => 1,
        b'-' => 2,
        _ => return None,
    };
    is_blank(&s[count(s, 0, |b| b == s[0])..]).then_some(level)
}

/// How many cells the row `s` has, if there is a `|` in it.
fn columns_of_row(s: &[u8]) -> Option<usize> {
    work::add(s.len());
    if !s.contains(&b'|') {
        return None;
    }
    let is_bar = |i: usize| s[i] == b'|' && (i == 0 || s[i - 1] != b'\\');
    let last = (0..s.len()).rev().find(|&i| is_bar(i))?;
    let bars = (0..=last).filter(|&i| is_bar(i)).count();
    // A bar at the start or the end of the row is around the cells, not between them.
    Some(bars + 1 - usize::from(s[0] == b'|') - usize::from(is_blank(&s[last + 1..])))
}

/// Gives `each` the alignments of the row of marks `s`, as `|:--|--:|`. Returns how many there are, or None if `s`
/// is no such row.
fn alignments(s: &[u8], mut each: impl FnMut(Align)) -> Option<usize> {
    let indent = count(s, 0, |b| b == b' ');
    if indent > 3 {
        return None;
    }
    let s = &s[indent..];
    let mut has_bar = s.first() == Some(&b'|');
    let mut has_dash = false;
    let mut columns = 0;
    let mut cells = s[usize::from(has_bar)..].split(|&b| b == b'|').peekable();
    while let Some(cell) = cells.next() {
        work::add(cell.len() + 1);
        let is_last = cells.peek().is_none();
        has_bar |= !is_last;
        if !cell.iter().all(|b| matches!(b, b' ' | b':' | b'-')) {
            return None;
        }
        let mut marks = cell.iter().filter(|&&b| b != b' ');
        let dashes = cell.contains(&b'-');
        has_dash |= dashes;
        let left = marks.next() == Some(&b':');
        if is_last && !left && !dashes {
            break;
        }
        if !is_last && !dashes {
            return None;
        }
        let right = marks.any(|&b| b == b':');
        each(match (left, right) {
            (true, true) => Align::Center,
            (true, false) => Align::Left,
            (false, true) => Align::Right,
            (false, false) => Align::None,
        });
        columns += 1;
    }
    (has_bar && has_dash && columns > 0).then_some(columns)
}

/// A definition at the start of a text: where its label and its address are, and how much of the text it takes.
struct Definition {
    label: Range<usize>,
    address: Range<usize>,
    len: usize,
    lines: usize,
}

/// The definition that `s` starts with. Only its label can go past `lazy`.
fn definition(s: &str, lazy: usize) -> Option<Definition> {
    let bytes = s.as_bytes();
    let colon = label(s, 0)?;
    if bytes.get(colon) != Some(&b':') || colon >= lazy {
        return None;
    }
    let bytes = &bytes[..lazy];
    let after_space = |at: usize| at + count(bytes, at, is_space);
    // Over white space with one line break at most.
    let skip = |at: usize| {
        let end = after_space(at);
        if bytes.get(end) == Some(&b'\n') { after_space(end + 1) } else { end }
    };
    let is_line_end = |at: &usize| matches!(bytes.get(*at), None | Some(b'\n'));
    let start = skip(colon + 1);
    let (address, end) = address(bytes, start)?;
    if end == start {
        return None;
    }
    let title_start = skip(end);
    let title_end = if title_start > end { title(bytes, title_start) } else { None };
    // A title that does not end its line is none, and then the address has to.
    let end = title_end.map(after_space).filter(is_line_end).or_else(|| Some(after_space(end)).filter(is_line_end))?;
    let len = (end + 1).min(s.len());
    work::add(len);
    let lines = 1 + bytes[..end].iter().filter(|&&b| b == b'\n').count();
    Some(Definition { label: 1..colon - 1, address, len, lines })
}
