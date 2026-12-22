//! What a name is compared by: letter case and accents do not count, and
//! digits in a row are one number.

/// The letters under the accents of U+00E0 to U+0233, small ones only. `ø`, `đ`,
/// `ħ`, `ı`, `ł` and `ŧ` count as such too. A dot stands for a character that
/// stays as it is, and each line but the last ends before a multiple of 64.
const LATIN: &str = "aaaaaa.ceeeeiiii.nooooo.ouuuuy.y\
.a.a.a.c.c.c.c.d.d.e.e.e.e.e.g.g.g.g.h.h.i.i.i.i.i...j.k..l.l.l.\
..l.n.n.n....o.o.o...r.r.r.s.s.s.s.t.t.t.u.u.u.u.u.u.w.y..z.z.zs\
.................................o..............u...............\
..............a.i.o.u.u.u.u.u..a.a.....g.k.o.o..j....g...n.a...o\
.a.a.e.e.i.i.o.o.r.r.u.u.s.t...h.......a.e.o.o.o.o.y";

/// The same for U+1E00 to U+1EF9.
const MORE_LATIN: &str = ".a.b.b.b.c.d.d.d.d.d.e.e.e.e.e.f.g.h.h.h.h.h.i.i.k.k.k.l.l.l.l.m\
.m.m.n.n.n.n.o.o.o.o.p.p.r.r.r.r.s.s.s.s.s.t.t.t.t.u.u.u.u.u.v.v\
.w.w.w.w.w.x.x.y.z.z.zhtwy.s.....a.a.a.a.a.a.a.a.a.a.a.a.e.e.e.e\
.e.e.e.e.i.i.o.o.o.o.o.o.o.o.o.o.o.o.u.u.u.u.u.u.u.y.y.y.y";

/// Writes `name` in small letters without accents into `out`, in place of what
/// is there. It is the same whether a letter is one character or a letter and
/// its marks, as the Finder writes it and HFS+ and FAT keep it. Only polytonic
/// Greek and the Indian vowels of two parts are not.
pub(crate) fn fold(name: &str, out: &mut String) {
    out.clear();
    if name.is_ascii() {
        out.push_str(name);
        out.make_ascii_lowercase();
        return;
    }
    for c in name.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else {
            c.to_lowercase().for_each(|c| fold_letter(c, out));
        }
    }
}

/// Adds a small letter that is not ASCII, or a mark, to what is folded so far.
fn fold_letter(c: char, out: &mut String) {
    match c {
        // The marks of Latin, Greek and Cyrillic, of Arabic, and of kana.
        '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{655}' | '\u{3099}' | '\u{309a}' => {
            let last = out.pop();
            out.extend(last.map(|last| marked(last, c)));
        }
        // A syllable of Hangul is made of two or three letters, by its number.
        '가'..='힣' => {
            let n = c as u32 - '가' as u32;
            let letters = [0x1100 + n / 588, 0x1161 + n % 588 / 28, 0x11a7 + n % 28];
            let count = if n.is_multiple_of(28) { 2 } else { 3 };
            out.extend(letters[..count].iter().filter_map(|&letter| char::from_u32(letter)));
        }
        _ => out.push(bare(c)),
    }
}

/// The letter `last` with `mark` after it: the letter alone, or the one that
/// both are together where that is a letter of its own.
fn marked(last: char, mark: char) -> char {
    let further = |steps| char::from_u32(last as u32 + steps).unwrap_or(last);
    match (last, mark) {
        ('и', '\u{306}') => 'й',
        ('у', '\u{306}') => 'ў',
        ('і', '\u{308}') => 'ї',
        ('г', '\u{301}') => 'ѓ',
        ('к', '\u{301}') => 'ќ',
        ('う' | 'ウ', '\u{3099}') => further(0x4e),
        ('ワ'..='ヲ', '\u{3099}') => further(8),
        ('か'..='ほ' | 'カ'..='ホ' | 'ゝ' | 'ヽ', '\u{3099}') => further(1),
        ('は'..='ほ' | 'ハ'..='ホ', '\u{309a}') => further(2),
        _ => last,
    }
}

/// The small letter `c` without its accent.
fn bare(c: char) -> char {
    let of = |table: &str, first: char| match table.as_bytes()[c as usize - first as usize] {
        b'.' => c,
        letter => char::from(letter),
    };
    match c {
        'ǣ' | 'ǽ' => 'æ',
        'ǯ' => 'ʒ',
        'à'..='ȳ' => of(LATIN, 'à'),
        'Ḁ'..='ỹ' => of(MORE_LATIN, 'Ḁ'),
        'ά' => 'α',
        'έ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ς' => 'σ',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ӑ' | 'ӓ' => 'а',
        'ѐ' | 'ё' | 'ӗ' => 'е',
        'ӂ' | 'ӝ' => 'ж',
        'ӟ' => 'з',
        'ѝ' | 'ӣ' | 'ӥ' => 'и',
        'ӧ' => 'о',
        'ӯ' | 'ӱ' | 'ӳ' => 'у',
        'ӵ' => 'ч',
        'ӹ' => 'ы',
        'ӭ' => 'э',
        'ӛ' => 'ә',
        'ӫ' => 'ө',
        // Alef, waw and yeh with a hamza or a madda, and three letters of Urdu and Kurdish.
        '\u{622}' | '\u{623}' | '\u{625}' => '\u{627}',
        '\u{624}' => '\u{648}',
        '\u{626}' => '\u{64a}',
        '\u{6c0}' => '\u{6d5}',
        '\u{6c2}' => '\u{6c1}',
        '\u{6d3}' => '\u{6d2}',
        _ => c,
    }
}

/// Ends a key. No character of a name comes before it, so a name comes before
/// a longer one that starts with it.
pub(crate) const END: u8 = 0;

/// Appends the key of a folded name: bytes that compare as the names do for a reader.
pub(crate) fn push_key(folded: &str, out: &mut Vec<u8>) {
    let mut rest = folded.as_bytes();
    while let Some(start) = rest.iter().position(u8::is_ascii_digit) {
        out.extend(&rest[..start]);
        rest = &rest[start..];
        let end = rest.iter().position(|b| !b.is_ascii_digit()).unwrap_or(rest.len());
        let zeros = rest[..end].iter().take_while(|&&b| b == b'0').count();
        let number = &rest[zeros..end];
        // Of two numbers the longer one is the larger one.
        out.extend([b'0', number.len().min(254) as u8 + 1]);
        out.extend(number);
        rest = &rest[end..];
    }
    out.extend(rest);
    out.push(END);
}

/// Compares two keys, each of which may be followed by others.
pub(crate) fn compare(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    for (x, y) in a.iter().zip(b) {
        if x != y {
            return x.cmp(y);
        }
        if *x == END {
            break;
        }
    }
    std::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folded(name: &str) -> String {
        let mut out = "what was there".to_string();
        fold(name, &mut out);
        out
    }

    #[test]
    fn letter_case_and_accents_do_not_count() {
        assert_eq!(folded("Žluťoučký KŮŇ Ærø ß.TXT"), "zlutoucky kun æro ß.txt");
        assert_eq!((folded("Ёлка"), folded("Йога"), folded("Її")), ("елка".into(), "йога".into(), "її".into()));
        assert_eq!((folded("ΟΔΟΣ"), folded("Άλφα")), (folded("οδος"), "αλφα".into()));
        assert_eq!(folded("Tiếng Việt"), "tieng viet");
    }

    #[test]
    fn a_name_folds_the_same_however_its_accents_are_written() {
        assert_eq!(LATIN.len(), 'ȳ' as usize - 'à' as usize + 1);
        assert_eq!(MORE_LATIN.len(), 'ỹ' as usize - 'Ḁ' as usize + 1);
        let pairs = [
            ("Résumé", "Re\u{301}sume\u{301}"),
            ("Ёлка", "Е\u{308}лка"),
            ("Йога", "И\u{306}ога"),
            ("Ќе", "К\u{301}е"),
            ("Tiếng", "Tie\u{302}\u{301}ng"),
            ("Ștefan", "S\u{326}tefan"),
            ("Άλφα", "Α\u{301}λφα"),
            ("한글", "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af}"),
            ("ガパヴヷ", "カ\u{3099}ハ\u{309a}ウ\u{3099}ワ\u{3099}"),
            ("\u{623}\u{626}", "\u{627}\u{654}\u{64a}\u{654}"),
        ];
        for (whole, in_parts) in pairs {
            assert_eq!(folded(whole), folded(in_parts), "{whole}");
        }
        assert_eq!(folded("\u{301}a"), "a", "a mark with nothing before it");
    }
}
