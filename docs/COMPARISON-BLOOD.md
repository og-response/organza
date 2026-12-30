# Organza and Blood: a comparison

[Blood](https://github.com/anomalyco/blood) is a programming language. Its library `ui` draws native windows on the
GPU, as Organza does. Organza is a library for Rust. So this page compares two things: `ui` with Organza, and Blood with
Rust as the language an app is written in.

**What is compared.** Blood v0.0.26 (28 December 2026) with the documents of its `dev` branch on 29 December 2026.
Organza is this repository on 29 and 30 December. What Blood has is taken from its documents. The measurements use its
released compiler and the sources of `ui` at v0.0.26.

## In short

| | Better | By how much |
| --- | --- | --- |
| CPU time for a frame of a busy page | Organza | 3 times less on a Mac, 10 to 17 on Linux and 37 on Windows without a GPU |
| Frames a second without a GPU | Organza | 63 to 120 against 14 to 96, but for one scene that needs only 32 |
| Memory of a busy page | Organza | 24 to 78 % less on the machines of GitHub, 2 to 12 % on a Mac with an M5 Max |
| Size of the program | Organza | 31 % smaller on macOS, 28 % on Windows and as large on Linux, where Blood's needs a library of 9.33 MB beside it |
| Ready controls | Organza | all 65 kinds that we looked for, against 31 |
| Checking an app | Blood | 1.1 to 1.7 times sooner from nothing, 1.7 to 9 times after an edit |
| Building an app for development | neither | after a changed text level on macOS and Linux, and Blood 1.4 times sooner on Windows |
| Building a small program | Rust | 1.2 to 5.8 times sooner, but not after a comment on macOS and Linux |
| Speed of the language | neither | within 5 % on average |
| Regular expressions, TOML, Markdown | Blood | 1.6 to 3.5 times faster than the usual crates, and 1.6 to 1.9 times than Organza's own reader of Markdown |
| A page that follows from its state | neither | both have it, Organza since 30 December. See [the counter](#a-button-that-counts) |
| Screen readers | Organza | both have them on macOS, Windows, iOS, Android and in a browser. Blood has none on Linux |

The two sections that follow are of a Mac with an M5 Max, measured before Organza's node became smaller.

## The same small app in both

The app is a file browser with two panes. Each pane has a path field, a search field, a sort button, 50 rows a page and
a status line. The Blood version was there first, and the Organza version was written to match it. Both opened the same
two folders, one with 1000 files.

Mac with an M5 Max, macOS 27.2.1, one display of 3440 × 1440 at scale 1. Five rounds, one program at a time, in
alternating order. Each cell is the median, with the smallest and the largest value.

| | Blood `ui` | Organza |
| --- | --- | --- |
| Memory at rest (physical footprint), MB | 38.0 (37.5–38.4) | **34.9** (32.6–35.9) |
| Peak memory, at the start, MB | 191.6 (191.1–191.9) | **188.5** (186.5–189.5) |
| Resident memory, MB | 100.9 (100.5–101.4) | 99.5 (94.3–101.5) |
| CPU time up to three seconds after the window shows, ms | 163 (144–221) | 152 (121–171) |
| CPU time at rest, ms a second | 0.26 (0.13–0.30) | 0.36 (0.20–4.04) |
| From the start to the window, ms | 179 (151–408) | 193 (154–203) |
| Program file, MB | 1.69 | **1.39**, or 1.21 built for size |
| Lines of source | 267 | 271 |

In short: Organza took about 3 MB less, 8 % at rest. In the times the ranges overlap. By the median Blood is ahead from
the start to the window and at rest, and Organza up to three seconds after the window shows.

Measured again the same evening, three rounds, with other programs busy: 33.0–34.0 MB at rest for Organza and 39.0–46.2
for Blood.

What this does not show:

- It is one simple window at rest. Scrolling, long lists and the GPU are in the next part.
- Organza's window was 32 px taller: Blood counts the title bar in the height of 720. Its larger picture counts against it.
- The Blood program was built, as its README says, with `blood build` and no other options. The Organza one was measured
  as a `release` build. Its file is that of the first three lines that the [guide](GUIDE.md#a-smaller-program-file)
  gives for an app that ships, with the same speed: with debug symbols and thin LTO it is 1.96 MB. The guide has smaller
  settings since. They are measured with the busy pages below, not with this app.
- Blood publishes no memory or GPU numbers for `ui`. Its own benchmark of `ui` runs without a window.

## The same busy pages in both

These are the nine scenes of `organza-perf`, the ones used against GPUI, written again for Blood: the same texts, data,
sizes and colours. Each cell is Blood / Organza, the median of five rounds, for one drawn frame. Memory is the whole
process. An asterisk means that the ranges of the two overlap.

| Scene | Instructions, millions | CPU time, ms | GPU time, ms | Memory, MB |
| --- | --- | --- | --- | --- |
| Spinner | 3.2 / 0.5 | 0.31 / 0.20 | 0.85 / 0.54 | 188 / 170 |
| Scroll the sidebar | 4.2 / 0.6 | 0.35 / 0.15 | 0.91 / 0.55\* | 188 / 171 |
| Scroll a page | 4.1 / 0.6 | 0.34 / 0.16 | 0.85 / 0.53\* | 188 / 170 |
| Scroll a table | 5.5 / 0.8 | 0.61 / 0.20\* | 0.98 / 0.60 | 178 / 170 |
| Refresh a table | 6.6 / 0.8 | 0.72 / 0.23 | 0.98 / 0.51 | 176 / 170 |
| Scroll a list | 5.7 / 0.5 | 0.43 / 0.20 | 0.70 / 0.54\* | 174 / 170 |
| Trading: quotes | 20.0 / 2.9 | 1.67 / 0.47 | 1.06 / 0.66\* | 197 / 180 |
| Trading: scroll | 20.3 / 2.1 | 1.44 / 0.50 | 0.99 / 0.60 | 204 / 179 |
| Trading: hover | 13.9 / 1.8 | 0.96 / 0.33 | 1.10 / 0.52 | 197 / 179 |

In short: Organza did less work in all nine scenes. It ran 6 to 11 times fewer instructions and took 1.6 to 3.6 times
less CPU time and 1.3 to 2.1 times less GPU time. It used 4 to 25 MB less memory. On the CPU the ranges overlap in one
scene, on the GPU in four.

Why: Blood lays the pages out again only where the state changed, but it builds the list of everything on the screen
again for each frame, even when only a spinner moves. Organza changes the nodes that differ and keeps the rest.

How it was measured:

- Mac with an M5 Max. One program at a time, in alternating order, 1.5 seconds each after a warm-up. macOS counted the
  instructions, the CPU time, the GPU time and the memory from outside, in the same way for both.
- There was no window. Each program had a turn 120 times a second, and drew a page of 1280 × 820 into a texture when
  something had changed. So the cost of showing a window is left out for both.
- In a window, one round gave Organza 4 to 7 times fewer instructions. That is a smaller gap, because showing the
  picture costs both the same.
- Both kept their 120 frames a second. The quotes come every 16 ms: Blood drew them 55 times a second and Organza 63,
  because the Blood version counts the 16 ms from the turn that handled the last one.
- Other programs were running, so the times spread. The number of instructions hardly did: 6 % at most.
- Organza was measured as it was about an hour before the last changes of that day. One round with the last code gave the
  same number of instructions within 4 %, and about 20 % fewer in the first three scenes.

What to keep in mind:

- We wrote both. The Blood version uses what `ui` offers against needless work: remembered regions, a virtual list,
  scrolling by painting alone. Someone who knows Blood better may still make it faster.
- `ui` does not wrap a row of items, so the Blood version works out the lines of the component page itself.
- Blood sends changes to the tree for screen readers with each change. On a Mac Organza builds that tree when a reader
  asks.
- On a display of 240 Hz, Blood's window asks macOS for 120 frames a second at most. Organza's drew 208 to 230.
- In a window that animates, macOS wakes both about once for each frame: Organza 1.2 times and Blood 1.1. Until 30
  December it was 2.2 times for Organza. On macOS 14 and later Metal's own display link, `CAMetalDisplayLink`, now paces a
  long animation. It costs about 4 MB while the animation runs. A window at rest has no frames, and so no wake-ups.

## The same pages on three systems

The same nine scenes on the machines of GitHub, on the evening of 30 December 2026, five rounds of two seconds. Each
cell is Blood / Organza. Linux and Windows have no GPU there: the processor draws, so the CPU time is all the work of a
frame. The Mac is a virtual one with three cores. An asterisk means that the ranges of the two overlap.

CPU time for a frame, in ms:

| Scene | Mac | Linux | Windows |
| --- | --- | --- | --- |
| Spinner | 0.86 / 0.33 | 89.43 / 0.37 | 176.64 / 0.26 |
| Scroll the sidebar | 1.03 / 0.42 | 90.62 / 11.33 | 176.19 / 10.75 |
| Scroll a page | 1.53 / 0.33 | 89.77 / 10.91 | 177.99 / 10.62 |
| Scroll a table | 1.63 / 0.93\* | 128.57 / 15.08 | 254.57 / 15.86 |
| Refresh a table | 3.49 / 0.80 | 125.05 / 2.67 | 247.70 / 1.23 |
| Scroll a list | 1.36 / 0.65\* | 72.40 / 9.17 | 138.17 / 8.72 |
| Trading: quotes | 5.79 / 2.08 | 136.89 / 14.94 | 257.85 / 16.41 |
| Trading: scroll | 7.12 / 1.79 | 136.46 / 9.86 | 262.16 / 9.71 |
| Trading: hover | 6.21 / 1.55 | 136.11 / 8.79 | 257.83 / 8.34 |
| **Blood ÷ Organza, geometric mean** | **3.0** | **16.6** | **36.9** |

Frames a second, of 120 that were asked for, and memory in MB:

| Scene | Mac | | Linux | | Windows | |
| --- | --- | --- | --- | --- | --- | --- |
| | Frames | Memory | Frames | Memory | Frames | Memory |
| Spinner | 55 / 54\* | 37 / 16 | 43 / 120 | 56 / 33\* | 20 / 117 | 71 / 16 |
| Scroll the sidebar | 52 / 50\* | 37 / 17 | 42 / 120 | 57 / 34 | 20 / 116 | 70 / 19 |
| Scroll a page | 52 / 48\* | 37 / 16 | 42 / 120 | 56 / 34 | 20 / 116 | 70 / 19 |
| Scroll a table | 60 / 53\* | 25 / 17 | 30 / 120 | 49 / 35 | 15 / 115 | 59 / 20 |
| Refresh a table | 16 / 18\* | 24 / 17 | 28 / 32 | 48 / 34 | 15 / 32 | 60 / 18 |
| Scroll a list | 60 / 48\* | 22 / 17 | 52 / 120 | 48 / 34 | 26 / 116 | 59 / 20 |
| Trading: quotes | 20 / 40 | 43 / 22 | 27 / 63 | 64 / 44 | 14 / 63 | 76 / 29 |
| Trading: scroll | 54 / 53\* | 51 / 23 | 26 / 111 | 67 / 44 | 14 / 115 | 97 / 30 |
| Trading: hover | 53 / 53\* | 44 / 22 | 27 / 108 | 64 / 44 | 14 / 112 | 76 / 28 |

The program, built as an app that ships and without its tables for a debugger:

| | Blood | Organza |
| --- | --- | --- |
| macOS | 1.80 MB | **1.25 MB** |
| Windows | 1.88 MB | **1.36 MB** |
| Linux | 1.73 MB, and `libwgpu_native.so` of 9.33 MB beside it | 1.73 MB, and the libraries that a desktop has |

What this shows and what not:

- Without a GPU the difference is large because Organza draws again only the part of the window that changed. Blood
  draws the whole one. With a GPU we measured both only on a Mac.
- The new quotes come every 16 ms and the table changes every 33 ms, so more frames have no use there.
- The virtual Mac gives a program about half of the frames it asks for. Its frame rates say little.
- Nobody saw these windows: both programs drew into a texture. We measured Windows with a real GPU against GPUI, not
  against Blood.
- The numbers move from one run to the next, as the machines differ. A second run of the same version gave 2.8 on the
  Mac, 9.7 on Linux and 38 on Windows. In nine or more runs the mean was 2.4 to 3.1 on the Mac, 9.7 to 17 on Linux and
  33 to 41 on Windows.
- That evening Organza's node had become smaller, 368 bytes in place of 904. The version from before it ran at the same
  time: on average the new one takes 8 % less memory in these scenes on the Mac, 4 % on Windows and 2 % on Linux. The
  time of a frame differs by no more than between two runs. The program of the new version, which has more in it than the
  smaller node, is 0.02 to 0.04 MB larger.
- Organza was built with the [settings](GUIDE.md#a-smaller-program-file) for a small file. They make a frame 10 to 14 %
  more work for the CPU, which is in these times.

## The libraries

| | Blood `ui` | Organza |
| --- | --- | --- |
| How a page is written | `draw` describes the whole window for a state, and `on` changes the state | the same with a `View`, for a whole window or a part of it. Or elements are mounted once, and setters change the nodes that differ |
| macOS | yes, Metal | yes, Metal |
| Windows | experimental, Direct3D 12 | yes, Direct3D 11 |
| Linux | yes, through `wgpu-native`, a library of 9.33 MB to install separately | yes, Vulkan, not yet tried on a desktop with a real GPU |
| In a browser | yes, WebGPU; a canvas in 2D where there is none | yes, WebGPU |
| iOS and Android | yes | yes, new: used in the simulators, not yet on a real phone |
| Screen readers in a browser and on phones | yes | yes, new: what the system tells them is tested, and nobody has listened yet |
| More than one window | yes | yes, on macOS, Windows and Linux |
| A number whose digits roll | yes | yes |
| Notifications | macOS | macOS, Windows and Linux |
| File dialogs | macOS and Windows | macOS, Windows and Linux |
| Screen readers on Linux | no | yes |
| Input methods under Wayland | no | yes |
| Ready controls | 31 of the 65 kinds that we looked for | All of them. Only it has a table, a tree, a combobox, a number field, a calendar, a date picker, a colour picker, a time field, a one-time code field, a field with a label, a hint and an error, a split pane, a command palette, a sidebar, a toolbar, a status bar, a breadcrumb, pages with numbers, a stepper, a toggle button, a button with a menu, a rating, a shortcut field, a hover card, a description list, a chart, a diff, a carousel, a settings page, chat messages and a dock with panels to move |
| Tests without a window | yes | yes, and pictures |
| Animation | springs and curves | springs and curves |

## The languages

| | Blood | Rust, for Organza |
| --- | --- | --- |
| State | early pre-alpha, no backward compatibility before 1.0 | stable since 2015 |
| Memory safety | ownership checked by the compiler, without lifetime parameters. Its authors say that the checker still accepts some unsafe programs | ownership and lifetimes checked by the compiler. The core of Organza forbids `unsafe` |
| Services such as files and the clock | listed in the type of a function (`needs`), so a test replaces them | passed by hand |
| Overflow in a release build | stops the program | wraps, unless turned on |
| Libraries | one repository with the compiler: SQL, HTTP, formats, compression | crates.io |
| Tools | check, test, benchmark, profile and package manager in one command | cargo, clippy, rustfmt and others |

### Speed of the languages

Nine small programs, each written the same way in both, on the machines of GitHub on 30 December 2026: Blood 0.0.26 and
Rust 1.101. A cell is the time of Rust divided by that of Blood, from the medians of ten runs. Above 1 Blood is faster. All
answers were equal.

| Program | Mac | Linux | Windows |
| --- | --- | --- | --- |
| nbody | 1.11 | 0.90 | 0.82 |
| spectral-norm | 1.02 | 1.04 | 0.99 |
| fannkuch-redux | 1.04 | 1.02 | 1.15 |
| mandelbrot | 0.96 | 0.97 | 0.96 |
| binary-trees | 0.90 | 1.36 | 0.87 |
| sieve, small | 1.03 | 1.01 | 0.95 |
| mandelbrot, small | 0.97 | 1.00 | 0.99 |
| nbody, small | 0.97 | 1.03 | 1.24 |
| heapsort, small | 1.36 | 1.15 | 1.07 |
| **Geometric mean** | **1.03** | **1.05** | **1.00** |
| The same, with overflow checks in Rust | 1.09 | 1.10 | 1.03 |

In short: neither is faster. Both make their machine code with LLVM. Blood always checks for overflow, so the last row is
the fairer one, and there it is 3 to 10 % ahead.

### Building

Five programs of one file, in ms, the median of the five. Blood / Rust.

| | From nothing | A comment added | A number or text changed |
| --- | --- | --- | --- |
| Check, Mac | 151 / 321 | 17 / 86 | 32 / 78 |
| Check, Linux | 38 / 57 | 11 / 30 | 21 / 31 |
| Check, Windows | 339 / 192 | 52 / 90 | 104 / 90 |
| Development build, Mac | 912 / 385 | 63 / 172 | 285 / 169 |
| Development build, Linux | 390 / 95 | 39 / 68 | 172 / 69 |
| Development build, Windows | 1311 / 332 | 258 / 208 | 457 / 204 |
| Release build, Mac | 964 / 437 | 58 / 213 | 301 / 220 |
| Release build, Linux | 563 / 97 | 39 / 70 | 183 / 70 |
| Release build, Windows | 1383 / 317 | 257 / 223 | 471 / 236 |

In short: Blood checks sooner on the Mac and on Linux, and Rust builds sooner. After a comment alone Blood is sooner in
both there, as it sees that nothing changed. On Windows Rust is sooner in all but a check after a comment. These are small
programs: for a large one see Blood's own numbers below.

The program of the nine scenes with the library it is written with, in ms, the median of three. Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check, Mac | 2580 / 4310 | 42 / 300 | 50 / 307 |
| Check, Linux | 2503 / 4041 | 31 / 289 | 47 / 293 |
| Check, Windows | 3636 / 4176 | 194 / 364 | 213 / 363 |
| Development build, Mac | 10348 / 7371 | 1013 / 1108 | 1126 / 1101 |
| Development build, Linux | 7024 / 8703 | 779 / 1066 | 995 / 1076 |
| Development build, Windows | 6719 / 10645 | 998 / 1718 | 1196 / 1698 |

Here Blood checks sooner on all three systems. After a changed text a development build takes both about as long on the
Mac and on Linux, and Rust 1.4 times longer on Windows. This is the time of `rustc` and Cargo for a program of all nine
scenes. Organza's own part is small: a new app with one page and Organza is checked again in 44 to 47 ms on an M5 Max,
and an empty program in 37 ms.

### Their libraries

Blood's own packages against the crates that most programs use. A cell is the time of the fastest crate divided by that of
Blood, the geometric mean over the inputs.

| | Mac | Linux | Windows |
| --- | --- | --- | --- |
| Regular expressions, against `regex` | 2.17 | 2.36 | 2.54 |
| TOML, against `toml` and `toml_edit` | 2.18 | 3.45 | 2.82 |
| Markdown, against `pulldown-cmark` and `comrak` | 1.68 | 1.60 | 1.83 |
| Markdown, against the reader of `organza-markdown` | 1.79 | 1.60 | 1.94 |

Blood is faster in all three. In two of the eight searches it is 6 to 13 times faster, in the others 1.0 to 2.5. The
Markdown programs do not give the same HTML, so those rows are rough ones.

Organza uses none of these crates. Its own reader of Markdown makes the blocks that a page is drawn from. On Linux it is
as fast as `pulldown-cmark`, and 4 to 8 % slower on the Mac and on Windows, or up to 23 % there in another run. For a
page this is little: a Mac with an M5 Max reads 15 MB of this repository's documents in 47 ms, so an answer of 10 KB
takes a thirtieth of a millisecond. An answer that comes in by and by is read again from its last block only.

### Blood's own numbers

From [blood-benchmarks](https://github.com/anomalyco/blood-benchmarks) (Blood v0.0.17, Rust 1.100.1, a shared cloud
machine with Linux). Its authors call them exploratory. We did not run these again.

| | Blood | Rust | |
| --- | --- | --- | --- |
| 38 small programs, Rust with ready crates | 0.85 of Rust's time | 1 | Blood faster in 23 of 38 |
| The same, Rust with its standard library, but for one | 0.54 of Rust's time | 1 | Blood faster in 30 of 38 |
| Check after a change of one line, 1.04 million lines | **78 ms** | 541 ms | `cargo check` |
| Development build after the same change | 9.5 s | **0.74 s** | `cargo build` |
| Release build from nothing | 62 s | **42 s** | `cargo build --release` |

- The first two rows are the geometric mean over the programs, of a run from start to end.
- The builds were run two or three times each, on code made for the test.
- None of this says how fast a window is. We found no published times for Blood's `ui`, only our own above.

The pages on the three systems, and building them, are in
[`bench/results/2026-12-30-1928-blood`](../bench/results/2026-12-30-1928-blood): the run of the tables, a second one and
the version with the larger node. The languages and the libraries are in
[`bench/results/2026-12-30-1258-blood`](../bench/results/2026-12-30-1258-blood), whose single runs are
[in the history](https://github.com/og-response/organza/tree/d3414a5/bench/results/2026-12-30-1258-blood).
[`bench/blood`](../bench/blood) makes all of them again.

## A button that counts

Blood, from the documents of `ui`:

```text
fn draw(s: State, mut v: ui.View<Msg>) {
    v.text("count", "Clicked ${s.count} times", ui.StyleId.none())
    v.button("add", "Add one", .Add)
}

fn on(mut s: State, move msg: Msg, move cmds: ui.Cmds<Msg>) -> ui.Cmds<Msg> {
    match msg { .Add => s.count += 1 }
    move cmds
}
```

Organza:

```rust
use organza::{El, View, div, text};
use organza_widgets::Theme;

struct State {
    count: i32,
}

fn draw(s: &State, v: &View<State>) -> El {
    div()
        .flex_col()
        .child(text(format!("Clicked {} times", s.count)))
        .child(Theme::light().button("Add one").on_click(v.on(|s: &mut State| s.count += 1)))
}
```

Both describe the page for a state. In Blood all changes go through one `on` and a list of messages, so they are in one
place and a test can send them. In Organza a change stands at the button that makes it. In Blood each element has a name,
as `count` and `add` above. Organza compares the elements in their order, and only the rows of a list need a key.

Organza also has a second way, in which the app says which node changes. A frame then does only that work:

```rust
use std::cell::Cell;

use organza::{Slot, Ui, div, text};
use organza_widgets::Theme;

fn counter(ui: &mut Ui, theme: &Theme) {
    let (label, count) = (Slot::default(), Cell::new(0));
    let shown = label.clone();
    let add = theme.button("Add one").on_click(move |ui, _| {
        count.set(count.get() + 1);
        ui.set_text(shown.get().unwrap(), &format!("Clicked {} times", count.get()));
    });
    ui.append(ui.root(), div().flex_col().child(text("Clicked 0 times").slot(&label)).child(add));
}
```

The nine scenes above use this second way. The first one costs 0.1 to 0.15 ms more for each change of a page of 1000 nodes,
measured on an M5 Max.
