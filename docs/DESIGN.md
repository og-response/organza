# Weft design

Weft is a native GPU UI framework in Rust. The goal is a smaller CPU cost per
frame than GPUI and GPUI Fast on the same screens, with fewer dependencies and
no unsafe code in the core.

## Why GPUI spends CPU every frame

GPUI is a hybrid immediate-mode framework. A view that notifies is rendered
again: GPUI builds new elements, lays them out with Taffy, paints them into a
new scene, sorts the scene and sends it to the GPU. GPUI Fast adds retained
views and cached scroll tiles, which cut 73-88% of that cost. Both still build
and paint something on every frame where anything changes.

## What Weft does instead

1. **Retained tree, no rebuild.** The application builds nodes once and
   changes them with setters (`set_text`, `set_bg`, `set_opacity`). Nothing is
   rebuilt or diffed.
2. **Two kinds of change.** A paint change (colour, opacity) patches the
   node's GPU instances in place. A layout change (size, text, children)
   clears Taffy's cache on the node and its ancestors; the next layout reuses
   every clean subtree from the cache.
3. **Layers.** The children of a scroll container or of a node marked
   `.layer()` are encoded into their own instance buffer. The parent layer
   only stores where the child layer goes. Scrolling changes a transform at
   draw time: no layout, no encoding, no upload.
4. **Clips per instance.** Every instance carries the rectangle of its
   clipping ancestors and the fragment shader cuts to it. `overflow_hidden`
   costs no layer and no draw call, so a table can clip every cell.
5. **Virtual lists.** `VirtualList` keeps spacers above and below the rows in
   view and each row in its own layer. Scrolling moves the layers; a row is
   built when it comes into view and dropped when it leaves.
6. **One pipeline.** Quads, borders, shadows, glyphs, strokes, polygons and
   arcs share one 64-byte instance format, one pipeline and one draw call per
   layer segment. Painter's order is the tree order, so nothing is sorted.
7. **Patches keep their place.** A node with a hover paint emits the same
   instances in both states, and a canvas that draws as many shapes as
   before overwrites its own; so hovering and live charts patch in place.
   Each layer counts its encodes, and a node patches only instances from
   the latest one.
8. **Idle is free.** With no dirty node and no animation the display link
   stops. `Ui::wake_at` sleeps until a timer is due instead of ticking.

## What Weft does not have yet

GPUI is a full application framework; Weft is a renderer, a layout engine
and input routing. Missing so far: text input and IME, keyboard focus and
actions, accessibility, images, multiple windows, and every platform but
macOS. The core's code size and dependency count are small partly for that
reason; see BENCHMARKS.md for what is measured.

## Crates

| Crate | Unsafe | What it holds |
| --- | --- | --- |
| `weft` | forbidden | tree, styles, layout (Taffy), text layout, layers, encoding, canvas, input, virtual lists |
| `weft-macos` | yes (FFI) | AppKit window, CADisplayLink, Metal renderer, CoreText shaping and glyph atlas |
| `weft-perf` | no | the benchmark showcase: the same scenarios as GPUI Fast's `gpui_perf` |

The core talks to the platform through one trait, `TextBackend` (shaping and
glyph rasterisation). Tests use a fake backend, so the core runs headless.
The core forbids `unsafe`; a differential fuzz test checks that patched
frames match a full rebuild over thousands of random trees and edits.

## Layout engine

Weft uses Taffy, the same engine as GPUI, through Taffy's low-level tree
traits on Weft's own node storage. The same engine means the same boxes on
screen, so the benchmark compares architecture, not layout rules.

## How claims are checked

`weft-perf --auto` runs the `gpui_perf --auto` scenarios with the same
content, window size, scroll speed (32 px a frame), warm-up (30 frames),
measured frames (240), stepping (every display tick) and the same counters:
main-thread CPU per frame (median and p95), instructions, process CPU and
memory footprint, with a helper process holding the CPU clock up. `bench/compare.sh` runs GPUI, GPUI Fast and Weft
alternately on one machine and writes `bench/results/`.
