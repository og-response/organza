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

## Next

1. Transforms: scale and translate, eased on hover and press; pressed
   state; pointer cursor. A transform moves a whole subtree without
   re-emitting it: the subtree's layer is drawn with the transform.
2. Images: decode once, upload to the GPU, `object-fit` cover and contain,
   rounded corners.
3. Vector icons: SVG path data rasterized by Weft's own scanline
   rasterizer into the atlas, tinted like text.
4. Text input: focus, caret, typing, selection, clipboard, IME.
5. Gradient text and text shadow.
6. Backdrop blur (frosted glass).
7. Damage-rect drawing: the GPU redraws only the pixels that changed.
8. Gallery v2 with every feature; a feature and speed comparison with GPUI.
