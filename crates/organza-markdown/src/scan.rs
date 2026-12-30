//! The small parts of the syntax, each read from the place where it starts.

use std::ops::Range;

use crate::chars::entity;
use crate::work;

/// White space inside a line.
pub(crate) fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x0b | 0x0c)
}

fn is_space_or_end(b: u8) -> bool {
    is_space(b) || matches!(b, b'\n' | b'\r')
}

/// How many bytes from `at` on are as `is` asks.
pub(crate) fn count(s: &[u8], at: usize, is: impl Fn(u8) -> bool) -> usize {
    let n = s.get(at..).map_or(0, |s| s.iter().take_while(|&&b| is(b)).count());
    work::add(n + 1);
    n
}

/// How many bytes there are from `at` to the first that is as `is` asks, or to the end. It looks at sixteen at once, so
/// it is for texts and not for the few bytes of a mark. `is` has no branch, which lets the compiler do so.
pub(crate) fn count_until(s: &[u8], at: usize, is: impl Fn(u8) -> bool) -> usize {
    let rest = s.get(at..).unwrap_or_default();
    let mut n = 0;
    while let Some(chunk) = rest[n..].first_chunk::<16>() {
        let found = chunk.map(|b| u8::from(is(b)));
        let found = u128::from_le_bytes(found);
        if found != 0 {
            n += found.trailing_zeros() as usize / 8;
            work::add(n + 1);
            return n;
        }
        n += 16;
    }
    n += rest[n..].iter().take_while(|&&b| !is(b)).count();
    work::add(n + 1);
    n
}

/// How many bytes at the end of `s` are as `is` asks.
pub(crate) fn count_back(s: &[u8], is: impl Fn(u8) -> bool) -> usize {
    let n = s.iter().rev().take_while(|&&b| is(b)).count();
    work::add(n + 1);
    n
}

/// Where `what` is in `s` from `at` on.
pub(crate) fn find(s: &str, at: usize, what: &str) -> Option<usize> {
    let found = s[at..].find(what).map(|i| at + i);
    work::add(found.unwrap_or(s.len()) - at + 1);
    found
}

/// Whether `s` has only white space.
pub(crate) fn is_blank(s: &[u8]) -> bool {
    count(s, 0, is_space) == s.len()
}

/// `s` without the white space at its ends.
pub(crate) fn trim(s: &str) -> &str {
    let s = trim_end(s);
    &s[count(s.as_bytes(), 0, is_space)..]
}

/// `s` without the white space at its end.
pub(crate) fn trim_end(s: &str) -> &str {
    &s[..s.len() - count_back(s.as_bytes(), is_space)]
}

/// The end of the tag of HTML that starts at `at`, or None if it is no whole tag.
pub(crate) fn html_tag(s: &[u8], at: usize) -> Option<usize> {
    let closes = s.get(at + 1) == Some(&b'/');
    let mut i = at + 1 + usize::from(closes);
    if !s.get(i)?.is_ascii_alphabetic() {
        return None;
    }
    i += count(s, i, |b| b.is_ascii_alphanumeric() || b == b'-');
    if closes {
        i += count(s, i, is_space);
    } else {
        loop {
            let space = count(s, i, is_space_or_end);
            i += space;
            match s.get(i)? {
                b'/' => {
                    i += 1;
                    break;
                }
                b'>' => break,
                _ if space == 0 => return None,
                _ => i = attribute(s, i)?,
            }
        }
    }
    (s.get(i) == Some(&b'>')).then_some(i + 1)
}

/// The end of the attribute of a tag that starts at `at`.
fn attribute(s: &[u8], at: usize) -> Option<usize> {
    if !s[at].is_ascii_alphabetic() && !matches!(s[at], b'_' | b':') {
        return None;
    }
    let end = at + count(s, at, |b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'));
    let mut i = end + count(s, end, is_space_or_end);
    if s.get(i) != Some(&b'=') {
        return Some(end);
    }
    i += 1;
    i += count(s, i, is_space_or_end);
    match *s.get(i)? {
        quote @ (b'"' | b'\'') => {
            let len = count(s, i + 1, |b| b != quote);
            s.get(i + 1 + len).map(|_| i + len + 2)
        }
        _ => {
            let len = count(s, i, |b| !matches!(b, b'\'' | b'"' | b' ' | b'=' | b'>' | b'<' | b'`' | b'\n' | b'\r'));
            (len > 0).then_some(i + len)
        }
    }
}

/// The tags that start a block of HTML which goes up to an empty line, in the order of their bytes.
const BLOCK_TAGS: [&str; 62] = [
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// What ends the block of HTML that starts with the line `s`, and starts even below the text of a paragraph.
pub(crate) enum HtmlEnd {
    /// The first line with this in it.
    With(&'static str),
    /// The line before an empty one.
    Blank,
}

pub(crate) fn html_block(s: &[u8]) -> Option<HtmlEnd> {
    let s = s.strip_prefix(b"<")?;
    let name = |s: &[u8]| count(s, 0, |b| b.is_ascii_alphanumeric());
    let (tag, rest) = s.split_at(name(s));
    if rest.first().is_none_or(|&b| is_space(b) || b == b'>') {
        let ends = [("pre", "</pre>"), ("style", "</style>"), ("script", "</script>"), ("textarea", "</textarea>")];
        if let Some((_, end)) = ends.iter().find(|(name, _)| tag.eq_ignore_ascii_case(name.as_bytes())) {
            return Some(HtmlEnd::With(end));
        }
    }
    for (start, end) in [("!--", "-->"), ("?", "?>"), ("![CDATA[", "]]>")] {
        if s.starts_with(start.as_bytes()) {
            return Some(HtmlEnd::With(end));
        }
    }
    if s.first() == Some(&b'!') && s.get(1).is_some_and(u8::is_ascii_alphabetic) {
        return Some(HtmlEnd::With(">"));
    }
    let s = s.strip_prefix(b"/").unwrap_or(s);
    let (tag, rest) = s.split_at(name(s));
    let known = BLOCK_TAGS.binary_search_by(|t| t.bytes().cmp(tag.iter().map(u8::to_ascii_lowercase))).is_ok();
    let ends = matches!(rest.first(), None | Some(b' ' | b'\t' | b'>')) || rest.starts_with(b"/>");
    (known && ends).then_some(HtmlEnd::Blank)
}

/// Where the address in `<>` ends whose `<` is just before `at`.
pub(crate) fn autolink(s: &[u8], at: usize) -> Option<usize> {
    let scheme = count(s, at, |b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'));
    if s.get(at).is_some_and(u8::is_ascii_alphabetic) && (2..=32).contains(&scheme) && s.get(at + scheme) == Some(&b':')
    {
        let end = at + count(s, at, |b| b > b' ' && !matches!(b, b'<' | b'>'));
        if s.get(end) == Some(&b'>') {
            return Some(end);
        }
    }
    email(s, at)
}

fn email(s: &[u8], at: usize) -> Option<usize> {
    let user = count(s, at, |b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b));
    let mut i = at + user;
    if user == 0 || s.get(i) != Some(&b'@') {
        return None;
    }
    loop {
        i += 1;
        let label = count(s, i, |b| b.is_ascii_alphanumeric() || b == b'-');
        if !(1..=63).contains(&label) || s[i] == b'-' || s[i + label - 1] == b'-' {
            return None;
        }
        i += label;
        match s.get(i)? {
            b'.' => {}
            b'>' => return Some(i),
            _ => return None,
        }
    }
}

/// How deep the brackets in the address of a link can go.
const MAX_PARENS: usize = 32;

/// The address of a link that starts at `at`, and where it ends.
pub(crate) fn address(s: &[u8], at: usize) -> Option<(Range<usize>, usize)> {
    let escape = |i: usize| s[i] == b'\\' && s.get(i + 1).is_some_and(u8::is_ascii_punctuation);
    if s.get(at) == Some(&b'<') {
        let mut i = at + 1;
        loop {
            work::add(1);
            match s.get(i)? {
                b'\n' | b'<' => return None,
                b'>' => return Some((at + 1..i, i + 1)),
                _ => i += 1 + usize::from(escape(i)),
            }
        }
    }
    let (mut i, mut open) = (at, 0);
    while let Some(&b) = s.get(i) {
        work::add(1);
        match b {
            0..=b' ' => break,
            b'(' if open > MAX_PARENS => return None,
            b'(' => open += 1,
            b')' if open == 0 => break,
            b')' => open -= 1,
            _ => i += usize::from(escape(i)),
        }
        i += 1;
    }
    (open == 0).then_some((at..i, i))
}

/// The end of the title of a link that starts at `at`.
pub(crate) fn title(s: &[u8], at: usize) -> Option<usize> {
    let open = *s.get(at)?;
    let close = match open {
        b'"' | b'\'' => open,
        b'(' => b')',
        _ => return None,
    };
    let mut i = at + 1;
    loop {
        work::add(1);
        match *s.get(i)? {
            b if b == close => return Some(i + 1),
            b if b == open => return None,
            b'\\' if s.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 2,
            _ => i += 1,
        }
    }
}

/// The most characters in the label of a link, as the CommonMark specification has it.
const MAX_LABEL: usize = 999;

/// The end of the label in `[]` that starts at `at`.
pub(crate) fn label(s: &str, at: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(at) != Some(&b'[') {
        return None;
    }
    let (mut i, mut blank) = (at + 1, true);
    loop {
        work::add(1);
        match *bytes.get(i)? {
            b'[' => return None,
            b']' => break,
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                blank = false;
                i += 2;
            }
            b => {
                blank &= is_space_or_end(b);
                i += 1;
            }
        }
    }
    let long = i - at > MAX_LABEL && s[at + 1..i].chars().count() > MAX_LABEL;
    (!blank && !long).then_some(i + 1)
}

/// `s` with its escapes and its named characters replaced.
pub(crate) fn unescape(s: &str) -> std::borrow::Cow<'_, str> {
    work::add(s.len());
    if !s.contains(['\\', '&']) {
        return s.into();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(['\\', '&']) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some((len, (first, second))) = entity(rest) {
            out.push(first);
            out.extend(second);
            rest = &rest[len..];
        } else if rest.as_bytes().get(1).is_some_and(u8::is_ascii_punctuation) && rest.starts_with('\\') {
            out.push_str(&rest[1..2]);
            rest = &rest[2..];
        } else {
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out.into()
}
