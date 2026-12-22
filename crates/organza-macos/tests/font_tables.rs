//! The plans of the system's own fonts, read from their tables through Core
//! Text, against what Core Text itself does with the same text. The test that
//! a check allocates nothing counts every allocation of its thread, so it needs
//! a global allocator, which takes `unsafe`, so it is here and not in the core.

#![cfg(target_os = "macos")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Instant;

use organza::font_tables::{FontTables, SimplePlan};
use organza_macos::Retained;
use organza_macos::sys::appkit::NSFont;
use organza_macos::sys::core_foundation::{CFAttributedString, CFData, CFDictionary, CFString};
use organza_macos::sys::core_text::{self, CTFont, CTFontSymbolicTraits, CTLine};
use organza_macos::sys::geometry::CGPoint;

thread_local! {
    /// Blocks made or made larger.
    static TAKEN: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: each call goes to the system allocator unchanged. The count is a plain cell of the thread and allocates
// nothing.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = TAKEN.try_with(|c| c.set(c.get() + 1));
        // SAFETY: the caller keeps the rules of `alloc`.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = TAKEN.try_with(|c| c.set(c.get() + 1));
        // SAFETY: the caller keeps the rules of `alloc_zeroed`.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if size > layout.size() {
            let _ = TAKEN.try_with(|c| c.set(c.get() + 1));
        }
        // SAFETY: the caller keeps the rules of `realloc`.
        unsafe { System.realloc(at, layout, size) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        // SAFETY: the caller keeps the rules of `dealloc`.
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const SIZE: f64 = 13.;

/// The faces of the measurements, made as the backend makes them.
const FACES: [&str; 10] =
    ["sys400", "sys500", "sys600", "sys700", "tab400", "tab600", "ital400", "menlo", "helvneue", "helvneue700"];

fn face(kind: &str) -> Retained<CTFont> {
    // Core Text's weights for CSS 400, 500, 600 and 700.
    let weight = |css: u16| match css {
        500 => 0.23,
        600 => 0.3,
        700 => 0.4,
        _ => 0.,
    };
    match kind {
        "sys400" | "sys500" | "sys600" | "sys700" => {
            NSFont::into_ct(NSFont::system(SIZE, weight(kind[3..].parse().unwrap())))
        }
        "tab400" | "tab600" => NSFont::into_ct(NSFont::system_tabular(SIZE, weight(kind[3..].parse().unwrap()))),
        "ital400" => {
            let upright = NSFont::into_ct(NSFont::system(SIZE, 0.));
            upright.with_traits(SIZE, CTFontSymbolicTraits::Italic).expect("SF has an italic")
        }
        "menlo" => CTFont::with_name(&CFString::from_text("Menlo"), SIZE),
        "helvneue" => CTFont::with_name(&CFString::from_text("HelveticaNeue"), SIZE),
        "helvneue700" => CTFont::with_name(&CFString::from_text("HelveticaNeue-Bold"), SIZE),
        _ => unreachable!("a face of the list"),
    }
}

/// The tables of `font` that a plan reads.
struct Tables([Option<Retained<CFData>>; 8]);

const TAGS: [&[u8; 4]; 8] = [b"cmap", b"GSUB", b"GPOS", b"GDEF", b"morx", b"mort", b"kern", b"kerx"];

impl Tables {
    fn of(font: &CTFont) -> Tables {
        let tags = font.table_tags();
        Tables(TAGS.map(|tag| tags.contains(tag).then(|| font.table(*tag)).flatten()))
    }

    fn plan(&self) -> SimplePlan {
        let [cmap, gsub, gpos, gdef, morx, mort, kern, kerx] =
            self.0.each_ref().map(|t| t.as_deref().map(CFData::bytes));
        SimplePlan::new(&FontTables { cmap, gsub, gpos, gdef, morx, mort, kern, kerx })
    }
}

/// The glyphs Core Text gives `text` in `font`, or `None` when some run falls
/// back to another font.
fn core_text_glyphs(font: &CTFont, text: &str) -> Option<Vec<u16>> {
    let attributes = CFDictionary::pair(core_text::font_attribute(), font);
    let line = CTLine::new(&CFAttributedString::new(&CFString::from_text(text), &attributes));
    let mut glyphs = Vec::new();
    for run in line.runs() {
        if !run.font().is_some_and(|f| std::ptr::eq(f, font)) {
            return None;
        }
        let n = run.len();
        if n == 0 {
            continue;
        }
        let (mut ids, mut positions, mut indices) = (vec![0; n], vec![CGPoint::default(); n], vec![0; n]);
        run.read(0, &mut ids, &mut positions, &mut indices);
        glyphs.extend(ids);
    }
    Some(glyphs)
}

/// The characters the measurements found Core Text to shape other than by
/// their own glyph: SF's that it splits in two, and Helvetica Neue's 'f', which
/// morx joins with what follows.
#[test]
fn the_unsafe_characters_of_system_fonts_are_those_measured() {
    let sf = "ĲĳĿŀǅǆǇǈǉǊǋǌǲǳ";
    for kind in FACES {
        let plan = Tables::of(&face(kind)).plan();
        assert_eq!(plan.refused(), None, "{kind}");
        let found: String = plan.unsafe_chars().collect();
        let expected = match kind {
            "ital400" => "Ŀŀ",
            "menlo" => "",
            "helvneue" | "helvneue700" => "f",
            _ => sf,
        };
        eprintln!("{kind}: {} safe, unsafe {found:?}", plan.safe_chars().count());
        assert_eq!(found, expected, "{kind}");
    }
}

#[test]
fn two_em_dashes_are_a_ligature_of_sf_upright() {
    for kind in ["sys400", "sys700", "tab400"] {
        let plan = Tables::of(&face(kind)).plan();
        assert!(plan.check("a—b"), "{kind}");
        assert!(!plan.check("a——b"), "{kind}");
        assert!(!plan.check("———"), "{kind}");
        assert!(plan.check("—a—"), "{kind}");
    }
}

/// The colon between digits or capitals, in upright and italic, and the florin
/// next to a digit, in upright.
#[test]
fn the_colon_and_the_florin_of_sf_change_by_their_neighbours() {
    for kind in ["sys400", "sys600", "ital400"] {
        let font = face(kind);
        let plan = Tables::of(&font).plan();
        let changing: &[char] = if kind == "ital400" { &[':'] } else { &[':', 'ƒ'] };
        for &c in changing {
            let glyph = plan.glyph(c).expect("SF has it");
            assert!(plan.contexts().iter().any(|ctx| ctx.covers(glyph)), "{kind} {c}");
        }
        let mut glyphs = Vec::new();
        assert!(plan.glyphs("12:30", &mut glyphs));
        assert_ne!(glyphs[2], plan.glyph(':').unwrap(), "{kind}");
        assert_eq!(core_text_glyphs(&font, "12:30").as_ref(), Some(&glyphs), "{kind}");
        assert!(plan.glyphs("a:b", &mut glyphs));
        assert_eq!(glyphs[1], plan.glyph(':').unwrap(), "{kind}");
        if kind != "ital400" {
            assert!(plan.glyphs("ƒ1", &mut glyphs));
            assert_ne!(glyphs[0], plan.glyph('ƒ').unwrap(), "{kind}");
            assert_eq!(core_text_glyphs(&font, "ƒ1").as_ref(), Some(&glyphs), "{kind}");
        }
    }
}

/// A tiny xorshift generator, so that a failing string can be made again from its seed.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Short strings of the kinds the measurements took: numbers, times, prices,
/// words, and characters of every fast range next to colons, florins and dashes.
fn strings(count: usize) -> Vec<String> {
    let words = ["office", "fluffy", "Apple", "appl", "THEX", "1A2B+3C", "Łódź", "Москва", "Ωμέγα", "jK", "VzP"];
    let marks = [":", "ƒ", "—", "–", "-", "/", "€", "₪", " ", ".", "№", "™", "→", "−"];
    let fast: Vec<char> =
        (0x20..0x2213).filter_map(char::from_u32).filter(|&c| organza::font_tables::is_fast_char(c)).collect();
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    let mut out: Vec<String> =
        ["12:30", "6:34:00 am", "A:Б", "Б:A", "Ω:1", "1:Ω", "ƒ1", "1ƒ", "/ƒ/", "ƒ", "::", "1::2", "——", "—"]
            .map(String::from)
            .to_vec();
    while out.len() < count {
        let mut s = String::new();
        for _ in 0..1 + rng.below(8) {
            match rng.below(4) {
                0 => s.push_str(words[rng.below(words.len())]),
                1 => s.push_str(marks[rng.below(marks.len())]),
                2 => s.push_str(&rng.below(10_000).to_string()),
                _ => s.push(fast[rng.below(fast.len())]),
            }
        }
        out.push(s);
    }
    out
}

/// Every string the plan takes gets from it the glyphs that Core Text gives.
/// Tabular faces are left out: their digits are the backend's to learn.
#[test]
fn the_glyphs_of_the_plan_are_those_of_core_text() {
    let count: usize = std::env::var("ORGANZA_FONT_STRINGS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let strings = strings(count);
    for kind in FACES.iter().filter(|k| !k.starts_with("tab")) {
        let font = face(kind);
        let plan = Tables::of(&font).plan();
        let (mut taken, mut changed, mut glyphs) = (0, 0, Vec::new());
        for s in &strings {
            if !plan.glyphs(s, &mut glyphs) {
                continue;
            }
            let Some(expected) = core_text_glyphs(&font, s) else { panic!("{kind}: {s:?} falls back") };
            assert_eq!(glyphs, expected, "{kind}: {s:?}");
            taken += 1;
            changed += s.chars().zip(&glyphs).any(|(c, &g)| plan.glyph(c) != Some(g)) as usize;
        }
        eprintln!(
            "{kind}: {taken} of {} strings taken, {changed} with a glyph changed by its neighbours",
            strings.len()
        );
        assert!(taken > strings.len() / 5, "{kind}");
    }
}

#[test]
fn the_plan_reads_the_glyphs_that_core_text_maps() {
    for kind in FACES {
        let font = face(kind);
        let plan = Tables::of(&font).plan();
        for c in plan.safe_chars() {
            let (mut unit, mut glyph) = ([0; 2], [0; 1]);
            c.encode_utf16(&mut unit);
            assert!(font.glyphs_for(&unit[..1], &mut glyph), "{kind} {c}");
            assert_eq!(plan.glyph(c), Some(glyph[0]), "{kind} {c}");
        }
    }
}

/// Checking strings and writing their glyphs into a buffer with room takes no
/// memory, in a font with contexts and ligatures and in one without.
#[test]
fn checking_a_string_allocates_nothing() {
    let strings = strings(2000);
    for kind in ["sys400", "helvneue"] {
        let font = face(kind);
        let tables = Tables::of(&font);
        let start = Instant::now();
        let plan = tables.plan();
        let made = start.elapsed();
        let mut glyphs = Vec::with_capacity(256);
        let (before, start) = (TAKEN.get(), Instant::now());
        let mut taken = 0;
        for s in &strings {
            taken += plan.check(s) as usize;
            taken += plan.glyphs(s, &mut glyphs) as usize;
        }
        let (allocations, elapsed) = (TAKEN.get() - before, start.elapsed());
        eprintln!(
            "{kind}: plan made in {made:?}; {} checks and glyph writes in {elapsed:?}, {taken} taken",
            2 * strings.len()
        );
        assert_eq!(allocations, 0, "{kind}");
    }
}

/// The bytes of a table the font may lack.
type Bytes = Option<Vec<u8>>;

/// Changes `bytes` a little, as the core's fuzzer does.
fn mutate(bytes: &mut Vec<u8>, rng: &mut Rng) {
    if bytes.is_empty() {
        return;
    }
    let at = rng.below(bytes.len());
    match rng.below(5) {
        0 => bytes[at] = rng.below(256) as u8,
        1 => bytes[at] ^= 1 << rng.below(8),
        2 if at + 2 <= bytes.len() => {
            let value = [0, 1, 0xFFFF, rng.below(bytes.len().min(0x10000)) as u16][rng.below(4)];
            bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
        }
        3 => bytes.truncate(at),
        _ => bytes[at] = 0,
    }
}

/// The real tables of the system's fonts, each changed a little, never make a
/// plan panic. Where the cmap is not changed, a plan takes only characters the
/// font has, with the glyphs Core Text gives them; Core Text reads the font as
/// it is, so a changed cmap has nothing to be checked against.
#[test]
fn changed_system_tables_never_make_a_plan_panic() {
    let count: usize = std::env::var("ORGANZA_FONT_FUZZ").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
    let fonts: Vec<(Retained<CTFont>, Vec<Bytes>)> = ["sys400", "ital400", "menlo", "helvneue700"]
        .into_iter()
        .map(|kind| {
            let font = face(kind);
            let tables = Tables::of(&font).0.iter().map(|t| t.as_deref().map(|d| d.bytes().to_vec())).collect();
            (font, tables)
        })
        .collect();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut refused, mut slowest) = (0, std::time::Duration::ZERO);
    for _ in 0..count {
        let (font, tables) = &fonts[rng.below(fonts.len())];
        let mut tables = tables.clone();
        let present: Vec<usize> = (0..tables.len()).filter(|&i| tables[i].is_some()).collect();
        let mut cmap_changed = false;
        for _ in 0..1 + rng.below(3) {
            let pick = present[rng.below(present.len())];
            mutate(tables[pick].as_mut().unwrap(), &mut rng);
            cmap_changed |= pick == 0;
        }
        let table = |i: usize| tables[i].as_deref();
        let start = Instant::now();
        let plan = SimplePlan::new(&FontTables {
            cmap: table(0),
            gsub: table(1),
            gpos: table(2),
            gdef: table(3),
            morx: table(4),
            mort: table(5),
            kern: table(6),
            kerx: table(7),
        });
        slowest = slowest.max(start.elapsed());
        refused += plan.refused().is_some() as usize;
        if cmap_changed {
            continue;
        }
        for c in plan.safe_chars() {
            let (mut unit, mut glyph) = ([0; 2], [0; 1]);
            c.encode_utf16(&mut unit);
            font.glyphs_for(&unit[..1], &mut glyph);
            assert_eq!(plan.glyph(c), Some(glyph[0]), "{c}");
        }
    }
    eprintln!("{count} changed system fonts: {refused} refused; the slowest plan took {slowest:?}");
}
