//! Answers recorded from pulldown-cmark 0.13.6, which the parser follows. `record.txt` has a line for each text here,
//! with the blocks that came of it. The file was made with these texts on the crate as it was when that library read
//! them for it. `DIFFERENCES` has the texts that are read another way now.
//!
//! An answer is short: `P`, `H1` to `H6`, `C`, `L`, `Q`, `T` and `R` are the kinds of blocks, `-`, `x` and `o` the
//! items of a list, and `b`, `i`, `s` and `c` the styles of the text after them. An `@` comes before an address.
//! The line of a text that is cut after each of its characters has an answer for each cut, with a tab between them. It
//! tells how many bytes to take off the end of the answer before it, and what to add.

use std::fmt::Write;

use crate::model::{Block, Inline, parse};

const RECORD: &str = include_str!("record.txt");

/// Every part of the syntax. Each text is also read as it streams in, cut after each of its characters.
const EXAMPLES: &[&str] = &[
    // Headings.
    "# One\n## Two ##\n### Three #\n#### Four#\n##### Five \\#\n###### Six\n####### Seven\n#Eight\n#\n## ##\n",
    "Title\n=====\nSubtitle\n---\ntwo\nlines\n===\n\n===\n    code\n---\n",
    "   # moved\n    # code\ntext\n# ends it\ntext\n    # goes on\n",
    "# *a* `b # c` [d](e) #\n",
    // Paragraphs and line breaks.
    "one\ntwo  \nthree\\\nfour   \n     five\\\n\nsix  \n\n\n   seven\n    \n",
    "a  b\tc \u{a0} d\u{2003}e  ",
    // Rules.
    "***\n---\n___\n - - -\n* * * *\n_ _ _ x\n--\n+++\n-- -\n    ***\n",
    // Emphasis.
    "*one* **two** ***three*** _four_ __five__ ___six___ *a **b** c* **a *b* c**",
    "*a**b*c** **a*b**c* ***a** b* ***a* b** *a _b* c_ __a *b__ c*",
    "a*b*c a_b_c a__b__c *(a)*b _(a)_b _(a)_. ** a** *a * _ a_ **a**b",
    "*****a***** ******b****** **c* *d** ***e** f*** g *** h",
    "«*a*» „_b_“ é*ü*é €*5*€ *“q”*x \u{a0}*n*\u{a0} 日*本*語 日_本_語",
    "*one\ntwo* **three\n\nfour**\n",
    "\\*a* \\_b_ *c\\* d\\\\* **e\\*** `*f*` *`g*`*",
    // Struck text.
    "~~one~~ a~~two~~b ~three~ a~four~b ~~~five~~~ ~~six ~~ ~~*a*~~ *~~b~~* ~~a",
    // Code in text.
    "`a` ``b ` c`` ` d ` `  ` `` `e` `` ` f` `g\nh` ` i\n` `j``k` ``l`",
    "`a\\` `b` \\`c` `&amp;` `<b>` ```d``` `unclosed\n\n`x",
    // Names of characters.
    "&amp; &lt;b&gt; &copy; &AElig; &nbsp;x &NotEqualTilde; &ngE; &nosuch; &amp &#38; &#x26; &#X1F642; &#0; &#xD800;",
    "&#12345678; &#x1234567; &#; &#x; &; &a.b; \\&amp; [a](&auml; \"&quot;\")\n\n    &amp;\n",
    // Escapes.
    "\\!\\\"\\#\\$\\%\\&\\'\\(\\)\\*\\+\\,\\-\\.\\/\\:\\;\\<\\=\\>\\?\\@\\[\\\\\\]\\^\\_\\`\\{\\|\\}\\~ \\a \\é \\ \\",
    "\\# a\n\n\\- b\n\n1\\. c\n\n\\> d\n\n\\``` e\n\n\\| f |\n|---|\n",
    // Links and images.
    "[a](b) [a]( b ) [a](<b c>) [a](b \"t\") [a](b 't') [a](b (t)) [a]() [a](<>) [a](b c) [a](b \"t\"x)",
    "[a](b(c)d) [a](b(c) [a](b\\)c) [a](b\"c\") [a](<b)c>) [a](<b\nc>) [a](\nb\n\"t\nt\"\n) [a](b\n\n)",
    "[*a* `b` c](d) *[a*](b) [a`](b)` [a<b](c)> \\[a](b) [a\\](b) [a]\\(b) [a] (b) ![](b)c",
    "[a [b](c) d](e) ![a [b](c) d](e) [![a](b)](c) [a ![b [c](d)](e)](f) [a [b] c](d) [a] b](c)",
    "[a](http://b.c/d?e=f&g=h#i) [a](b%20c) [a](ä) [a](b\\\\c\\*d) [a](\\<b)",
    // Links whose address is elsewhere.
    "[one] [One][] [text][one] [*text*][ONE] [one][none] [none] ![one] [one](x) [one]: x\n\n[one]: /first 'title'\n",
    "[a\n b] [ a b ][] [A  B][x]\n\n[a b]:\n   /u\n   \"title\"\n\n[x]: <with space>\n[x]: /second\n",
    "[a]: b\n[c]: d 'e'\ntext [a] [c]\n[f]: g\n\n[f]\n\n[h]: i 'j' k\n\n[h]\n",
    "[a]: b 'no\nend\n\n[a]\n\n[c]: d\n'no title' x\n\n[c]\n",
    "> [a]: b\n> c\n\n- [d]: e\n\n[a] [d]\n\n# [a]\n[b]: c\n===\n[b]\n",
    "[ẞ] [ÄÖ] [ΑΓΩ]\n\n[SS]: /1\n[äö]: /2\n[αγω]: /3\n\n[a\\]b]\n\n[a\\]b]: /4\n[]: /5\n[ ]: /6\n\n[] [ ]\n",
    "[a]: b\n=\n[c]:\n\n[c]: \n[d]: e f\n    [g]: h\n\n[a] [c] [d] [g]\n",
    // Addresses in the text.
    "<https://a.b/c?d=e&f> <mailto:a@b.c> <a@b.c> <a+b_c@d-e.f> <a.b:c> <x:y> <http://a b> <a@-b> <\\a:b> https://a.b",
    "[a <http://b.c> d](e) *<http://a*b> <http://a\\*b> <http://ä.b/&amp;>",
    // HTML in text.
    "a <b>c</b> <d e f=g h='i' j=\"k\" l = m/> <n\no> </p > <q r=> < s> <t <3 </u v> <w-x> <y_z>",
    "a <!-- b --> <!----> <!--> c <? d ?> <!E f> <![CDATA[ g > ]]> <!-- h\ni --> <! j> <!-- k",
    "<a href=\"*b*\">*c*</a> <d e=\"`\">`",
    // Blocks of HTML.
    "<div>\n*a*\n\n*b*\n</div>\nc\n\n<p\nclass=\"d\">e\n\n  <table>\n   <tr>\n\n    <td>\n",
    "a\n<div>b\n\na\n<span>b\n\n<span>\n*b*\n\n<span> *b*\n\n</ins>\nc\n\n<nosuch>\nd\n",
    "<pre>\n\na\n\n</pre> b\nc\n<script>\nd\n</script>\n<style>e</style>\n*f*\n<textarea>\n\n",
    "<!-- a\n\nb --> *c*\nd\n<?e\n\n?>\nf\n<!G\n>\nh\n<![CDATA[\n\ni]]>\n*j*\n",
    "> <div>\n> a\nb\n\n- <div>\n  a\n\n  b\n- <p>\nc\n",
    // Code that is indented.
    "    a\n     b\n\n\n    c\n   \n\n\td\n  \te\nf\n    g\n",
    "- a\n\n      b\n\n     c\n-     d\n\n  e\n-\tf\n-\t\tg\n",
    // Code between fences.
    "```\na\n\n b\n```\n\n~~~ rust ignore\n```\n~~~~\nc\n````\n```\n`````\nd\n",
    "``` Rust,ignore\na\n```\n```C++ {x}\nb\n   ```  \n``` a`b\n~~~ c`~d\ne\n~~~\n",
    "  ```\n a\n   b\n  c\n    ```\n ``` x\n ```\n```a\\*b&auml;\n```\n\n`````\n\n```\n",
    "> ```\n> a\n>  b\nc\n\n- ```x\n  a\n\n   b\n  ```\n- ~~~\n  c\nd\n",
    "a\n```\nb\n```\nc\n~~~\n\n\n",
    // Quotes.
    "> a\n> b\nc\n> # d\n>\n> e\n>f\n\n> g\n>\n\n>\n> h\n>\n",
    "> > a\n> b\n>> c\n> \n> d\n> - e\n- f\n> 1. g\n> h\n>     i\n\n>     j\n>\tk\n",
    "> a\n---\n> b\n===\n> ```\nc\n>     d\n    e\n",
    // Lists.
    "- a\n- b\n\n- c\n  d\n\n  e\n\n\n f\n* g\n+ h\n- i\n",
    "1. a\n2. b\n5. c\n3) d\n4) e\n\n007. f\n0) g\n1234567890. h\n-1. i\n1.j\n",
    "- a\n  - b\n    - c\n  - d\n - e\n      - f\n- g\n",
    "-\n- a\n-\n  b\n-\n\n  c\n1.\n\n   d\n*\n",
    "a\n- b\nc\n1. d\ne\n2. f\ng\n-\nh\n*\n",
    "- # a\n- > b\n  c\n- ```\n  d\n  ```\n- ---\n- - e\n  - f\n- 1. g\n     h\n   2) i\n",
    "10. a\n\n    b\n\n   c\n 11. d\n     e\n  12. f\n",
    "- a\n\n b\n- c\n\n\n\n  d\n- * + - e\n        f\n",
    "- a\n-b\n- c\n ---\n- d\n---\n- e\n* * *\n* f\n",
    "- - - a\n\n      b\n\n    c\n\n  d\n",
    // Tasks.
    "- [ ] a\n- [x] b\n- [X] *c*\n- [] d\n- [y] e\n- [x]f\n- [x]\n- [ ]\n\n  [ ] g\n1. [ ] h\n2. [x]  i\n",
    "- a\n\n  [x] b\n- [ ]\ta\n- [x] [a](b)\n- [ ] a\n  * [x] b\n    c\n\n[x] d\n> - [ ] e\n",
    // Tables.
    "| a | b |\n|---|---|\n| c | d |\n| e |\n| f | g | h |\ni | j\nk\n\nl\n",
    "a | b | c | d\n:-- | :-: | --: | ---\n**e** | `f` | [g](h) | i\\|j\n| `k\\|l` | m \\\\| n |\n",
    "| a |\n|---|\n\n| b |\n| --- |\n|\n||\n| c\n# d\n\na\n---|\n\n|a|\n|--|--|\n",
    "a\n| b |\n|---|\n| c |\n> d\n\n| e |\n|---|\nf\n- g\n\n| h\n| -\n| i\n",
    "> | a | b\n> |---|---\n> | c | d\n> e\nf | g\n\n- | a |\n  |---|\n  | b |\n  c\nd\n",
    "| a |  | b |\n|:-|-:|:-:|\n|  |c||\n|:--|\n",
    "| a |\n| b |\n|---|\n| c |\n\n| d |\n|-:-|\n\n| e |\n|---|---|\n\n    | f |\n    |---|\n\n| g |\n    |---|\n",
    // All of it together.
    "# Größe\n\nText with **bold**, *italic*, `code`, ~~gone~~ and [a link][l].\n\n1. one\n   - [x] in\n   - [ ] out\n2. two\n\n\
     > quoted\n> ```rust\n> fn main() {}\n> ```\n\n| A | B |\n|:--|--:|\n| 1 | **2** |\n\n---\n\n<b>html</b> &amp; more\n\n\
     [l]: https://example.com\n",
];

/// A text with the line ends of Windows, and texts nested deeper than blocks are kept.
fn more_examples() -> Vec<String> {
    let windows = "# a\r\n\r\nb  \r\nc\\\r\nd\r\n\r\n```x\r\ne\r\n\r\nf\r\n```\r\n\r\n- g\r\n- h\r\n\r\n| i |\r\n|---|\r\n| j |\r\n";
    let deep = [("> ", 23), ("> ", 24), ("> ", 30), ("- ", 23), ("- ", 24), ("1. ", 40)];
    let deep = deep.map(|(mark, depth)| format!("{}a *b* `c`\n\n[d](e)\n", mark.repeat(depth)));
    std::iter::once(windows.into()).chain(deep).collect()
}

/// A text that is read another way than the library reads it, on purpose.
struct Difference {
    why: &'static str,
    text: &'static str,
    /// The answer of the library, and that of this crate.
    library: &'static str,
    ours: &'static str,
}

/// All the ways in which the library is not followed. The specification is that of CommonMark 0.31.2.
const DIFFERENCES: &[Difference] = &[
    Difference {
        why: "The specification takes white space off the end of a heading. The library leaves a tab.",
        text: "# a\t",
        library: r#"H1"a\t""#,
        ours: r#"H1"a""#,
    },
    Difference {
        why: "Marks of another length cannot be the partner of `~~`. The library forgets the `~~` when a `~` comes.",
        text: "~~a~ b~~ c",
        library: r#"P"~~a~ b~~ c""#,
        ours: r#"Ps"a~ b"" c""#,
    },
    Difference {
        why: "The mark of a quote is no part of the text in it. The library has it in a comment of several lines.",
        text: "> a <!-- b\n> c --> d",
        library: r#"Q(P"a <!-- b\n> c --> d")"#,
        ours: r#"Q(P"a <!-- b\nc --> d")"#,
    },
    Difference {
        why: "Nor is the indent of an item, which the library has in an instruction.",
        text: "- a <?b\n  c?>",
        library: r#"L[-(P"a <?b\n  c?>")]"#,
        ours: r#"L[-(P"a <?b\nc?>")]"#,
    },
    Difference {
        why: r"A bracket after a `\` is text. The library takes it for the label of the link before it.",
        text: "[a]\\[b]\n\n[a]: /u\n\n[b]: /v",
        library: r#"P"a"@"/v""#,
        ours: r#"P"a"@"/u""[b]""#,
    },
    Difference {
        why: "The same for an empty label.",
        text: "[a]\\[]\n\n[a]: /u",
        library: r#"P"a"@"/u""#,
        ours: r#"P"a"@"/u""[]""#,
    },
    Difference {
        why: "The box of a task is drawn whatever its text is. The library drops it when that is a heading.",
        text: "- [x] a\n  ===",
        library: r#"L[-(H1"a")]"#,
        ours: r#"L[x(H1"a")]"#,
    },
    Difference {
        why: "Or a table.",
        text: "- [ ] | a |\n  |---|",
        library: r#"L[-(TN[|"a"/])]"#,
        ours: r#"L[o(TN[|"a"/])]"#,
    },
    Difference {
        why: r"A `\` before the end of a line breaks the line. The library shows it at the end of the text of a link.",
        text: "[*a*\\\n](u)",
        library: r#"Pi"a"@"u""\\"@"u""#,
        ours: r#"Pi"a"@"u""\n"@"u""#,
    },
    Difference {
        why: r"GitHub's specification has `\|` as a `|` everywhere in a cell. The library leaves the `\` in tags.",
        text: "| <b c=\"\\|\"> | <ab:\\|> |\n|---|---|",
        library: r#"TNN[|"<b c=\"\\|\">"|"ab:\\|"@"ab:\\|"/]"#,
        ours: r#"TNN[|"<b c=\"|\">"|"ab:|"@"ab:|"/]"#,
    },
    Difference {
        why: "A paragraph of nothing but a link without a text is one. The library drops it in a list.",
        text: "- a\n- [](b)",
        library: r#"L[-(P"a")-()]"#,
        ours: r#"L[-(P"a")-(P)]"#,
    },
    Difference {
        why: "Code keeps the spaces a line starts with. The library drops them when nothing else is in the line.",
        text: "- ``a\n ``",
        library: r#"L[-(Pc"a ")]"#,
        ours: r#"L[-(Pc"a  ")]"#,
    },
    Difference {
        why: "A carriage return and a line feed are one line end. The library makes two spaces of them in code.",
        text: "`a\r\nb`",
        library: r#"Pc"a  b""#,
        ours: r#"Pc"a b""#,
    },
    Difference {
        why: "And has both in a tag, which would be drawn as two lines.",
        text: "a <b\r\nc>",
        library: r#"P"a <b\r\nc>""#,
        ours: r#"P"a <b\nc>""#,
    },
    Difference {
        why: "A carriage return alone is a line end too.",
        text: "a <!-- b\rc -->",
        library: r#"P"a <!-- b\rc -->""#,
        ours: r#"P"a <!-- b\nc -->""#,
    },
    Difference {
        why: "A CDATA section ends with `]]>`. That of the library ends with `]>` too.",
        text: "a <![CDATA[b]>*c*]]>",
        library: r#"P"a <![CDATA[b]>"i"c""]]>""#,
        ours: r#"P"a <![CDATA[b]>*c*]]>""#,
    },
    Difference {
        why: "The punctuation is that of Unicode 16. The table of the library is older.",
        text: "a*\u{1b4e}b*",
        library: "P\"a\"i\"\u{1b4e}b\"",
        ours: "P\"a*\u{1b4e}b*\"",
    },
];

/// The parts that random texts are made of, with a `·` between them. Each line is for texts of one kind.
pub(crate) const PARTS: [&str; 8] = [
    "*·**·_·__·***·a·b· · ·.·(·)·é·“·`·[x](u)·~~·\n",
    "[a·[b·![c·]·](u)·](<v w>)·][a]·[a]·[b]·(·)· ·*·`·\"·'·\n·d",
    "|·|· | ·-·--·\n·\n·\n|·:·a·b· ·\\|·`·*·\n|--|--|·\n|a|b|·\n\n",
    "- ·- ·> ·> ·1. ·3) ·  ·    ·a·b·c·\n·\n·\n\n·```·\n---·\n===·* ",
    "\n> ·\n>·\n- ·\n-·\n1. ·\n2) ·\n  ·\n    ·\n\t·\n# ·\n```·\n```rs·\n\n·a·b *c*",
    "<b>·</b>·<b c='d'>·<div>·</div>·<·>·a· ·\n·\n\n·&amp;·&lt·`·<x:y>·=·\"",
    "\n[a]: /u·\n[b]: <v> 't'·\n[a]:· \"t\"·\n\n·\n·[a]·[b]·[a][b]·\n> ·\n- ·text· ·  ·/w",
    "The quick brown fox ·jumps over **the** dog·. ·\n·  \n·\\\n·\n\n·\n# ·\n- ·`code`·[link](/to)·\n| a | b |\n|---|---|\n| c | d |·é ",
];

/// How many random texts there are, and how many of them are also cut after each character.
const RANDOM: usize = 3000;
const CUT: usize = 300;

pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(seed: usize) -> Rng {
        Rng((seed as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// A part of the random texts of this kind.
pub(crate) fn part(rng: &mut Rng, kind: usize) -> &'static str {
    let parts = PARTS[kind];
    parts.split('·').nth(rng.below(parts.split('·').count())).unwrap()
}

pub(crate) fn random_text(seed: usize) -> String {
    let mut rng = Rng::new(seed);
    let len = 3 + rng.below(if seed < CUT { 14 } else { 20 });
    // Some have parts of all kinds.
    let is_mixed = rng.below(4) == 0;
    let kind = |rng: &mut Rng| if is_mixed { rng.below(PARTS.len()) } else { seed % PARTS.len() };
    (0..len)
        .map(|_| {
            let kind = kind(&mut rng);
            part(&mut rng, kind)
        })
        .collect()
}

/// Each text, and whether it is also cut after each character.
pub(crate) fn texts() -> impl Iterator<Item = (String, bool)> {
    let examples = EXAMPLES.iter().map(|s| (s.to_string(), true));
    let more = more_examples().into_iter().map(|s| (s, false));
    examples.chain(more).chain((0..RANDOM).map(|seed| (random_text(seed), seed < CUT)))
}

/// `text` cut after each of its characters.
pub(crate) fn cuts(text: &str) -> impl Iterator<Item = &str> {
    text.char_indices().map(|(i, c)| &text[..i + c.len_utf8()])
}

/// The answers of a line of the record.
fn recorded(line: &str) -> Vec<String> {
    let mut answer = String::new();
    let next = |step: &str| {
        if let Some((off, add)) = step.split_once(':') {
            answer.truncate(answer.len() - off.parse::<usize>().unwrap());
            answer.push_str(add);
        }
        answer.clone()
    };
    line.split('\t').map(next).collect()
}

#[test]
fn the_blocks_are_those_that_were_recorded() {
    let mut lines = RECORD.lines();
    for (text, is_cut) in texts() {
        let line = lines.next().expect("the record is too short");
        if is_cut {
            for (cut, answer) in cuts(&text).zip(recorded(line)) {
                assert_eq!(show(&parse(cut)), answer, "{cut:?}");
            }
        } else {
            assert_eq!(show(&parse(&text)), line, "{text:?}");
        }
    }
    assert_eq!(lines.next(), None);
}

#[test]
fn the_blocks_differ_from_those_of_the_library_only_where_they_should() {
    for Difference { why, text, library, ours } in DIFFERENCES {
        assert_ne!(library, ours, "{text:?}");
        assert_eq!(show(&parse(text)), *ours, "{text:?}: {why}");
    }
}

/// The library counts only the spaces, the escapes and the letters past ASCII of a label.
#[test]
fn a_label_has_999_characters_at_most() {
    let is_link = |label: &str| parse(&format!("[{label}]\n\n[{label}]: /u")).len() == 1;
    assert!(is_link(&"a".repeat(999)) && is_link(&"é".repeat(999)));
    assert!(!is_link(&"a".repeat(1000)) && !is_link(&"é".repeat(1000)));
}

/// The library stops to put addresses in when they make more text than the source has, or 100 KB. Here each address
/// is in memory once.
#[test]
fn every_link_gets_its_address() {
    let source = "[a]: /".to_string() + &"u".repeat(1000) + "\n\n" + &"[a] ".repeat(1000);
    let [Block::Paragraph(runs)] = &parse(&source)[..] else { panic!("no paragraph") };
    assert_eq!(runs.iter().filter(|run| run.link.is_some()).count(), 1000);
}

/// The library ends such a table. A row without its last cells is drawn the same as one with empty cells.
#[test]
fn rows_that_are_too_short_get_cells_only_up_to_a_limit() {
    let wide = "a|".repeat(1000) + "\n" + &"-|".repeat(1000) + "\n";
    let [Block::Table { rows, .. }] = &parse(&(wide + &"b\n".repeat(1000)))[..] else { panic!("no table") };
    assert_eq!(rows.len(), 1001);
    assert!(rows.iter().map(Vec::len).sum::<usize>() < 300_000);
}

pub(crate) fn show(blocks: &[Block]) -> String {
    let mut out = String::new();
    show_blocks(blocks, &mut out);
    out
}

fn show_blocks(blocks: &[Block], out: &mut String) {
    for block in blocks {
        match block {
            Block::Paragraph(text) => {
                out.push('P');
                show_text(text, out);
            }
            Block::Heading(level, text) => {
                write!(out, "H{level}").unwrap();
                show_text(text, out);
            }
            Block::Code { lang, code } => write!(out, "C{lang:?}{code:?}").unwrap(),
            Block::List { start, items } => {
                out.push('L');
                out.push_str(&start.map_or(String::new(), |n| n.to_string()));
                out.push('[');
                for item in items {
                    out.push_str(item.task.map_or("-(", |done| if done { "x(" } else { "o(" }));
                    show_blocks(&item.blocks, out);
                    out.push(')');
                }
                out.push(']');
            }
            Block::Quote(blocks) => {
                out.push_str("Q(");
                show_blocks(blocks, out);
                out.push(')');
            }
            Block::Table { aligns, rows } => {
                out.push('T');
                aligns.iter().for_each(|align| out.push_str(&format!("{align:?}")[..1]));
                out.push('[');
                for row in rows {
                    for cell in row {
                        out.push('|');
                        show_text(cell, out);
                    }
                    out.push('/');
                }
                out.push(']');
            }
            Block::Rule => out.push('R'),
        }
    }
}

/// Runs without text are left out: nothing is drawn for them.
fn show_text(runs: &[Inline], out: &mut String) {
    for run in runs.iter().filter(|run| !run.text.is_empty()) {
        let styles = [(run.bold, 'b'), (run.italic, 'i'), (run.strike, 's'), (run.code, 'c')];
        out.extend(styles.into_iter().filter(|style| style.0).map(|style| style.1));
        write!(out, "{:?}", run.text).unwrap();
        if let Some(address) = &run.link {
            write!(out, "@{:?}", &address[..]).unwrap();
        }
    }
}
