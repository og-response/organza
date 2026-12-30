//! The source as a list of blocks, which the view compares and draws.

pub(crate) use crate::blocks::Align;
use crate::blocks::{Blocks, Event, MAX_DEPTH, Piece};
pub(crate) use crate::inline::{Look, Runs};
use crate::inline::{Place, Reader};
use crate::links::{Links, TopBlock};
use crate::scan::{Finder, Specials, count, unescape};
use crate::work;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    /// Whether the task of the item is done, if it is one.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Block {
    Paragraph(Runs),
    Heading(u8, Runs),
    Code {
        lang: String,
        code: String,
    },
    /// The number of the first item, or None for bullets.
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Quote(Vec<Block>),
    /// The rows, the header first. Each cell is a paragraph.
    Table {
        aligns: Vec<Align>,
        rows: Vec<Vec<Runs>>,
    },
    Rule,
}

/// A source that is read again as it grows.
#[derive(Default)]
pub(crate) struct Source {
    text: String,
    /// The last top block whose first two lines are complete.
    last: TopBlock,
    links: Links,
    blocks: Blocks,
    reader: Reader,
}

impl Source {
    /// Takes `text` as the source now. Returns how many blocks stay as they
    /// were, and the blocks after them. When the source only grew, blocks that
    /// can no longer change are not read again.
    pub fn set(&mut self, text: &str) -> (usize, Vec<Block>) {
        if let Some(more) = text.strip_prefix(self.text.as_str()) {
            self.text.push_str(more);
        } else {
            self.last = TopBlock::default();
            self.text.clear();
            self.text.push_str(text);
        }
        let mut from = self.last;
        let before = self.links.forget_from(from.start);
        self.blocks.read(&self.text, from.start, &mut self.links);
        // The address of a link can stand anywhere below it.
        if let Some(changed) = self.links.first_changed(&before, from.start) {
            from = changed;
            self.links.forget_from(from.start);
            self.blocks.read(&self.text, from.start, &mut self.links);
        }
        let last = self.blocks.tops.iter().rposition(|top| has_two_lines(&self.text[top.start..]));
        let mut builder = Builder {
            text: &self.text,
            blocks: &self.blocks,
            reader: &mut self.reader,
            links: &mut self.links,
            specials: Default::default(),
            top: from,
            next: 0,
        };
        let mut out = Vec::with_capacity(self.blocks.tops.len());
        for (k, top) in self.blocks.tops.iter().enumerate() {
            builder.top = TopBlock { index: from.index + out.len(), start: top.start };
            if Some(k) == last {
                self.last = builder.top;
            }
            let end = self.blocks.tops.get(k + 1).map_or(self.blocks.events.len(), |next| next.event);
            while builder.next < end {
                builder.block(&mut out, 0);
            }
        }
        self.blocks.trim();
        self.reader.trim();
        (from.index, out)
    }
}

/// Whether the first two lines of `text` are complete. Until then a block can still join the one before it: the
/// second line is what makes a table.
fn has_two_lines(text: &str) -> bool {
    let line = |at| at + count(text.as_bytes(), at, |b| b != b'\n') + 1;
    line(line(0)) <= text.len()
}

/// The blocks of `source`.
#[cfg(test)]
pub(crate) fn parse(source: &str) -> Vec<Block> {
    Source::default().set(source).1
}

/// Makes the blocks from their events.
struct Builder<'a> {
    text: &'a str,
    blocks: &'a Blocks,
    reader: &'a mut Reader,
    links: &'a mut Links,
    /// The special bytes of the source, and of the texts that the blocks joined.
    specials: [Finder<Specials>; 2],
    /// The top block that is made now, and the event that is read next.
    top: TopBlock,
    next: usize,
}

impl Builder<'_> {
    fn event(&mut self) -> Event {
        work::add(1);
        self.next += 1;
        self.blocks.events[self.next - 1]
    }

    fn inlines(&mut self, piece: Piece) -> Runs {
        let (source, range) = self.blocks.place(self.text, piece);
        let specials = &mut self.specials[usize::from(piece.joined)];
        self.reader.runs(&mut Place { source, range, specials }, self.links, self.top)
    }

    /// Makes the block that starts here. HTML makes one for each line that is not empty.
    fn block(&mut self, out: &mut Vec<Block>, depth: usize) {
        match self.event() {
            Event::Paragraph(text) => out.push(Block::Paragraph(self.inlines(text))),
            Event::Heading(level, text) => out.push(Block::Heading(level, self.inlines(text))),
            Event::Words(words) => {
                let words = first_word(&unescape(self.blocks.get(self.text, words)));
                self.block(out, depth);
                if let Some(Block::Code { lang, .. }) = out.last_mut() {
                    *lang = words;
                }
            }
            Event::Code(code) => {
                let code = self.blocks.get(self.text, code);
                work::add(code.len());
                out.push(Block::Code { lang: String::new(), code: code.strip_suffix('\n').unwrap_or(code).into() });
            }
            Event::List(start) => {
                let mut items = Vec::new();
                while let Event::Item(task) = self.event() {
                    let (blocks, is_flat) = self.nested(depth);
                    items.push(Item { task: task.filter(|_| !is_flat), blocks });
                }
                out.push(Block::List { start, items });
            }
            Event::Quote => out.push(Block::Quote(self.nested(depth).0)),
            Event::Table(first, end) => {
                let mut rows = Vec::new();
                while let Event::Row = self.event() {
                    let mut row = Vec::with_capacity(end - first);
                    while let Event::Cell(text) = self.event() {
                        row.push(self.inlines(text));
                    }
                    rows.push(row);
                }
                out.push(Block::Table { aligns: self.blocks.aligns[first..end].to_vec(), rows });
            }
            Event::Html(spaces, line) => {
                if spaces > 0 {
                    out.push(plain(" ".repeat(spaces)));
                }
                let line = self.blocks.get(self.text, line).trim_end();
                if !line.is_empty() {
                    out.push(plain(line.into()));
                }
            }
            Event::Rule => out.push(Block::Rule),
            Event::Item(_) | Event::Row | Event::Cell(_) | Event::End => {}
        }
    }

    /// The blocks inside a list item or a quote. Past the depth limit, only their text, and true.
    fn nested(&mut self, depth: usize) -> (Vec<Block>, bool) {
        if depth >= MAX_DEPTH {
            return (vec![plain(self.plain_text())], true);
        }
        let mut out = Vec::new();
        while !matches!(self.blocks.events[self.next], Event::End) {
            self.block(&mut out, depth + 1);
        }
        self.next += 1;
        (out, false)
    }

    /// The text up to the end of the block just opened, with the marks inside it left out.
    fn plain_text(&mut self) -> String {
        let mut out = String::new();
        let mut open = 1;
        while open > 0 {
            match self.event() {
                Event::Quote | Event::List(_) | Event::Item(_) | Event::Table(..) | Event::Row => open += 1,
                Event::End => open -= 1,
                Event::Paragraph(text) | Event::Heading(_, text) | Event::Cell(text) => {
                    let (source, range) = self.blocks.place(self.text, text);
                    let specials = &mut self.specials[usize::from(text.joined)];
                    self.reader.plain(&mut Place { source, range, specials }, self.links, self.top, &mut out);
                }
                Event::Code(text) => out.push_str(self.blocks.get(self.text, text)),
                Event::Html(spaces, text) => {
                    out.extend(std::iter::repeat_n(' ', spaces));
                    out.push_str(self.blocks.get(self.text, text));
                }
                Event::Rule | Event::Words(_) => {}
            }
        }
        out
    }
}

fn plain(text: String) -> Block {
    Block::Paragraph(Runs::plain(text))
}

fn first_word(info: &str) -> String {
    info.split([' ', ',', '{']).next().unwrap_or_default().to_lowercase()
}
