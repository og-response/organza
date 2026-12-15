## cfpath: how few mallocs the CTLine path can make per new text (macOS, Rust 1.100.1, system font 13pt, malloc_logger, current thread only)

**Answer:** the minimum I verified is **7–9 mallocs** for a short Latin or Cyrillic text (today 15–17). For complex scripts it is **CTLine's own count + about 5–11**. With fallback fonts pre-set on their ranges, Hebrew and Georgian drop by 10–30x.

- **Identity check:** every row marked "minimal" gave the same glyph ids, x, y, clusters and width as today's `CoreText::shape`, over 5 fresh variants of each text.
- **Fresh texts:** each variant is "<base> <unique number>". Numbers are steady-state medians; spread between variants was 0–2.
- **No per-text cache in CoreText:** a CTLine on the same attributed string again, on a new attributed string with the same text, and on another string that shares its words all cost the same (7, 7, 7, 7).

### 1. Steps of today's path (config A, fresh variants)
| text (glyphs/runs) | today's shape | CFString | CFAttributedString | CTLine | GetGlyphRuns | run attrs (fallback runs) | positions | composed lookup | **minimal verified** |
|---|---|---|---|---|---|---|---|---|---|
| "Row 48213" (9/1) | 15–16 (first time 16) | 1 (0 for exact "Row 48213": tagged pointer) | 5 | 6–7 | 1 | 0 | 1 | 0 | **7** |
| "12:30" (5/1) | 25 (first time 28) | 1 (0 exact) | 5 | 16 | 1 | 0 | 1 | 0 | **17** |
| "Quarterly revenue report for EMEA" (33/1) | 17 | 1 | 5 | 8 | 1 | 0 | 1 | 0 | **9** |
| "Офис в Москве" (13/1) | 17 | 1 | 5 | 8 | 1 | 0 | 1 | 0 | **9** |
| "Hi 👋🏽 team 🎉👨‍👩‍👧" (12/4) | 112 | 1 | 5 | 88 | 1 | 5 | 5 | 0 | **95** |
| "مرحبا بالعالم" (15/5 with suffix) | 170 (first time 196) | 1 | 5 | 146 | 1 | 5 | 5 | 0 | **158**; ≈121 with fallback pre-set (section 4) |
| "नमस्ते दुनिया" (12/4) | 208 (first time 220) | 1 | 5 | 185 | 1 | 5 | 4 | 0 | **196**; ≈165 with fallback pre-set |
| "Hello 世界" (8/3) | 67 | 1 | 5 | 50 | 1 | 3 | 3 | 0 | **53** |
| "שלום עולם" | 360 | 1 | 5 | 333 | 1 | 4 | 6 | 0 | **344**; ≈39 with fallback pre-set |
| "สวัสดีชาวโลก" | 99 | | | 83 | | | | | **89** |
| "office ffi fl" | 27 | | | 18 | | | | | **19** |
| "e\u{301}te\u{301} cafe\u{301}" | 43 | | | 34 | | | | | **36** |
| "😀🇺🇦1️⃣" | 72 | | | 56 | | | | | **60** |
| "اُردُو زَبان" | 179 | | | 155 | | | | | **167** |
| "ক্ষ্ম বাংলা" | 193 | | | 170 | | | | | **176** |

First time ever in the process (font tables loading): Thai 837, Bengali 813, first CJK 1773.

### 2. Each alternative measured
**CFString**
- `CFStringCreateWithBytes`: 1 (0 for short ASCII, which becomes a tagged pointer).
- `CFStringCreateWithBytesNoCopy(kCFAllocatorNull)`: 1 (0 tagged).
- `CFStringCreateWithCharacters`: 1 (0 tagged).
- `CFStringCreateWithCharactersNoCopy(kCFAllocatorNull)`: always 1 (the object itself).
- Reused `CFMutableString` with `CFStringReplaceAll`: 0–1; with Delete + AppendCharacters: 0–1 (it grows).
- **Reused `CFStringCreateMutableWithExternalCharactersNoCopy` + `CFStringSetExternalCharactersNoCopy` on our own `Vec<u16>`: 0.**
- But `CFAttributedStringCreate` copies a mutable string (5 becomes 6). So the external string only saves anything when the attributed string does not copy it (section 3).

**Attributed string**
- New `CFAttributedStringCreate`: 5.
- Reused `CFMutableAttributedString` (BeginEditing + ReplaceString + SetAttributes + EndEditing): 2. But CTLine copies a mutable attributed string, so CTLine costs +9 (Row 6 → 15). Net worse by 4–5.
- `CTTypesetterCreateWithAttributedString` costs the same as CTLine. `CTTypesetterCreateLine` then adds 3 (Latin), 10 (Arabic), 14 (CJK), 17 (Devanagari), 19 (emoji). Always worse.

**Reading runs**
- `CTLineGetGlyphRuns`: 1, a lazily made CFArray.
- `CTRunGetGlyphCount` + `CTRunGetAttributes`: 0 on base-font runs, about 1–2 per fallback run (lazy dictionary).
- `CTRunGetGlyphs` and `CTRunGetStringIndices` into stack buffers: 0.
- `CTRunGetPositions`: 1 per run, filled lazily. `CTRunGetBaseAdvancesAndOrigins` is also 1 per run, a separate buffer.
- `CTRunGetGlyphsPtr`, `PositionsPtr` and `StringIndicesPtr` are not null for most runs. They are null for 2 of the emoji runs and 1 of the Devanagari runs, so they do not save anything.
- `CTRunGetAdvancesPtr` is always null.
- `CTRunGetAdvances`: 0 on simple runs, about 2 per text on complex ones.

**Composed-character lookup**
- `as_ns().composed_character_at` and `CFStringGetRangeOfComposedCharactersAtIndex`: 0 mallocs for every UTF-16 index of every text.

**Custom CFAllocator (bump arena via `CFAllocatorCreate`)**
- Passed explicitly to CFString and CFAttributedString: they use it (7 arena allocations, 0 mallocs). CTLine has no allocator parameter and allocates nothing through the arena. Worse, CTLine then costs +10 (Row 6 → 16, emoji 88 → 98), apparently because it copies the attributed string. Net worse.
- As the thread's default (`CFAllocatorSetDefault`): CoreText sends 10–30 CF objects per line through it. Row drops to 5 mallocs + 10 arena allocations, emoji 80 + 27, Arabic 140 + 25. Only the C++ (libc++) and Swift allocations stay on malloc.
- **Not usable:**
  - 3 arena objects outlive every line, even inside an autoreleasepool (frees = allocs − 3 for every text), so CoreText keeps them.
  - Resetting and poisoning the arena after one line crashes the next normal `shape` with SIGSEGV. Reproduced for both warm and new-font texts.
  - An arena that never resets is a leak, and a freeing CFAllocator is just malloc again.

**Where CTLine's own allocations come from (backtrace in malloc_logger)**
- "Row 48213" (10): 8 CoreText (OTL GPOS pair positioning 3, `_CTNativeGlyphStorage`, CTRun vector, TTypesetterAttrString, ranges) + 2 CF objects.
- "12:30" (22): mostly `std::vector<int>` and `std::vector<long>` inside OTL lookups for the colon/digit context.
- Arabic (201 in that run): 31 under `TBaseFont::CopyXTProperties`, 12 Swift, bidi, morx/GSUB.
- Devanagari (212): IndicShapingEngine and GDEF iteration with `std::function` heap blocks.
- None of this can be reached from outside except through fallback (section 4).

### 3. Minimal path, verified
**Own reusable NSAttributedString subclass** (one instance for the process) plus the reused external-chars CFMutableString:
- Methods: `string`, `length`, `attributesAtIndex:effectiveRange:`, `attribute:atIndex:effectiveRange:`, and `copyWithZone:` returning `CFRetain(self)`.
- CTLine calls copyWithZone (our object answers with itself), `string` and `attributesAtIndex`. Arabic also calls `attribute:atIndex:effectiveRange:`.
- It does not copy our mutable string.
- Retain counts of the subclass instance and of the external-chars string are back to their values after `CFRelease(line)`, so reusing both is safe.
- Result: string 0 + attributed string 0. CTLine costs the same as with a CFAttributedString.

```rust
// class pair on NSAttributedString, statics STR/ATTRS/LEN set per text
extern "C" fn m_string(_: P, _: P) -> P { STR.load(Relaxed) }
extern "C" fn m_length(_: P, _: P) -> usize { LEN.load(Relaxed) }
extern "C" fn m_attrs(_: P, _: P, _i: usize, r: *mut NSRange) -> P { if !r.is_null() { unsafe { *r = NSRange{loc:0,len:LEN.load(Relaxed)} } } ATTRS.load(Relaxed) }
extern "C" fn m_attr(_: P, _: P, k: P, _i: usize, r: *mut NSRange) -> P { /* same range */ unsafe { CFDictionaryGetValue(ATTRS.load(Relaxed), k) } }
extern "C" fn m_copy(this: P, _: P, _z: P) -> P { unsafe { CFRetain(this) } }
// type encodings: "@@:", "Q@:", "@@:Q^{_NSRange=QQ}", "@@:@Q^{_NSRange=QQ}", "@@:^v"
// per text: buf = utf16(text); CFStringSetExternalCharactersNoCopy(ext, buf.as_mut_ptr(), len, cap); STR=ext; LEN=len;
// line = CTLineCreateWithAttributedString(obj); read; CFRelease(line)
```

**Positions without the lazy positions buffer:**
- For runs where `CTRunGetStatus(run) & 16 == 0`, read `CTRunGetAdvances` instead (0 mallocs) and use x = running sum across runs, y = 0.
- This held in 56 of 56 runs over 27 scripts and samples. Runs with bit 16 set did not always match (5 of 10), so those keep `CTRunGetPositions`.
- Bit 16 is undocumented. The documented ones are 1, 2 and 4.
- It saves 1 malloc per simple run.

**Other avoidable mallocs in today's `shape`:**
- The output `Vec<ShapedGlyph>`: 1.
- `concrete_face` calls `postscript_name().to_string()` on every fallback run: 2 for .SFNS, 3 for .SFArabic and .AppleColorEmojiUI. The name comparison itself is 0. A map keyed by the CTFont pointer (keeping the Retained font in `faces`) before the name map removes this: about 2–3 per fallback run, about 6–8 for the emoji, Arabic and Devanagari samples.

### 4. Biggest lever for fallback scripts: pre-set the fallback font on its ranges
CoreText rebuilds the fallback font on every line for SF Hebrew and SF Georgian (`CreateFontWithVariation`, `TBaseFont::CopyXTProperties` 99, `CalculateFontMetrics` 18, Swift 45). That is why Hebrew costs 333 and Georgian 239 every time.

Setting the CTFont that CoreText chose in an earlier line as the font attribute of that script's ranges gave **identical glyphs and positions** in every case tested:

| script | CTLine before | CTLine with fallback pre-set |
|---|---|---|
| Hebrew | 333 | 28 |
| Georgian | 239 | 10 |
| Arabic | 145 | 109 |
| Devanagari | 184 | 153 |

- The rule tested was simply "characters in the script's Unicode block → fallback font".
- With the own subclass, `attributesAtIndex` can return per-range dictionaries without allocating.
- Risk: our itemization must match CoreText's choice (spaces between RTL words, digits, combining marks, ZWJ, language). It was only verified on these 4 texts × 4 variants.

### 5. Fonts per new size
- `NSFont::system` (+ `into_ct`): 7–8 below 17pt, 46 at 17.25, 21 and 28 (it seems to switch to a new font instance).
- `CTFontCreateCopyWithAttributes`: 17, or 24–25 at 17pt and above.
- `CFDictionary::pair`: 1. ascent + descent: 0.
- First `shape("x")` at a new size: 30–36 below 17pt, but **727–758 at 17.25 / 21 / 28** (new instance loads tables).
- First Arabic at a new size: 164–211 below 17pt, 560–577 at 17pt and above.
- "12:30" first time at a size: 39–41, then 25.
- So an animated size above about 17pt costs hundreds of mallocs per new size, and the `sized` map (`MAX_SIZED` 512) does not help a continuous animation.

### Files (throwaway checkout, not kept)
All under <work>/scratch/text/cfpath/repo/crates/organza-macos/tests/:
- cfpath_common.rs: FFI, malloc_logger, arena allocator.
- cfpath.rs: pipeline configurations A–I with per-step counts.
- cfpath2.rs: backtrace attribution, positions alternatives, Hebrew trace, fallback pre-set.
- cfpath3.rs: advances vs positions, arena poison/reset crash.
- cfpath4.rs: font sizes, fallback-name cost.
- cfpath5.rs: run-status bit 16 rule.
- cfpath6.rs: own NSAttributedString minimal path with identity checks.

Run with: `CARGO_TARGET_DIR=.../scratch/text/cfpath/target cargo test --offline -p organza-macos --test cfpathN -- --nocapture`.