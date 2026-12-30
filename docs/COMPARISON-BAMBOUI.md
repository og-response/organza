# Organza and BamboUI: a comparison

[BamboUI](https://github.com/Scrakk-Team/bamboui) is a library for C++20 that draws native windows on the GPU, as Organza
does for Rust. It is public since 23 December 2026.

**What is compared.** BamboUI at commit ed4e365 of 30 December 2026, version 0.0.1, and this repository on the same day.
Nothing in its sources was changed.

## In short

| | Better | By how much |
| --- | --- | --- |
| CPU time for a frame, without a GPU | Organza | 2.9 to 3.2 times less on Linux, 3.7 to 5.2 times on Windows |
| Frames a second, of 60 that are due | Organza on Windows | 57 to 59 against 48 to 51. On Linux BamboUI draws 59.8 and Organza 59.5 |
| Memory of a busy page | Organza | about half on Linux, 10 MB against 81 to 98 on Windows |
| From the start to the window | Organza | 21 to 28 ms against 214 on Linux, 46 to 50 against 106 to 110 on Windows |
| What an app ships | Organza | 1.8 MB against 30 on Linux, 1.2 against 63 on Windows |
| Systems, screen readers, the keyboard, several windows | Organza | see [the table](#what-each-one-has) |
| Effects, 3D, shaders of the app's own | BamboUI | see [the table](#what-each-one-has) |

Neither was measured with a real GPU, and not on a Mac: BamboUI's authors have not tried it there.

## The same two pages in both

BamboUI has two benchmark programs, `random_bench` and `deep_tree_bench`. They ran as its authors wrote them, on its fast
way: bindings that change nodes in place. [The same two pages](../bench/bamboo/src/main.rs) were written for Organza, with
the same seed, texts, sizes and colours. Both change the page 60 times a second in a window of 1080 × 760.

- **25 cards and 32 bars.** Every frame changes numbers, bars and colours all over the page.
- **A tree of 12 levels** with 383 elements. Every frame changes the texts, bars and borders of its 32 leaves.

Each cell is the median of five rounds of six seconds, with the smallest and the largest value. The system counted the
time and the memory of the whole process from outside. The programs ran one at a time, in alternating order.

### Linux

A machine of GitHub with 4 threads, Ubuntu 24.04, X11 in Xvfb. Vulkan is Mesa's lavapipe, so the processor draws and its
time is in the numbers.

| | BamboUI, cards | Organza, cards | BamboUI, tree | Organza, tree |
| --- | --- | --- | --- | --- |
| Frames a second, of 60 | **59.8** (59.8–59.9) | 59.5 (59.3–59.5) | **59.8** (59.8–59.9) | 59.5 (59.2–59.5) |
| CPU time for a frame, ms | 4.91 (4.83–5.09) | **1.71** (1.60–1.79) | 45.46 (45.07–45.88) | **14.06** (13.92–14.24) |
| CPU while it moves, % of a core | 29.4 (28.9–30.4) | **10.1** (9.5–10.6) | 271.9 (269.8–274.8) | **83.6** (82.7–84.6) |
| Private memory while it moves, MB | 44.2 (43.9–70.6) | **23.6** (23.5–27.0) | 50.8 (50.7–53.1) | **24.5** (24.1–24.5) |
| The same with a part of what is shared (PSS), MB | 141.1 (140.8–174.8) | **76.5** (76.3–82.3) | 147.6 (147.6–147.7) | **77.3** (76.9–77.4) |
| Private memory at rest, MB | 40.8 (40.6–41.0) | **23.3** (23.3–23.4) | 44.0 (43.8–44.1) | **23.2** (23.2–23.3) |
| CPU at rest, % of a core | 0.00 (0.00–0.17) | 0.00 | 0.17 (0.00–0.17) | 0.00 |
| From the start to the window, ms | 214 (200–227) | **28** (21–29) | 214 (207–221) | **21** (20–29) |

### Windows

A machine of GitHub with 4 threads, Windows Server 2025. Both draw with Microsoft's software adapter.

| | BamboUI, cards | Organza, cards | BamboUI, tree | Organza, tree |
| --- | --- | --- | --- | --- |
| Frames a second, of 60 | 51.3 (51.1–53.4) | **58.8** (58.7–58.8) | 48.2 (47.4–48.5) | **57.2** (56.5–58.6) |
| CPU time for a frame, ms | 5.50 (4.92–6.00) | **1.06** (0.62–1.11) | 71.64 (70.39–74.32) | **19.53** (19.08–22.77) |
| CPU while it moves, % of a core | 28.1 (25.3–32.0) | **6.2** (3.6–6.5) | 346.7 (339.3–352.3) | **113.8** (111.7–128.9) |
| Private memory while it moves, MB | 80.5 (80.0–84.4) | **9.8** (8.9–10.3) | 97.8 (96.7–99.4) | **10.8** (10.6–13.0) |
| Private memory at rest, MB | 75.5 (75.3–76.9) | **5.4** (5.4–6.2) | 81.4 (80.3–82.0) | **5.5** (5.4–5.9) |
| CPU at rest, % of a core | 0.00 (0.00–0.26) | 0.00 | 0.00 | 0.00 |
| From the start to the window, ms | 106 (104–109) | **46** (45–54) | 110 (107–115) | **50** (48–60) |

### What an app ships

| | BamboUI | Organza |
| --- | --- | --- |
| Linux, program and its library, stripped, MB | 30.35 | **1.76** |
| Windows, program and its library, MB | 63.29 | **1.15** |
| Libraries of the system that it names, on Linux | 11, with GLib, ICU and OpenSSL | 3: those of C and of mathematics |

A program of BamboUI needs its library beside it. Organza is inside the program. On Linux Organza loads Vulkan, HarfBuzz,
FreeType, Fontconfig and the display's own library when it starts, which are part of a desktop. They are in no count here.

### What this does not show

- **A real GPU.** With one, the largest part of the work on the tree leaves the processor on both sides. How much is then left
  of the distance was not measured.
- **Two pages only**, and BamboUI's own at that. No long list, no scrolling, no text input.
- **The font is not the same.** BamboUI brings Inter, and Organza takes the font of the system. The pictures of both pages were
  compared by eye and are the same but for the letters.
- **On Windows the screen was smaller than the window**, 1024 × 768, for both.
- **How they were built:** BamboUI as its CI does it, `Release`; Organza with the profile `ship` of this repository, which the
  [guide](GUIDE.md#a-smaller-program-file) describes.
- Machines of GitHub share their hardware with others. Compare within one table only.

The [summaries](../bench/results/2026-12-30-1500-bamboo) are in the repository.
[`bench/bamboo/pages.py`](../bench/bamboo/pages.py) measures, and
[the workflow](../.github/workflows/bamboo.yml) shows how both are built.

## What each one has

What BamboUI has is taken from its documents and sources.

| | BamboUI | Organza |
| --- | --- | --- |
| Language | C++20 | Rust. The core forbids `unsafe` |
| Age | public since 23 December 2026, version 0.0.1 | version 0.1.0 |
| Licence | Apache-2.0 | Apache-2.0 |
| What it draws with | WebGPU, through Google's Dawn | Metal, Direct3D 11, Vulkan and, in a browser, WebGPU, without a library between |
| Linux | yes, tested by its authors | yes, not yet tried on a desktop with a real GPU |
| Windows | yes | yes |
| macOS | partly: prepared in the sources, not tested | yes |
| In a browser, on iOS and on Android | no | yes, new: used in the simulators, not yet on a real phone |
| Screen readers | no. Its documents say so | yes, on all of these systems |
| The Tab key moves between the controls | no. A button, a checkbox and a menu answer to the mouse only | yes, and every control has its keys |
| Input methods, for Chinese, Japanese and others | partly: on Linux with IBus. The code for Windows and macOS is prepared and untested | yes, on macOS, Windows and Linux, with Wayland |
| More than one window | no | yes |
| File dialogs | partly: choosing one file, on Linux | macOS, Windows and Linux |
| Notifications | no | macOS, Windows and Linux |
| Ready controls | 18 of the [65 kinds that we looked for](COMPONENTS.md) | all of them |
| Terminal | yes | yes, on macOS, Windows and Linux |
| Code editor | yes | yes |
| Colour picker | yes | yes |
| 3D scenes | yes | no |
| Shaders of the app's own | yes | no |
| Ready effects | 116 animations, and moving backgrounds such as an aurora and particles | springs, curves and a ready motion for each control |
| The page changes while the program runs, after an edit of the code | yes | yes, and it keeps its state |
| A window that inspects the page | yes | no |
| HTML and CSS turned into code | yes, a tool for the first draft | no |
| Used from C | yes | no |

The 18 kinds of BamboUI: button, checkbox, switch, select, slider, text field, text area, colour picker, code
editor, split pane, scroll area, card, menu, dialog, tooltip, rolling number, diff and Markdown. It has no radio group,
tabs, accordion, table, tree, calendar, progress bar or toast.

In short: BamboUI is ahead where a page should impress: effects, 3D and an app's own shaders. It also has a window that
inspects the page. Organza is ahead in what an app for everyone needs: more systems, screen readers, the keyboard, several
windows, tables and dates. Both have a terminal, a code editor and changes without a restart.
