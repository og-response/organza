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
- Shadows (Gaussian, spread, inset, several on one node), linear gradients on boxes, texts and icons, eased transitions
- Backdrop blur (frosted glass): `El::backdrop_blur`
- Moving backgrounds that a shader draws (`El::bg_shader`), and twelve that are ready (`organza-shaders`)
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
- Text inputs for passwords (`El::password`): dots, no copies, and a role of its own for screen readers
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
  `on_drop_over`), and files dragged in from the system and out to it on macOS,
  Windows, X11 and Wayland. No drag preview picture yet
- Overlays anchored to a node: they follow it and stay in the window
- A change of the code on the page of the running app, with its state (`organza-reload`)
- An inspector, and an MCP server by which an AI agent uses the running app (`organza-devtools`)
- Ready-made widgets: button, primary button, danger button, icon button, toggle button and group, button with a menu,
  split button, text field, text area, checkbox,
  switch, radio group, segmented control, slider, select, combobox, multi select, number field, time field,
  one-time code field, shortcut field, rating, calendar, date picker, colour picker, field with a label, a hint and an error, a question before
  something is done, sidebar, toolbar, status bar, breadcrumb, pages with numbers, stepper, tabs, accordion, carousel, ring, row and pile of cards in depth, card that leans, card with two sides, raised button, loading screen, bar of icons that grow, card that opens to a page, pill that grows, two pictures with a line between them, drum, button that shows its work, button to hold, card with a light round it, endless row, confetti, board of cards, list to put in order, range of days, slider with two knobs, place to drop files and rows for them, timeline, grid of activity, grid of pictures and wall of photos with a viewer, pile of notifications, tour of the app, switch from light to dark in a growing circle, settings page, dock with panels to move, table with sorting, column widths, icons, several selected rows and rows to drag, tree with the same, chart, diff, chat, ball that moves with a voice, box to ask an assistant in, steps of its thoughts, graph of nodes with links, plan by days, globe on which light flies between places, ribbons that show how much goes where, parts for the cards of a dashboard (progress ring, dial, level, waveform, sparkline, countdown and more), split pane, card, divider,
  avatar, badge, key cap, progress bar, meter with limits, rolling number, spinner, skeleton, callout, empty state,
  description list, context menu with submenus and check marks, command palette, dialog, popover, hover card, drawer, toasts, tooltip, scroll area (its
  thumb is the scrollbar)
- A code editor with colours, line numbers, undo, and nodes only for the lines in view
- A terminal in which the shell of the user or any other program runs, on macOS, Windows and Linux (`organza-terminal`)
- Selecting and copying text outside inputs, across elements (`El::selectable`)
- Markdown with code colours and tables, updated in place while it streams in
  (`organza-markdown`)
- Folders for apps that show files (`organza-files`): read, put in order, search
  and watch, and copy, move and rename files, put them in the Trash and remove
  them for good, on macOS, Windows and Linux
- README, licence, a guide (`docs/GUIDE.md`) and a to-do example
- `organza-windows`: Windows without another crate. A Win32 window, a Direct3D 11
  renderer, text with DirectWrite, pictures with WIC, UI Automation for screen readers
  and the system's file dialogs. `organza-desktop` is this crate on Windows
- The system's dialogs that choose files, on macOS, Windows and Linux (`Ui::choose_files`)
- More windows than one, on macOS, Windows and Linux (`Ui::open_window`)
- Notifications of the system, with clicks that come back to the page, on macOS, Windows and Linux (`Ui::notify_with`)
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

## Where Organza is not ahead

Every cell of [BENCHMARKS.md](BENCHMARKS.md) and of [the comparison with Blood](docs/COMPARISON-BLOOD.md)
where a rival is better or equal, as of 30 December 2026. A cell leaves the list when a new
measurement of all sides shows it, not when the code changes.

| Where | Against | Organza | Rival | State |
| --- | --- | --- | --- | --- |
| macOS, GPU time in Spinner, 2× | GPUI Fast | 55 µs | 57 µs | equal on 29 December; ahead in the other eight scenes, and in all nine at 1× |
| macOS, GPU time, the six scenes without the workspace, no window | GPUI | 156–258 µs | 86–166 µs | behind on 3 December; GPUI not measured again since four changes |
| macOS, frames a second in WorkspaceQuotes and WorkspaceHover, no window | GPUI | 52 and 58 | 59–60 | 3 December; against GPUI Fast Organza is ahead on 29 December, 64 to 47 and 120 to 114 |
| macOS, memory in Spinner and ScrollSidebar | GPUI Fast | 240 and 257 MB | 237 and 255 MB | equal; 6–29 % less in the other seven |
| macOS, CPU time at rest | Blood | 0.36 ms a second | 0.26 | inside the spread |
| macOS, from the start to the window | Blood | 193 ms | 179 | inside the spread |
| macOS, peak memory at the start | Blood | 188.5 MB | 191.6 | equal; 35 MB at rest, so most of it is given back |
| macOS, wake-ups in a window that animates | Blood | 1.2 a frame | 1.1 | nearly equal since 30 December, when Metal's display link took over; before it was 2.2 |
| Checking the nine scenes again after a changed text | Blood | 293–363 ms | 47–213 ms | the time of Rust, with little of Organza's. A development build on Windows too, 1.7 s against 1.2: see [Building](docs/COMPARISON-BLOOD.md#building) |
| Reading fifteen long documents in Markdown | Blood | 144–188 ms | 83–87 ms | 1.7 to 2.2 times behind on 30 December, and about level with the crate `pulldown-cmark`. On an M5 Max an answer of 10 KB takes 0.03 ms |
| A browser, iOS and Android | Blood | new, used in Chrome and in the simulators | there before | a real phone not tried, nor a screen reader by hand |
| Windows, an integrated GPU, GPU time in Spinner, ScrollSidebar, ScrollPage | GPUI Fast | 2–4 % more | | behind on 22 December, before a frame drew only what changed; not measured again, as the PC of 30 December has its integrated GPU turned off |
| Windows, a card of its own, GPU time in ScrollPage, ScrollList, ScrollSidebar | both | 190–194 µs | 192–212 | 3–10 % ahead on 30 December, which is about the spread |
| Windows, peak working set, no window | both | 145–188 MiB | 27–131, 42–56 | an old build on wgpu, and only Organza held a device; not measured again. With a window Organza's peak is the lowest: 55 MB on WARP against 197 and 109 |

Start time against GPUI Fast and GPUI is measured on Windows alone, where Organza is ahead.

## After 0.1

1. Text shadow.
2. Drawing only the pixels that changed on macOS too, as Windows and Linux do.
3. Gallery v2 with every feature.
4. Exit animations, and animating layout by itself.
5. Reading a text that is not in an input letter by letter with a screen reader on macOS and Windows.
6. Wrapping right-to-left paragraphs in reading order.
7. Reaching the links of a rich text with the keyboard and VoiceOver.
8. More ready components than Blood and gpui-component: the batches are in [docs/COMPONENTS.md](docs/COMPONENTS.md).
