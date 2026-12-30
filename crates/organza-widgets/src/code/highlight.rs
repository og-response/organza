//! Colours for code. It knows strings, comments, numbers and words, not the
//! grammar of a language, so it also works on code that is not finished yet.

use std::ops::Range;

use organza::{Color, Span, rgb, span};

/// The colours of the parts of code. Anything else has the colour of the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeColors {
    /// Words of the language, such as `if`.
    pub keyword: Color,
    /// Strings and characters in quotes.
    pub string: Color,
    /// Numbers.
    pub number: Color,
    /// Comments.
    pub comment: Color,
    /// Names that are called, and names that start with a capital letter.
    pub name: Color,
    /// Lines a diff adds.
    pub added: Color,
    /// Lines a diff removes.
    pub removed: Color,
}

impl CodeColors {
    /// Colours to read on a light page.
    pub fn light() -> CodeColors {
        CodeColors {
            keyword: rgb(0x9333ea),
            string: rgb(0x15803d),
            number: rgb(0xb45309),
            comment: rgb(0x64748b),
            name: rgb(0x1d4ed8),
            added: rgb(0x15803d),
            removed: rgb(0xb91c1c),
        }
    }

    /// Colours to read on a dark page.
    pub fn dark() -> CodeColors {
        CodeColors {
            keyword: rgb(0xc4a7f5),
            string: rgb(0x9ad6a5),
            number: rgb(0xf0b77a),
            comment: rgb(0x8291a7),
            name: rgb(0x8ab8f8),
            added: rgb(0x86d99a),
            removed: rgb(0xf59a9a),
        }
    }
}

/// What a part of code is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Keyword,
    String,
    Number,
    Comment,
    Name,
    Added,
    Removed,
}

impl CodeColors {
    pub(crate) fn of(&self, part: Part) -> Color {
        match part {
            Part::Keyword => self.keyword,
            Part::String => self.string,
            Part::Number => self.number,
            Part::Comment => self.comment,
            Part::Name => self.name,
            Part::Added => self.added,
            Part::Removed => self.removed,
        }
    }
}

/// What the code before a line leaves open for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Open {
    #[default]
    Nothing,
    Comment,
    /// A string that ends with this quote.
    String(char),
    /// A string that ends with three of this quote.
    Triple(char),
}

/// How a language writes comments, and its words.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Language {
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    words: &'static [&'static str],
    /// Whether `'` starts a string. In Rust it also starts a lifetime.
    single_quotes: bool,
    /// Whether the words may also be in upper case.
    any_case: bool,
}

const C_LIKE: &[&str] = &[
    "abstract",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "defer",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "extension",
    "false",
    "final",
    "finally",
    "for",
    "from",
    "func",
    "function",
    "go",
    "guard",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "internal",
    "is",
    "let",
    "namespace",
    "new",
    "nil",
    "null",
    "of",
    "override",
    "package",
    "private",
    "protected",
    "protocol",
    "public",
    "range",
    "readonly",
    "return",
    "self",
    "static",
    "struct",
    "super",
    "switch",
    "this",
    "throw",
    "throws",
    "true",
    "try",
    "type",
    "typeof",
    "undefined",
    "using",
    "val",
    "var",
    "virtual",
    "void",
    "when",
    "where",
    "while",
    "yield",
    "int",
    "char",
    "float",
    "double",
    "bool",
    "boolean",
    "string",
    "unsigned",
    "long",
    "fun",
    "object",
];
const RUST: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "bool", "char", "str",
    "u8", "u16", "u32", "u64", "usize", "i8", "i16", "i32", "i64", "isize", "f32", "f64",
];
const SCRIPT: &[&str] = &[
    "and", "as", "assert", "async", "await", "begin", "break", "case", "class", "continue", "def", "del", "do", "done",
    "elif", "else", "end", "esac", "except", "export", "false", "False", "fi", "finally", "for", "from", "function",
    "global", "if", "import", "in", "is", "lambda", "local", "module", "nil", "None", "nonlocal", "not", "or", "pass",
    "raise", "require", "return", "self", "then", "true", "True", "try", "unless", "until", "while", "with", "yield",
    "null",
];
const SQL: &[&str] = &[
    "add",
    "all",
    "alter",
    "and",
    "as",
    "asc",
    "begin",
    "between",
    "by",
    "case",
    "commit",
    "constraint",
    "create",
    "default",
    "delete",
    "desc",
    "distinct",
    "drop",
    "else",
    "end",
    "exists",
    "foreign",
    "from",
    "full",
    "group",
    "having",
    "if",
    "in",
    "index",
    "inner",
    "insert",
    "into",
    "is",
    "join",
    "key",
    "left",
    "like",
    "limit",
    "not",
    "null",
    "on",
    "or",
    "order",
    "outer",
    "primary",
    "references",
    "returning",
    "right",
    "select",
    "set",
    "table",
    "then",
    "union",
    "unique",
    "update",
    "values",
    "view",
    "when",
    "where",
    "with",
];

/// How code in one language is coloured.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Syntax {
    Plain,
    Diff,
    Words(Language),
}

impl Syntax {
    /// The syntax of the language named `lang` as after a code fence.
    pub(crate) fn of(lang: &str) -> Syntax {
        match lang {
            "diff" | "patch" => Syntax::Diff,
            _ => language(lang).map_or(Syntax::Plain, Syntax::Words),
        }
    }

    /// What starts a comment that goes to the end of its line.
    pub(crate) fn line_comment(&self) -> Option<&'static str> {
        match self {
            Syntax::Words(language) => language.line.first().copied(),
            _ => None,
        }
    }

    /// Whether a block starts after a colon at the end of a line, as in Python.
    pub(crate) fn ends_with_colon(&self) -> bool {
        self.line_comment() == Some("#")
    }

    /// Whether `'` starts a string.
    pub(crate) fn single_quotes(&self) -> bool {
        matches!(self, Syntax::Words(language) if language.single_quotes)
    }

    /// The coloured parts of one line without its newline, which starts inside
    /// of `open`. Returns what it leaves open for the next line.
    pub(crate) fn line(&self, line: &str, open: Open, out: &mut Vec<(Range<usize>, Part)>) -> Open {
        let language = match self {
            Syntax::Plain => return Open::Nothing,
            Syntax::Diff => {
                out.extend(diff_part(line).map(|part| (0..line.len(), part)));
                return Open::Nothing;
            }
            Syntax::Words(language) => language,
        };
        let (mut at, mut left) = match open {
            Open::Nothing => (0, Open::Nothing),
            Open::Comment => match language.block.and_then(|(_, close)| Some(line.find(close)? + close.len())) {
                Some(end) => (end, Open::Nothing),
                None => (line.len(), open),
            },
            Open::Triple(quote) => triple_end(line, quote),
            Open::String(quote) => quoted_end(line, 0, quote),
        };
        if at > 0 {
            out.push((0..at, if open == Open::Comment { Part::Comment } else { Part::String }));
        }
        while at < line.len() {
            let (len, part, open) = token(&line[at..], language, line[..at].chars().next_back());
            if let Some(part) = part {
                out.push((at..at + len, part));
            }
            (at, left) = (at + len, open);
        }
        left
    }
}

fn language(lang: &str) -> Option<Language> {
    let slashes: &[&str] = &["//"];
    Some(match lang {
        "rust" | "rs" => {
            Language { line: slashes, block: Some(("/*", "*/")), words: RUST, single_quotes: false, any_case: false }
        }
        "js" | "jsx" | "ts" | "tsx" | "javascript" | "typescript" | "c" | "cpp" | "c++" | "h" | "cs" | "csharp"
        | "java" | "kotlin" | "kt" | "swift" | "go" | "dart" | "php" | "scala" | "json" | "jsonc" | "css" | "scss" => {
            Language { line: slashes, block: Some(("/*", "*/")), words: C_LIKE, single_quotes: true, any_case: false }
        }
        "python" | "py" | "ruby" | "rb" | "sh" | "bash" | "zsh" | "shell" | "console" | "yaml" | "yml" | "toml"
        | "ini" | "dockerfile" | "makefile" | "r" | "elixir" | "fish" => {
            Language { line: &["#"], block: None, words: SCRIPT, single_quotes: true, any_case: false }
        }
        "sql" => Language { line: &["--"], block: Some(("/*", "*/")), words: SQL, single_quotes: true, any_case: true },
        "lua" | "haskell" | "hs" => {
            Language { line: &["--"], block: None, words: SCRIPT, single_quotes: true, any_case: false }
        }
        _ => return None,
    })
}

/// The spans of `code`, written in the language named `lang` as after a code
/// fence. They join to the code exactly. An unknown language gives one span.
pub fn highlight(lang: &str, code: &str, colors: &CodeColors) -> Vec<Span> {
    let language = match Syntax::of(lang) {
        Syntax::Plain => return vec![span(code)],
        Syntax::Diff => return diff(code, colors),
        Syntax::Words(language) => language,
    };
    let mut out = Pieces { code, spans: Vec::new(), plain: 0 };
    let mut at = 0;
    while at < code.len() {
        let rest = &code[at..];
        let (len, part, _) = token(rest, &language, code[..at].chars().next_back());
        if let Some(part) = part {
            out.push(at, at + len, colors.of(part));
        }
        at += len;
    }
    out.finish()
}

/// Gathers coloured parts, with the plain code between them.
struct Pieces<'a> {
    code: &'a str,
    spans: Vec<Span>,
    /// Where the code not pushed yet starts.
    plain: usize,
}

impl Pieces<'_> {
    fn push(&mut self, from: usize, to: usize, color: Color) {
        if self.plain < from {
            self.spans.push(span(&self.code[self.plain..from]));
        }
        self.spans.push(span(&self.code[from..to]).text_color(color));
        self.plain = to;
    }

    fn finish(mut self) -> Vec<Span> {
        if self.plain < self.code.len() || self.spans.is_empty() {
            self.spans.push(span(&self.code[self.plain..]));
        }
        self.spans
    }
}

/// The length in bytes of the token `rest` starts with, at least one
/// character, what it is, and what it leaves open when `rest` ends in it.
/// `before` is the character before it.
fn token(rest: &str, language: &Language, before: Option<char>) -> (usize, Option<Part>, Open) {
    let first = rest.chars().next().expect("not empty");
    let line_end = || rest.find('\n').unwrap_or(rest.len());
    if language.line.iter().any(|c| rest.starts_with(c)) {
        // In a shell, `#` inside a word is not a comment.
        let inside_word = first == '#' && before.is_some_and(|c| !c.is_whitespace());
        let (len, part) = if inside_word { (1, None) } else { (line_end(), Some(Part::Comment)) };
        return (len, part, Open::Nothing);
    }
    if let Some((open, close)) = language.block.filter(|b| rest.starts_with(b.0)) {
        let end = rest[open.len()..].find(close).map(|i| open.len() + i + close.len());
        let left = if end.is_some() { Open::Nothing } else { Open::Comment };
        return (end.unwrap_or(rest.len()), Some(Part::Comment), left);
    }
    if first == '"' || first == '`' || (first == '\'' && (language.single_quotes || is_char_literal(rest))) {
        let (end, open) = string_end(rest, first);
        return (end, Some(Part::String), open);
    }
    if first.is_ascii_digit() {
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_')).unwrap_or(rest.len());
        return (end, Some(Part::Number), Open::Nothing);
    }
    if first.is_alphabetic() || first == '_' {
        let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        let word = &rest[..end];
        let known = language.words.contains(&word)
            || (language.any_case && language.words.contains(&word.to_lowercase().as_str()));
        let called = rest[end..].starts_with('(') || rest[end..].starts_with("!(");
        let part = if known { Some(Part::Keyword) } else { (called || first.is_uppercase()).then_some(Part::Name) };
        return (end, part, Open::Nothing);
    }
    (first.len_utf8(), None, Open::Nothing)
}

/// Whether `rest` starts with a character in quotes, and not with a Rust lifetime.
fn is_char_literal(rest: &str) -> bool {
    let mut chars = rest.chars().skip(1);
    match chars.next() {
        Some('\\') => true,
        Some(_) => chars.next() == Some('\''),
        None => false,
    }
}

/// Where the string that `rest` starts with ends, and what it leaves open.
fn string_end(rest: &str, quote: char) -> (usize, Open) {
    if rest.chars().take(3).filter(|&c| c == quote).count() == 3 {
        let (end, open) = triple_end(&rest[3..], quote);
        return (3 + end, open);
    }
    quoted_end(rest, 1, quote)
}

/// Where the string with three quotes ends that `rest` is in.
fn triple_end(rest: &str, quote: char) -> (usize, Open) {
    let close = match quote {
        '"' => "\"\"\"",
        '`' => "```",
        _ => "'''",
    };
    rest.find(close).map_or((rest.len(), Open::Triple(quote)), |i| (i + close.len(), Open::Nothing))
}

/// Where the string ends that `rest` is in from its byte `from` on. One that is
/// not closed ends at its line, so a stray quote does not colour the code below
/// it. After a backslash at the end of a line it goes on in the next one.
fn quoted_end(rest: &str, from: usize, quote: char) -> (usize, Open) {
    let mut escaped = false;
    for (i, c) in rest[from..].char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return (from + i + c.len_utf8(), Open::Nothing);
        } else if c == '\n' && quote != '`' {
            return (from + i, Open::Nothing);
        }
    }
    (rest.len(), if escaped || quote == '`' { Open::String(quote) } else { Open::Nothing })
}

/// What a line of a diff is, by its first character.
fn diff_part(line: &str) -> Option<Part> {
    match line.as_bytes().first()? {
        b'+' => Some(Part::Added),
        b'-' => Some(Part::Removed),
        b'@' => Some(Part::Name),
        _ => None,
    }
}

fn diff(code: &str, colors: &CodeColors) -> Vec<Span> {
    let spans: Vec<Span> = code
        .split_inclusive('\n')
        .map(|line| match diff_part(line) {
            Some(part) => span(line).text_color(colors.of(part)),
            None => span(line),
        })
        .collect();
    if spans.is_empty() { vec![span("")] } else { spans }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What each byte of the code is when it is read line by line. The newlines are left out.
    fn by_lines(code: &str, syntax: Syntax) -> Vec<Option<Part>> {
        let (mut out, mut open) = (Vec::new(), Open::Nothing);
        for line in code.split('\n') {
            let mut parts = Vec::new();
            open = syntax.line(line, open, &mut parts);
            let from = out.len();
            out.resize(from + line.len(), None);
            for (range, part) in parts {
                out[from + range.start..from + range.end].fill(Some(part));
            }
        }
        out
    }

    /// The same when it is read as a whole.
    fn at_once(code: &str, language: &Language) -> Vec<Option<Part>> {
        let (mut out, mut at) = (Vec::new(), 0);
        while at < code.len() {
            let (len, part, _) = token(&code[at..], language, code[..at].chars().next_back());
            out.extend(code[at..at + len].bytes().filter(|b| *b != b'\n').map(|_| part));
            at += len;
        }
        out
    }

    #[test]
    fn code_read_line_by_line_has_the_parts_of_the_whole_code() {
        let codes = [
            (
                "rust",
                "/* a\nb */ let s = \"x\\\ny\"; // end\nfn f<'a>(x: &'a str) -> char { '\\n' }\n\"open\nlet x = 1.5;",
            ),
            ("js", "const a = `one\ntwo ${b}` + 'c';\n/* never\n\nclosed"),
            ("python", "def f():\n    \"\"\"doc\n    more\"\"\"\n    return 'it' # why\nx = '''a\nb"),
            ("sql", "SELECT * FROM t -- all\nwhere a = 'b';"),
        ];
        for (lang, code) in codes {
            let syntax = Syntax::of(lang);
            let Syntax::Words(language) = syntax else { panic!("{lang} is known") };
            assert_eq!(by_lines(code, syntax), at_once(code, &language), "{lang}");
        }
    }

    #[test]
    fn a_stray_quote_colours_its_own_line_alone() {
        let mut parts = Vec::new();
        assert_eq!(Syntax::of("rust").line("let a = \"b", Open::Nothing, &mut parts), Open::Nothing);
        assert_eq!(parts.last(), Some(&(8..10, Part::String)));
    }

    #[test]
    fn a_diff_and_an_unknown_language_are_read_by_line_too() {
        let mut parts = Vec::new();
        for line in ["@@ -1 +1 @@", "-a", "+b", " c", ""] {
            Syntax::of("diff").line(line, Open::Nothing, &mut parts);
        }
        assert_eq!(parts, [(0..11, Part::Name), (0..2, Part::Removed), (0..2, Part::Added)]);
        parts.clear();
        Syntax::of("none").line("let a = \"b\"", Open::Nothing, &mut parts);
        assert!(parts.is_empty());
    }
}
