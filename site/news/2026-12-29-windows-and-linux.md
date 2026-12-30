---
title: Windows and Linux windows of our own
about: Organza now opens, draws and reads out its windows on Windows and Linux without another crate.
---
Until now Organza drew with its own code only on macOS. On Windows and Linux it used `wgpu`, `winit` and `cosmic-text`. Two new crates take their place:

- `organza-windows` has a Win32 window, a Direct3D 11 renderer and DirectWrite text.
- `organza-linux` has a Wayland or X11 window, a Vulkan renderer, and text with the system's HarfBuzz, FreeType and fontconfig.

An app changes nothing. `organza-desktop` is the crate of the system it runs on.

## What an app gets

- Only what changed in a frame is drawn, with a GPU and without one.
- Screen readers read the page and use its controls, and walk the text of an input by letters, words and lines.
- `Ui::choose_files` opens the system's own dialogs to open and save files.
- Files can be dropped on the window, and they go to the element under the pointer.

## What to know

The Linux window runs in our tests with a software GPU. We have not tried it on a desktop with a real one yet. If you do, [tell us how it went](https://github.com/og-response/organza/issues).
