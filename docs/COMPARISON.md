# Organza and GPUI: a feature comparison

This page compares what Organza and GPUI have in their sources. It does not compare speed. For speed, see [BENCHMARKS.md](../BENCHMARKS.md).

**What is compared.**

- Organza: this repository at the commit that last changed this page; line numbers are from `62c112c` (2 December 2026) unless a row is newer. The crates are `organza`, `organza-shell`, `organza-macos`, `organza-windows`, `organza-linux` and `organza-widgets`; `organza-desktop` is the one of the system. Most rows name the lines for macOS. The windows of Linux run in CI with a software GPU and are not yet tried on a desktop with a real one.
- GPUI Fast: `gpui-fast` at commit `f0a91cf` (1 December 2026). The crates are `gpui`, `gpui_macos`, `gpui_platform` and the others in `crates/`.
- GPUI Fast is a fork of Zed's GPUI. `UPSTREAM:5` names the Zed commit it imports (`a36d4850f3`). Its own code is in `crates/gpui/src/fast/`. When a claim is about the fork only, the row says "Fast". Otherwise the claim is about code that both have. Zed's own repository was not read, so this page does not say what Zed's GPUI lacks.

**How to read it.** Each claim has a file and a line. Organza paths start in `crates/`. GPUI paths start in `crates/` of `gpui-fast`. "W:" is Organza and "G:" is GPUI. "Not found in the sources" means that a search found nothing. It does not prove that the feature is absent. A claim that the code does not show is marked "(docs only)".

GPUI has more features than Organza. Organza is a smaller framework.

## Layout

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Flexbox | yes | yes | W: `organza/src/el.rs:414`, `organza/src/layout.rs:95`. G: `gpui/src/styled.rs:45` |
| Block layout | yes (the default) | yes | W: `organza/src/el.rs:237`. G: `gpui/src/styled.rs:38` |
| Absolute position | yes | yes | W: `organza/src/el.rs:599`. G: `gpui_macros/src/styles.rs:118` |
| Grid | yes. Baseline alignment acts as start | yes | W: `organza/src/el.rs:482`, `organza/src/layout.rs:114`. G: `gpui/src/styled.rs:52`, `gpui/src/styled.rs:752` |
| Direct access to the layout style | yes | not found in the sources | W: `organza/src/el.rs:399` |

## Text

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Wrap, and no-wrap | yes | yes | W: `organza/src/text.rs:210`, `organza/src/el.rs:831`. G: `gpui/src/styled.rs:82` |
| Ellipsis | yes: end, start and middle | yes: end, start and middle | W: `organza/src/el.rs:846`, `:1278` (`truncate_middle`), `organza/src/text.rs:302`. G: `gpui/src/styled.rs:89`, `:97`, `:105`, `gpui/src/style.rs:407` |
| Line clamp | yes | yes | W: `organza/src/el.rs:841`. G: `gpui/src/styled.rs:145`, `gpui/src/style.rs:482` |
| Rich text: several styles in one paragraph | yes: spans set their own font, colour, background, underline and line-through; the size and line height stay the element's | yes | W: `organza/src/rich.rs:98` (`rich_text`), `:14` (`Span`), `organza/src/tree.rs:1284` (`set_rich_text`). G: `gpui/src/elements/text.rs:502`, `gpui/src/text_system.rs:1076` |
| Underline and strikethrough | yes: one rule per line. The IME marked underline is separate | yes | W: `organza/src/el.rs:851`, `:856`, `organza/src/scene.rs:792`. G: `gpui/src/styled.rs:608`, `:619`, `:655` |
| Italic | yes: macOS uses the italic face of the system font and of a named family; a family with none is upright | yes | W: `organza/src/el.rs:846`, `organza-macos/src/coretext.rs:64`. G: `gpui/src/styled.rs:594` |
| Text alignment | yes: left, centre and right per text | yes | W: `organza/src/el.rs:861`, `:865`, `organza/src/text.rs:228`. G: `gpui/src/styled.rs:117` |
| Colour emoji | yes | yes | W: `organza-macos/src/atlas.rs:39`. G: `gpui_apple/src/text_system.rs:424`, `:476` |
| Selecting plain text (not in an input) | yes: `El::selectable`, across elements | not found in the sources: only clickable ranges | W: `organza/src/selection.rs`. G: `gpui/src/elements/text.rs:830` |
| Right-to-left text | partly: the platform shapes it. No bidi reordering or wrapping found | partly: Fast wraps in reading order | W: `organza/src/text.rs:50`. G: `gpui/src/fast/bidi_wrap.rs:1` |

## Text input built in

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Single-line input | yes | partly: a trait and an example, no element | W: `organza/src/el.rs:295`, `organza-widgets/src/text_field.rs:19`. G: `gpui/src/input.rs:26`, `gpui/examples/input.rs:1` |
| Multi-line input | yes | not found in the sources | W: `organza/src/el.rs:943`, `organza/src/text_input.rs:39`. G: the example has no newline handling |
| IME (marked text) | yes | yes: the platform hooks are in the framework | W: `organza-macos/src/view.rs:228`, `:257`. G: `gpui/src/input.rs:45`, `:71`, `gpui/src/platform.rs:2449` |
| Selection, word and line moves | yes | partly: the example has single-step moves | W: `organza/src/edit.rs:125`. G: `gpui/examples/input.rs:19` |
| Undo and redo | yes: Command-Z and Command-Shift-Z in text inputs, and the Edit menu. Typing and deleting merge into steps; 100 are kept | not found in the sources: the doc in `key_dispatch.rs` only names `Undo` as an example action | W: `organza/src/history.rs:52`, `organza/src/text_input.rs:328`, `organza-macos/src/keys.rs:147`, `organza-macos/src/menu.rs:47`. G: `gpui/src/key_dispatch.rs:9` |

## Images and icons

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Raster images with fit (fill, contain, cover) | yes | yes (more fit modes not checked) | W: `organza/src/image.rs:33`, `organza/src/el.rs:275`. G: `gpui/src/elements/img.rs:155` |
| Image sources and decoding | partly: system decoders, a file or bytes | yes: image cache, loading from URIs, GIF example | W: `organza-macos/src/decode.rs:20`. G: `gpui/src/elements/img.rs:38`, `gpui/src/elements/image_cache.rs`, `gpui/examples/gif_viewer.rs` |
| SVG icons | partly: shapes only (path, circle, ellipse, rect, line, polyline, polygon). `transform` makes the load fail | yes: a full SVG renderer | W: `organza/src/icon.rs:49`. G: `gpui/src/elements/svg.rs:30`, `gpui/src/svg_renderer.rs:8`, `gpui/Cargo.toml:97` |
| Built-in icon set | yes: 20 icons | not found in the sources | W: `organza/src/icons.rs:7`, `:48` |
| Animated or transformed SVG | no | yes | G: `gpui/src/elements/svg.rs:69`, `:264`, `:280` |

## Paint and motion

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Shadows | yes: blur and spread, several on a box, inset | yes | W: `organza/src/el.rs:948`, `organza/src/shadow.rs:18`. G: `gpui/src/style.rs:354`, `gpui/src/styled.rs:34` |
| Gradients | partly: linear, two colours, one angle | partly: linear (other kinds not checked) | W: `organza/src/el.rs:690`. G: `gpui/src/color.rs:865` |
| Backdrop blur of an element | yes | not found in the sources. There is a window-level blur | W: `organza/src/el.rs:1036`, `organza-shell/src/blur.rs`. G: `gpui/src/platform.rs:3013`, `:3028` |
| Opacity | yes | yes | W: `organza/src/el.rs:669`, `organza/src/tree.rs:1140`. G: `gpui/src/styled.rs:746` |
| Transforms of an element | yes: scale, translate and rotate | not found for elements. Only for SVG and paths | W: `organza/src/el.rs:714`, `:721`. G: `gpui/src/scene.rs:960`, `:988`, `gpui/src/elements/svg.rs:69` |
| Eased transitions between states | yes: hover, pressed, focus | not found in the sources | W: `organza/src/el.rs:695`, `:726`, `:743`, `:879` |
| Timed and spring animations | yes: curves, springs, enter transitions, timed loops | yes | W: `organza/src/timing.rs:343`. G: `gpui/src/elements/animation.rs:15`, `:96`, `gpui/src/spring.rs:13`, `:472` |
| Custom drawing | yes: lines, polygons, arcs | yes: canvas element, paths | W: `organza/src/canvas.rs:18`, `organza/src/el.rs:267`. G: `gpui/src/elements/canvas.rs`, `gpui/src/window.rs:5315` |
| Gradient text, text shadow | partly: a linear gradient of two colours, no shadow | not found in the sources | W: `organza/src/el.rs:1024` |

## Layers and caching

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Retained tree, changed in place | yes: the whole model | Fast: retained views and a record of what each view read | W: `organza/src/tree.rs:1135`. G: `gpui/src/fast/retained.rs:1` |
| Cached subtree you mark | yes: `.layer()` | yes: `cached` views | W: `organza/src/el.rs:641`. G: `gpui/src/view.rs:41`, `:254` |
| Scroll content cached and moved by offset | yes | Fast: tiles | W: `organza/src/el.rs:626`. G: `gpui/src/fast/layers/mod.rs:1`, `gpui/src/fast/layers/tiles.rs` |
| Idle frame is free | yes: the display link pauses | not found in the sources | W: `organza-macos/src/view.rs:624` |

## Lists and scrolling

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Virtual list, rows of different height | yes | yes | W: `organza/src/list.rs:33`. G: `gpui/src/elements/list.rs:24` |
| Virtual list, rows of one height | yes: `VirtualGrid` with `GridShape::rows` | yes | W: `organza/src/virtual_grid.rs:31`. G: `gpui/src/elements/uniform_list.rs:22` |
| Vertical scroll container | yes | yes | W: `organza/src/el.rs:646`. G: `gpui/src/elements/div.rs:1583` |
| Horizontal scroll container | yes | yes | W: `organza/src/el.rs:652` (`overflow_x_scroll`), `:658` (`overflow_scroll`, both ways). G: `gpui/src/elements/div.rs:1577` |
| Scroll position from code, scroll events | yes | yes | W: `organza/src/input.rs:492` (`scroll_to`), `:499` (`scroll_to_x`), `organza/src/el.rs:918` (`on_scroll`). G: `gpui/src/elements/div.rs:1597`, `:4417` |

## Overlays

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Overlay above the page, modal or not | yes | yes: `deferred` | W: `organza/src/overlay.rs:14`, `:59`. G: `gpui/src/elements/deferred.rs:7` |
| Anchored to a node, kept in the window | yes | yes | W: `organza/src/anchor.rs`, `organza/src/overlay.rs:22`. G: `gpui/src/elements/anchored.rs:39` |
| Tooltip | yes | yes | W: `organza-widgets/src/tooltip.rs:48`. G: `gpui/src/elements/div.rs:722`, `:759` |
| Dialog in the framework | yes: a widget | not found in the sources. There is a native prompt | W: `organza-widgets/src/dialog.rs:26`. G: `gpui/src/platform.rs:1329` |
| Focus returns after a modal closes | yes | not found in the sources | W: `organza/src/overlay.rs:30`, `:67` |

## Focus and keyboard

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Tab and Shift-Tab order | yes: tab index (negative skips Tab), then tree order | yes: tab index and tab stop | W: `organza/src/focus.rs:156`, `:114`. G: `gpui/src/elements/div.rs:824`, `:833`, `gpui/src/tab_stop.rs` |
| Focus paint (ring, colours) | yes | yes (example) | W: `organza/src/el.rs:879`, `:897`. G: `gpui/examples/focus_visible.rs` |
| Key handlers on nodes | yes: bubbling | yes | W: `organza/src/el.rs:905`, `organza/src/focus.rs:81`. G: `gpui/src/elements/div.rs:520`, `:1180` |
| Key bindings and named actions | partly: key sequences and chords that run closures, per node or per app (`Keymap`). No named actions, and no keymap file | yes | W: `organza/src/keymap.rs`. G: `gpui/src/action.rs:24`, `gpui/src/keymap/binding.rs:10`, `gpui/src/elements/div.rs:482`, `:854` |
| Keys with non-Latin layouts | yes | yes (keyboard mapper) | W: `ROADMAP.md:16` (docs only), `organza-macos/src/keys.rs`. G: `gpui/src/platform/keyboard.rs` |

## Drag and drop

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Drag inside the app | yes: a value with `drag_value`, `on_drop` by type, `on_drop_over`, Escape cancels; no drag view | yes: payload, drag view, drop target | W: `organza/src/drop.rs`, `organza/src/el.rs` (`drag_value`, `on_drop`). G: `gpui/src/elements/div.rs:592`, `:639`, `:1238`, `gpui/examples/drag_drop.rs` |
| Files dragged in from outside | yes: `on_drop::<Files>` and `on_drop_over`; no drag view. Tried with a real file manager on X11 and Wayland (Thunar) | yes | W: `organza/src/drop.rs`, `organza-macos/src/view.rs` (`performDragOperation:`), `organza-windows/src/files.rs`, `organza-linux/src/x11/drag.rs`. G: `gpui/src/interactive.rs:715`, `:758`, `gpui/src/elements/div.rs:331` |
| Files dragged out to other applications | yes: `on_drag_out` and `Ui::drag_files_out`, on macOS, Windows, X11 and Wayland; copied or, except on macOS, linked, never moved. On Wayland not where another window covers the page | not looked for | W: `organza/src/drop.rs`, `organza-macos/src/files_out.rs`, `organza-windows/src/files_out.rs`, `organza-linux/src/x11/drag.rs`, `organza-linux/src/wayland/data.rs` |

## Clipboard and cursors

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Clipboard text | yes: for text inputs | yes | W: `organza/src/edit.rs:68`, `organza-macos/src/clipboard.rs:11`. G: `gpui/src/platform.rs:631`, `:632` |
| Clipboard images, paths, rich items | partly: files, on macOS. No images | yes | W: `organza-macos/src/clipboard.rs:36`. G: `gpui/src/platform.rs:3218`, `:3259`, `:3393` |
| Cursor shapes | yes: 28, among them no pointer. A system without one shows the nearest that it has | yes: many | W: `organza/src/input.rs:10`. G: `gpui/src/platform.rs:3130` |

## Ready-made widgets in the framework

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Widgets with a theme (button, text field, checkbox, switch, slider, select, dialog, tooltip, scroll area) | yes: light and dark. Since 29 December also tabs, segmented control, radio group, progress bar, spinner, accordion, popover, drawer, toasts, table, tree, combobox, number field, calendar, date picker, split pane, command palette, icon button, text area, card, divider, avatar, badge, key cap, meter, rolling number, skeleton, callout and empty state, and since 30 December a multi select, a time field, a one-time code field, a field with a label, a hint and an error, a question before something is done, toggle buttons, a button with a menu, a rating, a shortcut field, a sidebar, a toolbar, a status bar, a breadcrumb, pages with numbers, a stepper, a hover card, a description list, a chart, a diff, a carousel, a settings page, a chat and a dock with panels to move, which were not looked for in GPUI. [Kind by kind](COMPONENTS.md) | not found in the sources: GPUI ships elements, not widgets | W: `organza-widgets/src/lib.rs:40`, `organza-widgets/src/theme.rs:39`, `:57`. G: search of `gpui/src` found no button, checkbox, switch, slider or dialog type |
| Dark appearance | yes | yes | W: `organza-macos/src/lib.rs:115`. G: `gpui/src/platform.rs:457` |

## Accessibility

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Access tree in the framework | yes: roles, labels, values, press, adjust, set text | yes: AccessKit tree | W: `organza/src/access.rs:163`, `:193`, `:200`, `:209`. G: `gpui/src/fast/a11y.rs:1`, `gpui/src/_accessibility.rs`, `gpui/Cargo.toml:64` |
| Screen reader on macOS | partly: tested headless only. Not tried by hand | yes (AccessKit in the macOS crate). Hand tests not known | W: `organza-macos/src/access_element.rs:137`, `README.md:72`. G: `gpui_macos/Cargo.toml:27`, `gpui_macos/src/window.rs` |
| Screen reader on Windows | partly: UI Automation, tested against the system's client. Not tried by hand with Narrator | yes (AccessKit). Hand tests not known | W: `organza-windows/src/access.rs`. G: `gpui_windows/src/window.rs` |
| Screen reader on Linux | partly: AT-SPI, tested through the library that screen readers use. Not tried by hand with Orca | yes (AccessKit). Hand tests not known | W: `organza-linux/src/access.rs`. G: `gpui_linux/src/linux/x11/window.rs` |
| Selecting text with a screen reader | partly: in inputs, on macOS, Windows and Linux. New: its tests have not run yet | not found in the sources | W: `organza-macos/src/access_text.rs`, `organza-windows/src/access/text.rs`, `organza-linux/src/access.rs` |

## Windows, menus and the system

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| More than one window | yes: `Ui::open_window`, on macOS, Windows and Linux | yes. On the web: one window | W: `organza/src/windows.rs`. G: `gpui/src/app.rs:1696`, `gpui_web/src/gpui_web.rs:1` |
| Menu bar | partly: the app adds menus between Edit and Window, with items, separators and shortcuts (macOS); the App, Edit and Window menus are fixed | yes: the app defines menus | W: `organza/src/menu.rs:17`, `organza-macos/src/menu.rs:67`. G: `gpui/src/platform/app_menu.rs:76`, `gpui/src/app.rs:3072` |
| Dock menu | not found in the sources | yes | G: `gpui/src/app.rs:3083` |
| Context menu | yes: a widget, `Theme::open_menu`, with submenus and check marks | not found in the sources | W: `organza-widgets/src/menu.rs:99` |
| System notifications | yes: `Ui::notify_with`, on macOS, Windows and Linux. A click comes back to the page | yes (macOS code found) | W: `organza/src/notification.rs`, `organza-macos/src/notifications.rs`, `organza-windows/src/notifications.rs`, `organza-linux/src/notifications.rs`. G: `gpui/src/platform.rs:575`, `gpui_macos/src/system_notifications.rs:1` |
| File open and save dialogs | yes: `Ui::choose_files`, with types of files and a folder to start in. Tested with a real dialog on Windows; on macOS and Linux not yet tried by hand | yes | W: `organza/src/file_dialog.rs`, `organza-windows/src/file_dialog.rs`, `organza-macos/src/file_dialog.rs`, `organza-linux/src/file_dialog.rs`. G: `gpui/src/platform.rs:485`, `:489` |
| Embedding a native view | not found in the sources | yes (Fast) | G: `README.md:7` of `gpui-fast`, `gpui/src/fast/composition.rs` |

## Async and state

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Async tasks and executors | partly: `on_main` sends a closure to the main thread. No executor | yes: foreground and background executors | W: `organza-macos/src/lib.rs:110`. G: `gpui/src/executor.rs:19`, `:27`, `:44` |
| Timers | yes: `wake_at` | yes (executor timers; not checked in detail) | W: `organza/src/tree.rs:655`. G: `gpui/src/executor.rs` |
| Entities, observers, events | no | yes | G: `gpui/src/app/entity_map.rs:521`, `gpui/src/app/context.rs:63`, `:93`, `:216` |
| Setters on a retained tree | yes: this is the state model | no: views render again. Fast skips views whose inputs did not change | W: `organza/src/tree.rs:1135`, `:1140`, `:1182`, `organza/src/el.rs:116`. G: `gpui/src/fast/retained.rs:1` |

## Tests and tools

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| Headless runs with keys and frames | yes | yes | W: `organza-macos/src/headless.rs:37`, `:58`, `:63`, `organza/src/lib.rs:20`. G: `gpui/src/app/test_context.rs:35`, `:624`, `:882` |
| Fake text backend for tests | yes | yes: test platform | W: `organza/src/text.rs:447`. G: `gpui/src/platform/test.rs` |
| Snapshot to an image | yes: PNG | yes: render to image, macOS visual tests | W: `organza-macos/src/lib.rs:215`, `organza-macos/src/png.rs:30`. G: `gpui/src/window.rs:3296`, `gpui/src/platform/visual_test.rs:1` |
| Hot reload | yes: the page changes and keeps its state | yes | W: `organza-reload/src/lib.rs`. G: `gpui/src/hot_reload.rs` |
| Inspector | yes: in a window of its own | yes | W: `organza-devtools/src/inspector.rs`. G: `gpui/src/inspector.rs` |
| An AI agent uses the running app | yes: an MCP server | not looked for | W: `organza-devtools/src/mcp.rs` |
| Profiler | not found in the sources | yes | G: `gpui/src/profiler.rs` |
| `unsafe` in the core | none: `forbid(unsafe_code)` | not forbidden; `unsafe` appears in `window.rs` | W: `organza/src/lib.rs:56`. G: `gpui/src/window.rs` (2 uses) |

## Platforms, licence, publishing

| Feature | Organza | GPUI | Where |
| --- | --- | --- | --- |
| macOS | yes | yes | W: `organza-macos/src/lib.rs`. G: `gpui_platform/src/gpui_platform.rs:65` |
| Windows | yes: Win32, Direct3D 11 and DirectWrite, without another crate | yes | W: `organza-windows/src/lib.rs`. G: `gpui_platform/src/gpui_platform.rs:66` |
| Linux (Wayland, X11) | yes: Wayland, X11 and Vulkan, without another crate. Runs in CI with a software GPU, not yet on real hardware | yes | W: `organza-linux/src/lib.rs`. G: `gpui_platform/src/gpui_platform.rs:71` |
| Web | yes: one page, WebGPU, new. Used in Chrome | yes: one window | W: `organza-web/src/lib.rs`. G: `gpui_web/src/gpui_web.rs:1` |
| iOS | yes: one page, new. Used in the simulator | yes: a crate exists | W: `organza-macos/src/ios.rs`. G: `gpui_platform/src/gpui_platform.rs:64` |
| Android | yes: one page, new. Used in the emulator | not found in the sources | W: `organza-linux/src/android.rs` |
| Licence | Apache-2.0 | Apache-2.0 | W: `Cargo.toml:7`. G: `gpui/Cargo.toml:8`, `README.md` ("License") |
| Crate published | no (README says so; version is `0.1.0`) | yes, as `gpui-fast`, by the README. The registry was not checked. `crates/gpui` has `publish = false` | W: `README.md:97`, `Cargo.toml:8`. G: `README.md:3`, `docs/releasing.md:3`, `gpui/Cargo.toml:7` |

## Where Organza is ahead

Each point is in the tables above.

- Ready-made themed widgets (button, text field, checkbox, switch, slider, select, dialog, tooltip, scroll area) are in the framework. None were found in GPUI.
- A text input is an element, with single-line and multi-line editing, IME and the system clipboard. GPUI has the trait and a single-line example.
- Eased transitions between hover, pressed and focus paints are one call. No equivalent was found in GPUI.
- Elements can be scaled, turned and translated. Hit testing follows the transform. GPUI has transforms only for SVG and paths.
- The core forbids `unsafe` code.
- A page is described by its state, as in GPUI, or its tree is changed in place with setters, where no view renders again.
- The focus returns to its place when a modal overlay closes.

## Where GPUI is ahead

- Platforms tried on real hardware: Linux and the web. Organza's window on Linux runs in CI with a software GPU, and its versions for a browser, iOS and Android are new.
- Named actions, so bindings can be listed and loaded from a file.
- Drag preview pictures: the picture that follows the pointer during a drag.
- Clipboard images, and files on Windows and Linux.
- A dock menu.
- A full SVG renderer and an image cache with loading from URIs.
- Executors for async work, and entities with observers.
- Embedding a native view.
- Profiler.
