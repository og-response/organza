# Roadmap

Weft is written from scratch: the node tree, layers, encoding, patching,
input, text layout, the Metal renderer and its shaders. It uses Taffy for
flexbox layout, `objc2` bindings to reach AppKit, Metal and CoreText, and
CoreText to rasterize glyphs. The benchmark app is a rebuild of GPUI Fast's
`gpui_perf`; see NOTICE.

Each step lands with tests, the differential fuzz, an independent
acceptance check and a look at the running app. Speed claims are measured.

## Done

- Retained tree, Taffy layout, layers (root, scroll, cached), patch in place
- Text: shaping cache, wrapping, glyph atlas
- Input: hover, click, scroll, keys (non-Latin layouts too)
- Canvas: strokes, polygons, arcs
- Shadows (Gaussian, spread), linear gradients, eased transitions
- Headless PNG snapshots; benchmarks against GPUI and GPUI Fast
- Landing-page gallery with its cost measured
- Transforms (scale, translate) eased on hover and press, pressed state,
  cursors. A moving node gets its own layer, so its subtree moves by one
  draw parameter and is never re-emitted
- Images: system decoders, uploaded to the GPU once, `object-fit` fill,
  contain and cover, rounded corners, drawn inside the border
- Vector icons: SVG shapes drawn by Weft's own rasterizer, twice as fast as
  the system one at small sizes; 20 built-in icons, tinted like text
- Text inputs: single and multi-line editing, selection by mouse and keys,
  word and line motions, a blinking caret, placeholder, IME composition,
  clipboard; typing encodes only the input's own layer
- Text inputs on macOS: keyboard, accents, IME and the system clipboard
  through `NSTextInputClient`; multi-line inputs scroll to the caret
- Colour emoji from a lazily made atlas; letters and emoji have the system's
  shapes at every scale; one visible character is one caret step, one
  Backspace, and never split by a line break

## Next: 0.1

1. Glyph atlases that start small, grow, and recover when they are full.
   Today a full atlas leaves new glyphs blank for good. Less memory for
   layers that do not change.
2. Menu bar, Quit, updates from other threads.
3. Keyboard focus, key handlers and drag.
4. Ready-made widgets: button, checkbox, switch, slider, select, dialog,
   tooltip, scrollbar.
5. README, licence, a guide and a to-do example; what the new-user trial and
   the code review found.

## After 0.1

1. Gradient text and text shadow.
2. Backdrop blur (frosted glass).
3. Damage-rect drawing: the GPU redraws only the pixels that changed.
4. Layer opacity as a draw parameter, like transforms: fading a large
   subtree costs one number, not a re-encode.
5. Gallery v2 with every feature; a feature and speed comparison with GPUI.
6. Windows and Linux. VoiceOver.
