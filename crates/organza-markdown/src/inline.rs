//! The text of a block as runs of one style each.
//!
//! The text is read once, from its start to its end. Code, tags, addresses and links are settled on the way: they come
//! before the emphasis around them. `*`, `_` and `~` wait until the end of the text, or of the link they are in, and
//! then find their partners.

use std::ops::Range;
use std::rc::Rc;

use crate::blocks::KEPT;
use crate::chars::{Chars, entity, is_punctuation};
use crate::links::{Links, TopBlock};
use crate::scan::{
    Finder, Specials, address, autolink, count, count_back, find, html_tag, is_space, label, title, trim_end, unescape,
};
use crate::work;

/// How a run of text looks, and the address that it is a link to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<Rc<str>>,
}

/// A text as runs with one look each. The runs share one string, as most texts have one run and many have a few words
/// in others.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Runs {
    text: String,
    /// The end of each run in the text. It is empty when the whole text is plain.
    looks: Vec<(usize, Look)>,
}

impl Runs {
    /// A text with one plain run, or with none if it is empty.
    pub fn plain(text: String) -> Runs {
        Runs { text, looks: Vec::new() }
    }

    /// The runs, each with some text.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Look)> {
        const PLAIN: &Look = &Look { bold: false, italic: false, code: false, strike: false, link: None };
        let is_plain = self.looks.is_empty() && !self.text.is_empty();
        let mut start = 0;
        let looks =
            self.looks.iter().map(move |(end, look)| (&self.text[std::mem::replace(&mut start, *end)..*end], look));
        is_plain.then_some((self.text.as_str(), PLAIN)).into_iter().chain(looks)
    }
}

/// A part of the text, in the order of the source.
enum Part {
    /// Text as it is, from one place to another.
    Text(usize, usize),
    Chars(Chars),
    Code(usize, usize),
    /// A line break in the source, which is a space in the text.
    Space,
    Break,
    /// Some of `*`, `_` or `~`: the marks at this index.
    Marks(usize),
    /// A `[` or a `![`, as long as no link has started there.
    Open {
        image: bool,
    },
    /// The start of a link to the address at this index.
    Link(usize),
    LinkEnd,
}

/// A row of the same marks.
struct Marks {
    byte: u8,
    /// How many there are, and how many of them have no partner yet.
    len: usize,
    left: usize,
    opens: bool,
    closes: bool,
    /// The emphasis that ends here, and that which starts here.
    ended: Emphasis,
    started: Emphasis,
}

/// How many pairs of marks there are of each kind.
#[derive(Clone, Copy, Default)]
struct Emphasis {
    bold: usize,
    italic: usize,
    strike: usize,
}

/// A `[` that waits for its `]`.
struct Bracket {
    /// Its part, and where the text after it starts.
    part: usize,
    text: usize,
    image: bool,
    /// How many marks waited when it came.
    marks: usize,
}

/// What a comment, an instruction, a declaration and a CDATA section of HTML start and end with. The end of a comment
/// can share its dashes with the start.
const SPANS: [(&str, usize, &str); 4] = [("<!--", 2, "-->"), ("<?", 2, "?>"), ("<![CDATA[", 9, "]]>"), ("<!", 3, ">")];

/// Where a text is in its source, with what is known of the special bytes there.
pub(crate) struct Place<'a> {
    pub source: &'a str,
    pub range: Range<usize>,
    pub specials: &'a mut Finder<Specials>,
}

impl Place<'_> {
    /// The first special byte of the text from its byte `at` on, or its end.
    fn next_special(&mut self, at: usize) -> usize {
        let Range { start, end } = self.range;
        self.specials.next(self.source.as_bytes(), start + at, end) - start
    }
}

/// Reads texts. It keeps its memory from one to the next.
#[derive(Default)]
pub(crate) struct Reader {
    parts: Vec<Part>,
    marks: Vec<Marks>,
    /// The marks that have not looked for a partner yet, and those that wait for one after them.
    waiting: Vec<usize>,
    openers: Vec<usize>,
    brackets: Vec<Bracket>,
    /// How many of the brackets, from the first, are around a link, and so can be none.
    around_link: usize,
    addresses: Vec<Rc<str>>,
    /// Where the last row of backticks of each length starts, once `ticks_known`.
    ticks: Vec<usize>,
    ticks_known: bool,
    /// Which of `SPANS` have no end in the rest of the text.
    endless: [bool; SPANS.len()],
    writer: Writer,
}

impl Reader {
    /// The runs of the text at `place`, which is in `block`.
    pub fn runs(&mut self, place: &mut Place, links: &mut Links, block: TopBlock) -> Runs {
        let text = &place.source[place.range.clone()];
        if place.next_special(0) == text.len() {
            return Runs::plain(trim_end(text).into());
        }
        self.read(place, links, block);
        self.write(text, " ");
        // What is given out has no room to spare, as it is kept for long.
        let looks = match &mut self.writer.looks[..] {
            [(_, look)] if *look == Look::default() => Vec::new(),
            looks => looks.iter_mut().map(|(end, look)| (*end, std::mem::take(look))).collect(),
        };
        Runs { text: self.writer.text.as_str().into(), looks }
    }

    /// Adds the text at `place` to `out` without its styles, with the lines of the source.
    pub fn plain(&mut self, place: &mut Place, links: &mut Links, block: TopBlock, out: &mut String) {
        self.read(place, links, block);
        self.write(&place.source[place.range.clone()], "\n");
        out.push_str(&self.writer.text);
    }

    /// Gives back the memory that only a large text needs.
    pub fn trim(&mut self) {
        self.parts.clear();
        self.parts.shrink_to(KEPT);
        self.marks.clear();
        self.marks.shrink_to(KEPT);
        self.waiting.shrink_to(KEPT);
        self.openers.clear();
        self.openers.shrink_to(KEPT);
        self.brackets.clear();
        self.brackets.shrink_to(KEPT);
        self.addresses.clear();
        self.addresses.shrink_to(KEPT);
        self.ticks.clear();
        self.ticks.shrink_to(KEPT);
        self.writer.text.shrink_to(16 * KEPT);
        self.writer.looks.clear();
        self.writer.looks.shrink_to(KEPT);
    }

    fn read(&mut self, place: &mut Place, links: &mut Links, block: TopBlock) {
        let text = &place.source[place.range.clone()];
        self.parts.clear();
        self.marks.clear();
        self.waiting.clear();
        self.brackets.clear();
        self.around_link = 0;
        self.addresses.clear();
        self.ticks.clear();
        self.ticks_known = false;
        self.endless = Default::default();

        let bytes = text.as_bytes();
        // The text from `from` up to `at` is as it is, and has no part yet.
        let (mut from, mut at) = (0, 0);
        loop {
            at = place.next_special(at);
            let Some(&byte) = bytes.get(at) else { break };
            let next = bytes.get(at + 1).copied();
            match byte {
                b'\n' => {
                    let spaces = count_back(&bytes[..at], is_space);
                    self.text(from, at - spaces);
                    self.parts.push(if spaces >= 2 { Part::Break } else { Part::Space });
                    at = start_of_text(bytes, at + 1);
                    from = at;
                }
                b'\\' if next == Some(b'\n') => {
                    self.text(from, at);
                    self.parts.push(Part::Break);
                    at = start_of_text(bytes, at + 2);
                    from = at;
                }
                b'\\' if next.is_some_and(|b| b.is_ascii_punctuation()) => {
                    self.text(from, at);
                    from = at + 1;
                    at += 2;
                }
                b'&' => match entity(&text[at..]) {
                    Some((len, chars)) => {
                        self.text(from, at);
                        self.parts.push(Part::Chars(chars));
                        at += len;
                        from = at;
                    }
                    None => at += 1,
                },
                b'`' => {
                    let len = count(bytes, at, |b| b == b'`');
                    match self.closing_ticks(bytes, at + len, len) {
                        Some(end) => {
                            self.text(from, at);
                            self.parts.push(Part::Code(at + len, end));
                            at = end + len;
                            from = at;
                        }
                        None => at += len,
                    }
                }
                b'<' => {
                    if let Some(end) = autolink(bytes, at + 1) {
                        self.text(from, at);
                        self.start_link(text[at + 1..end].into());
                        self.text(at + 1, end);
                        self.parts.push(Part::LinkEnd);
                        at = end + 1;
                        from = at;
                    } else if let Some(end) = self.html(text, at) {
                        self.text(from, at);
                        self.text(at, end);
                        at = end;
                        from = at;
                    } else {
                        at += 1;
                    }
                }
                b'[' => {
                    // The text that has no part yet starts with an escaped byte, if one is in it.
                    let is_escaped = at - from == 1 && text[..from].ends_with('\\');
                    let image = at > from && bytes[at - 1] == b'!' && !is_escaped;
                    self.text(from, at - usize::from(image));
                    let bracket = Bracket { part: self.parts.len(), text: at + 1, image, marks: self.waiting.len() };
                    self.brackets.push(bracket);
                    self.parts.push(Part::Open { image });
                    at += 1;
                    from = at;
                }
                b']' => match self.close_bracket(text, at, links, block) {
                    Some((bracket, address, end)) => {
                        self.text(from, at);
                        self.pair_marks(bracket.marks);
                        self.parts[bracket.part] = Part::Link(self.addresses.len());
                        self.addresses.push(address);
                        self.parts.push(Part::LinkEnd);
                        if !bracket.image {
                            self.around_link = self.brackets.len();
                        }
                        at = end;
                        from = at;
                    }
                    None => at += 1,
                },
                b'*' | b'_' | b'~' => {
                    let len = count(bytes, at, |b| b == byte);
                    let (opens, closes) = flanks(byte, len, &text[..at], &text[at + len..]);
                    if (opens || closes) && (byte != b'~' || len <= 2) {
                        self.text(from, at);
                        let none = Emphasis::default();
                        self.waiting.push(self.marks.len());
                        self.parts.push(Part::Marks(self.marks.len()));
                        self.marks.push(Marks { byte, len, left: len, opens, closes, ended: none, started: none });
                        from = at + len;
                    }
                    at += len;
                }
                _ => at += 1,
            }
        }
        self.text(from, trim_end(text).len());
        self.pair_marks(0);
    }

    fn text(&mut self, from: usize, to: usize) {
        if from < to {
            self.parts.push(Part::Text(from, to));
        }
    }

    fn start_link(&mut self, address: Rc<str>) {
        self.parts.push(Part::Link(self.addresses.len()));
        self.addresses.push(address);
    }

    /// Where the next row of `len` backticks from `at` on starts.
    fn closing_ticks(&mut self, bytes: &[u8], mut at: usize, len: usize) -> Option<usize> {
        if self.ticks_known && self.ticks.get(len).is_none_or(|&last| last < at) {
            return None;
        }
        loop {
            at += count(bytes, at, |b| b != b'`');
            if at == bytes.len() {
                self.ticks_known = true;
                return None;
            }
            let found = count(bytes, at, |b| b == b'`');
            if found == len {
                return Some(at);
            }
            if !self.ticks_known {
                self.ticks.resize(self.ticks.len().max(found + 1), 0);
                self.ticks[found] = at;
            }
            at += found;
        }
    }

    /// The end of the tag, the comment or the like that starts at `at`.
    fn html(&mut self, text: &str, at: usize) -> Option<usize> {
        let rest = &text[at..];
        if !rest[1..].starts_with(['!', '?']) {
            return html_tag(text.as_bytes(), at);
        }
        let k = SPANS.iter().position(|(start, ..)| rest.starts_with(start))?;
        let (start, skip, end) = SPANS[k];
        if self.endless[k] || start == "<!" && !rest[2..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        let found = find(rest, skip, end);
        self.endless[k] = found.is_none();
        found.map(|i| at + i + end.len())
    }

    /// The bracket that the `]` at `at` closes, if the two make a link, with its address and its end.
    fn close_bracket(
        &mut self,
        text: &str,
        at: usize,
        links: &mut Links,
        block: TopBlock,
    ) -> Option<(Bracket, Rc<str>, usize)> {
        let bracket = self.brackets.pop()?;
        let is_around_link = self.brackets.len() < self.around_link;
        self.around_link = self.around_link.min(self.brackets.len());
        if is_around_link && !bracket.image {
            return None;
        }
        if let Some((address, end)) = destination(text, at + 1) {
            return Some((bracket, address, end));
        }
        let own = bracket.text - 1;
        let (from, end) = match label(text, at + 1) {
            Some(end) => (at + 1, end),
            None => {
                let end = if text[at + 1..].starts_with("[]") { at + 3 } else { at + 1 };
                (own, (label(text, own)? == at + 1).then_some(end)?)
            }
        };
        let name = if from == own { &text[own + 1..at] } else { &text[from + 1..end - 1] };
        Some((bracket, links.address(name, block)?, end))
    }

    /// Finds the partners of the marks that wait, from the one at `first` on.
    fn pair_marks(&mut self, first: usize) {
        self.openers.clear();
        // For each kind of closing marks, the first marks that a search by them has not gone past yet.
        let mut floors = [0; KINDS];
        work::add(self.waiting.len() - first);
        for k in first..self.waiting.len() {
            let closer = self.waiting[k];
            while self.marks[closer].closes && self.marks[closer].left > 0 {
                let floor = &mut floors[self.marks[closer].kind()];
                let mut near = self.openers.iter().rev().inspect(|_| work::add(1)).take_while(|&o| o >= floor);
                let Some(passed) = near.position(|&o| self.marks[o].fits(&self.marks[closer])) else {
                    *floor = closer;
                    break;
                };
                self.openers.truncate(self.openers.len() - passed);
                let opener = self.openers[self.openers.len() - 1];
                let pairs = self.marks[opener].left.min(self.marks[closer].left);
                let (is_strike, both) = (self.marks[closer].byte == b'~', [opener, closer]);
                for (i, m) in both.into_iter().enumerate() {
                    let marks = &mut self.marks[m];
                    marks.left -= pairs;
                    let emphasis = if i == 0 { &mut marks.started } else { &mut marks.ended };
                    if is_strike {
                        emphasis.strike += 1;
                    } else {
                        emphasis.bold += pairs / 2;
                        emphasis.italic += pairs % 2;
                    }
                }
                if self.marks[opener].left == 0 {
                    self.openers.pop();
                }
            }
            if self.marks[closer].opens && self.marks[closer].left > 0 {
                self.openers.push(closer);
            }
        }
        self.waiting.truncate(first);
    }

    /// Makes the runs of `text`, as it was read. `line_end` is what a line break of the source becomes.
    fn write(&mut self, text: &str, line_end: &str) {
        work::add(self.parts.len());
        let writer = &mut self.writer;
        writer.text.clear();
        writer.looks.clear();
        for part in &self.parts {
            match *part {
                Part::Text(from, to) => writer.write(&text[from..to], &self.addresses),
                Part::Chars((first, second)) => {
                    writer.write(first.encode_utf8(&mut [0; 4]), &self.addresses);
                    if let Some(second) = second {
                        writer.write(second.encode_utf8(&mut [0; 4]), &self.addresses);
                    }
                }
                Part::Code(from, to) => {
                    writer.now.code = true;
                    let is_padded = |b: Option<&u8>| matches!(b, Some(b' ' | b'\n'));
                    let bytes = &text.as_bytes()[from..to];
                    let has_text = bytes.iter().any(|b| !matches!(b, b' ' | b'\n'));
                    let pad = usize::from(has_text && is_padded(bytes.first()) && is_padded(bytes.last()));
                    for (i, line) in text[from + pad..to - pad].split('\n').enumerate() {
                        if i > 0 {
                            writer.write(" ", &self.addresses);
                        }
                        writer.write(line, &self.addresses);
                    }
                    writer.now.code = false;
                }
                Part::Space => writer.write(line_end, &self.addresses),
                Part::Break => writer.write("\n", &self.addresses),
                Part::Marks(k) => {
                    let marks = &self.marks[k];
                    writer.open.bold -= marks.ended.bold;
                    writer.open.italic -= marks.ended.italic;
                    writer.open.strike -= marks.ended.strike;
                    writer.restyle();
                    for _ in 0..marks.left {
                        writer.write(char::from(marks.byte).encode_utf8(&mut [0; 4]), &self.addresses);
                    }
                    writer.open.bold += marks.started.bold;
                    writer.open.italic += marks.started.italic;
                    writer.open.strike += marks.started.strike;
                    writer.restyle();
                }
                Part::Open { image } => writer.write(if image { "![" } else { "[" }, &self.addresses),
                Part::Link(k) => {
                    writer.links.push(k);
                    writer.now.link = Some(k);
                }
                Part::LinkEnd => {
                    writer.links.pop();
                    writer.now.link = writer.links.last().copied();
                }
            }
        }
        writer.finish(&self.addresses);
        writer.style = Style::default();
    }
}

/// How many kinds of closing marks there are: those of one kind can close the same ones.
const KINDS: usize = 14;

impl Marks {
    /// Whether the marks can close what `self` opens. Where one of them could do both, their lengths decide, as the
    /// specification has it: `*a**b*` is one emphasis with `**` in it.
    fn fits(&self, closer: &Marks) -> bool {
        if self.byte != closer.byte {
            return false;
        }
        if self.byte == b'~' {
            return self.len == closer.len;
        }
        !(self.closes || closer.opens) || !(self.len + closer.len).is_multiple_of(3) || closer.len.is_multiple_of(3)
    }

    fn kind(&self) -> usize {
        match self.byte {
            b'~' => 11 + self.len,
            b'*' => self.len % 3 + 3 * usize::from(self.opens),
            _ => 6 + self.len % 3 + 3 * usize::from(self.opens),
        }
    }
}

/// Puts text of one style together into runs.
#[derive(Default)]
struct Writer {
    text: String,
    /// The end and the look of each run that is finished, and the style of the one that is not.
    looks: Vec<(usize, Look)>,
    style: Style,
    /// The style of what comes next, and what is open around it.
    now: Style,
    open: Emphasis,
    links: Vec<usize>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    /// The index of its address.
    link: Option<usize>,
}

impl Writer {
    fn restyle(&mut self) {
        self.now.bold = self.open.bold > 0;
        self.now.italic = self.open.italic > 0;
        self.now.strike = self.open.strike > 0;
    }

    fn write(&mut self, text: &str, addresses: &[Rc<str>]) {
        let address = |s: Style| s.link.map(|k| &addresses[k]);
        let same = |a: Style, b: Style| a == Style { link: a.link, ..b } && address(a) == address(b);
        if self.style != self.now && !same(self.style, self.now) {
            self.finish(addresses);
            self.style = self.now;
        }
        work::add(text.len());
        self.text.push_str(text);
    }

    /// Ends the run.
    fn finish(&mut self, addresses: &[Rc<str>]) {
        if self.text.len() > self.looks.last().map_or(0, |run| run.0) {
            let Style { bold, italic, strike, code, link } = self.style;
            let link = link.map(|k| addresses[k].clone());
            self.looks.push((self.text.len(), Look { bold, italic, code, strike, link }));
        }
    }
}

/// The address in the `()` after the text of a link, which can start at `at`, and where they end.
fn destination(text: &str, at: usize) -> Option<(Rc<str>, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(at) != Some(&b'(') {
        return None;
    }
    let skip = |at: usize| at + count(bytes, at, |b| is_space(b) || b == b'\n');
    let (address, end) = address(bytes, skip(at + 1))?;
    let mut end = skip(end);
    if let Some(after) = title(bytes, end) {
        end = skip(after);
    }
    (bytes.get(end) == Some(&b')')).then(|| (unescape(&text[address]).into(), end + 1))
}

/// Whether `len` marks between `before` and `after` can open and can close emphasis.
fn flanks(byte: u8, len: usize, before: &str, after: &str) -> (bool, bool) {
    let (before, after) = (before.chars().next_back(), after.chars().next());
    let is_space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let is_mark = |c: Option<char>| c.is_some_and(is_punctuation);
    let opens = !is_space(after);
    let closes = !is_space(before);
    let edge_before = is_space(before) || is_mark(before);
    let edge_after = is_space(after) || is_mark(after);
    match byte {
        b'*' => (opens && (edge_before || !is_mark(after)), closes && (edge_after || !is_mark(before))),
        // They do not open or close inside a word.
        b'_' => (opens && edge_before, closes && edge_after),
        // One does not either, but two do.
        _ => {
            let two = len == 2;
            (opens && (edge_before || two), closes && (edge_after || two && !is_mark(before) || before == Some('~')))
        }
    }
}

/// Where the text of the line that starts at `at` starts.
fn start_of_text(bytes: &[u8], at: usize) -> usize {
    at + count(bytes, at, |b| matches!(b, b' ' | b'\t'))
}
