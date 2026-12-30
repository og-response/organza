//! Organza's own reader of Markdown as a program: it reads a file and writes its blocks as HTML, which is what the
//! programs it is compared with do. The reader is the one that `organza-markdown` draws from, as it is there.
//!
//!     rustc --edition=2024 -C opt-level=3 bench/blood/markdown.rs && ./markdown commonmark FILE

#![allow(dead_code)]

use std::io::Write;

#[path = "../../crates/organza-markdown/src/blocks.rs"]
mod blocks;
#[path = "../../crates/organza-markdown/src/chars.rs"]
mod chars;
#[path = "../../crates/organza-markdown/src/inline.rs"]
mod inline;
#[path = "../../crates/organza-markdown/src/links.rs"]
mod links;
#[path = "../../crates/organza-markdown/src/model.rs"]
mod model;
#[path = "../../crates/organza-markdown/src/scan.rs"]
mod scan;
#[path = "../../crates/organza-markdown/src/work.rs"]
mod work;

use model::{Block, Inline, Source};

fn main() {
    let file = std::env::args().nth(2).expect("commonmark FILE");
    let text = std::fs::read_to_string(&file).expect("a file of text");
    let (_, blocks) = Source::default().set(&text);
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    write_blocks(&mut out, &blocks);
    std::io::stdout().write_all(out.as_bytes()).expect("a place to write to");
    // The program ends here: the system takes the memory back faster than piece by piece.
    std::process::exit(0);
}

fn write_blocks(out: &mut String, blocks: &[Block]) {
    for block in blocks {
        match block {
            Block::Paragraph(runs) => tagged(out, "p", |out| write_runs(out, runs)),
            Block::Heading(level, runs) => {
                let tag = ["h1", "h2", "h3", "h4", "h5", "h6"][usize::from(*level - 1).min(5)];
                tagged(out, tag, |out| write_runs(out, runs));
            }
            Block::Code { lang, code } => {
                out.push_str("<pre><code class=\"language-");
                escape(out, lang);
                out.push_str("\">");
                escape(out, code);
                out.push_str("\n</code></pre>\n");
            }
            Block::List { start, items } => tagged(out, if start.is_some() { "ol" } else { "ul" }, |out| {
                items.iter().for_each(|item| tagged(out, "li", |out| write_blocks(out, &item.blocks)));
            }),
            Block::Quote(blocks) => tagged(out, "blockquote", |out| write_blocks(out, blocks)),
            Block::Table { rows, .. } => tagged(out, "table", |out| {
                for row in rows {
                    tagged(out, "tr", |out| row.iter().for_each(|cell| tagged(out, "td", |out| write_runs(out, cell))));
                }
            }),
            Block::Rule => out.push_str("<hr />\n"),
        }
    }
}

fn tagged(out: &mut String, tag: &str, inside: impl FnOnce(&mut String)) {
    for part in ["<", tag, ">"] {
        out.push_str(part);
    }
    inside(out);
    for part in ["</", tag, ">\n"] {
        out.push_str(part);
    }
}

fn write_runs(out: &mut String, runs: &[Inline]) {
    for run in runs {
        if let Some(address) = &run.link {
            out.push_str("<a href=\"");
            escape(out, address);
            out.push_str("\">");
        }
        let styles = [(run.bold, "strong"), (run.italic, "em"), (run.strike, "del"), (run.code, "code")];
        for (_, tag) in styles.iter().filter(|(is, _)| *is) {
            ["<", tag, ">"].into_iter().for_each(|part| out.push_str(part));
        }
        escape(out, &run.text);
        for (_, tag) in styles.iter().rev().filter(|(is, _)| *is) {
            ["</", tag, ">"].into_iter().for_each(|part| out.push_str(part));
        }
        if run.link.is_some() {
            out.push_str("</a>");
        }
    }
}

fn escape(out: &mut String, text: &str) {
    let mut from = 0;
    loop {
        let at =
            from + scan::count_until(text.as_bytes(), from, |b| (b == b'&') | (b == b'<') | (b == b'>') | (b == b'"'));
        out.push_str(&text[from..at]);
        out.push_str(match text.as_bytes().get(at) {
            Some(b'&') => "&amp;",
            Some(b'<') => "&lt;",
            Some(b'>') => "&gt;",
            Some(_) => "&quot;",
            None => return,
        });
        from = at + 1;
    }
}
