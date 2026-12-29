//! Plans of tiny fonts made here byte by byte, one for each kind of lookup, and
//! a fuzzer that changes their bytes at random.

use super::analysis::MAX_PARTS;
use super::read::{ClassDef, Coverage, Data, GlyphSet, Glyphs, Work};
use super::{FontTables, SimplePlan, is_fast_char};

/// Big-endian bytes, with offsets to parts that are written after them. An
/// offset counts from the start of the part that holds it.
#[derive(Clone, Default)]
struct B {
    bytes: Vec<u8>,
    later: Vec<(usize, bool, B)>,
}

fn b() -> B {
    B::default()
}

impl B {
    fn u16(mut self, value: u16) -> B {
        self.bytes.extend(value.to_be_bytes());
        self
    }

    fn u32(mut self, value: u32) -> B {
        self.bytes.extend(value.to_be_bytes());
        self
    }

    fn u16s(self, values: &[u16]) -> B {
        values.iter().fold(self, |b, &v| b.u16(v))
    }

    fn tag(mut self, tag: &[u8; 4]) -> B {
        self.bytes.extend(tag);
        self
    }

    fn off16(mut self, part: B) -> B {
        self.later.push((self.bytes.len(), false, part));
        self.u16(0)
    }

    fn off32(mut self, part: B) -> B {
        self.later.push((self.bytes.len(), true, part));
        self.u32(0)
    }

    fn build(&self) -> Vec<u8> {
        let mut out = self.bytes.clone();
        for (at, wide, part) in &self.later {
            let offset = out.len();
            if *wide {
                out[*at..*at + 4].copy_from_slice(&(offset as u32).to_be_bytes());
            } else {
                out[*at..*at + 2].copy_from_slice(&(offset as u16).to_be_bytes());
            }
            out.extend(part.build());
        }
        out
    }
}

/// The characters of the test fonts. Each has the glyph 10 + its place.
const CHARS: &str = "abcfilxyz0123456789:-—ƒ ";

fn g(c: char) -> u16 {
    10 + CHARS.chars().position(|x| x == c).expect("a character of the test fonts") as u16
}

fn gs(text: &str) -> Vec<u16> {
    text.chars().map(g).collect()
}

/// A cmap of one format 4 subtable for Windows Unicode.
fn cmap(chars: &str) -> Vec<u8> {
    b().u16s(&[0, 1, 3, 1]).off32(cmap4(chars)).build()
}

/// A cmap subtable of format 4, a segment per character.
fn cmap4(chars: &str) -> B {
    let mut chars: Vec<char> = chars.chars().collect();
    chars.sort_unstable();
    let codes: Vec<u16> = chars.iter().map(|&c| c as u16).chain([0xFFFF]).collect();
    let deltas: Vec<u16> = chars.iter().map(|&c| g(c).wrapping_sub(c as u16)).chain([1]).collect();
    let n = codes.len() as u16;
    b().u16s(&[4, 0, 0, 2 * n, 0, 0, 0]).u16s(&codes).u16(0).u16s(&codes).u16s(&deltas).u16s(&vec![0; n as usize])
}

fn coverage(glyphs: &[u16]) -> B {
    let mut sorted = glyphs.to_vec();
    sorted.sort_unstable();
    b().u16(1).u16(sorted.len() as u16).u16s(&sorted)
}

fn lookup(kind: u16, flag: u16, subtables: Vec<B>) -> B {
    subtables.into_iter().fold(b().u16s(&[kind, flag]).u16(0), |b, s| b.off16(s)).count_subtables()
}

impl B {
    /// Writes the number of subtables of a lookup that `lookup` made.
    fn count_subtables(mut self) -> B {
        let n = self.later.len() as u16;
        self.bytes[4..6].copy_from_slice(&n.to_be_bytes());
        self
    }
}

/// A GSUB or GPOS table with the given scripts, each with a default language
/// system of the given features and required feature.
fn layout_with(scripts: &[(&[u8; 4], &[u16], u16)], features: &[(&[u8; 4], &[u16])], lookups: Vec<B>) -> Vec<u8> {
    let script_list = scripts.iter().fold(b().u16(scripts.len() as u16), |list, &(tag, indices, required)| {
        let langsys = b().u16(0).u16(required).u16(indices.len() as u16).u16s(indices);
        list.tag(tag).off16(b().off16(langsys).u16(0))
    });
    let feature_list = features.iter().fold(b().u16(features.len() as u16), |list, &(tag, indices)| {
        list.tag(tag).off16(b().u16(0).u16(indices.len() as u16).u16s(indices))
    });
    let lookup_list = lookups.into_iter().fold(b().u16(0), |list, l| list.off16(l));
    let mut lookup_list = lookup_list;
    let n = lookup_list.later.len() as u16;
    lookup_list.bytes[0..2].copy_from_slice(&n.to_be_bytes());
    b().u16s(&[1, 0]).off16(script_list).off16(feature_list).off16(lookup_list).build()
}

/// A GSUB or GPOS table whose one script, DFLT, has every feature.
fn layout(features: &[(&[u8; 4], &[u16])], lookups: Vec<B>) -> Vec<u8> {
    let all: Vec<u16> = (0..features.len() as u16).collect();
    layout_with(&[(b"DFLT", &all, 0xFFFF)], features, lookups)
}

fn single(from: &[u16], to: &[u16]) -> B {
    b().u16(2).off16(coverage(from)).u16(to.len() as u16).u16s(to)
}

/// A chained context subtable of format 3 with one record of lookup `nested` at the first input.
fn chain3(backtrack: &[&[u16]], input: &[&[u16]], lookahead: &[&[u16]], nested: &[u16]) -> B {
    let mut t = b().u16(3).u16(backtrack.len() as u16);
    for glyphs in backtrack {
        t = t.off16(coverage(glyphs));
    }
    t = t.u16(input.len() as u16);
    for glyphs in input {
        t = t.off16(coverage(glyphs));
    }
    t = t.u16(lookahead.len() as u16);
    for glyphs in lookahead {
        t = t.off16(coverage(glyphs));
    }
    t = t.u16(nested.len() as u16);
    nested.iter().fold(t, |t, &n| t.u16s(&[0, n]))
}

/// A ligature subtable: each ligature is its glyphs and the glyph they become.
fn ligatures(list: &[(&[u16], u16)]) -> B {
    let mut firsts: Vec<u16> = list.iter().map(|l| l.0[0]).collect();
    firsts.sort_unstable();
    firsts.dedup();
    let mut t = b().u16(1).off16(coverage(&firsts)).u16(firsts.len() as u16);
    for first in firsts {
        let these: Vec<_> = list.iter().filter(|l| l.0[0] == first).collect();
        let mut set = b().u16(these.len() as u16);
        for (glyphs, ligature) in these {
            set = set.off16(b().u16(*ligature).u16(glyphs.len() as u16).u16s(&glyphs[1..]));
        }
        t = t.off16(set);
    }
    t
}

/// A test font: its characters and its tables.
#[derive(Clone, Default)]
struct Font {
    cmap: Vec<u8>,
    gsub: Option<Vec<u8>>,
    gpos: Option<Vec<u8>>,
    gdef: Option<Vec<u8>>,
    morx: Option<Vec<u8>>,
    kern: Option<Vec<u8>>,
    kerx: Option<Vec<u8>>,
}

fn font() -> Font {
    Font { cmap: cmap(CHARS), ..Font::default() }
}

impl Font {
    fn gsub(self, table: Vec<u8>) -> Font {
        Font { gsub: Some(table), ..self }
    }

    fn plan(&self) -> SimplePlan {
        SimplePlan::new(&FontTables {
            cmap: Some(&self.cmap),
            gsub: self.gsub.as_deref(),
            gpos: self.gpos.as_deref(),
            gdef: self.gdef.as_deref(),
            morx: self.morx.as_deref(),
            mort: None,
            kern: self.kern.as_deref(),
            kerx: self.kerx.as_deref(),
        })
    }
}

fn unsafe_chars(plan: &SimplePlan) -> String {
    assert_eq!(plan.refused(), None);
    plan.unsafe_chars().collect()
}

fn glyphs(plan: &SimplePlan, text: &str) -> Option<Vec<u16>> {
    let mut out = Vec::new();
    plan.glyphs(text, &mut out).then_some(out)
}

#[test]
fn the_fast_characters_are_the_measured_set() {
    let count = (0..=0x10FFFF).filter_map(char::from_u32).filter(|&c| is_fast_char(c)).count();
    assert_eq!(count, 1030);
    for c in ['a', 'é', 'Ж', 'Ω', '—', '€', '№', '™', '→', '−'] {
        assert!(is_fast_char(c), "{c}");
    }
    for c in ['\u{AD}', '\u{483}', '\u{300}', '\n', '中', '😀', '\u{2028}'] {
        assert!(!is_fast_char(c), "{c:?}");
    }
}

#[test]
fn a_font_without_layout_tables_takes_every_character_it_has() {
    let plan = font().plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert_eq!(plan.safe_chars().count(), CHARS.chars().count());
    assert_eq!(plan.glyph('a'), Some(g('a')));
    assert!(plan.check("abc 123"));
    assert!(plan.check(""));
    assert!(!plan.check("abé"), "a character the font lacks");
    assert!(!plan.check("a\nb"), "a character outside the set");
    assert_eq!(glyphs(&plan, "ab"), Some(gs("ab")));
}

#[test]
fn a_font_without_a_cmap_takes_nothing() {
    let plan = SimplePlan::new(&FontTables::default());
    assert_eq!(plan.refused().map(|r| r.table), Some("cmap"));
    assert!(!plan.check("a"));
    assert!(plan.check(""));
}

#[test]
fn a_font_with_mort_takes_nothing() {
    let cmap = cmap(CHARS);
    let plan = SimplePlan::new(&FontTables { cmap: Some(&cmap), mort: Some(&[0; 8]), ..FontTables::default() });
    assert_eq!(plan.refused().map(|r| r.table), Some("mort"));
    assert_eq!(plan.safe_chars().count(), 0);
}

#[test]
fn a_symbol_cmap_takes_nothing() {
    let table = b().u16s(&[0, 1, 3, 0]).off32(b().u16s(&[6, 0, 0, 0x20, 1, 5])).build();
    let plan = SimplePlan::new(&FontTables { cmap: Some(&table), ..FontTables::default() });
    assert!(plan.refused().is_some());
}

#[test]
fn subtables_of_cmap_that_disagree_leave_the_character_out() {
    // Format 6 for Unicode 2.0 maps 'a' and 'b' (U+61, U+62) to 10 and 99, format 4 to 10 and 11.
    let six = b().u16s(&[6, 0, 0, 0x61, 2, 10, 99]);
    let table = b().u16s(&[0, 2, 0, 3]).off32(six).u16s(&[3, 1]).off32(cmap4("ab")).build();
    let plan = SimplePlan::new(&FontTables { cmap: Some(&table), ..FontTables::default() });
    assert_eq!(plan.glyph('a'), Some(10));
    assert_eq!(plan.glyph('b'), None);
}

#[test]
fn a_cmap_of_format_12_is_read() {
    let groups = b().u16s(&[12, 0]).u32(0).u32(0).u32(2).u32(0x61).u32(0x63).u32(40).u32(0x416).u32(0x416).u32(50);
    let table = b().u16s(&[0, 1, 3, 10]).off32(groups).build();
    let plan = SimplePlan::new(&FontTables { cmap: Some(&table), ..FontTables::default() });
    assert_eq!(
        [plan.glyph('a'), plan.glyph('c'), plan.glyph('d'), plan.glyph('Ж')],
        [Some(40), Some(42), None, Some(50)]
    );
}

#[test]
fn a_single_substitution_on_by_default_is_applied() {
    let by_delta = b().u16(1).off16(coverage(&[g('a')])).u16(100);
    let by_list = single(&[g('b')], &[200]);
    let plan = font()
        .gsub(layout(&[(b"calt", &[0, 1])], vec![lookup(1, 0, vec![by_delta]), lookup(1, 0, vec![by_list])]))
        .plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert_eq!(glyphs(&plan, "abc"), Some(vec![g('a') + 100, 200, g('c')]));
    assert_eq!(plan.contexts().len(), 2);
}

#[test]
fn a_substitution_of_a_feature_asked_for_is_not_applied() {
    let plan = font()
        .gsub(layout(&[(b"smcp", &[0]), (b"ss01", &[0])], vec![lookup(1, 0, vec![single(&[g('a')], &[200])])]))
        .plan();
    assert_eq!(glyphs(&plan, "a"), Some(gs("a")));
    assert!(plan.contexts().is_empty());
}

#[test]
fn the_required_feature_is_applied_whatever_its_tag() {
    let table =
        layout_with(&[(b"DFLT", &[], 0)], &[(b"smcp", &[0])], vec![lookup(1, 0, vec![single(&[g('a')], &[200])])]);
    let plan = font().gsub(table).plan();
    assert_eq!(glyphs(&plan, "a"), Some(vec![200]));
}

#[test]
fn a_feature_that_may_be_on_makes_its_glyphs_unsafe() {
    let table = layout(&[(b"abcd", &[0])], vec![lookup(1, 0, vec![single(&[g('a')], &[200])])]);
    assert_eq!(unsafe_chars(&font().gsub(table).plan()), "a");
    let private = layout(&[(b"ABCD", &[0])], vec![lookup(1, 0, vec![single(&[g('a')], &[200])])]);
    assert_eq!(unsafe_chars(&font().gsub(private).plan()), "");
}

#[test]
fn a_lookup_that_only_some_scripts_apply_makes_its_glyphs_unsafe() {
    let table = layout_with(
        &[(b"DFLT", &[0], 0xFFFF), (b"latn", &[0], 0xFFFF), (b"cyrl", &[], 0xFFFF)],
        &[(b"calt", &[0])],
        vec![lookup(1, 0, vec![single(&[g('a')], &[200])])],
    );
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "a");
    assert!(plan.contexts().is_empty());
}

#[test]
fn multiple_alternate_and_reverse_substitutions_make_their_glyphs_unsafe() {
    let multiple = b().u16(1).off16(coverage(&[g('a')])).u16(1).off16(b().u16s(&[2, 1, 2]));
    let alternate = b().u16(1).off16(coverage(&[g('b')])).u16(1).off16(b().u16s(&[2, 1, 2]));
    let reverse = b().u16(1).off16(coverage(&[g('c'), 999])).u16s(&[0, 0, 2, 1, 2]);
    let table = layout(
        &[(b"ccmp", &[0, 1, 2])],
        vec![lookup(2, 0, vec![multiple]), lookup(3, 0, vec![alternate]), lookup(8, 0, vec![reverse])],
    );
    assert_eq!(unsafe_chars(&font().gsub(table).plan()), "abc");
}

#[test]
fn a_ligature_of_fast_characters_is_a_sequence_to_reject() {
    let table = layout(
        &[(b"liga", &[0])],
        vec![lookup(4, 0, vec![ligatures(&[(&gs("fi"), 300), (&gs("ffi"), 301), (&gs("——"), 302)])])],
    );
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert_eq!(plan.ligatures().len(), 3);
    for (text, takes) in
        [("fi", false), ("afib", false), ("f i", true), ("if", true), ("f", true), ("—", true), ("a——", false)]
    {
        assert_eq!(plan.check(text), takes, "{text:?}");
        assert_eq!(glyphs(&plan, text).is_some(), takes, "{text:?}");
    }
}

#[test]
fn a_ligature_of_a_glyph_no_character_has_is_ignored() {
    let table = layout(&[(b"liga", &[0])], vec![lookup(4, 0, vec![ligatures(&[(&[g('f'), 999], 300)])])]);
    let plan = font().gsub(table).plan();
    assert!(plan.ligatures().is_empty());
    assert!(plan.check("ff"));
}

#[test]
fn a_ligature_of_one_glyph_makes_it_unsafe() {
    let table = layout(&[(b"liga", &[0])], vec![lookup(4, 0, vec![ligatures(&[(&[g('f')], 300)])])]);
    assert_eq!(unsafe_chars(&font().gsub(table).plan()), "f");
}

#[test]
fn a_lookup_that_skips_base_glyphs_makes_its_glyphs_unsafe() {
    // With no GDEF a shaper takes every glyph of these characters for a base glyph.
    let table = layout(&[(b"liga", &[0])], vec![lookup(4, 0x2, vec![ligatures(&[(&gs("fi"), 300)])])]);
    assert_eq!(unsafe_chars(&font().gsub(table).plan()), "f");
}

#[test]
fn a_mark_of_gdef_is_unsafe_and_skipping_marks_changes_nothing_else() {
    let gdef = b().u16s(&[1, 0]).off16(b().u16s(&[2, 1, g('z'), g('z'), 3])).u16s(&[0, 0, 0]).build();
    let table = layout(&[(b"liga", &[0])], vec![lookup(4, 0x8, vec![ligatures(&[(&gs("fi"), 300)])])]);
    let plan = Font { gdef: Some(gdef), ..font().gsub(table) }.plan();
    assert_eq!(unsafe_chars(&plan), "z");
    assert!(!plan.check("fi"));
}

/// The colon of SF: changed between two digits.
fn colon_between_digits() -> Vec<u8> {
    let digits = gs("0123456789");
    layout(
        &[(b"calt", &[1])],
        vec![
            lookup(1, 0, vec![single(&[g(':')], &[500])]),
            lookup(6, 0, vec![chain3(&[&digits], &[&[g(':')]], &[&digits], &[0])]),
        ],
    )
}

#[test]
fn a_chained_context_of_one_glyph_each_side_is_applied() {
    let plan = font().gsub(colon_between_digits()).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert_eq!(plan.contexts().len(), 1);
    assert_eq!(plan.contexts()[0].lookup(), 1);
    assert!(plan.contexts()[0].covers(g(':')));
    assert_eq!(glyphs(&plan, "12:30"), Some(vec![g('1'), g('2'), 500, g('3'), g('0')]));
    for text in ["a:3", "1:a", ":3", "1:", ":"] {
        assert_eq!(glyphs(&plan, text), Some(gs(text)), "{text:?}");
    }
    assert_eq!(glyphs(&plan, "1:2:3"), Some(vec![g('1'), 500, g('2'), 500, g('3')]));
}

#[test]
fn a_chained_context_by_classes_is_applied() {
    // Class 1: digits; class 2: the colon. Rule set 2 (the colon): a digit before and after.
    let mut digits = gs("0123456789");
    digits.sort_unstable();
    let classes = b().u16s(&[2, 2, digits[0], digits[9], 1, g(':'), g(':'), 2]);
    let rule = b().u16s(&[1, 1, 1, 1, 1, 1, 0, 0]);
    let subtable = b()
        .u16(2)
        .off16(coverage(&[g(':')]))
        .off16(classes.clone())
        .off16(classes.clone())
        .off16(classes)
        .u16(3)
        .u16s(&[0, 0])
        .off16(b().u16(1).off16(rule));
    let table =
        layout(&[(b"calt", &[1])], vec![lookup(1, 0, vec![single(&[g(':')], &[500])]), lookup(6, 0, vec![subtable])]);
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert_eq!(glyphs(&plan, "1:2"), Some(vec![g('1'), 500, g('2')]));
    assert_eq!(glyphs(&plan, "a:2"), Some(gs("a:2")));
}

#[test]
fn a_context_by_glyphs_with_no_neighbours_is_applied() {
    // Context format 1: the input "x" alone, then lookup 0 on it.
    let rule = b().u16s(&[1, 1, 0, 0]);
    let subtable = b().u16(1).off16(coverage(&[g('x')])).u16(1).off16(b().u16(1).off16(rule));
    let table =
        layout(&[(b"calt", &[1])], vec![lookup(1, 0, vec![single(&[g('x')], &[600])]), lookup(5, 0, vec![subtable])]);
    let plan = font().gsub(table).plan();
    assert_eq!(glyphs(&plan, "axb"), Some(vec![g('a'), 600, g('b')]));
}

#[test]
fn a_longer_context_is_a_sequence_to_reject() {
    let digits = gs("0123456789");
    let table = layout(
        &[(b"calt", &[1])],
        vec![
            lookup(1, 0, vec![single(&[g(':')], &[500])]),
            lookup(6, 0, vec![chain3(&[&gs("ab")], &[&[g(':')]], &[&digits, &digits], &[0])]),
        ],
    );
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "");
    for (text, takes) in [("a:12", false), ("xb:00c", false), ("a:1", true), ("a:1b", true), (":12", true), (":", true)]
    {
        assert_eq!(plan.check(text), takes, "{text:?}");
        assert_eq!(glyphs(&plan, text).is_some(), takes, "{text:?}");
    }
}

#[test]
fn a_context_that_no_string_can_match_is_ignored() {
    let table = layout(
        &[(b"calt", &[1])],
        vec![
            lookup(1, 0, vec![single(&[g(':')], &[500])]),
            lookup(6, 0, vec![chain3(&[], &[&[g(':')]], &[&[900], &[901]], &[0])]),
        ],
    );
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert!(plan.contexts().is_empty());
}

#[test]
fn a_context_whose_nested_lookup_is_not_single_is_a_sequence_to_reject() {
    let multiple = b().u16(1).off16(coverage(&[g(':')])).u16(1).off16(b().u16s(&[2, 1, 2]));
    let table = layout(
        &[(b"calt", &[1])],
        vec![lookup(2, 0, vec![multiple]), lookup(6, 0, vec![chain3(&[&gs("1")], &[&[g(':')]], &[], &[0])])],
    );
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert!(!plan.check("1:") && plan.check("a:") && plan.check(":1"));
}

#[test]
fn a_context_of_some_scripts_rejects_the_sequences_it_matches_and_a_mark_it_waits_for_nothing() {
    // The first rule changes 'i' before a mark that no character has, the second before a dash.
    let table = |lookahead: &[u16]| {
        layout_with(
            &[(b"DFLT", &[], 0xFFFF), (b"latn", &[0], 0xFFFF)],
            &[(b"ccmp", &[0])],
            vec![
                lookup(6, 0, vec![chain3(&[], &[&[g('i')]], &[lookahead], &[1])]),
                lookup(1, 0, vec![single(&[g('i')], &[200])]),
            ],
        )
    };
    let plan = font().gsub(table(&[900])).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert!(plan.ligatures().is_empty());
    let plan = font().gsub(table(&[g('-'), 900])).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert!(plan.check("fix i") && !plan.check("fi-x"));
}

#[test]
fn sequences_that_take_too_much_room_make_the_glyph_they_start_at_unsafe() {
    let all: Vec<u16> = gs(CHARS);
    let rules = (0..MAX_PARTS / all.len() + 1).map(|_| chain3(&[&all], &[&[g('x')]], &[&gs("ab")], &[0])).collect();
    let multiple = b().u16(1).off16(coverage(&[g('x')])).u16(1).off16(b().u16s(&[2, 1, 2]));
    let table = layout(&[(b"calt", &[1])], vec![lookup(2, 0, vec![multiple]), lookup(6, 0, rules)]);
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "x");
    assert!(plan.ligatures().iter().flat_map(|l| l.parts()).map(<[u16]>::len).sum::<usize>() <= MAX_PARTS);
}

#[test]
fn a_context_sees_the_glyph_before_as_this_lookup_changed_it() {
    // 'a' after '1' becomes 600, and 'a' after 600 becomes 600 too, so a run of
    // a's after a 1 all change. The second rule is dead until the first gives 600.
    let table = layout(
        &[(b"calt", &[1])],
        vec![
            lookup(1, 0, vec![single(&[g('a')], &[600])]),
            lookup(
                6,
                0,
                vec![chain3(&[&gs("1")], &[&[g('a')]], &[], &[0]), chain3(&[&[600]], &[&[g('a')]], &[], &[0])],
            ),
        ],
    );
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert_eq!(glyphs(&plan, "1aaa"), Some(vec![g('1'), 600, 600, 600]));
    assert_eq!(glyphs(&plan, "baa"), Some(gs("baa")));
}

#[test]
fn lookups_apply_in_the_order_of_the_list() {
    // Lookup 0 turns 'a' into 'b's glyph; lookup 1 changes 'b' after '1'; lookup 2
    // joins 'b' and 'c', which "ac" forms too once 'a' has changed.
    let table = layout(
        &[(b"calt", &[0, 2]), (b"liga", &[3])],
        vec![
            lookup(1, 0, vec![single(&[g('a')], &[g('b')])]),
            lookup(1, 0, vec![single(&[g('b')], &[700])]),
            lookup(6, 0, vec![chain3(&[&gs("1")], &[&[g('b')]], &[], &[1])]),
            lookup(4, 0, vec![ligatures(&[(&gs("bc"), 800)])]),
        ],
    );
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "");
    assert_eq!(glyphs(&plan, "1a"), Some(vec![g('1'), 700]));
    assert_eq!(glyphs(&plan, "xa"), Some(vec![g('x'), g('b')]));
    assert!(!plan.check("ac"));
    assert!(!plan.check("bc"));
    assert!(plan.check("ca"));
}

#[test]
fn a_change_into_a_glyph_that_is_then_unsafe_makes_its_source_unsafe() {
    // 'a' becomes 600 before digits, and a later multiple substitution takes 600.
    let multiple = b().u16(1).off16(coverage(&[600])).u16(1).off16(b().u16s(&[2, 1, 2]));
    let table = layout(
        &[(b"calt", &[1, 2])],
        vec![
            lookup(1, 0, vec![single(&[g('a')], &[600])]),
            lookup(6, 0, vec![chain3(&[], &[&[g('a')]], &[&gs("1")], &[0])]),
            lookup(2, 0, vec![multiple]),
        ],
    );
    assert_eq!(unsafe_chars(&font().gsub(table).plan()), "a");
}

#[test]
fn a_change_into_a_glyph_that_is_already_unsafe_makes_its_source_unsafe() {
    // Lookup 0 splits 'b', so 'b' is unsafe. Lookup 1 turns 'a' into b's glyph, and
    // lookup 2 then splits it again, or joins it with 'c'.
    let multiple = || b().u16(1).off16(coverage(&[g('b')])).u16(1).off16(b().u16s(&[2, 1, 2]));
    let a_into_b = || lookup(1, 0, vec![single(&[g('a')], &[g('b')])]);
    let split = layout(
        &[(b"ccmp", &[0]), (b"calt", &[1, 2])],
        vec![lookup(2, 0, vec![multiple()]), a_into_b(), lookup(2, 0, vec![multiple()])],
    );
    let plan = font().gsub(split).plan();
    assert_eq!(unsafe_chars(&plan), "ab");
    assert!(!plan.check("a"));
    let joined = layout(
        &[(b"ccmp", &[0]), (b"calt", &[1]), (b"liga", &[2])],
        vec![lookup(2, 0, vec![multiple()]), a_into_b(), lookup(4, 0, vec![ligatures(&[(&gs("bc"), 800)])])],
    );
    let plan = font().gsub(joined).plan();
    assert_eq!(unsafe_chars(&plan), "ab");
    assert!(!plan.check("ac"));
    // One lookup turns 'a' into 'b' and 'b' into the unsafe 'c': refusing 'b'
    // refuses 'a' with it.
    let chained = layout(
        &[(b"ccmp", &[0]), (b"calt", &[1])],
        vec![
            lookup(2, 0, vec![b().u16(1).off16(coverage(&[g('c')])).u16(1).off16(b().u16s(&[2, 1, 2]))]),
            lookup(1, 0, vec![single(&gs("ab"), &gs("bc"))]),
        ],
    );
    assert_eq!(unsafe_chars(&font().gsub(chained).plan()), "abc");
}

#[test]
fn an_extension_lookup_is_read_as_the_lookup_it_holds() {
    let extension = b().u16(1).u16(1).off32(single(&[g('a')], &[200]));
    let plan = font().gsub(layout(&[(b"ccmp", &[0])], vec![lookup(7, 0, vec![extension])])).plan();
    assert_eq!(glyphs(&plan, "a"), Some(vec![200]));
}

#[test]
fn a_feature_variation_makes_its_lookups_unsafe() {
    let mut table = layout(&[(b"rvrn", &[0])], vec![lookup(1, 0, vec![single(&[g('a')], &[200])])]);
    // Version 1.1, with feature variations after the table: one record, whose
    // substitution gives feature 0 the same lookup.
    table[3] = 1;
    let variations_at = table.len() + 4;
    table.splice(10..10, (variations_at as u32).to_be_bytes());
    for i in [4, 6, 8] {
        let offset = u16::from_be_bytes([table[i], table[i + 1]]) + 4;
        table[i..i + 2].copy_from_slice(&offset.to_be_bytes());
    }
    let substitution = b().u16s(&[1, 0, 1, 0]).off32(b().u16s(&[0, 1, 0]));
    table.extend(b().u16s(&[1, 0]).u32(1).u32(0).off32(substitution).build());
    let plan = font().gsub(table).plan();
    assert_eq!(unsafe_chars(&plan), "a");
}

#[test]
fn many_changes_of_feature_variations_are_read_in_a_moment() {
    // A language system of 65,535 features that are all feature 0, which latn,
    // cyrl and grek fall back to, and one record of 65,535 changes to feature 1.
    let n = u16::MAX;
    let langsys = b().u16(0).u16(0xFFFF).u16(n).u16s(&vec![0; n as usize]);
    let scripts = b().u16(1).tag(b"DFLT").off16(b().off16(langsys).u16(0));
    let features = b().u16(1).tag(b"kern").off16(b().u16(0).u16(0));
    let substitution = (0..n).fold(b().u16s(&[1, 0]).u16(n), |s, _| s.u16(1).u32(0));
    let variations = b().u16s(&[1, 0]).u32(1).u32(0).off32(substitution);
    let table = b().u16s(&[1, 1]).off16(scripts).off16(features).off16(b().u16(0)).off32(variations).build();
    let start = std::time::Instant::now();
    let plan = font().gsub(table).plan();
    assert_eq!(plan.refused(), None);
    assert!(start.elapsed() < std::time::Duration::from_secs(2), "read in {:?}", start.elapsed());
}

fn gpos_font(lookups: Vec<B>) -> Font {
    Font { gpos: Some(layout(&[(b"kern", &(0..lookups.len() as u16).collect::<Vec<_>>())], lookups)), ..font() }
}

#[test]
fn kerning_of_the_first_advance_is_taken() {
    // XAdvance, and XAdvance with its device table.
    let pairs = |first| b().u16(1).off16(coverage(&gs("ab"))).u16(first).u16(0).u16(0);
    let plan = gpos_font(vec![lookup(2, 0x8, vec![pairs(0x4), pairs(0x44)])]).plan();
    assert_eq!(unsafe_chars(&plan), "");
}

#[test]
fn positioning_other_than_kerning_makes_its_first_glyphs_unsafe() {
    let pairs = |first, second| b().u16(1).off16(coverage(&gs("ab"))).u16(first).u16(second).u16(0);
    let moves = b().u16(1).off16(coverage(&gs("c"))).u16(0x1).u16(10);
    let cursive = b().u16(1).off16(coverage(&gs("f"))).u16(0);
    let plan = gpos_font(vec![
        lookup(2, 0, vec![pairs(0x4, 0x4)]),
        lookup(2, 0, vec![pairs(0x1, 0), b().u16(1).off16(coverage(&gs("x"))).u16(0x4).u16(0).u16(0)]),
        lookup(1, 0, vec![moves]),
        lookup(3, 0, vec![cursive]),
        lookup(8, 0, vec![chain3(&[], &[&gs("i")], &[], &[])]),
    ])
    .plan();
    assert_eq!(unsafe_chars(&plan), "abcfix");
}

#[test]
fn positioning_features_asked_for_are_ignored() {
    let moves = b().u16(1).off16(coverage(&gs("c"))).u16(0x1).u16(10);
    let table = layout(&[(b"ss09", &[0]), (b"kern", &[])], vec![lookup(1, 0, vec![moves])]);
    assert_eq!(unsafe_chars(&Font { gpos: Some(table), ..font() }.plan()), "");
}

/// A morx table of one chain whose default flags are 1, with `subtables` as
/// (coverage, feature flags, body).
fn morx(subtables: Vec<(u32, u32, B)>) -> Vec<u8> {
    let bodies: Vec<Vec<u8>> = subtables.iter().map(|s| s.2.build()).collect();
    let mut chain = b().u32(1).u32(0).u32(0).u32(subtables.len() as u32);
    for ((coverage, flags, _), body) in subtables.iter().zip(&bodies) {
        chain = chain.u32(12 + body.len() as u32).u32(*coverage).u32(*flags);
        chain.bytes.extend(body);
    }
    let length = chain.bytes.len() as u32;
    chain.bytes[4..8].copy_from_slice(&length.to_be_bytes());
    b().u16s(&[2, 0]).u32(1).build().into_iter().chain(chain.build()).collect()
}

/// A class lookup of format 2: (first, last, class).
fn classes(segments: &[(u16, u16, u16)]) -> B {
    let n = segments.len() as u16 + 1;
    let t = b().u16s(&[2, 6, n, 0, 0, 0]);
    segments.iter().fold(t, |t, &(first, last, class)| t.u16s(&[last, first, class])).u16s(&[0xFFFF, 0xFFFF, 0])
}

/// A ligature machine of six classes for "fi": 'f' is class 4 and 'i' class 5.
fn fi_machine() -> B {
    let states = b().u16s(&[0, 0, 0, 0, 1, 0]).u16s(&[0, 0, 0, 0, 1, 0]).u16s(&[0, 0, 0, 0, 1, 2]);
    // No step; set a component and go to state 2; set a component and join.
    let entries = b().u16s(&[0, 0, 0]).u16s(&[2, 0x8000, 0]).u16s(&[0, 0xA000, 0]);
    let class_table = classes(&[(g('f'), g('f'), 4), (g('i'), g('i'), 5)]);
    b().u32(6).off32(class_table).off32(states).off32(entries).u32(0).u32(0).u32(0)
}

#[test]
fn a_morx_ligature_makes_the_fewest_glyphs_unsafe() {
    let plan = Font { morx: Some(morx(vec![(2, 1, fi_machine())])), ..font() }.plan();
    assert_eq!(unsafe_chars(&plan), "f");
}

#[test]
fn a_morx_subtable_that_is_off_or_vertical_is_ignored() {
    let off = (2, 2, fi_machine());
    let vertical = (0x8000_0002, 1, fi_machine());
    let plan = Font { morx: Some(morx(vec![off, vertical])), ..font() }.plan();
    assert_eq!(unsafe_chars(&plan), "");
}

#[test]
fn a_morx_noncontextual_change_makes_its_glyphs_unsafe() {
    let swap = classes(&[(g('a'), g('a'), 900), (g('b'), g('b'), g('b'))]);
    let plan = Font { morx: Some(morx(vec![(4, 1, swap)])), ..font() }.plan();
    assert_eq!(unsafe_chars(&plan), "a");
}

#[test]
fn a_morx_machine_that_acts_at_the_start_of_every_text_takes_nothing() {
    // Rearrangement: from the start, the end of the text rearranges.
    let states = b().u16s(&[1, 0, 0, 0]).u16s(&[1, 0, 0, 0]);
    let entries = b().u16s(&[0, 0]).u16s(&[0, 0x1]);
    let machine = b().u32(4).off32(classes(&[])).off32(states).off32(entries);
    let plan = Font { morx: Some(morx(vec![(0, 1, machine)])), ..font() }.plan();
    assert_eq!(plan.safe_chars().count(), 0);
}

#[test]
fn with_morx_the_substitutions_of_gsub_are_not_followed() {
    let plan = Font { morx: Some(morx(vec![])), ..font().gsub(colon_between_digits()) }.plan();
    assert!(plan.contexts().is_empty());
    assert!(!plan.check("1:2") && plan.check("a:2") && plan.check("1:a"));
}

#[test]
fn kerning_tables_of_pairs_are_taken_and_others_refused() {
    let ot = |coverage: u16| b().u16s(&[0, 1, 0, 14, coverage, 0, 0, 0, 0]).build();
    let kerx = |coverage: u32| b().u16s(&[2, 0]).u32(1).u32(12).u32(coverage).u32(0).build();
    for (kern, kerx, takes) in [
        (Some(ot(0x0001)), None, true),
        (Some(ot(0x0201)), None, true),
        (Some(ot(0x0000)), None, true),
        (Some(ot(0x0101)), None, false),
        (Some(ot(0x0005)), None, false),
        (None, Some(kerx(0)), true),
        (None, Some(kerx(6)), true),
        (None, Some(kerx(0x8000_0001)), true),
        (None, Some(kerx(4)), false),
        (None, Some(kerx(0x4000_0000)), false),
    ] {
        let plan = Font { kern, kerx, ..font() }.plan();
        assert_eq!(plan.refused().is_none(), takes, "{:?}", plan.refused());
        assert_eq!(plan.check("ab"), takes);
    }
}

#[test]
fn many_records_on_one_large_part_run_out_of_work() {
    // 20,000 lookups that are one lookup of 2000 rules, which no string matches
    // and which each must be read to know it.
    let rule = b().u16s(&[0, 1, 1, 999, 0]);
    let set = (0..2000).fold(b().u16(2000), |s, _| s.off16(rule.clone()));
    let one = lookup(6, 0, vec![b().u16(1).off16(coverage(&[g('a')])).u16(1).off16(set)]).build();
    let n = 20_000u16;
    let mut lookups = b().u16(n).u16s(&vec![2 + 2 * n; n as usize]);
    lookups.bytes.extend(one);
    let indices: Vec<u16> = (0..n).collect();
    let scripts = b().u16(1).tag(b"DFLT").off16(b().off16(b().u16s(&[0, 0xFFFF, 1, 0])).u16(0));
    let features = b().u16(1).tag(b"calt").off16(b().u16(0).u16(n).u16s(&indices));
    let table = b().u16s(&[1, 0]).off16(scripts).off16(features).off16(lookups).build();
    let start = std::time::Instant::now();
    let plan = font().gsub(table).plan();
    assert_eq!(plan.refused().map(|r| r.reason), Some("the tables take too long to read"));
    assert_eq!(plan.safe_chars().count(), 0);
    eprintln!("ran out of work in {:?}", start.elapsed());
}

#[test]
fn many_rules_on_many_first_glyphs_run_out_of_work() {
    // About a thousand characters, each its own glyph, and a chained context by
    // classes whose one class takes them all: 32,000 rules that are one rule.
    let groups = [(0x20, 0x7E, 1), (0xA0, 0x24F, 100), (0x370, 0x4FF, 600)];
    let subtable = groups.iter().fold(b().u16s(&[12, 0]).u32(16 + 12 * 3).u32(0).u32(3), |s, &(first, last, glyph)| {
        s.u32(first).u32(last).u32(glyph)
    });
    let cmap = b().u16s(&[0, 1, 3, 10]).off32(subtable).build();
    let n = 32_000u16;
    // Two glyphs before, so that the plan refuses the rule.
    let set = b().u16(n).u16s(&vec![2 + 2 * n; n as usize]).u16s(&[2, 0, 0, 1, 0, 0]);
    let chain = b().u16(2).off16(b().u16s(&[2, 1, 0, 0xFFFF, 0])).u16s(&[0, 0, 0]).u16(1).off16(set);
    let gsub = layout(&[(b"calt", &[0])], vec![lookup(6, 0, vec![chain])]);
    let plan = SimplePlan::new(&FontTables { cmap: Some(&cmap), gsub: Some(&gsub), ..FontTables::default() });
    assert_eq!(plan.refused().map(|r| r.reason), Some("the tables take too long to read"));
}

#[test]
fn many_cmap_records_on_one_subtable_run_out_of_work() {
    let n = u16::MAX;
    let subtable_at = 4 + 8 * n as u32;
    let mut cmap = (0..n).fold(b().u16(0).u16(n), |t, _| t.u16s(&[3, 1]).u32(subtable_at)).build();
    cmap.extend(b().u16s(&[0, 262, 0]).build());
    cmap.extend((0..=255u8).map(|c| c.wrapping_add(3)));
    let plan = SimplePlan::new(&FontTables { cmap: Some(&cmap), ..FontTables::default() });
    assert_eq!(plan.refused().map(|r| r.reason), Some("the tables take too long to read"));
}

#[test]
fn glyph_sets_and_tables_read_as_written() {
    let mut glyphs = Glyphs::default();
    for glyph in [0, 63, 64, 65, 1000, 65535] {
        assert!(glyphs.insert(glyph));
    }
    assert!(!glyphs.insert(64));
    assert_eq!(glyphs.range(63, 1000).collect::<Vec<_>>(), [63, 64, 65, 1000]);
    assert_eq!(glyphs.range(64, 64).collect::<Vec<_>>(), [64]);
    assert_eq!(glyphs.range(66, 999).count(), 0);
    assert_eq!(glyphs.range(1000, 63).count(), 0);
    assert_eq!(glyphs.iter().count(), 6);

    let set = GlyphSet::new(vec![(10, 12), (5, 5), (11, 20)], false);
    assert!(set.contains(5) && set.contains(20) && !set.contains(6) && !set.contains(21));
    let outside = GlyphSet::new(vec![(10, 12)], true);
    assert!(outside.contains(9) && !outside.contains(11));

    let work = Work::new(1000);
    let ranges = b().u16s(&[2, 2, 20, 22, 0, 10, 11, 3]).build();
    let coverage = Coverage::read(Data::new(&ranges), &work).unwrap();
    assert_eq!(
        [coverage.index(10), coverage.index(11), coverage.index(21), coverage.index(12)],
        [Some(3), Some(4), Some(1), None]
    );
    let overlapping = b().u16s(&[2, 2, 20, 22, 0, 21, 25, 3]).build();
    assert!(Coverage::read(Data::new(&overlapping), &work).is_err());

    let classes = b().u16s(&[1, 5, 3, 1, 0, 2]).build();
    let classes = ClassDef::read(Data::new(&classes), &work).unwrap();
    assert_eq!(
        [classes.class(4), classes.class(5), classes.class(6), classes.class(7), classes.class(8)],
        [0, 1, 0, 2, 0]
    );
    let (zero, two) = (classes.set(0, &work).unwrap(), classes.set(2, &work).unwrap());
    assert!(zero.contains(6) && !zero.contains(5) && two.contains(7));
    assert!(work.left() < 1000);
}

/// A font with a table of each kind and lookups of each type, for the fuzzer to change.
fn rich_fonts() -> Vec<Font> {
    let digits = gs("0123456789");
    let multiple = b().u16(1).off16(coverage(&[g('b')])).u16(1).off16(b().u16s(&[2, 1, 2]));
    let rule = b().u16s(&[1, 1, 1, 1, 1, 1, 0, 0]);
    let class_table = b().u16s(&[2, 2, digits[0], digits[9], 1, g(':'), g(':'), 2]);
    let by_class = b()
        .u16(2)
        .off16(coverage(&[g(':')]))
        .off16(class_table.clone())
        .off16(class_table.clone())
        .off16(class_table)
        .u16(3)
        .u16s(&[0, 0])
        .off16(b().u16(1).off16(rule));
    let by_glyph =
        b().u16(1).off16(coverage(&[g('x')])).u16(1).off16(b().u16(1).off16(b().u16s(&[2, 1, g('y'), 0, 0])));
    let gsub = layout_with(
        &[(b"DFLT", &[0, 1], 0xFFFF), (b"latn", &[0, 1, 2], 0xFFFF)],
        &[(b"calt", &[1, 2, 3, 6]), (b"liga", &[4]), (b"abcd", &[5])],
        vec![
            lookup(1, 0, vec![single(&[g(':')], &[500])]),
            lookup(6, 0, vec![chain3(&[&digits], &[&[g(':')]], &[&digits], &[0])]),
            lookup(6, 0, vec![by_class]),
            lookup(5, 0, vec![by_glyph]),
            lookup(4, 0, vec![ligatures(&[(&gs("fi"), 300), (&gs("——"), 302)])]),
            lookup(2, 0, vec![multiple]),
            lookup(7, 0, vec![b().u16(1).u16(1).off32(single(&[g('z')], &[201]))]),
        ],
    );
    let pairs = b().u16(1).off16(coverage(&gs("ab"))).u16(0x4).u16(0).u16(0);
    let gpos = layout(
        &[(b"kern", &[0, 1])],
        vec![lookup(2, 0x8, vec![pairs]), lookup(1, 0, vec![b().u16(1).off16(coverage(&gs("c"))).u16(1).u16(10)])],
    );
    let gdef = b().u16s(&[1, 0]).off16(b().u16s(&[2, 1, g('z'), g('z'), 3])).u16s(&[0, 0, 0]).build();
    let kern = b().u16s(&[0, 1, 0, 14, 1, 0, 0, 0, 0]).build();
    let opentype = Font { gsub: Some(gsub), gpos: Some(gpos), gdef: Some(gdef), kern: Some(kern), ..font() };
    let swap = classes(&[(g('a'), g('a'), 900)]);
    let apple = Font {
        morx: Some(morx(vec![(2, 1, fi_machine()), (4, 1, swap)])),
        kerx: Some(b().u16s(&[2, 0]).u32(1).u32(12).u32(0).u32(0).build()),
        ..font()
    };
    vec![opentype, apple]
}

/// The tables a font has.
fn tables_mut(font: &mut Font) -> Vec<&mut Vec<u8>> {
    let all = [
        Some(&mut font.cmap),
        font.gsub.as_mut(),
        font.gpos.as_mut(),
        font.gdef.as_mut(),
        font.morx.as_mut(),
        font.kern.as_mut(),
        font.kerx.as_mut(),
    ];
    all.into_iter().flatten().collect()
}

/// Tiny xorshift, so that a failing input can be made again from its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Changes `bytes` a little: a byte, a number that may be an offset or a count,
/// a cut, or a copy of one part over another.
fn mutate(bytes: &mut Vec<u8>, rng: &mut Rng) {
    if bytes.is_empty() {
        bytes.push(rng.next() as u8);
        return;
    }
    let at = rng.below(bytes.len());
    match rng.below(6) {
        0 => bytes[at] = rng.next() as u8,
        1 => bytes[at] ^= 1 << rng.below(8),
        2 => {
            let value = match rng.below(3) {
                0 => rng.below(bytes.len() + 8) as u16,
                1 => [0, 1, 2, 0xFFFF, 0x7FFF, 0x8000][rng.below(6)],
                _ => rng.next() as u16,
            };
            if at + 2 <= bytes.len() {
                bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
            }
        }
        3 => bytes.truncate(at),
        4 => {
            let (from, len) = (rng.below(bytes.len()), rng.below(16));
            let part: Vec<u8> = bytes.iter().skip(from).take(len).copied().collect();
            for (i, byte) in part.into_iter().enumerate() {
                if let Some(b) = bytes.get_mut(at + i) {
                    *b = byte;
                }
            }
        }
        _ => {
            let extra: Vec<u8> = (0..rng.below(8)).map(|_| rng.next() as u8).collect();
            bytes.splice(at..at, extra);
        }
    }
}

/// Runs `count` changed fonts through a plan and its checks. Nothing may panic,
/// and a plan may only ever take characters the font maps.
fn fuzz(count: usize, seed: u64) {
    let fonts = rich_fonts();
    let mut rng = Rng(seed);
    let texts = ["12:30", "fi", "abc", "x:y", "——", "zab", ""];
    let mut out = Vec::new();
    let (mut refused, mut taken) = (0, 0);
    let mut reasons = std::collections::BTreeMap::new();
    for _ in 0..count {
        let mut font = fonts[rng.below(fonts.len())].clone();
        // Mostly one change, in a layout table picked by its size, so that most
        // fonts stay readable enough to reach the lookups. A changed cmap
        // mostly just stops being read, so it is changed less often.
        for _ in 0..[1, 1, 1, 2, 3][rng.below(5)] {
            let mut tables = tables_mut(&mut font);
            let cmap = tables.remove(0);
            if rng.below(10) == 0 {
                mutate(cmap, &mut rng);
                continue;
            }
            let mut at = rng.below(tables.iter().map(|t| t.len()).sum());
            for table in tables {
                if at < table.len() {
                    mutate(table, &mut rng);
                    break;
                }
                at -= table.len();
            }
        }
        let plan = font.plan();
        if let Some(why) = plan.refused() {
            *reasons.entry(why.to_string()).or_insert(0) += 1;
            refused += 1;
            assert_eq!(plan.safe_chars().count(), 0);
        }
        for c in plan.safe_chars() {
            assert!(plan.glyph(c).is_some_and(|g| g != 0));
        }
        for text in texts {
            let takes = plan.glyphs(text, &mut out);
            assert_eq!(takes, plan.check(text));
            if takes {
                taken += 1;
                assert_eq!(out.len(), text.chars().count());
            }
        }
    }
    eprintln!("{count} changed fonts: {refused} refused, {taken} texts taken");
    for (why, n) in reasons {
        eprintln!("  {n:8} {why}");
    }
}

#[test]
fn changed_bytes_never_make_a_plan_panic() {
    let count = std::env::var("ORGANZA_FONT_FUZZ").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    fuzz(count, 0x9E37_79B9_7F4A_7C15);
}

/// Millions of changed fonts: `cargo test --release -p organza fuzz_for_long -- --ignored`.
#[test]
#[ignore = "long"]
fn fuzz_for_long() {
    let count = std::env::var("ORGANZA_FONT_FUZZ").ok().and_then(|s| s.parse().ok()).unwrap_or(2_000_000);
    fuzz(count, 0x2545_F491_4F6C_DD1D);
}

#[test]
fn every_cut_of_every_table_is_read_without_panic() {
    for font in rich_fonts() {
        for table in 0..tables_mut(&mut font.clone()).len() {
            let full = tables_mut(&mut font.clone())[table].clone();
            for len in 0..full.len() {
                let mut cut = font.clone();
                *tables_mut(&mut cut)[table] = full[..len].to_vec();
                let plan = cut.plan();
                assert!(plan.safe_chars().all(|c| CHARS.contains(c)));
            }
        }
    }
}
