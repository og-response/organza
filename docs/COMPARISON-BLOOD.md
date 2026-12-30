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
| CPU time for a frame of a busy page | Organza | 3 times less on a Mac, 12 on Linux and 40 on Windows without a GPU |
| Frames a second without a GPU | Organza | 63 to 120 against 11 to 90, but for one scene that needs only 32 |
| Memory of a busy page | Organza | 18 to 76 % less on the machines of GitHub, 2 to 12 % on a Mac with an M5 Max |
| Size of the program | Organza on macOS and Windows | 5 to 7 % smaller. On Linux Blood's is 31 % smaller, but needs a library of 9.33 MB beside it |
| Ready controls | Organza | 42 of the 65 kinds that we looked for, against 31 |
| Checking a small program | Blood on macOS and Linux | 1.6 to 4.8 times sooner. On Windows Rust is mostly sooner |
| Building a small program | Rust | 1.3 to 5.3 times sooner, but not after a comment on macOS and Linux |
| Speed of the language | neither | within 4 % on average |
| Regular expressions, TOML, Markdown | Blood | 1.6 to 3.5 times faster than the usual crates |
| A page that follows from its state | neither | both have it, Organza since 30 December. See [the counter](#a-button-that-counts) |
| Screen readers | Organza | both have them on macOS, Windows, iOS, Android and in a browser. Blood has none on Linux |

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

In short: Organza took about 3 MB less, 8 % at rest. In the other times the ranges overlap, so there is no winner.

Measured again the same evening, three rounds, with other programs busy: 33.0–34.0 MB at rest for Organza and 39.0–46.2
for Blood.

What this does not show:

- It is one simple window at rest. Scrolling, long lists and the GPU are in the next part.
- Organza's window was 32 px taller: Blood counts the title bar in the height of 720. Its larger picture counts against it.
- The Blood program was built, as its README says, with `blood build` and no other options. The Organza one was measured
  as a `release` build. Its file is that of the settings that the [guide](GUIDE.md#a-smaller-program-file) gives for an
  app that ships, with the same speed: with debug symbols and thin LTO it is 1.96 MB.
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

The same nine scenes on the machines of GitHub, on 30 December 2026, five rounds of two seconds. Each cell is Blood /
Organza. Linux and Windows have no GPU there: the processor draws, so the CPU time is all the work of a frame. The Mac is
a virtual one with three cores. An asterisk means that the ranges of the two overlap.

CPU time for a frame, in ms:

| Scene | Mac | Linux | Windows |
| --- | --- | --- | --- |
| Spinner | 1.23 / 0.50 | 49.60 / 0.29 | 217.13 / 0.07 |
| Scroll the sidebar | 1.53 / 0.41 | 49.84 / 8.37 | 215.90 / 13.99 |
| Scroll a page | 1.37 / 0.54 | 49.66 / 8.00 | 216.47 / 13.35 |
| Scroll a table | 2.07 / 0.94 | 68.79 / 11.46 | 315.34 / 18.42 |
| Refresh a table | 1.71 / 0.73 | 68.99 / 2.04 | 306.04 / 2.47 |
| Scroll a list | 2.48 / 0.48 | 40.71 / 6.71 | 170.45 / 12.12 |
| Trading: quotes | 6.27 / 2.10 | 76.66 / 11.20 | 316.30 / 19.56 |
| Trading: scroll | 5.92 / 1.80 | 77.65 / 7.16 | 323.04 / 12.44 |
| Trading: hover | 4.88 / 1.47 | 77.23 / 6.17 | 319.02 / 11.47 |
| **Blood ÷ Organza, geometric mean** | **3.0** | **12.5** | **40.3** |

Frames a second, of 120 that were asked for, and memory in MB:

| Scene | Mac | | Linux | | Windows | |
| --- | --- | --- | --- | --- | --- | --- |
| | Frames | Memory | Frames | Memory | Frames | Memory |
| Spinner | 47 / 43\* | 37 / 18 | 76 / 120 | 56 / 34 | 16 / 115 | 72 / 17 |
| Scroll the sidebar | 57 / 51\* | 36 / 18 | 75 / 120 | 57 / 35 | 16 / 114 | 70 / 19 |
| Scroll a page | 54 / 53\* | 37 / 18 | 75 / 120 | 56 / 34 | 16 / 114 | 70 / 19 |
| Scroll a table | 60 / 52\* | 25 / 18 | 55 / 120 | 49 / 35 | 12 / 113 | 59 / 20 |
| Refresh a table | 18 / 18\* | 23 / 18 | 30 / 32 | 48 / 35 | 12 / 32 | 60 / 18 |
| Scroll a list | 58 / 48\* | 22 / 18 | 90 / 120 | 48 / 35 | 21 / 114 | 59 / 21 |
| Trading: quotes | 20 / 42 | 43 / 25 | 45 / 64 | 64 / 45 | 11 / 63 | 76 / 30 |
| Trading: scroll | 53 / 57\* | 50 / 26 | 44 / 120 | 67 / 46 | 11 / 110 | 97 / 31 |
| Trading: hover | 54 / 52\* | 44 / 25 | 46 / 116 | 64 / 45 | 11 / 108 | 76 / 30 |

The program, built as an app that ships and without its tables for a debugger:

| | Blood | Organza |
| --- | --- | --- |
| macOS | 1.80 MB | **1.68 MB** |
| Windows | 1.88 MB | **1.78 MB** |
| Linux | 1.73 MB, and `libwgpu_native.so` of 9.33 MB beside it | 2.49 MB, and the libraries that a desktop has |

What this shows and what not:

- Without a GPU the difference is large because Organza draws again only the part of the window that changed. Blood
  draws the whole one. With a GPU we measured both only on a Mac.
- The new quotes come every 16 ms and the table changes every 33 ms, so more frames have no use there.
- The virtual Mac gives a program about half of the frames it asks for. Its frame rates say little.
- Nobody saw these windows: both programs drew into a texture. We measured Windows with a real GPU against GPUI, not
  against Blood.
- The numbers move by up to a third from one run to the next, as the machines differ. In three or four runs the mean was
  2.4 to 3.0 on the Mac, 12 to 17 on Linux and 34 to 41 on Windows.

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
| Ready controls | 31 of the 65 kinds that we looked for | 42 of them. Only it has a table, a tree, a combobox, a number field, a calendar, a date picker, a split pane and a command palette |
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
| nbody | 1.13 | 0.81 | 0.93 |
| spectral-norm | 1.01 | 1.00 | 1.04 |
| fannkuch-redux | 1.01 | 1.13 | 1.01 |
| mandelbrot | 0.99 | 1.03 | 1.00 |
| binary-trees | 0.81 | 1.13 | 0.90 |
| sieve, small | 0.99 | 1.01 | 0.78 |
| mandelbrot, small | 1.00 | 0.99 | 1.00 |
| nbody, small | 1.03 | 1.25 | 1.02 |
| heapsort, small | 1.37 | 1.06 | 1.11 |
| **Geometric mean** | **1.03** | **1.04** | **0.97** |
| The same, with overflow checks in Rust | 1.07 | 1.06 | 1.01 |

In short: neither is faster. Both make their machine code with LLVM. Blood always checks for overflow, so the last row is
the fairer one, and there it is 1 to 7 % ahead.

### Building

Five programs of one file, in ms, the median of the five. Blood / Rust.

| | From nothing | A comment added | A number or text changed |
| --- | --- | --- | --- |
| Check, Mac | 122 / 244 | 15 / 72 | 28 / 76 |
| Check, Linux | 32 / 51 | 9 / 26 | 15 / 26 |
| Check, Windows | 364 / 206 | 71 / 100 | 122 / 101 |
| Development build, Mac | 821 / 323 | 53 / 156 | 271 / 155 |
| Development build, Linux | 284 / 81 | 35 / 60 | 143 / 60 |
| Development build, Windows | 1355 / 342 | 318 / 249 | 484 / 244 |
| Release build, Mac | 915 / 377 | 50 / 173 | 243 / 187 |
| Release build, Linux | 466 / 88 | 35 / 63 | 158 / 64 |
| Release build, Windows | 1385 / 367 | 344 / 259 | 564 / 268 |

In short: Blood checks sooner on the Mac and on Linux, and Rust builds sooner. After a comment alone Blood is sooner in
both there, as it sees that nothing changed. On Windows Rust is sooner in all but a check after a comment. These are small programs: for a large one see Blood's own numbers below.

### Their libraries

Blood's own packages against the crates that most programs use. A cell is the time of the fastest crate divided by that of
Blood, the geometric mean over the inputs.

| | Mac | Linux | Windows |
| --- | --- | --- | --- |
| Regular expressions, against `regex` | 2.29 | 2.37 | 2.62 |
| TOML, against `toml` and `toml_edit` | 2.24 | 3.48 | 2.93 |
| Markdown, against `pulldown-cmark` and `comrak` | 1.59 | 1.61 | 1.84 |

Blood is faster in all three. In two of the eight searches it is 6 to 13 times faster, in the others 1.0 to 2.7. The
Markdown programs do not give the same HTML, so that row is a rough one. Organza uses none of these crates.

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

All of our numbers on the three systems are in
[`bench/results/2026-12-30-0318-blood`](../bench/results/2026-12-30-0318-blood), and
[`bench/blood`](../bench/blood) makes them again.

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
