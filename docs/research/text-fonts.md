FONTS: can Organza shape "simple" text itself, with zero allocations once warm, and match CTLine exactly?

Answer: yes. The design below gives CTLine's glyph ids, f32 x of every glyph, y (always 0) and f32 line width.
- **f32 test:** about 14.9M strings were compared against a fresh CTLine, across 10 faces × 8 sizes, on a synthetic corpus and a real-text corpus. There were 0 mismatches.
- **f64 test:** the results are also bit-exact in f64 for SF (every weight, tabular, italic) and Menlo.
- **Helvetica Neue exception:** x is f64-exact, but the f64 line width is 1–2 ulp off in about 10–15% of lines that carry AAT kerning. After the f32 cast it always matched.
- **The plain pairwise model is not enough.** Three CoreText quirks have to go into the cache key or the learning step (classes F1–F3 below). Advances must be learned from CTLine's own CTRunGetAdvances, not from CTFontGetAdvancesForGlyphs or GPOS.

Probe code is in <work>/scratch/text/fonts/repo/crates/organza-macos/tests/ (throwaway checkout):
- fp/ot.rs: GSUB/GPOS parser, `analyse`, `Ctx1`
- fp/aat.rs: morx/kern/kerx parser, `unsafe_classes`
- fp_final.rs: the full model and validation
- fp_malloc.rs, fp_cold.rs, fp_ctx.rs, fp_adv*.rs, fp_width.rs

## 1. Tables (CTFontCopyAvailableTables)

**SF (.SFNS-Regular / Medium / Semibold / Bold / RegularItalic), upem 2048**
- Tables: GDEF, GPOS, GSUB, HVAR, MERG, MVAR, OS/2, STAT, avar, cmap, fvar, glyf, gvar, head, hhea, hmtx, loca, maxp, meta, name, post, trak.
- No morx, kern or kerx.
- Variation axes: wght is 510 for weight 500, 590 for 600, 700 for 700, unset for 400. opsz is 17 at sizes 11–13, then 20 @20 and 32 @32. Italic @32 reports no variation.
- Tabular faces: same tables, plus feature setting type 6 / selector 0, which shapes as `tnum`.

**GSUB, script/feature layout**
- The DFLT, latn, cyrl and grek scripts carry 40+ features.

Default-relevant features:
- ccmp: lookups 0 (multiple), 1 (chain), 3 (multiple), 4 (ligature), 5 (multiple)
- calt: lookups 23 (colon), 24, 26 (ƒ), 65
- liga: lookups 62 (em-dash: "——"→1408, "———"→1409), 63 and 64 (cap + enclosing-glyph ligatures; their components are unreachable from text)
- rlig: lookup 42 (unreachable)
- locl: language systems only (BGR, SRB, AZE, TRK, CAT, …)
- tnum: lookup 28
- No clig, rclt or rvrn; no FeatureVariations.

**GPOS**
- Only `kern` (lookups 3 and 4) and `ss09`.
- kern is PairPos only, 9+9 subtables, format 1 and 2.
- valueFormat1 = 0x44 (XAdvance + variation device), valueFormat2 = 0, LookupFlag = IgnoreMarks.
- GDEF has no mark-class glyphs.
- No mark, mkmk, curs or dist.

**Menlo-Regular, upem 2048**
- Tables: OS/2, cmap, cvt, feat, fpgm, glyf, hdmx, head, hhea, hmtx, loca, maxp, meta, morx, name, post, prep.
- No kerning.
- morx has 4 ligature subtables. fi/fl is off by default; the others are inert for text without combining marks.

**HelveticaNeue, upem 1000**
- Tables: as Menlo, plus kern (OT format 0, pairs) and fond.
- morx default-on ligature subtables: fi, fl, ffi, ffl.
- HelveticaNeue-Bold also has kerx v3 format 0 and xref.

## 2. What CTLine does (pairwise model vs CTLine, 200k strings per face/size, 16M total)

**Naive model, exact match rate after f32 (rest of the strings fell back to another font)**

| Face | Exact after f32 | Fell back |
|---|---|---|
| SF 400–700, sizes 11–32 | 90.06–90.18% | ~7% |
| SF tabular | 42.4–42.9% | |
| SF italic | 91.7–91.8% | |
| Menlo | 99.96–99.98% | |
| Helvetica Neue / Bold | 92.5–92.8% | |

**Glyph and glyph-count mismatch classes**

- **G1. SF calt colon.**
  - ':' becomes 1449→1778 upright, 1303→1305 italic.
  - It fires when the previous and next glyph are both in {Latin, Cyrillic, Greek caps, digits}; italic also counts €₩₪₨₾ as digits.
  - All rules look one glyph back and one ahead (format 2 class chain, nested single substitution).
  - About 15,030 per 200k strings (7.5%). Examples: "12:30", "6:34:00 am", "VzP:6s", "jK:UL".
- **G2. SF calt ƒ.** 710→1259 before or after a digit, '/' or one other unreachable class (format 3, contexts one glyph long).
- **G3. SF ccmp decomposition, 1 char → 2 glyphs.**
  - Upright: Ĳ ĳ Ŀ ŀ ǅ ǆ Ǉ ǈ ǉ Ǌ ǋ ǌ ǲ ǳ (also U+FB01 ﬁ). Italic: Ŀ ŀ.
- **G4. SF liga em dash.** "——" collapses to one glyph.
  - ccmp lookup 1 (i/j before combining marks) never fires without marks.
- **G5. Tabular digits.** 0–9 go through tnum (1308→1323, …), context-free.
- **G6. Soft hyphen.** In Menlo and Helvetica Neue, U+00AD becomes glyph 0xFFFF or is dropped.
- **G7. Helvetica Neue ligatures.** fi, fl, ffi, ffl (morx, on by default).
- **G8. Font fallback.** SF lacks 221 of 1030 "fast" characters (many Latin Ext-B, archaic Greek, historic Cyrillic, some punctuation); italic lacks 257.

**Things CTLine does not do on these fonts**
- No fi/fl ligature in SF; no case forms by default.
- No mark positioning; y is always 0.
- No contextual or chained kerning.
- tracking (trak) and optical size are already inside CTLine's advances.

**Kerned ASCII pairs out of 9025**

| Face | Sizes 11–16 | Sizes 20/24 | Size 32 |
|---|---|---|---|
| SF 400 | 1240 | 1422 | 940 |
| SF 500–700 | 1474 | 1941 | 1565 |
| Menlo | 0 | 0 | 0 |

**Float mismatch classes (only at the 1e-9..5e-7 pt level, visible in f32 for a few strings)**

- **F1. Substitution mode.**
  - Affects SF non-400 weights and tabular at sizes 20/24, and other SF at 24.
  - If any GSUB substitution happens anywhere in the line (tnum digit, colon or ƒ alternate, em-dash ligature), every advance in the line shifts slightly.
  - Example, sys600@20, advance of Ł: "Łódź" gives 10.958846872672439, "Łódź 12:30" gives 10.95884710084647.
  - Before the fix, tab600@20 had 763 f32 mismatches per 86k strings. Fix: add a mode bit (line has a substitution) to the key.
- **F2. Same glyph, different advance per character (deterministic).**
  - sys400@24: µ U+00B5 and μ U+03BC are both glyph 942, but advance 14.035871744155884 vs 14.035872459411621.
  - Ð U+00D0 and Đ U+0110 are both glyph 70: 17.139211893081665 vs 17.139212608337402.
  - Fix: put the characters in the key.
- **F3. Cold first use.**
  - The first CTLine using a kerning pair returns a slightly different value than all later calls.
  - Seen at sys500, sys600 and tab600 at 20/24: 101–223 of 9025 ASCII pairs differ in f64, 0–5 in f32. Example: "74" at sys600@24 gives 12.314337252464611 the first time, 12.314337274117861 after.
  - Later calls are stable (0 changes after 100k further lines). Fix: when learning, shape twice and harvest the second result.
- **F4. Helvetica Neue width.**
  - x positions are f64-exact. Width does not equal x_last + adv_last in f64 for about 45% of lines that contain a kerned pair; it is off by 1–2 ulp.
  - I tried 20 summation orders (reverse, lanes, pairwise, units×scale, FMA, nominal+kern); none reproduces it.
  - f32 width matched in 100% of lines.

## 3. Rule (cheap, derived from the tables)

**Built once per font file at font load**
1. Reachable glyphs R = cmap of the fast-character set:
   - U+0020–007E, 00A0–024F except 00AD
   - 0370–03FF, 0400–0482, 048A–04FF
   - 2010–2027, 2030–205E, 20A0–20C0
   - 2116, 2122, 2190–2193, 2212
2. Walk the lookups of {ccmp, rlig, calt, liga, clig, rclt, rvrn} for DFLT/latn/cyrl/grek. locl is excluded because Organza sets no language (see caveats).
   - Single substitution: handled by learning the glyph from a one-character CTLine (covers tnum).
   - Multiple, alternate, reverse-chain, or ligature with lookup flags: unsafe if the coverage includes any glyph in R.
   - Ligature with flag 0: becomes a "sequence check" if every component is in R, else it is ignored.
   - Chain/context lookups whose contexts are one glyph each and whose nested lookups are single substitutions: become a `Ctx1` evaluator (colon, ƒ, i/j). Any other context lookup: its coverage is unsafe.
3. GPOS must be PairPos only, with valueFormat2 = 0, valueFormat1 limited to XAdvance plus device, and no reachable marks. SF passes.
4. AAT fonts (morx): for each enabled subtable, find the smallest class that, once removed, leaves no reachable state-table action for glyphs in R. Noncontextual subtables mark changed glyphs unsafe.
   - Result: Menlo has no unsafe characters; Helvetica Neue and Bold have 'f'.

**Per-string check (no allocation)**
- Every character is in the fast set, maps to a glyph, and is not unsafe.
- No ligature sequence (for SF, "——") is present.
- `Ctx1` substitutions are applied, with contexts evaluated on cmap glyphs.

**Unsafe characters found**

| Face | Unsafe characters |
|---|---|
| SF upright, all weights and tabular | Ĳ ĳ Ŀ ŀ ǅ ǆ Ǉ ǈ ǉ Ǌ ǋ ǌ ǲ ǳ, plus "——" |
| SF italic | Ŀ ŀ |
| Menlo | none |
| Helvetica Neue | f |

The colon, ƒ, i and j stay on the fast path through `Ctx1`.

**Coverage**

| Corpus | Face | Strings that pass |
|---|---|---|
| Real text¹ | SF (all) and Menlo | 100% |
| Real text¹ | Helvetica Neue | 89.0–89.3% (strings with 'f' fail) |
| Synthetic² | SF upright | 91.3–91.5% (~7% fail on fallback characters) |
| Synthetic² | SF italic | 91.7–91.8% |
| Synthetic² | Menlo | 93.3–93.5% |
| Synthetic² | Helvetica Neue | 83.0–83.5% |

¹ Real text: /usr/share/dict words, prices, ±%, volumes, hh:mm:ss times, organza-perf company names.
² Synthetic: words, numbers, prices, dates, times, punctuation, random Latin/Cyrillic/Greek characters.

**Result with the rule (100k measured strings per face/size per corpus, after 50k warm-up)**
- f32: exact for every string whose pairs were known, all 80 configurations.
- f64: exact for SF and Menlo. Helvetica Neue width only, real corpus: 78,323–84,649 of ~89k exact.
- Pairs already known after warm-up: 100% for real text, 92–95% for synthetic.

## 4. Learning and allocations

**Learning sources**
- **CTFontGetAdvancesForGlyphs** does not equal CTLine at SF 20/24:
  - Differences up to 1.43e-6 pt; 103–171 of about 730 glyphs differ even in f32.
  - CTLine's advances look rounded through f32 there (for example 31.56499671936035, where the API gives 31.564998149871826).
  - It is exact at the other sizes.
- **GPOS** values carry variation deltas, and CoreText's internal precision (F1–F3) cannot be reproduced from them. Do not read advances from GPOS.
- **CTLine is the source.** Use CTRunGetAdvances of a CTLine; it equals x[i+1]−x[i] as summed, in 100% of 43,856 checked strings. One- or two-character probes also work.

**Malloc counts (malloc_logger, 28-character string)**

| Call | Mallocs | Time |
|---|---|---|
| CTFontGetGlyphsForCharacters | 0, cold and warm | 136–473 ns |
| CTFontGetAdvancesForGlyphs, first call per font | 16 sys400, 3 sys500, 38 Menlo, 40 Helvetica Neue | |
| CTFontGetAdvancesForGlyphs, after that | 0 | 49 ns (1769 ns at sys500, a variable instance that is not cached) |
| CTLine path, first call (CFString + CFAttributedString + CTLine + reads) | 1371 sys400, 751 sys500, 58 tab400, 122 Menlo, 132 Helvetica Neue | 7.6–8.1 µs SF, 1.3–1.5 µs Menlo/Helvetica |
| Warm CTLine("Hello") | 20 | |
| Model fast path (hash lookups + f64 sum into reserved Vecs) | 0 | ~195 ns with std SipHash HashMap; FastMap will be faster |

ShapedRun currently returns a new `Vec<ShapedGlyph>`, which is 1 malloc per shape. Zero needs the caller's buffer to be reused.

## 5. Float exactness
- Summing the harvested per-glyph advances in f64, in order from 0, reproduces CTLine's x bit for bit in f64 on every font. Width matches too, except Helvetica Neue (F4).
- Summing in f32 is wrong: 13–736 of ~43k Helvetica strings match, 297–24,863 for SF.
- Integer units × scale is wrong for variable SF: it matches 8–58 of ~44k at sizes 20/24.

## Recommended design (per (font, size))

```rust
// Built once per font file (no per-size work): fast-char bitset minus unsafe chars,
// ligature sequences, Ctx1 rules (prev/next class sets -> single subst).
// Per (font, size):
glyph: FastMap<u16 /*char*/, u16>,  // learned from a one-char CTLine (includes tnum)
adv:   FastMap<(u16 c, u16 g, u16 c_next, u16 g_next, bool mode), f64>, // next = 0xFFFF at line end
// shape_fast(text) -> Option<run>:
//   for each char: not allowed => None
//   g[i] = glyph[c]; apply Ctx1 on cmap glyphs (colon, ƒ); a ligature sequence => None
//   mode = any(g[i] != cmap[c_i])        // F1
//   x = 0f64; for i: out.x[i] = x as f32; x += adv[(c_i,g_i,c_i+1,g_i+1,mode)]?  // missing => None
//   width = x as f32; y = 0; cluster = byte offset of c_i (1 char = 1 glyph)
// On None: today's CTLine path; if the text is allowed and only pairs were missing,
// make the CTLine a second time (F3) and harvest every
// (c_i,g_i,c_i+1,g_i+1,mode) -> CTRunGetAdvances[i]; check the run font == requested font.
```

**Cache sizes**
- After about 150k mixed strings: ~29k keys for SF, ~37k tabular, ~35k Menlo, ~36k Helvetica Neue. Most of this is random synthetic characters.
- Steady-state real text needs far fewer; I did not measure that separately.
- A compact alternative: one advance per (c, g, mode), plus keys only for pairs the GPOS PairPos coverage says are kerned. I did not test it.

## Caveats
- **locl:** treated as inactive because Organza sets no kCTLanguageAttributeName. No locl glyph appeared in 16M strings on this machine. A Serbian or Bulgarian system locale was not tested. Cheap guard: at font load, confirm a one-character CTLine of a locl-covered character (б, д) returns the cmap glyph.
- **Lookup order:** the `Ctx1` contexts are evaluated on cmap glyphs, which is right for SF because lookups 23 and 26 run before tnum lookup 28. A general implementation must respect lookup order.
- **Evidence for F1–F3:** these CoreText behaviours were found empirically. The key and the double shaping cover them in every configuration tested (sizes 11–32, the 10 faces above). Other sizes, weights, or macOS versions should be re-validated with tests/fp_final.rs (env V2=1 N=… WARM=… KINDS=… SIZES=…).