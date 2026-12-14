use std::cell::RefCell;
use std::rc::Rc;

use organza::text::FakeText;
use organza::{Event, NodeId, Point, Ui, div, size};
use organza_widgets::Theme;

use crate::highlight::{CodeColors, highlight};
use crate::model::{Block, Source, parse};
use crate::{MarkdownStyle, MarkdownView};

/// Every kind of block and inline, with letters of more than one byte.
const SAMPLE: &str = "# Überschrift\n\nText with **bold**, *italic*, `code`, ~~gone~~ and [a link](https://example.com).\n\n\
- one\n- two\n  1. inner\n  2. größer\n- [x] done\n- [ ] open\n\n> quoted\n> text\n\n\
```rust\nfn main() {\n    let s = \"café\"; // note\n}\n```\n\n| A | B |\n|:--|--:|\n| 1 | **2** |\n\n---\n\nlast <b>html</b>\n";

fn view() -> MarkdownView {
    MarkdownView::new(MarkdownStyle::new(&Theme::light()))
}

fn page(view: &mut MarkdownView, source: &str) -> Ui {
    let root = div().size_full().child(view.build(source));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(600., 2000.), 1., root);
    ui.prepare();
    ui
}

fn texts(ui: &Ui) -> Vec<String> {
    fn walk(ui: &Ui, id: NodeId, out: &mut Vec<String>) {
        out.extend(ui.text(id).map(String::from));
        for c in ui.children(id) {
            walk(ui, c, out);
        }
    }
    let mut out = Vec::new();
    walk(ui, ui.root(), &mut out);
    out
}

fn all_text(ui: &mut Ui, view: &MarkdownView) -> String {
    ui.select_text(view.node().unwrap());
    ui.selected_text().unwrap_or_default()
}

#[test]
fn the_sample_has_one_block_of_each_kind() {
    let kinds: Vec<&str> = parse(SAMPLE)
        .iter()
        .map(|b| match b {
            Block::Paragraph(_) => "p",
            Block::Heading(..) => "h",
            Block::Code { .. } => "code",
            Block::List { .. } => "list",
            Block::Quote(_) => "quote",
            Block::Table { .. } => "table",
            Block::Rule => "rule",
        })
        .collect();
    assert_eq!(kinds, ["h", "p", "list", "quote", "code", "table", "rule", "p"]);
}

#[test]
fn all_the_text_can_be_selected_without_the_label_and_the_button_of_the_code() {
    let mut view = view();
    let mut ui = page(&mut view, SAMPLE);
    let text = all_text(&mut ui, &view);
    for part in [
        "Überschrift\nText with bold, italic, code, gone and a link.\n",
        "•\tone\n",
        "2.\tgrößer\n",
        "☑\tdone\n",
        "\nquoted text\n",
        "fn main() {\n    let s = \"café\"; // note\n}\n",
        "A\tB\n1\t2\n",
        "last <b>html</b>",
    ] {
        assert!(text.contains(part), "{part:?} is not in {text:?}");
    }
    assert!(!text.contains("Copy") && !text.contains("rust"), "{text:?}");
}

/// A source that grows by any step must end as if it had been drawn at once.
#[test]
fn a_streamed_source_looks_like_one_drawn_at_once_at_every_step() {
    let ends: Vec<usize> = SAMPLE.char_indices().map(|(i, _)| i).chain([SAMPLE.len()]).collect();
    let mut streamed = view();
    let mut ui = page(&mut streamed, "");
    for &end in &ends {
        streamed.set(&mut ui, &SAMPLE[..end]);
        ui.prepare();
        let mut whole = view();
        assert_eq!(texts(&ui), texts(&page(&mut whole, &SAMPLE[..end])), "at {end}");
    }
    // And back, as when an answer is replaced.
    for &end in ends.iter().rev().step_by(7) {
        streamed.set(&mut ui, &SAMPLE[..end]);
        ui.prepare();
        let mut whole = view();
        assert_eq!(texts(&ui), texts(&page(&mut whole, &SAMPLE[..end])), "back at {end}");
    }
}

#[test]
fn a_selection_stays_while_the_answer_grows() {
    let mut view = view();
    let mut ui = page(&mut view, "first\n\nsecond");
    let pos = |ui: &Ui, text: &str| {
        let node = ui.children(view.node().unwrap()).into_iter().find(|&n| ui.text(n) == Some(text)).unwrap();
        ui.bounds(node).unwrap()
    };
    let b = pos(&ui, "second");
    let y = b.y + b.h / 2.;
    ui.dispatch(Event::MouseDown { pos: Point { x: b.x, y } });
    ui.dispatch(Event::MouseMove { pos: Point { x: b.x + 500., y } });
    ui.dispatch(Event::MouseUp { pos: Point { x: b.x + 500., y } });
    assert_eq!(ui.selected_text().as_deref(), Some("second"));
    view.set(&mut ui, "first\n\nsecond grows\n\n```js\nlet a = 1\n```\n\nand more");
    ui.prepare();
    assert_eq!(ui.selected_text().as_deref(), Some("second"));
}

#[test]
fn a_block_that_did_not_change_keeps_its_node() {
    let mut view = view();
    let mut ui = page(&mut view, "one\n\ntwo");
    let before = ui.children(view.node().unwrap());
    view.set(&mut ui, "one\n\ntwo more\n\nthree");
    let after = ui.children(view.node().unwrap());
    assert_eq!(after[..2], before[..]);
    assert_eq!(after.len(), 3);
}

#[test]
fn a_link_that_streams_in_opens_its_own_address() {
    let opened: Rc<RefCell<Vec<String>>> = Rc::default();
    let seen = opened.clone();
    let style = MarkdownStyle::new(&Theme::light()).on_link(move |_, url| seen.borrow_mut().push(url.into()));
    let mut view = MarkdownView::new(style);
    let mut ui = page(&mut view, "[on");
    view.set(&mut ui, "[one](https://a.test) [two](https://b.test)");
    ui.prepare();
    let b = ui.bounds(ui.children(view.node().unwrap())[0]).unwrap();
    let pos = Point { x: b.x + 2., y: b.y + 5. };
    ui.dispatch(Event::MouseDown { pos });
    ui.dispatch(Event::MouseUp { pos });
    assert_eq!(*opened.borrow(), ["https://a.test"]);
}

#[test]
fn the_colours_never_change_the_code() {
    let colors = CodeColors::dark();
    let codes = [
        "fn f<'a>(x: &'a str) -> char { 'x' } /* open",
        "s = 'not clösed\nx = 1 # cömment",
        "echo \"a$b\" 'c' `d` #e\n",
        "--- a\n+++ b\n@@ -1 +1 @@\n-old\n+new",
        "\"\\",
        "'''three\nlïnes'''",
        "",
        "🙂🙂 1.5e3 \"🙂",
    ];
    for lang in ["rust", "python", "ts", "sh", "sql", "diff", "lua", "unknown", ""] {
        for code in codes.iter().copied().chain([SAMPLE]) {
            for (end, _) in code.char_indices().chain([(code.len(), ' ')]) {
                let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
                let root = ui.root();
                let id = ui.append(root, organza::rich_text(highlight(lang, &code[..end], &colors))).unwrap();
                assert_eq!(ui.text(id), Some(&code[..end]), "{lang}");
            }
        }
    }
}

#[test]
fn a_deep_nesting_is_cut_and_does_not_overflow_the_stack() {
    let mut view = view();
    let source = ">".repeat(5000) + " deep";
    let mut ui = page(&mut view, &source);
    ui.prepare();
    assert!(all_text(&mut ui, &view).contains("deep"));
    let nested: String = (0..300).map(|i| format!("{}- item\n", "  ".repeat(i))).collect();
    view.set(&mut ui, &nested);
    ui.prepare();
}

#[test]
fn emphasis_nested_thousands_deep_does_not_overflow_the_stack() {
    let source = "*a ".repeat(20_000) + &"b* ".repeat(20_000);
    assert!(!parse(&source).is_empty());
}

/// Reading only the end of a source that grows must give what reading all of it gives.
#[test]
fn a_source_read_as_it_grows_has_the_blocks_of_one_read_at_once() {
    let pieces = [
        "# a",
        "text",
        "\n",
        "\n",
        "\n\n",
        " ",
        "    ",
        "- ",
        "* ",
        "1. ",
        "2) ",
        "> ",
        "```",
        "~~~",
        "```rust\n",
        "---",
        "===",
        "| a | b |",
        "|---|---|",
        "**",
        "*",
        "`",
        "<div>",
        "</div>",
        "<!--",
        "-->",
        "<b>",
        "[x]",
        "[x]: /u",
        "](u)",
        "[",
        "é",
        "\t",
        "\\",
        "\r\n",
        "- [ ] ",
        "&amp;",
        "![",
        "~~",
        "0",
    ];
    let mut seed = 1u64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..4000 {
        let mut text = String::new();
        let mut source = Source::default();
        let mut blocks: Vec<Block> = Vec::new();
        for _ in 0..25 {
            text.push_str(pieces[random(pieces.len())]);
            let (kept, new) = source.set(&text);
            blocks.truncate(kept);
            blocks.extend(new);
            assert_eq!(blocks, parse(&text), "{text:?}");
        }
    }
}

#[test]
fn a_long_source_that_grows_is_read_from_its_last_block() {
    let mut text = "Some **text** here.\n\n".repeat(100);
    let mut source = Source::default();
    source.set(&text);
    text.push_str("more");
    let (kept, new) = source.set(&text);
    assert_eq!((kept, new.len()), (99, 2));
}

#[test]
fn sql_words_have_their_colour_in_both_cases() {
    let colors = CodeColors::light();
    let first = |lang: &str, code: &str| format!("{:?}", highlight(lang, code, &colors)[0]);
    let keyword = format!("{:?}", organza::span("SELECT").text_color(colors.keyword));
    assert_eq!(first("sql", "SELECT a"), keyword);
    assert_eq!(first("sql", "select a"), keyword.replace("SELECT", "select"));
    assert_ne!(first("python", "IF a"), keyword.replace("SELECT", "IF"));
}

#[test]
fn a_row_that_turns_out_to_be_no_table_joins_the_text_above_it() {
    let mut source = Source::default();
    source.set("text\n| a |\n|---|");
    let (kept, new) = source.set("text\n| a |\n|---| b");
    assert_eq!((kept, new), (0, parse("text\n| a |\n|---| b")));
}
