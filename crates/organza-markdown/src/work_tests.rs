//! No text may take a time that grows faster than its length. The tests count the steps of the parser, not the seconds.

use crate::blocks::Align;
use crate::model::{Block, Source, parse};
use crate::record_tests::{PARTS, Rng, part};
use crate::work;

/// The most steps that a byte of a text may take. An address can have 32 brackets open, so `[a](` can be read that often.
const MOST: usize = 48;

fn steps(text: &str) -> usize {
    work::of(|| drop(parse(text)))
}

/// Parts that ask for much work when they come again and again, with a `·` between them. Most start something that
/// never ends.
const HOSTILE: [&str; 9] = [
    // Blocks in each other, and what comes after them.
    ">·> ·- ·* ·+ ·1. ·- * + ·> - ·- > ·- > 1) ·-\t·-     ·- - - ·* * ·_ _ ",
    // Lines.
    "\n· ·\t·\r·\r\n·a\n·a  \n·a\\\n·\\\n·a\r·> a\n·>\n\n·> a\nb\n·>> a\n> b\n·- a\n·- a\n\n·-\n·-\n\n·1. a\n·- [ ] a\n·- a\n  - b\n· - a\n",
    "    a\n·\ta\n\n·# a\n·# a #\n·#·# ·=\n·a\n=\n·a\n---\n·---\n·- - -\n·***\n·```\n·```·~~~\n·```a\n\n·``` `\n",
    "<div>\n·<div>\n\n·<a>\n·<a>b\n·<!--\n·<?\n·<pre>\n·</p>\n\n",
    // Links.
    "[·![·]·[]·[a]·[a][·[a](·[a](b·[a](<b·[a](b \"·[a](b 'c' ·[a]((·[](·[a](\\·[[a](b)·[a](b)](c) ·![a](b) ·[a\n·[a][b] ·[\\",
    "[a]:·[a]: b\n·[a]: b\n\n·[a]: b 'c\n·[a]:\n·[a]: b\n'\n·[a]: <b\n·[a]: b\n=\n",
    // Emphasis.
    "*a ·a* ·*a* ·**a ·a** ·a**b·*a _b ·a* b_ ·*a **b ***c ·a* b** c*** ·*a* **·_a __b ·a_b_·~a ·~~a ·a~ ·a~~ ·a~ ~~b ·*·* ·_·**a*·*a**·*[a](b) ·*[a ·a* [b](c) ",
    // Code, tags, addresses and names of characters.
    "`·`a·` `` ·``a`·\\`·<·<a·<a ·<a b·<a b ·<a b=·<a b='·<a b=\"' ·<a b='c' ·<a\n·</·</a ·<!--·<!-- --·<!-- a -->·<?·<!A·<![CDATA[·<![CDATA[]]·<ab:·<a@b·<a@b.·&·&a·&amp·&amp;·&#·&#1·&#x·&#x1;·&#0000000·\\·\\a·é·a",
    // Tables.
    "|·|a·a|·| a |\n·a|\n·|\n·|a|\n|-|\n·|a|\n|-|\n|b|\n·|-·|-|\n·-|·:-:|·\\||·|\\\n·||\n",
];

/// The part is repeated on its own, on one line, and with another line or an end after it.
fn hostile(part: &str, size: usize) -> impl Iterator<Item = String> {
    let many = part.repeat(size / part.len());
    let half = part.repeat(size / part.len() / 2);
    [
        format!("{half}\n{half}"),
        format!("{half}\n{}", "\n".repeat(size / 2)),
        format!("{half}a\n{}", "a\n".repeat(size / 4)),
        format!("|a|\n|-|\n|{half}|"),
        format!("> {many}"),
        format!("- a\n\n  {many}"),
        format!("[{many}](a)"),
        format!("*{many}*\n\n[a]: b"),
        format!("<!-- ` {many} ` -->"),
        many,
    ]
    .into_iter()
}

fn check(text: &str, name: &str) {
    let steps = steps(text);
    assert!(steps <= MOST * (text.len() + 20), "{} for each byte of {name:?}", steps / text.len());
}

#[test]
fn a_part_that_comes_again_and_again_takes_the_same_work_each_time() {
    for part in HOSTILE.iter().flat_map(|parts| parts.split('·')) {
        for text in hostile(part, 6000) {
            check(&text, &text.chars().take(40).collect::<String>());
        }
    }
}

/// Rows of backticks that are all of another length: none ends the code that another one starts.
#[test]
fn rows_of_backticks_look_for_their_partner_only_once() {
    let rows = |lens: &mut dyn Iterator<Item = usize>| lens.map(|n| "`".repeat(n) + "a").collect::<String>();
    check(&rows(&mut (1..150)), "rows that get longer");
    check(&rows(&mut (1..150).rev()), "rows that get shorter");
}

/// Each mark of the lists could also be the first of a rule, which the end of the line decides.
#[test]
fn lists_in_each_other_look_only_once_whether_a_line_is_a_rule() {
    check(&("- + ".repeat(1000) + &"-".repeat(4000)), "lists before what could be a rule");
    check(&("* + ".repeat(1000) + &"* ".repeat(2000)), "lists before more of them");
}

#[test]
fn random_parts_that_come_again_and_again_take_the_same_work_each_time() {
    for seed in 0..1500 {
        let mut rng = Rng::new(seed);
        let mut parts = |most: usize| {
            let kind = rng.below(PARTS.len());
            (0..rng.below(most)).map(|_| part(&mut rng, kind)).collect::<String>()
        };
        let [start, first, between, second, end] = [4, 5, 3, 5, 3].map(&mut parts);
        let times = 4000 / (first.len() + second.len()).max(1);
        let text = [&start, &first.repeat(times), &between, &second.repeat(times), &end].map(String::as_str).concat();
        check(&text, &format!("{seed}: {start} {first} {between} {second} {end}"));
    }
}

/// The cells of rows that are too short come on top of the work for the text, but only up to a limit.
#[test]
fn short_rows_of_a_wide_table_take_work_only_up_to_a_limit() {
    let table =
        |columns: usize, rows: usize| "a|".repeat(columns) + "\n" + &"-|".repeat(columns) + "\n" + &"b\n".repeat(rows);
    let most = steps(&table(1000, 1000));
    assert!(steps(&table(1000, 2000)) < most + MOST * 2000);
    let Block::Table { aligns, .. } = &parse(&table(3, 1))[0] else { panic!("no table") };
    assert_eq!(aligns, &[Align::None; 3]);
}

/// The parts of a text above its last block take no work when the text grows. Both texts end at the same place among 64
/// bytes, as that many are looked at at once.
#[test]
fn a_source_that_grows_takes_the_same_work_whatever_is_above() {
    let grow = |blocks: usize| {
        let mut text = "Some **text** and [a link](/to).\n\n- one\n- two\n\n[a]\n\n[b]: /c\n\n".repeat(blocks);
        let mut source = Source::default();
        source.set(&text);
        work::of(|| {
            for c in "More [text][b] comes, a `character` at a time.\n\n| a | b |\n|---|---|\n| c | d |\n\nEnd".chars()
            {
                text.push(c);
                source.set(&text);
            }
        })
    };
    assert_eq!(grow(10), grow(10 + 64 * 16));
}
