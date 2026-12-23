# Organza

Organza is a GPU UI framework for macOS, Windows and Linux, written in Rust. The app
builds a tree of nodes once and changes it with setters, and the renderer patches
only what changed. macOS has a native Metal renderer; Windows and Linux use wgpu
(see [Crates](#crates)).

[![ci](https://github.com/og-response/organza/actions/workflows/ci.yml/badge.svg)](https://github.com/og-response/organza/actions/workflows/ci.yml)

## Example

A counter: a label and a button in a window.

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{Slot, Ui, div, text};
use organza_macos::WindowOptions;
use organza_widgets::Theme;

fn main() {
    let theme = Theme::light();
    let options = WindowOptions { title: "Counter".into(), width: 320., height: 200., clear: theme.background, ..Default::default() };
    organza_macos::run(options, move |ui: &mut Ui| {
        let count = Rc::new(Cell::new(0));
        let label = Slot::default();
        let page = div()
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(16.)
            .child(text("0").text_size(32.).text_color(theme.text).slot(&label))
            .child(theme.button("Add one").on_click(move |ui, _| {
                count.set(count.get() + 1);
                if let Some(id) = label.get() {
                    ui.set_text(id, &count.get().to_string());
                }
            }));
        ui.append(ui.root(), page);
        Box::new(())
    });
}
```

Run it with `cargo run` in a project that has the three crates below as
dependencies. The full guide is in [docs/GUIDE.md](docs/GUIDE.md).

## What it has

- **Layout**: flexbox, block and grid layout of its own, with the rules of CSS, sizes, padding, gaps,
  borders and clipping (`overflow_hidden`), and scroll containers in y, x or both
  (`overflow_y_scroll`, `overflow_x_scroll`, `overflow_scroll`).
- **Text**: shaping and wrapping with a shaping cache, a glyph atlas that grows,
  colour emoji, sizes, weights, italic, line heights, letter spacing, alignment,
  underline and strikethrough, tabular numbers and line limits with an ellipsis (`line_clamp`,
  `truncate`, `truncate_middle`).
- **Text input**: single and multi-line editing, selection, word and line
  motions, a caret, placeholders, the system clipboard, undo and redo, and IME
  composition.
- **Selecting text**: text outside inputs is selected with the mouse across
  elements, and copied.
- **Markdown**: headings, lists, tables and coloured code, updated in place while
  it streams in.
- **Paint**: colours, borders, rounded corners, shadows (several on one element, and
  inset ones), linear gradients, opacity and transforms
  (move, scale and rotate).
- **States**: hover, pressed and focus paints, the text colour among them, and eased transitions between them.
- **Input**: mouse, scroll wheel, drag, keys, keyboard focus with Tab, and key
  and wheel handlers on any node. Keys that no node uses reach the app.
  `Keymap` binds key sequences, chords included, to actions.
- **Layers**: scroll containers and marked nodes draw in their own layer, so
  scrolling moves a layer and encodes nothing.
- **Virtual lists and grids**: `VirtualList` builds only the rows in view, and
  `VirtualGrid` fills the same few cells again and again.
- **Overlays**: modal and non-modal overlays above the page.
- **Images**: system decoders, `object-fit` fill, contain and cover, rounded
  corners, and PNG encode and decode.
- **Icons and canvas**: 20 built-in SVG icons tinted like text, your own SVG
  icons (shapes without `transform`), and a canvas for lines, polygons and arcs.
- **Widgets**: button, primary button, text field, checkbox, switch, slider,
  select, context menu, dialog, tooltip and scroll area, drawn from a `Theme`
  with light and dark values.
- **App**: a menu bar with App, Edit and Window menus, the app's own menus with
  shortcuts (`WindowOptions.menus`), `on_main` for updates
  from other threads, timers with `Ui::wake_at`, and `dark_appearance`.
- **In another program**: `organza_macos::open` opens the window in a macOS app that has
  an event loop and a menu bar already, whatever draws its other windows.
- **VoiceOver** reads the page and presses, adjusts and edits its controls.
  Selecting text with VoiceOver is not there yet. Tested headless; not yet
  tried by hand with VoiceOver.
- **Tests and pictures**: `Headless` runs frames and keys without a window and
  saves a PNG. The core runs headless in tests with a fake text backend.

## What it does not have yet

- More than one window at a time.
- Windows and Linux: `organza-desktop` has a window (winit, on X11 and Wayland) with
  the same app API as macOS. Its logic is tested, and it
  runs in CI on Windows and Linux with software GPUs, but not yet tried on a desktop with a real GPU.
- Backdrop blur.
- Gradient text.

## Speed

On the owner's Mac (Apple silicon), 2 December 2026, a 60 Hz display, the
benchmark showcase takes 0.07–0.87 ms of main-thread CPU per
frame (median, by scene). GPUI Fast takes 0.33–2.47 ms and GPUI 1.87–6.97 ms.
Frames a second are the same in seven of nine scenes; in WorkspaceQuotes Organza
drew 52 against 59–60, most likely because of the benchmark's own timer. The showcase
binary is 1.49 MB as built; GPUI Fast's is 19.47 MB. The method, the machine,
every scenario and where Organza is slower are in [BENCHMARKS.md](BENCHMARKS.md).
In an offscreen run on the same Mac the GPU was busy 2.6–4.2 times longer per frame with Organza than with GPUI Fast; the cause is not known yet.
On Windows (an integrated GPU with DirectX 12), without a window and without GPU commands, six of the nine scenes take 8–27 times fewer main-thread cycles than GPUI Fast and 21–270 times fewer than upstream GPUI. The peak working set was higher than theirs in all nine, but only Organza's process holds a GPU device there.
The process's working set after `Renderer::new` is 111 MiB, against 291 MiB before the DX12 memory setting.
The Windows table, its units and its caveats are in [BENCHMARKS.md](BENCHMARKS.md#on-windows-without-a-window).

## Add it to a project

Organza is not on crates.io. Depend on it by path, from a checkout:

```toml
[dependencies]
organza = { path = "../organza/crates/organza" }
organza-macos = { path = "../organza/crates/organza-macos" }
organza-widgets = { path = "../organza/crates/organza-widgets" }
```

Or by git:

```toml
[dependencies]
organza = { git = "https://github.com/og-response/organza" }
organza-macos = { git = "https://github.com/og-response/organza" }
organza-widgets = { git = "https://github.com/og-response/organza" }
```

## Crates

| Crate | What it holds |
| --- | --- |
| `organza` | The platform-independent core: tree, styles, layout, text layout, layers, encoding, canvas, input, overlays and virtual lists. No `unsafe`. |
| `organza-macos` | The macOS platform: AppKit window, CADisplayLink, Metal renderer, CoreText and the glyph atlas. Calls the system through its own FFI layer. |
| `organza-desktop` | Windows and Linux (and macOS, for tests): a window (`run`) with the same app API as macOS, a wgpu renderer, and a headless app. Draws every shape, image, clip and transform, and text with the system's fonts. The window runs in CI on Windows and Linux with software GPUs; not yet tried on a desktop with a real GPU. |
| `organza-widgets` | Ready-made widgets drawn from a `Theme`. |
| `organza-markdown` | Markdown as selectable text, also while it streams in. |
| `organza-files` | Folders: read one, put it in order, search it by name, and hear of its changes. On macOS, copy, move and rename files and put them in the Trash. Knows nothing of windows. Calls macOS through FFI. |
| `organza-perf` | The benchmark showcase, not published. See [BENCHMARKS.md](BENCHMARKS.md). |

## Requirements

- Rust 1.90 or newer (edition 2024).
- macOS with a Metal device, for `organza-macos`.
- A GPU that wgpu can use (Metal on macOS, DirectX 12 on Windows, Vulkan on Linux), for `organza-desktop`.

## Documents

- [docs/GUIDE.md](docs/GUIDE.md): a first app, and each feature with an example.
- [docs/DESIGN.md](docs/DESIGN.md): how the framework works and why.
- [BENCHMARKS.md](BENCHMARKS.md): the measurements and how they were made.
- [docs/COMPARISON.md](docs/COMPARISON.md): the features of Organza and GPUI, side by side.
- [ROADMAP.md](ROADMAP.md): what is done and what comes next.
- [THIRD-PARTY.md](THIRD-PARTY.md): the crates the library depends on, with licences.
- [CHANGELOG.md](CHANGELOG.md): what changed in each release.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to build, test and send a change.
- [SECURITY.md](SECURITY.md): how to report a vulnerability.

## Licence

Apache License 2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
