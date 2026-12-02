# Roadmap

Weft is written from scratch: the node tree, layers, encoding, patching,
input, text layout, the Metal renderer and its shaders. It uses Taffy for
flexbox layout, `objc2` bindings to reach AppKit, Metal and CoreText, and
CoreText to rasterize glyphs.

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

## Next

1. Colour emoji.
2. Gradient text and text shadow.
3. Backdrop blur (frosted glass).
4. Damage-rect drawing: the GPU redraws only the pixels that changed.
5. Layer opacity as a draw parameter, like transforms: fading a large
   subtree costs one number, not a re-encode.
6. Gallery v2 with every feature; a feature and speed comparison with GPUI.
