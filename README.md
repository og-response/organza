# Organza

Organza is a GPU UI framework for macOS, Windows and Linux, written in Rust. The same app also runs
in a browser, on iOS and on Android. The app
describes its page for a state, or builds a tree of nodes once and changes it with setters. Either way
the renderer patches only what changed. Each system has a window, a renderer and text of Organza's own,
with Metal, Direct3D or Vulkan, and none depends on another crate (see [Crates](#crates)).

[![ci](https://github.com/og-response/organza/actions/workflows/ci.yml/badge.svg)](https://github.com/og-response/organza/actions/workflows/ci.yml)

## Example

A counter: a label and a button in a window.

```rust
use organza::{El, View, div, text};
use organza_desktop::WindowOptions;
use organza_widgets::Theme;

/// The page for a count.
fn draw(count: &i32, view: &View<i32>) -> El {
    let theme = Theme::light();
    let number = text(count.to_string()).text_size(32.).text_color(theme.text);
    let add = theme.button("Add one").on_click(view.on(|count| *count += 1));
    div().size_full().flex_col().items_center().justify_center().gap(16.).child(number).child(add)
}

fn main() {
    let options = WindowOptions { title: "Counter".into(), width: 320., height: 200., ..Default::default() };
    organza_desktop::run(options, |ui| {
        ui.append(ui.root(), View::new(0, draw).el());
        Box::new(())
    });
}
```

A click changes the count, `draw` runs again, and the one text that differs is written anew. Where a page has a single
thing to change, `ui.set_text` and the other setters do it with no description at all.

Run it with `cargo run` in a project that has [the three crates](#add-it-to-a-project) as
dependencies. The full guide is in [docs/GUIDE.md](https://github.com/og-response/organza/blob/main/docs/GUIDE.md).

## What it has

- **State**: a `View` describes a part of the page for a state, and only the nodes that differ are changed. A setter
  changes one node directly.
- **Layout**: flexbox, block and grid layout of its own, with the rules of CSS, sizes, padding, gaps,
  borders and clipping (`overflow_hidden`), and scroll containers in y, x or both
  (`overflow_y_scroll`, `overflow_x_scroll`, `overflow_scroll`).
- **Text**: shaping and wrapping with a shaping cache, a glyph atlas that grows,
  colour emoji, sizes, weights, italic, line heights, letter spacing, alignment,
  underline and strikethrough, tabular numbers and line limits with an ellipsis (`line_clamp`,
  `truncate`, `truncate_middle`).
- **Text input**: single and multi-line editing, selection, word and line
  motions, a caret, placeholders, the system clipboard, undo and redo, IME
  composition, and passwords.
- **Selecting text**: text outside inputs is selected with the mouse across
  elements, and copied.
- **Markdown**: headings, lists, tables and coloured code, updated in place while
  it streams in.
- **A code editor** with colours, line numbers and undo, and **a terminal** that runs the shell of the user. Both make
  nodes only for the lines in view.
- **Tools for a running app** (`organza-devtools`): an inspector, and an MCP server by which an AI agent reads the page,
  clicks, types and takes pictures.
- **Paint**: colours, borders, rounded corners, shadows (several on one element, and
  inset ones), linear gradients on boxes and on text, a blur of what is behind an
  element (frosted glass), moving backgrounds that a shader draws, opacity and transforms (move, scale and rotate).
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
- **Widgets**: button, primary button, danger button, icon button, toggle button and group, button with a menu,
  split button, text field, text area, checkbox, switch,
  radio group, segmented control, slider, select, combobox, multi select, number field, time field, one-time code
  field, shortcut field, rating, calendar, date picker, field with a label, a hint and an error, a question before something is done,
  sidebar, toolbar, tools that fold into a menu, search field, title bar of a window, tabs of open documents, status bar, breadcrumb, pages with numbers, stepper, tabs, accordion, carousel, ring, row and pile of cards in depth, card that leans, card with two sides, raised button, loading screen, bar of icons that grow, card that opens to a page, pill that grows, two pictures with a line between them, drum, button that shows its work, button to hold, card with a light round it, endless row, confetti, board of cards, list to put in order, range of days, slider with two knobs, place to drop files and rows for them, timeline, grid of activity, grid of pictures and wall of photos with a viewer, pile of notifications, tour of the app, switch from light to dark in a growing circle, settings page, dock with panels to move, table and tree with several selected rows and rows to drag, chart, diff, chat, ball that moves with a voice, box to ask an assistant in, steps of its thoughts, graph of nodes with links, plan by days, globe on which light flies between places, ribbons that show how much goes where, parts for the cards of a dashboard (progress ring, bar and ring of a budget with a tick for today, line that goes on in dots, dial, level, waveform, sparkline, countdown and more), glossy tile for an icon, light at the top of a page, bar that floats over a page, split pane, card, divider, avatar, badge, key cap, progress bar,
  meter, rolling number, spinner, skeleton, callout, empty state, description list, context menu with submenus, command palette, dialog, popover, hover card,
  drawer, toasts, tooltip and scroll area, drawn from a `Theme` with light and dark values, and a second look, `Rolyn`, in six colours. Also texts that rise, come into focus, are
  decoded or turn into each other, and effects at the pointer: a trail, a ring, sparks, a card with a light and a button that leans to it. [What is ready here, in Blood and in gpui-component](https://github.com/og-response/organza/blob/main/docs/COMPONENTS.md).
- **App**: a menu bar with App, Edit and Window menus, the app's own menus with
  shortcuts (`WindowOptions.menus`), `on_main` for updates
  from other threads, timers with `Ui::after` and `Ui::wake_at`, and `dark_appearance`.
- **Windows**: `Ui::open_window` opens another window with a page of its own, and the pages share what they show
  without a lock, as all windows run on one thread.
- **In another program**: `organza_macos::open` opens the window in a macOS app that has
  an event loop and a menu bar already, whatever draws its other windows.
- **File dialogs**: the system's own dialogs to open and save files and to choose a
  folder, with `Ui::choose_files`, on macOS, Windows and Linux.
- **Notifications**: `Ui::notify` has the system show a message outside of the window, and a click on
  it comes back to the page.
- **Screen readers**, on macOS, Windows and Linux, read the page and press, adjust and
  edit its controls. They walk the text of an input by letters, words and lines, and select
  in it. In a browser, on iOS and on Android they read, press and adjust. Tested against
  the system's own interfaces. Not yet tried by hand with VoiceOver, TalkBack, Narrator or
  Orca.
- **Tests and pictures**: `Headless` runs frames and keys without a window and
  saves a PNG. The core runs headless in tests with a fake text backend.

## What it does not have yet

- Linux: the window, on Wayland and X11, runs in CI with a software GPU, and was not yet
  tried on a desktop with a real GPU.

## Speed

On the owner's Mac (Apple silicon), 2 December 2026, a 60 Hz display, the
benchmark showcase takes 0.07–0.87 ms of main-thread CPU per
frame (median, by scene). GPUI Fast takes 0.33–2.47 ms and GPUI 1.87–6.97 ms.
Frames a second are the same in seven of nine scenes; in WorkspaceQuotes Organza
drew 52 against 59–60, most likely because of the benchmark's own timer. The showcase
binary is 1.49 MB as built; GPUI Fast's is 19.47 MB. The method, the machine,
every scenario and where Organza is slower are in [BENCHMARKS.md](https://github.com/og-response/organza/blob/main/BENCHMARKS.md).
On an M5 Max, 29 December 2026, a frame takes 46–67 µs of GPU time at Retina scale, by scene, and
57–93 µs with that day's GPUI Fast: Organza is ahead in eight of the nine scenes and level in
the ninth, Spinner ([every scene](https://github.com/og-response/organza/blob/main/BENCHMARKS.md#each-panel-drawn-once)).
On the owner's PC with Windows 11, 22 December 2026, a discrete GPU and a 240 Hz display,
the same scenes in a window, with every program read from outside:

| | Organza | GPUI Fast | GPUI |
| --- | --- | --- | --- |
| Start to the first frame shown, ms | 190 | 252 | 350 |
| CPU time per frame, ms, by scene | 0.15–0.57 | 0.60–3.32 | 2.88–8.38 |
| GPU time per frame, µs, by scene | 23–49 | 31–114 | 40–186 |
| Private memory at rest, MB | 60 | 80 | 100 |
| GPU memory at rest, dedicated and shared, MB | 22.0 + 0.7 | 34.1 + 1.5 | 29.8 + 1.2 |
| Program file, MB | 2.1 | 21.8 | 10.1 |

The program is a `release` build of 22 December. Built as [an app that ships](https://github.com/og-response/organza/blob/main/docs/GUIDE.md#a-smaller-program-file) it has
1.36 MB on Windows, 1.25 MB on macOS and 1.73 MB on Linux.

Organza draws all 240 frames a second in the seven scenes that ask for them, and takes 1.2 to 3.4
times less GPU time than GPUI Fast. On an integrated GPU, measured before its last change, it took
2–4 % more in the three simplest scenes. [BENCHMARKS.md](https://github.com/og-response/organza/blob/main/BENCHMARKS.md#on-windows-with-a-window-and-a-gpu-against-gpui-fast-and-gpui) has every scene, an integrated GPU,
the software adapter, and what the numbers do not show.
Nothing was measured on Linux with a real GPU yet.

## Add it to a project

```sh
cargo new my-app
cd my-app
cargo add organza organza-desktop organza-widgets
```

Put [the example](#example) into `src/main.rs`, and `cargo run` opens its window on macOS, Windows and Linux.
The [starter project](https://github.com/og-response/organza/tree/main/skills/organza/assets/starter) is a small finished app
to begin from. `cargo update` brings the fixes: from 0.1.0 to 0.1.1 an app stays as it is. From 0.1 to 0.2 it may have to
follow a change, and [the changelog](https://github.com/og-response/organza/blob/main/CHANGELOG.md) says which.

## Crates

| Crate | What it holds |
| --- | --- |
| `organza` | The platform-independent core: tree, styles, layout, text layout, layers, encoding, canvas, input, overlays and virtual lists. No `unsafe`. |
| `organza-macos` | The macOS platform: AppKit window, display link, Metal renderer, CoreText and the glyph atlas. Also the iOS platform, with a UIKit view. Calls the system through its own FFI layer. |
| `organza-desktop` | What an app uses to run on every system: a window (`run`) and a headless app. It is `organza-windows` on Windows, `organza-linux` on Linux and `organza-macos` on macOS. The same app runs on iOS, on Android and in a browser, without the headless one. |
| `organza-shell` | What the windows share on every system: events, keys, the frame clock, and the damage of a frame. No `unsafe` and no other crate. |
| `organza-windows` | The Windows platform: a Win32 window, a Direct3D 11 renderer, DirectWrite text, UI Automation for screen readers and the system's file dialogs. Calls the system through its own declarations. |
| `organza-linux` | The Linux platform: a window of Wayland or X11, a Vulkan renderer, text with HarfBuzz, FreeType and fontconfig, and the file dialogs of the desktop portals over D-Bus. Also the Android platform, with a small class in Java. Opens the system's libraries when it runs, through its own declarations. |
| `organza-web` | The browser platform: a canvas that WebGPU draws, text with the browser's fonts, and the script that runs the program. |
| `organza-widgets` | Ready-made widgets drawn from a `Theme`. |
| `organza-markdown` | Markdown as selectable text, also while it streams in. |
| `organza-terminal` | A terminal: a program that runs in it, such as the shell of the user, or a text with the colours and commands of one. Starts programs through its own declarations. |
| `organza-shaders` | Moving backgrounds that the GPU draws, such as satin, northern lights and liquid metal, and how to write another one. No `unsafe`. |
| `organza-reload` | A change of an app's code in the running app, with its state. For the time of writing only: a release build has nothing of it. |
| `organza-devtools` | An inspector for the page of a running app, and `organza-mcp`, by which an AI agent starts the app, reads its page, clicks, types and takes pictures. A release build has nothing of it. |
| `organza-files` | Folders: read one, put it in order, search it by name, and hear of its changes. Copy, move and rename files, put them in the Trash and remove them for good. Knows nothing of windows. Calls the system through its own declarations. |
| `organza-perf` | The benchmark showcase, not published. See [BENCHMARKS.md](https://github.com/og-response/organza/blob/main/BENCHMARKS.md). |

## Requirements

- Rust 1.90 or newer (edition 2024).
- macOS with a Metal device, for `organza-macos`.
- Windows 10 or newer, for `organza-windows`. Without a GPU it draws with the system's software adapter.
- Linux with Vulkan, HarfBuzz, FreeType and fontconfig, as a desktop has them, for `organza-linux`.
  Without a GPU it draws with Mesa's software driver.
- For the [other screens](https://github.com/og-response/organza/blob/main/docs/GUIDE.md#in-a-browser): a browser with WebGPU, iOS 17, or Android 10 with Vulkan. These
  are new, and were used only in Chrome and in the simulators.

## Documents

- [docs/GUIDE.md](https://github.com/og-response/organza/blob/main/docs/GUIDE.md): a first app, and each feature with an example.
- [skills/organza](https://github.com/og-response/organza/blob/main/skills/organza/SKILL.md): a skill for AI agents that write apps with Organza. It has every public name with
  its signature, examples that are known to build, and a starter project.
- [docs/DESIGN.md](https://github.com/og-response/organza/blob/main/docs/DESIGN.md): how the framework works and why.
- [BENCHMARKS.md](https://github.com/og-response/organza/blob/main/BENCHMARKS.md): the measurements and how they were made.
- [docs/COMPARISON.md](https://github.com/og-response/organza/blob/main/docs/COMPARISON.md): the features of Organza and GPUI, side by side.
- [ROADMAP.md](https://github.com/og-response/organza/blob/main/ROADMAP.md): what is done and what comes next.
- [THIRD-PARTY.md](https://github.com/og-response/organza/blob/main/THIRD-PARTY.md): the crates the library depends on, with licences.
- [CHANGELOG.md](https://github.com/og-response/organza/blob/main/CHANGELOG.md): what changed in each release.
- [CONTRIBUTING.md](https://github.com/og-response/organza/blob/main/CONTRIBUTING.md): how to build, test and send a change. [AGENTS.md](https://github.com/og-response/organza/blob/main/AGENTS.md) is the same for AI agents.
- [SECURITY.md](https://github.com/og-response/organza/blob/main/SECURITY.md): how to report a vulnerability.

## Licence

Apache License 2.0. See [LICENSE](https://github.com/og-response/organza/blob/main/LICENSE) and [NOTICE](https://github.com/og-response/organza/blob/main/NOTICE).
