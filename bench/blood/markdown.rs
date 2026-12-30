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

use model::{Block, Runs, Source};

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
            Block::Paragraph(runs) => {
                out.push_str("<p>");
                write_runs(out, runs);
                out.push_str("</p>\n");
            }
            Block::Heading(level, runs) => {
                let level = char::from(b'0' + level);
                out.extend(["<h", level.encode_utf8(&mut [0; 4]), ">"]);
                write_runs(out, runs);
                out.extend(["</h", level.encode_utf8(&mut [0; 4]), ">\n"]);
            }
            Block::Code { lang, code } => {
                out.push_str("<pre><code class=\"language-");
                escape(out, lang);
                out.push_str("\">");
                escape(out, code);
                out.push_str("\n</code></pre>\n");
            }
            Block::List { start, items } => {
                out.push_str(if start.is_some() { "<ol>\n" } else { "<ul>\n" });
                for item in items {
                    out.push_str("<li>");
                    write_blocks(out, &item.blocks);
                    out.push_str("</li>\n");
                }
                out.push_str(if start.is_some() { "</ol>\n" } else { "</ul>\n" });
            }
            Block::Quote(blocks) => {
                out.push_str("<blockquote>\n");
                write_blocks(out, blocks);
                out.push_str("</blockquote>\n");
            }
            Block::Table { rows, .. } => {
                out.push_str("<table>\n");
                for row in rows {
                    out.push_str("<tr>");
                    for cell in row {
                        out.push_str("<td>");
                        write_runs(out, cell);
                        out.push_str("</td>");
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</table>\n");
            }
            Block::Rule => out.push_str("<hr />\n"),
        }
    }
}

fn write_runs(out: &mut String, runs: &Runs) {
    for (text, look) in runs.iter() {
        if let Some(address) = &look.link {
            out.push_str("<a href=\"");
            escape(out, address);
            out.push_str("\">");
        }
        let styles = [
            (look.bold, "<strong>", "</strong>"),
            (look.italic, "<em>", "</em>"),
            (look.strike, "<del>", "</del>"),
            (look.code, "<code>", "</code>"),
        ];
        styles.iter().filter(|style| style.0).for_each(|style| out.push_str(style.1));
        escape(out, text);
        styles.iter().rev().filter(|style| style.0).for_each(|style| out.push_str(style.2));
        if look.link.is_some() {
            out.push_str("</a>");
        }
    }
}

/// The bytes that HTML writes in another way.
struct Marks;

impl scan::Wanted for Marks {
    fn is(b: u8) -> bool {
        (b == b'&') | (b == b'<') | (b == b'>') | (b == b'"')
    }
}

fn escape(out: &mut String, text: &str) {
    let (mut marks, mut from) = (scan::Finder::<Marks>::default(), 0);
    loop {
        let at = marks.next(text.as_bytes(), from, text.len());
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
