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

## Next

1. Images: decode once, upload to the GPU, `object-fit` cover and contain,
   rounded corners.
2. Vector icons: SVG path data rasterized by Weft's own scanline
   rasterizer into the atlas, tinted like text.
3. Text input: focus, caret, typing, selection, clipboard, IME.
4. Gradient text and text shadow.
5. Backdrop blur (frosted glass).
6. Damage-rect drawing: the GPU redraws only the pixels that changed.
7. Layer opacity as a draw parameter, like transforms: fading a large
   subtree costs one number, not a re-encode.
8. Gallery v2 with every feature; a feature and speed comparison with GPUI.
