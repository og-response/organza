//! The source as a list of blocks, which the view compares and draws.

use pulldown_cmark::{Alignment, CodeBlockKind, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// A run of text with one style.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Inline {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    /// Whether the task of the item is done, if it is one.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Block {
    Paragraph(Vec<Inline>),
    Heading(u8, Vec<Inline>),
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
        aligns: Vec<Alignment>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

/// Nesting deeper than this is drawn at this depth: layout walks the tree by recursion.
const MAX_DEPTH: usize = 24;

struct Reader<'a> {
    events: std::iter::Peekable<Parser<'a>>,
    depth: usize,
}

/// The blocks of `source`.
pub(crate) fn parse(source: &str) -> Vec<Block> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    Reader { events: Parser::new_ext(source, options).peekable(), depth: 0 }.blocks().0
}

impl Reader<'_> {
    /// Reads blocks up to the end of the block around them. A text with no
    /// paragraph around it, as in a tight list, makes one. The second value
    /// is the task marker, if the blocks start with one.
    fn blocks(&mut self) -> (Vec<Block>, Option<bool>) {
        let mut out: Vec<Block> = Vec::new();
        let mut task = None;
        let mut loose: Vec<Inline> = Vec::new();
        while let Some(event) = self.events.peek() {
            let inline = matches!(
                event,
                Event::Text(_)
                    | Event::Code(_)
                    | Event::InlineHtml(_)
                    | Event::SoftBreak
                    | Event::HardBreak
                    | Event::Start(
                        Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
                    )
            );
            if inline {
                self.inline(&mut loose);
                continue;
            }
            let Some(event) = self.events.next() else { break };
            if let Event::TaskListMarker(done) = event {
                task = Some(done);
                continue;
            }
            if !loose.is_empty() {
                out.push(Block::Paragraph(std::mem::take(&mut loose)));
            }
            match event {
                Event::End(_) => return (out, task),
                Event::Rule => out.push(Block::Rule),
                Event::Html(html) => push_html(&mut out, &html),
                Event::Start(tag) => self.block(tag, &mut out, &mut task),
                _ => {}
            }
        }
        if !loose.is_empty() {
            out.push(Block::Paragraph(loose));
        }
        (out, task)
    }

    fn block(&mut self, tag: Tag, out: &mut Vec<Block>, task: &mut Option<bool>) {
        match tag {
            Tag::Paragraph => {
                if let Some(&Event::TaskListMarker(done)) = self.events.peek() {
                    *task = Some(done);
                    self.events.next();
                }
                out.push(Block::Paragraph(self.inlines()));
            }
            Tag::Heading { level, .. } => out.push(Block::Heading(level_of(level), self.inlines())),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => first_word(&info),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = self.plain_text();
                if code.ends_with('\n') {
                    code.pop();
                }
                out.push(Block::Code { lang, code });
            }
            Tag::List(start) => {
                let mut items = Vec::new();
                while let Some(Event::Start(Tag::Item)) = self.events.next() {
                    let (blocks, task) = self.nested();
                    items.push(Item { task, blocks });
                }
                out.push(Block::List { start, items });
            }
            Tag::BlockQuote(_) => {
                let blocks = self.nested().0;
                out.push(Block::Quote(blocks));
            }
            Tag::Table(aligns) => {
                let rows = self.rows();
                out.push(Block::Table { aligns, rows });
            }
            // A block of HTML holds its text as it is written.
            _ => out.extend(self.blocks().0),
        }
    }

    /// The blocks inside a list item or a quote. Past the depth limit, only their text.
    fn nested(&mut self) -> (Vec<Block>, Option<bool>) {
        if self.depth >= MAX_DEPTH {
            let text = self.plain_text();
            return (vec![Block::Paragraph(vec![Inline { text, ..Inline::default() }])], None);
        }
        self.depth += 1;
        let read = self.blocks();
        self.depth -= 1;
        read
    }

    fn rows(&mut self) -> Vec<Vec<Vec<Inline>>> {
        let mut rows = Vec::new();
        while let Some(event) = self.events.next() {
            match event {
                Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
                Event::Start(Tag::TableCell) => {
                    let cell = self.inlines();
                    if let Some(row) = rows.last_mut() {
                        row.push(cell);
                    }
                }
                Event::End(TagEnd::Table) => break,
                _ => {}
            }
        }
        rows
    }

    /// The text up to the end of the tag just opened, with the tags inside it left out.
    fn plain_text(&mut self) -> String {
        let mut out = String::new();
        let mut open = 1;
        for event in self.events.by_ref() {
            match event {
                Event::Start(_) => open += 1,
                Event::End(_) => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) => out.push_str(&t),
                Event::SoftBreak | Event::HardBreak => out.push('\n'),
                _ => {}
            }
        }
        out
    }

    /// The text up to the end of the tag just opened.
    fn inlines(&mut self) -> Vec<Inline> {
        let mut out = Vec::new();
        while !matches!(self.events.peek(), None | Some(Event::End(_))) {
            self.inline(&mut out);
        }
        self.events.next();
        out
    }

    /// Reads one event of a text, and all that is inside it. The styles that
    /// are open are a list, not calls, as an answer can nest them without limit.
    fn inline(&mut self, out: &mut Vec<Inline>) {
        let mut open = vec![Inline::default()];
        for event in self.events.by_ref() {
            let style = open.last().expect("the plain style stays");
            match event {
                Event::Text(t) | Event::InlineHtml(t) => push_text(out, style, &t, false),
                Event::Code(t) => push_text(out, style, &t, true),
                // A line break in the source is a space in the text.
                Event::SoftBreak => push_text(out, style, " ", false),
                Event::HardBreak => push_text(out, style, "\n", false),
                Event::Start(tag) => {
                    let mut style = style.clone();
                    match tag {
                        Tag::Strong => style.bold = true,
                        Tag::Emphasis => style.italic = true,
                        Tag::Strikethrough => style.strike = true,
                        // An image is not loaded: its text links to it.
                        Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                            style.link = Some(dest_url.to_string());
                        }
                        _ => {}
                    }
                    open.push(style);
                }
                Event::End(_) => {
                    open.pop();
                }
                _ => {}
            }
            if open.len() <= 1 {
                return;
            }
        }
    }
}

/// Adds `text` in `style`, to the last run if that one has the same style.
fn push_text(out: &mut Vec<Inline>, style: &Inline, text: &str, code: bool) {
    let same = |last: &Inline| {
        (last.bold, last.italic, last.strike, last.code) == (style.bold, style.italic, style.strike, code)
            && last.link == style.link
    };
    match out.last_mut() {
        Some(last) if same(last) => last.text.push_str(text),
        _ => out.push(Inline { text: text.into(), code, ..style.clone() }),
    }
}

fn push_html(out: &mut Vec<Block>, html: &CowStr) {
    let text = html.trim_end();
    if !text.is_empty() {
        out.push(Block::Paragraph(vec![Inline { text: text.into(), ..Inline::default() }]));
    }
}

fn first_word(info: &str) -> String {
    info.split([' ', ',', '{']).next().unwrap_or_default().to_lowercase()
}

fn level_of(level: HeadingLevel) -> u8 {
    level as u8
}
