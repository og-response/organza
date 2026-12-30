//! What the shape of an app's values in the memory depends on, read from the text of its code.
//!
//! The new code gets the state that the old code made, so each type must be laid out the same in both. Rust does not say
//! how a type is laid out, but the same text gives the same layout. So the text of all types, traits and macros is
//! compared, and that of the constants which a type names. Some changes of that text alter no layout. The app then
//! starts again without need, and nothing else is wrong.

use std::collections::{BTreeMap, BTreeSet};

/// The definitions of an app by their names, each with its text.
#[derive(Default)]
pub struct Shape {
    definitions: BTreeMap<String, String>,
    /// The allocator of one copy of the code cannot take back memory from that of another, so there may be no other.
    has_allocator: bool,
}

/// What one file says of the shape.
#[derive(Default)]
pub struct Code {
    /// The name and the text of each type, trait and macro.
    types: Vec<(String, String)>,
    /// The name, the file and the text of each constant and each `const fn`.
    consts: Vec<(String, String, String)>,
    /// Every name in a type.
    named: BTreeSet<String>,
    has_allocator: bool,
}

impl Shape {
    /// The shape of the app that has these files.
    pub fn of<'a>(files: impl IntoIterator<Item = &'a Code>) -> Shape {
        let mut shape = Shape::default();
        let mut consts = Vec::new();
        let mut named: BTreeSet<&str> = BTreeSet::new();
        for file in files {
            file.types.iter().for_each(|(name, text)| shape.add(name.clone(), text));
            consts.extend(&file.consts);
            named.extend(file.named.iter().map(String::as_str));
            shape.has_allocator |= file.has_allocator;
        }
        // A constant counts when a type names it, or another constant that counts does.
        loop {
            let (used, rest): (Vec<_>, Vec<_>) = consts.into_iter().partition(|(name, ..)| named.contains(&**name));
            if used.is_empty() {
                return shape;
            }
            consts = rest;
            for (name, file, text) in used {
                named.extend(names(text));
                shape.add(format!("const {name} in {file}"), text);
            }
        }
    }

    /// Adds a definition. Two of one name, as for two systems, are one entry.
    pub fn add(&mut self, name: String, text: &str) {
        let entry = self.definitions.entry(name).or_default();
        entry.push_str(text);
        entry.push('\n');
    }

    /// The name of a definition that is not the same in both.
    pub fn difference(&self, new: &Shape) -> Option<String> {
        if self.has_allocator || new.has_allocator {
            return Some("something in an app with an allocator of its own".into());
        }
        let mut names = self.definitions.keys().chain(new.definitions.keys());
        names.find(|name| self.definitions.get(*name) != new.definitions.get(*name)).cloned()
    }
}

fn is_name(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphabetic() || c == '_')
}

fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split(' ').filter(|token| is_name(token))
}

impl Code {
    /// Reads the text of `file`.
    pub fn read(file: &str, text: &str) -> Code {
        let mut code = Code::default();
        let tokens = tokens(text);
        // The attributes before a definition that say something of its layout.
        let mut attributes = String::new();
        let mut at = 0;
        while at < tokens.len() {
            let next = |n: usize| tokens.get(at + n).copied().unwrap_or("");
            match tokens[at] {
                "#" if next(1) == "[" => {
                    let end = group(&tokens, at + 1);
                    code.has_allocator |= next(2) == "global_allocator";
                    if !matches!(next(2), "derive" | "doc" | "allow" | "expect" | "must_use") {
                        attributes.push_str(&tokens[at..end].join(" "));
                    }
                    at = end;
                }
                kind @ ("struct" | "enum" | "union" | "trait" | "type") if is_name(next(1)) => {
                    let end = item(&tokens, at);
                    let text = format!("{attributes} {}", tokens[at..end].join(" "));
                    code.named.extend(names(&text).map(str::to_owned));
                    code.types.push((format!("{kind} {} in {file}", next(1)), text));
                    attributes.clear();
                    at = end;
                }
                "macro_rules" if next(1) == "!" => {
                    let end = group(&tokens, at + 3);
                    code.types.push((format!("macro {} in {file}", next(2)), tokens[at..end].join(" ")));
                    attributes.clear();
                    at = end;
                }
                "const" if !matches!(at.checked_sub(1).map(|before| tokens[before]), Some("*" | "<" | ",")) => {
                    let name = if next(1) == "fn" { next(2) } else { next(1) };
                    if is_name(name) && !matches!(name, "unsafe" | "extern" | "async") {
                        let text = tokens[at..item(&tokens, at)].join(" ");
                        code.consts.push((name.into(), file.into(), text));
                    }
                    // Not after the whole of it: a type may be inside.
                    attributes.clear();
                    at += 1;
                }
                "pub" | "unsafe" | "crate" | "super" | "in" | "(" | ")" => at += 1,
                _ => {
                    attributes.clear();
                    at += 1;
                }
            }
        }
        code
    }
}

/// The token after the group that `open` begins.
fn group(tokens: &[&str], open: usize) -> usize {
    let mut depth = 0;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        match *token {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        if depth <= 0 {
            return at + 1;
        }
    }
    tokens.len()
}

/// The token after the definition that `start` begins: after its `;` or its last brace.
fn item(tokens: &[&str], start: usize) -> usize {
    let mut at = start;
    while at < tokens.len() {
        match tokens[at] {
            ";" => return at + 1,
            // It was inside a group that ends here.
            ")" | "]" | "}" => return at,
            "{" => {
                at = group(tokens, at);
                // `{ 3 }` may be the value of a parameter, or a part of a constant's.
                if !matches!(tokens.get(at), Some(&(">" | "," | ";" | "." | "+" | "-" | "*" | "/" | "else"))) {
                    return at;
                }
            }
            "(" | "[" => at = group(tokens, at),
            _ => at += 1,
        }
    }
    at
}

/// The words and signs of Rust code, without its comments.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let len = match first {
            _ if first.is_whitespace() => {
                rest = &rest[first.len_utf8()..];
                continue;
            }
            '/' if rest.starts_with("//") => {
                rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
                continue;
            }
            '/' if rest.starts_with("/*") => {
                rest = &rest[comment(rest)..];
                continue;
            }
            '"' => string(rest, 0),
            '\'' => letter(rest),
            _ => literal(rest).unwrap_or_else(|| word(rest).max(first.len_utf8())),
        };
        let (token, after) = rest.split_at(len);
        out.push(token);
        rest = after;
    }
    out
}

/// The length of the name or the number that the text begins with.
fn word(text: &str) -> usize {
    text.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(text.len())
}

/// The length of a comment that may have others inside.
fn comment(text: &str) -> usize {
    let mut depth = 0;
    let mut at = 0;
    while at < text.len() {
        let rest = &text.as_bytes()[at..];
        if rest.starts_with(b"/*") {
            depth += 1;
            at += 2;
        } else if rest.starts_with(b"*/") {
            depth -= 1;
            at += 2;
        } else {
            at += 1;
        }
        if depth == 0 {
            return at;
        }
    }
    text.len()
}

/// The length of a string whose first quote is at `from`.
fn string(text: &str, from: usize) -> usize {
    let mut is_escaped = false;
    for (at, c) in text.char_indices().skip_while(|(at, _)| *at <= from) {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => return at + 1,
            _ => {}
        }
    }
    text.len()
}

/// The length of what begins with a `'`: a letter, or the name of a lifetime.
fn letter(text: &str) -> usize {
    let mut chars = text.char_indices().skip(1);
    match chars.next() {
        // The letter after the `\` may be a quote, and the next quote is the end.
        Some((_, '\\')) => {
            chars.next();
            chars.find(|(_, c)| *c == '\'').map_or(text.len(), |(at, _)| at + 1)
        }
        Some((at, c)) if text[at + c.len_utf8()..].starts_with('\'') => at + c.len_utf8() + 1,
        _ => 1 + word(&text[1..]),
    }
}

/// The length of a string, a letter or a name with letters before it: `r"…"`, `br#"…"#`, `c"…"`, `b'…'`, `r#type`.
fn literal(text: &str) -> Option<usize> {
    let before = text.find(|c: char| !matches!(c, 'b' | 'c' | 'r')).filter(|len| (1..=2).contains(len))?;
    let rest = &text[before..];
    let is_raw = text[..before].ends_with('r');
    let hashes = rest.len() - rest.trim_start_matches('#').len();
    match rest[hashes..].chars().next()? {
        '"' if is_raw => {
            let end = format!("\"{}", &rest[..hashes]);
            let from = before + hashes + 1;
            Some(text[from..].find(&end).map_or(text.len(), |at| from + at + end.len()))
        }
        '"' if hashes == 0 => Some(string(text, before)),
        '\'' if hashes == 0 && &text[..before] == "b" => Some(before + letter(rest)),
        _ if is_raw && hashes == 1 => Some(before + 1 + word(&rest[1..])),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(text: &str) -> Shape {
        Shape::of([&Code::read("main.rs", text)])
    }

    fn difference(old: &str, new: &str) -> Option<String> {
        shape(old).difference(&shape(new))
    }

    const APP: &str = r##"
        const ROWS: usize = COLUMNS * 2;
        const COLUMNS: usize = 4;
        const GAP: f32 = 8.;
        /// The state. struct Nothing;
        #[derive(Clone)]
        #[repr(C)]
        pub(crate) struct State<'a> { count: i32, cells: [u8; ROWS], name: &'a str }
        enum Page { Home, Settings(Vec<String>) }
        type Shared = std::rc::Rc<State<'static>>;
        trait Store { type Key; fn load(&self) -> u8 { 1 } }
        macro_rules! row { ($a:expr) => { struct Row { a: u8 } }; }
        impl<const N: usize> Cells<N> { const ALL: [u8; 2] = [1, 2]; }
        fn draw(state: &State, _: *const u8) -> char {
            struct Inside(u8, u16);
            let quote = '"'; let escaped = '\''; let other = '\\';
            let raw = r#"struct Fake { "x" }"#; let bytes = b"\"struct Fake2;"; let r#type = 1;
            /* struct Old { /* struct Older; */ } */
            if GAP > 1. { quote } else { 'x' }
        }
    "##;

    #[test]
    fn finds_every_definition_and_no_other() {
        let shape = shape(APP);
        let names: Vec<&str> = shape.definitions.keys().map(|key| key.strip_suffix(" in main.rs").unwrap()).collect();
        let expected = [
            "const COLUMNS",
            "const ROWS",
            "enum Page",
            "macro row",
            "struct Inside",
            "struct State",
            "trait Store",
            "type Shared",
        ];
        assert_eq!(names, expected);
    }

    #[test]
    fn a_change_of_the_drawing_is_no_difference() {
        for (old, new) in [
            ("GAP: f32 = 8.", "GAP: f32 = 12."),
            ("if GAP > 1. { quote }", "if GAP > 2. { 'b' }"),
            ("/// The state.", "/// What the page shows."),
            ("#[derive(Clone)]", "#[derive(Clone, Debug)]"),
            ("#[derive(Clone)]", ""),
            ("{ count: i32,", "{\n    // How often.\n    count: i32,"),
            ("struct Older;", "struct Oldest;"),
            ("struct Fake {", "struct Faked {"),
        ] {
            assert!(APP.contains(old), "{old}");
            assert_eq!(difference(APP, &APP.replace(old, new)), None, "{old} -> {new}");
        }
    }

    #[test]
    fn a_change_of_a_type_is_one() {
        for (old, new, name) in [
            ("count: i32", "count: i64", "struct State"),
            ("#[repr(C)]", "", "struct State"),
            ("count: i32, cells", "#[cfg(test)] count: i32, cells", "struct State"),
            ("COLUMNS: usize = 4", "COLUMNS: usize = 5", "const COLUMNS"),
            ("Home, Settings", "Settings", "enum Page"),
            ("Rc<State", "Arc<State", "type Shared"),
            ("type Key;", "fn save(&self); type Key;", "trait Store"),
            ("a: u8 } };", "a: u16 } };", "macro row"),
            ("Inside(u8, u16)", "Inside(u16)", "struct Inside"),
            ("enum Page { Home, Settings(Vec<String>) }", "", "enum Page"),
            ("fn draw", "struct New; fn draw", "struct New"),
        ] {
            assert!(APP.contains(old), "{old}");
            let found = difference(APP, &APP.replace(old, new));
            assert_eq!(
                found.as_deref().map(|found| found.trim_end_matches(" in main.rs")),
                Some(name),
                "{old} -> {new}"
            );
        }
    }

    #[test]
    fn an_allocator_of_the_app_is_always_a_difference() {
        let app = "#[global_allocator] static OURS: Ours = Ours; fn draw() {}";
        assert!(difference(app, app).is_some());
    }

    #[test]
    fn reads_the_end_of_a_file_that_is_cut_off() {
        for end in (0..=APP.len()).filter(|end| APP.is_char_boundary(*end)) {
            shape(&APP[..end]);
        }
        for text in
            ["'", "'\\", "\"\\", "r#", "r#\"", "b'", "b", "/*", "/*/", "struct", "struct A {", "macro_rules!", "#["]
        {
            shape(text);
        }
    }
}
