//! Colours for code. It knows strings, comments, numbers and words, not the
//! grammar of a language, so it also works on code that is not finished yet.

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

/// How a language writes comments, and its words.
struct Language {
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
    if lang == "diff" || lang == "patch" {
        return diff(code, colors);
    }
    let Some(language) = language(lang) else { return vec![span(code)] };
    let mut out = Pieces { code, spans: Vec::new(), plain: 0 };
    let mut at = 0;
    while at < code.len() {
        let rest = &code[at..];
        let (len, color) = token(rest, &language, colors, code[..at].chars().next_back());
        if let Some(color) = color {
            out.push(at, at + len, color);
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
/// character, and its colour. `before` is the character before it.
fn token(rest: &str, language: &Language, colors: &CodeColors, before: Option<char>) -> (usize, Option<Color>) {
    let first = rest.chars().next().expect("not empty");
    let line_end = || rest.find('\n').unwrap_or(rest.len());
    if language.line.iter().any(|c| rest.starts_with(c)) {
        // In a shell, `#` inside a word is not a comment.
        let inside_word = first == '#' && before.is_some_and(|c| !c.is_whitespace());
        return if inside_word { (1, None) } else { (line_end(), Some(colors.comment)) };
    }
    if let Some((open, close)) = language.block.filter(|b| rest.starts_with(b.0)) {
        let end = rest[open.len()..].find(close).map_or(rest.len(), |i| open.len() + i + close.len());
        return (end, Some(colors.comment));
    }
    if first == '"' || first == '`' || (first == '\'' && (language.single_quotes || is_char_literal(rest))) {
        return (string_end(rest, first), Some(colors.string));
    }
    if first.is_ascii_digit() {
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_')).unwrap_or(rest.len());
        return (end, Some(colors.number));
    }
    if first.is_alphabetic() || first == '_' {
        let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        let word = &rest[..end];
        let known = language.words.contains(&word)
            || (language.any_case && language.words.contains(&word.to_lowercase().as_str()));
        let called = rest[end..].starts_with('(') || rest[end..].starts_with("!(");
        let color = if known { Some(colors.keyword) } else { (called || first.is_uppercase()).then_some(colors.name) };
        return (end, color);
    }
    (first.len_utf8(), None)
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

/// Where the string that `rest` starts with ends. One that is not closed ends
/// at its line, so a stray quote does not colour the code below it.
fn string_end(rest: &str, quote: char) -> usize {
    let triple: String = std::iter::repeat_n(quote, 3).collect();
    if rest.starts_with(&triple) {
        return rest[3..].find(&triple).map_or(rest.len(), |i| i + 6);
    }
    let mut escaped = false;
    for (i, c) in rest.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return i + c.len_utf8();
        } else if c == '\n' && quote != '`' {
            return i;
        }
    }
    rest.len()
}

fn diff(code: &str, colors: &CodeColors) -> Vec<Span> {
    let spans: Vec<Span> = code
        .split_inclusive('\n')
        .map(|line| match line.as_bytes().first() {
            Some(b'+') => span(line).text_color(colors.added),
            Some(b'-') => span(line).text_color(colors.removed),
            Some(b'@') => span(line).text_color(colors.name),
            _ => span(line),
        })
        .collect();
    if spans.is_empty() { vec![span("")] } else { spans }
}
