//! The fast path against Core Text: every text it shapes has the glyphs, places,
//! clusters and width of a fresh CTLine of the same text, the first time it
//! shapes the text and after many others.

use super::*;
use crate::simple_shaper::{END, Fast, LEARN_AFTER, MAX_LEARNED, MAX_PER_SIZE, MAX_TEXT, STALE, Script};
use crate::sys::core_foundation::CFAttributedString;

/// The faces of the measurements: SF at four weights, with tabular figures and
/// in italic, Menlo, and Helvetica Neue, which has morx and kern in place of GSUB and GPOS.
fn faces() -> Vec<(&'static str, FontSpec)> {
    let named = |family: &str| FontSpec { family: Some(family.into()), ..FontSpec::default() };
    vec![
        ("SF 400", FontSpec::default()),
        ("SF 500", FontSpec { weight: 500, ..FontSpec::default() }),
        ("SF 600", FontSpec { weight: 600, ..FontSpec::default() }),
        ("SF 700", FontSpec { weight: 700, ..FontSpec::default() }),
        ("SF tabular", FontSpec { tabular: true, ..FontSpec::default() }),
        ("SF italic", FontSpec { italic: true, ..FontSpec::default() }),
        ("Menlo", named("Menlo")),
        ("Helvetica Neue", named("Helvetica Neue")),
    ]
}

const SIZES: [f32; 8] = [11., 12., 13., 14., 16., 20., 24., 32.];

/// A tiny xorshift generator, so that a failing text can be made again from its seed.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const ENGLISH: &[&str] = &[
    "the",
    "quarterly",
    "revenue",
    "report",
    "for",
    "EMEA",
    "Office",
    "official",
    "finance",
    "flow",
    "fjord",
    "AVATAR",
    "Type",
    "To",
    "Yo",
    "We",
    "Vy",
    "Ta",
    "P.",
    "workspace",
    "table",
    "Settings",
    "Profile",
    "effect",
    "staff",
    "Wi-Fi",
    "Total",
    "Status",
    "Pending",
    "Approved",
    "Invoice",
    "Deadline",
    "Hello",
    "World",
    "quick",
    "brown",
    "fox",
    "jumps",
    "over",
    "lazy",
    "dog",
    "Kerning",
    "WAVE",
    "Tokyo",
    "Yvette",
    "Pacific",
    "Bank",
    "Holdings",
    "Motors",
];
const LATIN: &[&str] = &[
    "Fjäll",
    "naïve",
    "café",
    "résumé",
    "Zürich",
    "Ångström",
    "Łódź",
    "Kraków",
    "Dvořák",
    "Škoda",
    "Øresund",
    "façade",
    "Ærø",
    "São",
    "Paulo",
    "Ĳssel",
    "señor",
    "über",
    "Straße",
    "€",
    "£",
    "¥",
    "©",
    "°C",
    "±",
    "×",
    "÷",
];
const RUSSIAN: &[&str] = &[
    "Офис",
    "в",
    "Москве",
    "Привет",
    "мир",
    "Отчёт",
    "за",
    "квартал",
    "Таблица",
    "строка",
    "Настройки",
    "Профиль",
    "Сохранить",
    "Отмена",
    "ГОСТ",
    "Ульяновск",
    "Шёлк",
    "Щука",
    "Українська",
    "Ґанок",
    "Їжак",
    "Ђорђе",
    "Љубав",
];
const GREEK: &[&str] =
    &["Ελλάδα", "Αθήνα", "καλημέρα", "ΑΥΤΟ", "Ψυχή", "ώρα", "άνθρωπος", "Ώρα", "λόγος", "ΆΓΓΕΛΟΣ", "σοφία"];
const MARKS: &[&str] = &[".", ",", ":", "!", "?", ";", " —", "…", " – ", "/", "(", ")", "«", "»", "“", "”", "’"];

/// A text such as an interface shows: words in four scripts, numbers, prices,
/// percents, times, dates and codes. One in seventeen is a paragraph of such
/// texts of one script, of up to [`MAX_TEXT`] bytes.
fn text(rng: &mut Rng) -> String {
    if rng.below(17) > 0 {
        return short_text(rng);
    }
    let mut s = String::new();
    let mut script = Script::Common;
    let most = 64 + rng.below(MAX_TEXT - 64);
    loop {
        let more = short_text(rng);
        match Script::of_text(&more) {
            Some(Script::Common) => {}
            Some(own) if script == Script::Common || own == script => script = own,
            _ => continue,
        }
        if s.len() + more.len() + 1 > most {
            return s;
        }
        s.push_str(&more);
        s.push(' ');
    }
}

/// A text of a few words. One in sixteen is of words of three scripts, which
/// the fast path does not take, and one of characters from all the fast
/// ranges, which fonts lack, split or join more often.
fn short_text(rng: &mut Rng) -> String {
    let words = |rng: &mut Rng, list: &[&str], most: usize| {
        let mut s = String::new();
        for i in 0..1 + rng.below(most) {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(rng.pick(list));
        }
        s
    };
    match rng.below(16) {
        0 | 1 => words(rng, ENGLISH, 6) + rng.pick(&["", "", ".", ",", ":", "?", "!"]),
        2 => words(rng, LATIN, 4),
        3 => words(rng, RUSSIAN, 5),
        4 => words(rng, GREEK, 4),
        5 => format!(
            "{}{},{:03}.{:02}",
            rng.pick(&["$", "€", "£", "", "−", "-", "+"]),
            rng.below(10_000),
            rng.below(1000),
            rng.below(100)
        ),
        6 => format!("{:+}.{:02}%", rng.below(40) as i64 - 20, rng.below(100)),
        7 => {
            let seconds = if rng.below(2) == 0 { format!(":{:02}", rng.below(60)) } else { String::new() };
            format!("{}:{:02}{seconds}{}", rng.below(24), rng.below(60), rng.pick(&["", "", " AM", " PM"]))
        }
        8 => format!("{:04}-{:02}-{:02}", 1990 + rng.below(50), 1 + rng.below(12), 1 + rng.below(31)),
        9 => format!("{:02}.{:02}.{}", 1 + rng.below(31), 1 + rng.below(12), 2000 + rng.below(30)),
        10 => format!("{}{}", rng.pick(&["Row ", "#", "No. ", "v", "ID-", "S", "№ "]), rng.below(100_000)),
        11 => format!("{}.{}{}", rng.below(1000), rng.below(100), rng.pick(&["M", "K", "B", " shares", ""])),
        12 => format!("{} {}{}", rng.pick(ENGLISH), rng.below(1000), rng.pick(MARKS)),
        13 => format!("{} {} {}", rng.pick(RUSSIAN), rng.pick(GREEK), rng.pick(LATIN)),
        14 => format!("{} {}, {}", rng.pick(GREEK), rng.below(100), rng.pick(GREEK)),
        _ => {
            let fast: Vec<char> =
                (0x20..0x2213).filter_map(char::from_u32).filter(|&c| organza::font_tables::is_fast_char(c)).collect();
            (0..1 + rng.below(10)).map(|_| fast[rng.below(fast.len())]).collect()
        }
    }
}

/// A run as Core Text makes it for `text` in `font`, in a line of its own:
/// each glyph with its place and the byte its character starts at, and the width.
fn fresh_line(font: &CTFont, text: &str) -> (Vec<(u16, f32, f32, u32)>, f32) {
    let attributes = CFDictionary::pair(core_text::font_attribute(), font);
    let line = CTLine::new(&CFAttributedString::new(&CFString::from_text(text), &attributes));
    let bytes: Vec<u32> =
        text.char_indices().flat_map(|(at, c)| std::iter::repeat_n(at as u32, c.len_utf16())).collect();
    let mut glyphs = Vec::new();
    for run in line.runs() {
        assert!(run.font().is_some_and(|f| std::ptr::eq(f, font)), "{text:?} falls back");
        let n = run.len();
        if n == 0 {
            continue;
        }
        let (mut ids, mut at, mut indices) = (vec![0; n], vec![CGPoint::default(); n], vec![0; n]);
        run.read(0, &mut ids, &mut at, &mut indices);
        glyphs.extend((0..n).map(|i| (ids[i], at[i].x as f32, at[i].y as f32, bytes[indices[i] as usize])));
    }
    (glyphs, line.width() as f32)
}

/// A backend whose sizes learn from their first text on, as the tests of what the fast path gives need.
fn eager(renderer: &Renderer) -> CoreText {
    let mut t = CoreText::new(renderer);
    t.simple.learn_after = 0;
    t
}

/// The run of the fast path, if it shapes the text now. Nothing is learned.
fn fast(t: &mut CoreText, face: FontId, size: f32, text: &str) -> Option<ShapedRun> {
    let (font, attributes) = {
        let at = t.sized(face, size);
        (at.font.clone(), at.attributes.clone())
    };
    let plan = t.simple.plan(face, &font, &attributes, &t.line_text)?;
    let mut run = ShapedRun::default();
    let learned = &t.sized[&(face, size.to_bits())].learned;
    (t.simple.shape(&plan, learned, face, text, &mut run) == Fast::Shaped).then_some(run)
}

/// Asserts that `run` is the run of a fresh CTLine of `text`.
fn assert_as_core_text(t: &mut CoreText, face: FontId, size: f32, text: &str, run: &ShapedRun, what: &str) {
    let font = t.ctfont(face, size);
    let ours: Vec<_> = run.glyphs.iter().map(|g| (g.id, g.x, g.y, g.cluster)).collect();
    let (theirs, width) = fresh_line(&font, text);
    assert_eq!(ours, theirs, "{what}: {text:?}");
    assert_eq!(run.width.to_bits(), width.to_bits(), "{what}: the width of {text:?}");
    assert!(run.glyphs.iter().all(|g| g.font == face), "{what}: {text:?}");
}

/// Shapes `count` texts in every face and size, each first through the backend,
/// then by the fast path alone, and every one of them again by the fast path
/// after all the others. Returns the texts the fast path shaped, first and again.
fn shape_and_compare(count: usize, seed: u64) -> (usize, usize) {
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    let (mut first, mut again) = (0, 0);
    for (name, spec) in faces() {
        let face = t.font(&spec);
        for size in SIZES {
            let what = format!("{name} at {size}");
            let mut rng = Rng(seed ^ (face.0 as u64) << 32 ^ size.to_bits() as u64);
            let texts: Vec<String> = (0..count).map(|_| text(&mut rng)).collect();
            let (mut cold, mut warm) = (0, 0);
            for s in &texts {
                t.shape(face, size, s);
                if let Some(run) = fast(&mut t, face, size, s) {
                    assert_as_core_text(&mut t, face, size, s, &run, &what);
                    cold += 1;
                }
            }
            for s in &texts {
                if let Some(run) = fast(&mut t, face, size, s) {
                    assert_as_core_text(&mut t, face, size, s, &run, &what);
                    warm += 1;
                }
            }
            // Helvetica Neue takes no text with an 'f', SF none with Ĳ, and every face falls back for some.
            assert!(warm * 3 > count * 2, "{what}: only {warm} of {count} texts on the fast path");
            if size == 13. {
                eprintln!("{what}: {cold} of {count} texts on the fast path at once, {warm} again");
            }
            first += cold;
            again += warm;
        }
    }
    assert_eq!(t.simple.disagreed, 0, "no line disagreed with the advances learned before");
    (first, again)
}

#[test]
fn the_fast_path_gives_what_a_fresh_ct_line_gives() {
    let count: usize = std::env::var("ORGANZA_SHAPE_STRINGS").ok().and_then(|s| s.parse().ok()).unwrap_or(300);
    let (first, again) = shape_and_compare(count, 0x2545_F491_4F6C_DD1D);
    let all = count * faces().len() * SIZES.len();
    eprintln!(
        "{all} texts: {first} on the fast path at once, {again} after all the others, each as Core Text shapes it"
    );
}

/// Millions of texts: `cargo test --release -p organza-macos --lib fast_path_for_long -- --ignored`, with
/// `ORGANZA_SHAPE_STRINGS` texts in each face and size (20 000 by default).
#[test]
#[ignore = "long"]
fn the_fast_path_gives_what_a_fresh_ct_line_gives_for_long() {
    let count: usize = std::env::var("ORGANZA_SHAPE_STRINGS").ok().and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let (first, again) = shape_and_compare(count, 0x9E37_79B9_7F4A_7C15);
    let all = count * faces().len() * SIZES.len();
    eprintln!(
        "{all} texts: {first} on the fast path at once, {again} after all the others, each as Core Text shapes it"
    );
}

/// Core Text kerns no pair of a line longer than 10 240 UTF-16 units. Such a line is not learned from, so a short
/// text keeps its kerning, and is not shaped by the fast path.
#[test]
fn a_text_longer_than_core_text_kerns_takes_core_texts_path_and_teaches_nothing() {
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    let face = t.font(&FontSpec::default());
    let short = "Total 12:30, To";
    t.shape(face, 13., short);
    let long = short.repeat(1000);
    for _ in 0..2 {
        let run = t.shape(face, 13., &long);
        assert_as_core_text(&mut t, face, 13., &long, &run, "a long text");
        assert!(fast(&mut t, face, 13., &long).is_none());
    }
    let run = fast(&mut t, face, 13., short).expect("the short text is known");
    assert_as_core_text(&mut t, face, 13., short, &run, "a short text after a long one");
    assert!(t.simple.glyphs.capacity() <= MAX_TEXT && t.simple.advances.capacity() <= MAX_TEXT);
}

#[test]
fn a_face_of_one_font_file_shares_its_plan() {
    let renderer = Renderer::new().unwrap();
    let mut t = CoreText::new(&renderer);
    for weight in [400, 500, 600, 700] {
        let face = t.font(&FontSpec { weight, ..FontSpec::default() });
        t.shape(face, 13., "a");
    }
    let menlo = t.font(&FontSpec { family: Some("Menlo".into()), ..FontSpec::default() });
    t.shape(menlo, 13., "a");
    assert_eq!(t.simple.files(), 2, "SF upright and Menlo");
}

#[test]
fn a_text_the_plan_refuses_takes_core_texts_path_and_learns_nothing() {
    let renderer = Renderer::new().unwrap();
    let mut t = CoreText::new(&renderer);
    let face = t.font(&FontSpec::default());
    for text in ["Ĳssel", "a——b", "ﬁ", "Hi 👋", "مرحبا", "e\u{301}"] {
        let run = t.shape(face, 13., text);
        assert!(!run.glyphs.is_empty());
        assert!(fast(&mut t, face, 13., text).is_none(), "{text:?}");
    }
    assert_eq!(t.sized[&(face, 13f32.to_bits())].learned.len(), 0);
}

/// Core Text draws a text without ligatures, as one with letter spacing is, in a copy of the font it makes itself.
/// So the face has no fast path, and the copies do not pile up.
#[test]
fn a_face_without_ligatures_takes_core_texts_path() {
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    for family in [None, Some("Helvetica Neue")] {
        let spec = FontSpec { ligatures: false, family: family.map(Into::into), ..FontSpec::default() };
        let face = t.font(&spec);
        for i in 0..MAX_RUN_FONTS {
            let text = format!("Office {i}");
            let run = t.shape(face, 13., &text);
            assert!(run.glyphs.iter().all(|g| g.font == face), "{text:?}");
            assert_eq!(run.glyphs.len(), text.len(), "{text:?}");
            assert!(fast(&mut t, face, 13., &text).is_none(), "{text:?}");
        }
        eprintln!("{family:?}: {} fonts of runs", t.by_run_font.len());
    }
    assert_eq!(t.simple.learned, 0);
    assert!(t.by_run_font.len() <= 8, "{} copies", t.by_run_font.len());
}

/// A hidden window gives back what the sizes learned, and the next text is shaped as before.
#[test]
fn a_released_backend_learns_again() {
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    let face = t.font(&FontSpec::default());
    let text = "Total 12:30, To";
    let before = t.shape(face, 13., text);
    assert!(t.simple.learned > 0);
    t.release();
    assert_eq!((t.simple.learned, t.sized.len(), t.by_run_font.len()), (0, 0, 0));
    for _ in 0..2 {
        let run = t.shape(face, 13., text);
        assert_as_core_text(&mut t, face, 13., text, &run, "after a release");
        assert_eq!(run.width.to_bits(), before.width.to_bits());
    }
    assert!(fast(&mut t, face, 13., text).is_some());
}

/// The Latin letters of SF, and a text of `n` of them, almost each pair new.
fn latin_letters(t: &mut CoreText, face: FontId) -> Vec<char> {
    t.shape(face, 13., "a");
    let (font, attributes) = {
        let at = t.sized(face, 13.);
        (at.font.clone(), at.attributes.clone())
    };
    let plan = t.simple.plan(face, &font, &attributes, &t.line_text).expect("SF has a plan");
    plan.safe_chars().filter(|&c| Script::of(c) == Some(Script::Latin)).collect()
}

/// Asserts that the count of what is learned is what the sizes hold, and that it is bounded.
fn assert_bounded(t: &CoreText) -> usize {
    let sum: usize = t.sized.values().map(|at| at.learned.len()).sum();
    assert_eq!(t.simple.learned, sum, "the count is of what the sizes hold");
    assert!(t.sized.values().all(|at| at.learned.len() <= MAX_PER_SIZE));
    assert!(sum <= MAX_LEARNED);
    sum
}

/// Texts of random letters make a size start over in three sizes, and fill all that sizes may keep in six. Then
/// sizes used alone take the room of those not used for [`STALE`] shapes.
#[test]
fn the_learned_glyphs_and_advances_are_bounded_for_each_size_and_for_all() {
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    let face = t.font(&FontSpec::default());
    let letters = latin_letters(&mut t, face);
    let mut rng = Rng(7);
    let (mut most, mut fullest, mut started_over) = (0, 0, 0);
    for i in 0..4000 {
        let size = 10. + (i % if i < 1500 { 3 } else { 6 }) as f32;
        let text: String = (0..60).map(|_| letters[rng.below(letters.len())]).collect();
        let before = t.sized.get(&(face, size.to_bits())).map_or(0, |at| at.learned.len());
        t.shape(face, size, &text);
        started_over += (t.sized[&(face, size.to_bits())].learned.len() < before) as usize;
        most = most.max(assert_bounded(&t));
        fullest = fullest.max(t.sized.values().map(|at| at.learned.len()).max().unwrap_or(0));
    }
    eprintln!("at most {most} glyphs and advances, {fullest} in one size; {started_over} times a size started over");
    assert!(fullest > MAX_PER_SIZE * 9 / 10 && most > MAX_LEARNED * 9 / 10 && started_over > 3);
    let old: Vec<f32> = (10..16).map(|s| s as f32).collect();
    for i in 0..STALE as usize + 2000 {
        let size = 20. + (i % 3) as f32;
        let text: String = (0..60).map(|_| letters[rng.below(letters.len())]).collect();
        t.shape(face, size, &text);
        assert_bounded(&t);
    }
    let held = |t: &CoreText, size: f32| t.sized[&(face, size.to_bits())].learned.len();
    assert!(old.iter().all(|&size| held(&t, size) == 0), "the sizes not used gave up what they learned");
    assert!((20..23).all(|size| held(&t, size as f32) > 0), "the sizes in use learned");
}

/// When the sizes in use know together all they may, those that learned keep it, and the others take Core Text's
/// path, almost always without making lines to learn from: no size starts over again and again.
#[test]
fn sizes_in_use_keep_what_they_learned_when_together_they_know_too_much() {
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    let faces: Vec<FontId> =
        [300, 400, 600, 700].map(|weight| t.font(&FontSpec { weight, ..FontSpec::default() })).into();
    let letters = latin_letters(&mut t, faces[0]);
    let sizes = [11., 12., 13., 14., 16., 20.];
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let text = |rng: &mut Rng| -> String { (0..24).map(|_| letters[rng.below(letters.len())]).collect() };
    let mut full = false;
    while !full {
        let s = text(&mut rng);
        for &face in &faces {
            for size in sizes {
                t.shape(face, size, &s);
            }
        }
        full = t.simple.learned + 2 * MAX_TEXT > MAX_LEARNED;
    }
    let held = |t: &CoreText| -> Vec<usize> { t.sized.values().map(|at| at.learned.len()).collect() };
    let (lines, mut kept, mut all) = (t.simple.lines, held(&t), 0);
    for _ in 0..200 {
        let s = text(&mut rng);
        for &face in &faces {
            for size in sizes {
                t.shape(face, size, &s);
                all += 1;
            }
        }
        assert_bounded(&t);
        let now = held(&t);
        assert!(now.iter().zip(&kept).all(|(now, before)| now >= before), "a size gave up what it learned");
        kept = now;
    }
    let learning = t.simple.lines - lines;
    eprintln!("{all} texts once full: {learning} lines made to learn from");
    assert!(learning * 10 < all, "{learning} lines made to learn from for {all} texts");
}

/// A size asked for only while a text size is animated learns nothing, and costs no more than Core Text's path. A
/// size in use for [`LEARN_AFTER`] shapes learns.
#[test]
fn a_size_used_only_for_a_moment_learns_nothing() {
    let renderer = Renderer::new().unwrap();
    let mut t = CoreText::new(&renderer);
    let face = t.font(&FontSpec::default());
    let text = "Portfolio value 12,345.67 USD";
    for i in 0..300 {
        let size = 13. + i as f32 / 16.;
        let run = t.shape(face, size, text);
        assert_as_core_text(&mut t, face, size, text, &run, "an animated size");
    }
    assert_eq!(t.simple.lines, 0, "no line was made to learn from");
    assert_eq!(t.simple.learned, 0);
    for i in 0..LEARN_AFTER {
        t.shape(face, 13., &format!("{i}"));
    }
    t.shape(face, 13., text);
    let run = fast(&mut t, face, 13., text).expect("the size in use learned the text");
    assert_as_core_text(&mut t, face, 13., text, &run, "a size in use");
}

/// Every fast character packs into the key of an advance, and has the script Unicode gives it.
#[test]
fn every_fast_character_fits_the_key_and_has_its_script() {
    for c in (0..0x3000).filter_map(char::from_u32).filter(|&c| organza::font_tables::is_fast_char(c)) {
        assert!((c as u32) < u32::from(END), "{c:?}");
        let script = Script::of(c);
        if c.is_ascii() || matches!(c as u32, 0xA0..=0x24F) {
            let latin = c.is_alphabetic() && c != 'µ';
            assert_eq!(script == Some(Script::Latin), latin, "{c:?}");
        }
    }
    let cases = [
        ('A', Some(Script::Latin)),
        ('ª', Some(Script::Latin)),
        ('µ', Some(Script::Common)),
        ('×', Some(Script::Common)),
        ('Ω', Some(Script::Greek)),
        ('\u{375}', Some(Script::Greek)),
        ('\u{374}', Some(Script::Common)),
        ('\u{387}', Some(Script::Common)),
        ('\u{3E2}', None),
        ('Ж', Some(Script::Cyrillic)),
        ('\u{482}', Some(Script::Cyrillic)),
        ('«', Some(Script::Common)),
        ('€', Some(Script::Common)),
        ('№', Some(Script::Common)),
    ];
    for (c, script) in cases {
        assert_eq!(Script::of(c), script, "{c:?}");
    }
    assert_eq!(Script::of_text("12:30, «»"), Some(Script::Common));
    assert_eq!(Script::of_text("«Yes» 12"), Some(Script::Latin));
    assert_eq!(Script::of_text("Да, 12"), Some(Script::Cyrillic));
    assert_eq!(Script::of_text("Да «Yes»"), None);
    assert_eq!(Script::of_text("Ρ2’V"), None);
}

/// Core Text gives punctuation, digits and spaces the script of a letter near them, and Rockwell kerns `«Y` in a
/// Cyrillic run otherwise than in a Latin one. A text of two scripts teaches nothing, and so `«Yes»` after `Да «Yes»`
/// is as Core Text shapes it alone.
#[test]
fn the_advances_of_punctuation_are_those_of_the_script_of_its_text() {
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    let face = t.font(&FontSpec { family: Some("Rockwell".into()), ..FontSpec::default() });
    assert_eq!(t.ctfont(face, 13.).family_name().to_string(), "Rockwell", "Rockwell ships with macOS");
    for text in ["Да «Yes»", "Да «Yes»", "«Yes»", "«Yes»"] {
        let run = t.shape(face, 13., text);
        assert_as_core_text(&mut t, face, 13., text, &run, "Rockwell at 13");
    }
    assert!(fast(&mut t, face, 13., "Да «Yes»").is_none(), "a text of two scripts is not taken");
    let run = fast(&mut t, face, 13., "«Yes»").expect("a text of one script is");
    assert_as_core_text(&mut t, face, 13., "«Yes»", &run, "Rockwell at 13");
}

/// Short texts drawn from a few characters at a time, so that pairs are soon known and new texts of known pairs reach
/// the fast path the first time they are shaped. Rockwell and Tahoma kern punctuation and digits otherwise in Latin,
/// Greek and Cyrillic runs. Each text is compared with a fresh CTLine before it is shaped and after.
#[test]
fn new_texts_of_known_pairs_are_as_core_text_shapes_them() {
    const POOL: &str =
        "AVTWYLPFKJkvwyoaefiltrj.,:;-–—'’\"“”«»()[]/0123456789 АВТУГДЬЪЫЯавтугдбп ΑΤΥΡΛΔαβγό€$£%№…‹›‚„•′″";
    let pool: Vec<char> = POOL.chars().collect();
    let renderer = Renderer::new().unwrap();
    let mut t = eager(&renderer);
    let named = |family: &str, weight| FontSpec { family: Some(family.into()), weight, ..FontSpec::default() };
    let faces = [
        ("SF 400", FontSpec::default()),
        ("Rockwell 400", named("Rockwell", 400)),
        ("Rockwell 700", named("Rockwell", 700)),
        ("Tahoma 400", named("Tahoma", 400)),
    ];
    let (mut all, mut shaped) = (0, 0);
    for (name, spec) in faces {
        let face = t.font(&spec);
        for size in [9f32, 13., 22.] {
            let what = format!("{name} at {size}");
            let mut rng = Rng(0x1234_5678 ^ (face.0 as u64) << 32 ^ size.to_bits() as u64);
            for _ in 0..30 {
                let alphabet: Vec<char> = (0..3 + rng.below(8)).map(|_| pool[rng.below(pool.len())]).collect();
                for _ in 0..40 {
                    let s: String = (0..1 + rng.below(9)).map(|_| alphabet[rng.below(alphabet.len())]).collect();
                    if let Some(run) = fast(&mut t, face, size, &s) {
                        assert_as_core_text(&mut t, face, size, &s, &run, &format!("{what}, new"));
                        shaped += 1;
                    }
                    t.shape(face, size, &s);
                    if let Some(run) = fast(&mut t, face, size, &s) {
                        assert_as_core_text(&mut t, face, size, &s, &run, &format!("{what}, learned"));
                    }
                    all += 1;
                }
            }
        }
    }
    eprintln!("{all} texts: {shaped} on the fast path the first time they were shaped");
    assert!(shaped * 5 > all, "only {shaped} of {all} new texts on the fast path");
}
