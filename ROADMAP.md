# Roadmap

Organza is written from scratch: the node tree, layers, encoding, patching,
input, layout, text layout, the Metal renderer and its shaders, and the
bindings that reach AppKit, Metal and CoreText on macOS. The layout follows the
code of Taffy. CoreText rasterizes glyphs. The benchmark app is a rebuild of GPUI Fast's
`gpui_perf`; see NOTICE.

Each step lands with tests, the differential fuzz and a look at the running
app. Speed claims are measured.

## Done

- Retained tree, flexbox and block layout, layers (root, scroll, cached), patch in place
- Text: shaping cache, wrapping, glyph atlas, line limits with an ellipsis (`line_clamp`, `truncate`, `truncate_middle`), alignment, italic, letter spacing, underline and line-through
- Rich text: one paragraph of spans with their own font, colour, background, underline and line-through (`rich_text`, `Ui::set_rich_text`), clickable spans (`Span::link`, `El::on_span_click`)
- Grid: px, fr and auto columns and rows, spans, `col_start`, gaps, margins, alignment, absolute children, and `set_grid_columns`
- Input: hover, click, scroll, keys (non-Latin layouts too)
- Canvas: strokes, polygons, arcs
- Shadows (Gaussian, spread, inset, several on one node), linear gradients, eased transitions
- Motion: curves, springs, enter transitions, and timed animations that run
  each frame or loop. Reduced motion follows the system setting on macOS
- Headless PNG snapshots; benchmarks against GPUI and GPUI Fast
- Landing-page gallery with its cost measured
- Transforms (scale, translate, rotate) eased on hover and press, pressed state,
  cursors. A moving node gets its own layer, so its subtree moves by one
  draw parameter and is never re-emitted
- Images: system decoders, uploaded to the GPU once, `object-fit` fill,
  contain and cover, rounded corners, drawn inside the border
- Vector icons: SVG shapes drawn by Organza's own rasterizer, twice as fast as
  the system one at small sizes; 20 built-in icons, tinted like text
- Text inputs: single and multi-line editing, selection by mouse and keys,
  word and line motions, a blinking caret, placeholder, IME composition,
  clipboard, undo and redo (Command-Z, Command-Shift-Z); typing encodes only
  the input's own layer
- Text inputs on macOS: keyboard, accents, IME and the system clipboard
  through `NSTextInputClient`; multi-line inputs scroll to the caret
- Colour emoji from a lazily made atlas; letters and emoji have the system's
  shapes at every scale; one visible character is one caret step, one
  Backspace, and never split by a line break
- Glyph atlases that grow when they fill, and start over when they are full
- Menu bar with Quit; `on_main` for updates from other threads
- App menus between Edit and Window, with shortcuts, enabled rules and the same
  shortcuts in headless tests; Tab order by tab index; six more cursor shapes
- Horizontal and two-way scroll containers (`overflow_x_scroll`,
  `overflow_scroll`): the wheel's x and y go to different containers, reveal
  and Tab scroll both axes, and the differential fuzz covers them
- Keyboard focus with focus rings, key and wheel handlers, drag
- Drag and drop: a value carried between nodes (`drag_value`, `on_drop`,
  `on_drop_over`), and files dragged in from the system on macOS, Windows and
  X11 (tested headless, not yet with a real drag; no file events on Wayland).
  No drag preview picture yet
- Overlays anchored to a node: they follow it and stay in the window
- Ready-made widgets: button, primary button, text field, checkbox, switch,
  slider, select, context menu, dialog, tooltip, scroll area (its thumb is the
  scrollbar)
- Selecting and copying text outside inputs, across elements (`El::selectable`)
- Markdown with code colours and tables, updated in place while it streams in
  (`organza-markdown`)
- Folders for apps that show files (`organza-files`): read, put in order, search
  and watch. Changes are told by the system on macOS; elsewhere a thread looks
  once a second. On macOS it also copies, moves and renames files and puts them in
  the Trash
- README, licence, a guide (`docs/GUIDE.md`) and a to-do example
- `organza-windows`: Windows without another crate. A Win32 window, a Direct3D 11
  renderer, text with DirectWrite, pictures with WIC, UI Automation for screen readers
  and the system's file dialogs. `organza-desktop` is this crate on Windows
- The system's dialogs that choose files, on macOS, Windows and Linux (`Ui::choose_files`)
- `organza-linux`: Linux without another crate. A window of Wayland or X11, a Vulkan renderer,
  text with HarfBuzz, FreeType and fontconfig, and the desktop's settings, file dialogs and
  screen readers over D-Bus. `organza-desktop` is this crate on Linux. It runs in CI with a software GPU; not yet
  tried on a desktop with a real one
- `organza-desktop`: the crate of the system on Windows, Linux and macOS, with one API
- Windows with their own title bar, a zoom of the page and fonts that the app ships, on every system
- Accessibility on macOS: VoiceOver reads the page and presses, adjusts and
  edits its controls; the core's access tree and `Ui::access_at`. Tested
  headless, not yet by hand with VoiceOver
- Reading the text of an input by letters, words and lines and selecting in it with a
  screen reader, on macOS, Windows and Linux
- Layer opacity as a draw parameter: fading a large subtree costs one number
  per frame, not an encode
- Partial GPU uploads: a change of paint (a colour, a fade, a text of the same
  size) copies only the instances it changed (`Ui::layer_changes`). Adding or removing nodes, or resizing more than a quarter of a layer,
  may still copy the whole layer
- Encode in place: a layout or text change that keeps the number of instances
  and touches a quarter of a layer or less rewrites only those instances. One
  cell's style in 10 000 rows went from 1519 µs to 1.4 µs
- Incremental layout: a change goes up only while the answers of the boxes
  change. A text in one of 10 000 rows lays out at most four boxes, not 10 007,
  and takes 0.1 to 3 us instead of 1.2 ms. See `docs/DESIGN.md`
- Memory given back at rest and when hidden, and system glass on macOS.
- Less memory for layers that do not change.
- Frames drawn over the last one on Windows and Linux: a GPU draws the rectangle around what changed, and
  a software adapter the few rectangles that did. On Windows it moves the pixels of a scrolled page. See
  `docs/DESIGN.md`

## Next: 0.1

1. Final benchmarks, hand checks (with VoiceOver too), and what the new-user
   trial and the code review found.
2. Publishing.

## After 0.1

1. Gradient text and text shadow.
2. Backdrop blur (frosted glass).
3. Drawing only the pixels that changed on macOS too, as Windows and Linux do.
4. Gallery v2 with every feature.
5. Exit animations, and animating layout by itself.
6. More than one window.
7. Reading a text that is not in an input letter by letter with a screen reader on macOS and Windows.
8. Wrapping right-to-left paragraphs in reading order.
9. Reaching the links of a rich text with the keyboard and VoiceOver.
