REPORT (agent core): Organza's own Rust allocations for new texts, and how to get them to zero once warm

Setup and housekeeping
- Checkout: scratch/text/core/repo (detached at own-text d9c43cc). Target dir: scratch/text/core/target. Raw data is in scratch/text/core/out (st*/d4-* are allocation stacks, miss-*.txt are logs of shape-cache misses).
- One slip: my first `git -C organza worktree add` used a relative path, so the worktree landed inside organza/scratch/text/core/repo. I removed it at once with `git worktree remove` and deleted the empty folders. `git status` in organza is clean and the own-mac-stack branch was not touched.
- How I measured:
  (a) a probe allocator in organza-perf. It counts Rust allocations on the main thread per frame and walks frame pointers to find each site, symbolised with atos. Scenarios ran headless, 270 or 1230 frames each.
  (b) a test with a counting allocator and FakeText: crates/organza-macos/tests/text_alloc.rs, same pattern as layout_memory.rs, split by phase.
  These counts are Rust allocations only. CoreText's own mallocs (15–42 per text) are on top.

Backends
- `--headless --auto` on macOS uses organza_desktop::Headless, which shapes with cosmic-text.
- `--headless --metal` (with or without `--gpu`) uses organza_macos::Headless, which shapes with CoreText.
- Both run on the asleep display. All numbers below are CoreText (`--metal`) unless marked.

== 1. Sites: what is allocated per new text (CoreText path)

A. Shape-cache miss (ShapeCache::shape_in, text.rs:548-558): 3 Rust allocations per new text.
  - glyph Vec in the backend: coretext.rs:362 `Vec::with_capacity(text.len())` (FakeText makes 2, because collect grows the Vec).
  - `Rc::new(ShapedRun)`: text.rs:548.
  - cache key `text.into()` Box<str>: text.rs:550.
  - The hash map does not grow once warm (0 measured). Bucket::Many only on a 64-bit hash collision.
  - collect() frees the evicted run, its glyphs and its key: 3 frees per evicted entry.

B. set_text (tree.rs:1619, `t.text = text.into()`): 1 Box<str> on every set_text whose text changed, even when the shape cache hits. This is the largest Organza site in the workspace: 191–198 per frame.

C. set_text_color (tree.rs ~1640): `Rc::new((*t.style).clone())` every time the colour changes. 25–28 per frame in the workspace.

D. Mounting a text element (VirtualList rows):
  - Box<TextNode> (tree.rs:943): 1 per text.
  - `text: t.into()`: String to Box<str>. This only shrinks, so it does not count as a new block.
  - `t.lines` Vec, first push (layout.rs:182 ensure_unlimited_lines): 1 per text.
  - Layout-cache measure Vec (layout_cache.rs:381 push_in_steps): 1 per node, so the text node and its cell each take one.
  - Node children Vec (tree.rs:977): 1 per parent.
  - A row with `.layer()` gets new instances and cmds Vecs (alloc_layer, tree.rs:854). Growth then shows up at scene.rs:1225 and scene.rs:1746: about 10 per row.

E. Rich text (rich.rs compose, not used by these scenarios): every shape allocates a pieces Vec, a glyphs Vec that grows, and an Rc. These are never cached, even when every piece hits the cache. set_rich_text also allocates a spans Vec, the joined String and a Box<[StyledSpan]>.

F. Smaller sites:
  - `usable_size` None makes a fresh `Rc::new(ShapedRun::default())` on each call.
  - Glyph instances go into the layer Vec, so there is no per-text allocation once warm.
  - glyph_memo is a fixed 512-slot table. wrap_lines writes into t.lines.

G. Not text, but large in the same frames:
  - Ui::children() returns a Vec (tree.rs:1237): 21–35 per frame from the app's update_row.
  - The app's format! Strings: about 430 per frame in the workspace.
  - El building in el.rs: `text(&str)` makes a String.

Measured per frame before any change (CoreText, measured frames 60–80):

| Scenario | Total | glyph Vec | Rc | key Box | node Box (set_text) | set_text_color | lines Vec | layout cache | mount | El/app |
|---|---|---|---|---|---|---|---|---|---|---|
| ScrollTable | 116.5 | 7.2 | 7.2 | 7.2 | 0.2 | – | 8 | 17 | 26 | 28.5 |
| ScrollList | 27.9 | 0.55 | 0.35 | 0.35 | – | – | 1.2 | 7.35 | 5.25 | 6.35 |
| WorkspaceScroll | 954.9 | 36.25 | 36.25 | 36.25 | 191.25 | 28.2 | 15.75 | 67.25 | 57.25 | 457 (app 428) |
| WorkspaceHover | 796.3 | 31.25 | 31.25 | 31.25 | 197.6 | 28.35 | – | – | – | app 429 |

- ScrollTable also has encode 12 and touch_in 3.
- WorkspaceScroll also has encode 21.
- WorkspaceHover also has ui.children() 34.5 and encode 12.4.
- Text-path Organza allocations in WorkspaceHover: about 320 per frame. In WorkspaceScroll: about 345.
- Per-frame totals in the scenario runs, mean (p50):

| Scenario | Metal | cosmic |
|---|---|---|
| ScrollTable | 116.0 (115) | 170.6 |
| ScrollList | 30.4 (4) | 47.0 |
| WorkspaceScroll | 932 (1264) | 1511 |
| WorkspaceHover | 771 (1117) | 1316 |

- cosmic-text itself makes about 9–18 Rust allocations per miss: words.rs:303/338, cosmic layout.rs:512/514, organza-desktop text.rs:189/378. It would need its own `shape_into` and buffer reuse.

FakeText test before the change (quotes = N labels set to texts never seen before, each frame, after 1500 warm frames):
- set_text costs exactly 5 allocations per new text: 2 backend, 1 Rc, 1 key, 1 node Box<str>.
- prepare() costs 0: the in-place patch reuses `lines` and the instances.
- N=40 gives 200 per frame. N=200 gives 1000 per frame.
- Rows (1 row of 8 new texts mounted, 1 removed, per frame): app El 26 + mount 25 + prepare 66 = 117 per frame.

== 2. New texts per frame in the scenarios (CoreText, 240 measured frames, ORGANZA_MISSES log)

- ScrollTable: 7.07 per frame (p50 7, max 13), mean 5.9 chars.
  - SCROLL_SPEED is 32 px per frame and a row is 32 px, so one new row of 8 cells comes in each frame.
  - About 7 of its 8 texts are new: index "171", symbol "S0170", "Company 170", prices "51.43", "+0.10%"-style changes, volumes "338,311".
  - All digits, ASCII punctuation and Latin. Font 1 at 14 px (12 px for a few).
- ScrollList: 0.48 per frame (p50 0, max 6), mean 4.7 chars.
  - Almost all are times "09:22".
  - Bodies come from only ~24 combinations of 6 sentences, and authors and initials are fixed, so they hit the cache.
- WorkspaceScroll: 31.2 per frame (p50 34, max 73), mean 7.8 chars.
  - Quotes "1,194.063", "+0.816", "-2.35%", "77.19M shares", "93.23B", "MA5 260.652", "O 258.945 H 263.734 L 254.311 C 259.524".
  - Watchlist codes and names ("BNP", "Pacific Bank") from the row that scrolls in.
  - Sizes: 12 px 71%, 14 px 25%, 24 px 2%.
- WorkspaceHover: 28.2 per frame (p50 34, max 66), the same kinds of text.
- No Cyrillic and no emoji in any scenario. All texts are short ASCII numbers and words.
- Changed texts are a separate count: in the workspace about 191 set_text calls per frame change their text, but only ~31–36 of them are new to the cache. Trades shifting down a row hit the cache.

== 3. Design: zero allocations per new text once warm (prototyped and measured)

Prototype in my checkout: crates/organza/src/text.rs, tree.rs and crates/organza-macos/src/coretext.rs.

(1) TextBackend::shape_into. This is the only public API change, and it is additive with a default:
```rust
fn shape_into(&mut self, font: FontId, size: f32, text: &str, out: &mut ShapedRun) {
    *out = self.shape(font, size, text);
}
```
- CoreText overrides it: clear `out.glyphs`, push into it, set width and metrics. `shape()` becomes a wrapper around it.
- FakeText overrides it with `out.glyphs.extend(...)`.
- Backends that do not override it keep working, they just still allocate.
- Optional later step: make `shape_into` the required method and give `shape` the default.

(2) ShapeCache free list of evicted entries (internal only):
```rust
struct ShapeEntry { font, size_bits, text: String /* was Box<str> */, run: Rc<ShapedRun>, last_used }
struct Spare { text: String, run: Rc<ShapedRun> }
// ShapeCache { spare: Vec<Spare>, .. }

// miss:
let (mut key, mut run) = self.spare.pop()
    .map(|s| (s.text, s.run))
    .unwrap_or_else(|| (String::new(), Rc::new(ShapedRun::default())));
let room = text.len().next_power_of_two().max(16);
key.clear();
if key.capacity() < text.len() { key.reserve_exact(room) }
key.push_str(text);
let out = Rc::get_mut(&mut run).expect("spare is unique");
out.glyphs.clear();
if out.glyphs.capacity() < text.len() { out.glyphs.reserve_exact(room) }
backend.shape_into(font, size, text, out);

// collect: bucket.retain_or(keep, |gone| if fits { spare.push(Spare { text: gone.text, run: gone.run }) })
// then: spares + live entries <= len_limit
```
- Power-of-two sizes of at least 16 for the key and the glyphs let a spare fit most later texts. Without this, 2–4 per frame were left over from capacity mismatches.
- Spares whose blocks are over 256 bytes or 256 glyphs are dropped, not kept.
- Still to add: a byte budget for spares (spare_bytes ≤ byte_limit − bytes), and trimming spares after K quiet frames. Today memory stays at the cache's high-water mark instead of dropping after eviction.
- A cleaner way to take Bucket::One entries out: `HashMap::extract_if`, or a retain that returns the removed entry. My prototype swaps in a thread-local EMPTY Rc as a placeholder.

Recycling is safe. Who holds an Rc<ShapedRun>:
- the cache entry,
- `TextNode.run`,
- `TextNode.cut` (the shared "…"),
- short-lived clones inside one call: scene.rs:1137/1141, text_input.rs:716, the measure_text ellipsis local, `set_text`'s run before it is stored,
- rich compose output, which only the node holds.

No Weak exists, and the public API does not hand out any Rc<ShapedRun>. collect() already keeps any entry with `strong_count > 1`, so an evicted entry always has count 1 and Rc::get_mut cannot fail. Removed nodes must drop `run`/`cut` (the pool below does this) so that their entries can become spares.

(3) TextNode.text: Box<str> becomes String. set_text then does `t.text.clear(); t.text.push_str(text)`. This removes the tree.rs:1619 site (191 per frame). TextNode grows from 88 to 96 bytes, and the test `rich_tests::a_text_node_grows_by_at_most_sixteen_bytes` (BEFORE 72 + 16) must be relaxed. It is the only test that fails: 1168 other core tests pass, and all organza-macos tests pass, including layout_memory.

(4) set_text_color: `Rc::make_mut(&mut t.style).color = color`. A node's first change clones the shared style once. After that, toggling red and green costs 0 (it was 28 per frame).

(5) Pool of removed TextNode boxes in Ui:
- `spare_texts: Vec<Box<TextNode>>`, capped at 512, keeping only text capacity ≤ 256 and lines capacity ≤ 16.
- On remove: run = None, cut = None, lines.clear(), spans = default, then push.
- On mount: pop, fill with push_str, reset style, font and lines_width.
- This saves the Box<TextNode>, the lines Vec and the text buffer for each mounted text.

(6) Not in the prototype, same pattern:
- alloc_node and alloc_layer should keep the old slot's Vec capacity: layout cache measure Vec (17 per table row), children Vec, layer instances/cmds/changed/dirty.
- Rich compose should refill the node's own Rc with Rc::get_mut when its count is 1.
- `usable_size` None should use a shared EMPTY Rc.
- Optional public API: `Ui::child(id, i)` or a children slice, instead of `children()` returning a Vec.
- Optional public API: El text as `Cow<'static, str>`.

Results with (1)–(5):

FakeText test (quotes after 1500 warm frames, per frame):

| New texts per frame | set_text before | set_text after | prepare |
|---|---|---|---|
| 8 | 40 | 0.00 | 0 |
| 40 | 200 | 0.24 | 0 |
| 200 | 1000 | 9 | 0 |

- The N=40 and N=200 leftovers happen when spares run out between batch scans: each is a new spare (3 allocations), and the frees counter matches.
- Rows: mount 25 → 17, prepare 66 → 30. Backend 0. The rest is layout cache 17 and layer Vecs, which item (6) covers.

CoreText, 1230 frames, recorded at frames 1100–1120 (warm). Mean per frame (p50):

| Scenario | Before | After |
|---|---|---|
| WorkspaceScroll | 932 (1264) | 619 (792) |
| WorkspaceHover | 771 (1117) | 482 (707) |
| ScrollTable | 116 (115) | 98 (100) |
| ScrollList | 30.4 | 28.2 |

- The text path of WorkspaceHover fell from about 320 to 1.2 per frame: text.rs:609/616 spare misses, 0.6 + 0.6.
- What is left there is the app (430), ui.children() (35) and encode Vecs (9). The "set_text_color" label on 2.6 per frame was wrong: that is the app's detail_texts Vec at workspace.rs:1487.
- ScrollTable still makes 3 allocations per new text until the cache reaches its 8192-entry limit (about 1200 frames at 7 per frame). "Warm" here means the cache is full. Before that, the cache is growing by design.
- To reach an exact zero instead of near zero: evict on insert (one LRU or clock victim when at the limit) instead of batch scans, so each miss reuses exactly one entry.

API that changes
- Public: only the additive `TextBackend::shape_into`, with a default.
- Everything else is pub(crate): ShapeEntry.text, TextNode.text, the Ui pool, make_mut.
- Backends to update for zero allocations: CoreText (done in the prototype), organza-desktop Text (cosmic, not done), and the test wrappers in props.rs:1567 and tests.rs:1531/3098/3374, which should forward `shape_into`.

Files
- Probe test: <work>/scratch/text/core/repo/crates/organza-macos/tests/text_alloc.rs
- Prototype diff: same repo; `git diff` covers crates/organza/src/text.rs, tree.rs and crates/organza-macos/src/coretext.rs. The probe allocator is apps/organza-perf/src/alloc_probe.rs, wired in headless.rs and main.rs. ORGANZA_MISSES logging is in text.rs. Drop the probes before keeping anything.
- Symbolizers: <scratch>/sym.py, cat.py, miss.py
- Data: <work>/scratch/text/core/out
  - before: d4-st-*.txt
  - after, short runs: d4-st2-*
  - after, warm, before power-of-two sizes: d4-st3-*
  - after, warm, final: d4-st4-*