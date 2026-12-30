# Organza and Blood: a comparison

[Blood](https://github.com/anomalyco/blood) is a programming language. Its library `ui` draws native windows on the
GPU, as Organza does. Organza is a library for Rust. So this page compares two things: `ui` with Organza, and Blood with
Rust as the language an app is written in.

**What is compared.** Blood v0.0.26 (28 December 2026) with the documents of its `dev` branch on 29 December 2026.
Organza is this repository on the same day. What Blood has is taken from its documents. The measurements use its
released compiler and the sources of `ui` at v0.0.26.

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
  app that ships, with the same speed: with debug symbols and thin LTO it is 1.96 MB. The smallest one is the profile
  `bench-size`.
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
- Blood sends changes to the tree for screen readers with each change. Organza builds that tree when a reader asks.
- On a display of 240 Hz, Blood's window asks macOS for 120 frames a second at most. Organza's drew 208 to 230.
- In a window that animates, macOS wakes Organza about 250 times a second and Blood about 130. A window at rest has no
  frames, and so none of these wake-ups. Organza runs the standard event loop, `[NSApp run]`, and Blood one of its own.
  We tried a loop of our own in Organza on 29 December, three rounds each way: 7.7 interrupts a frame, against 7.7 to
  9.0 with the standard one, and 1 to 2 % fewer instructions. So the loop is not the cause, and Organza keeps the
  standard one.
- Apple's `CAMetalDisplayLink` took the wake-ups in Organza from 3.8 to 1.1 a frame, and the energy of the CPU from 0.94
  to 0.80 mJ with a spinner and from 1.70 to 1.65 mJ with the trading page. That is 6 to 16 milliwatts at 120 frames a
  second, and the ranges overlap. Organza does not use it: it costs about 4 MB, and with it macOS ends a program that
  asks for a picture to draw into at any other time.

## The libraries

| | Blood `ui` | Organza |
| --- | --- | --- |
| How a page is written | `draw` describes the whole window for a state, and `on` changes the state | elements are mounted once, and setters change the nodes that differ |
| macOS | yes, Metal | yes, Metal |
| Windows | experimental, Direct3D 12 | yes, Direct3D 11 |
| Linux | yes, through `wgpu-native`, installed separately | yes, Vulkan, not yet tried on a desktop with a real GPU |
| Web, iOS, Android | yes | no |
| More than one window | yes | no |
| Notifications | macOS | no |
| File dialogs | macOS and Windows | macOS, Windows and Linux |
| Screen readers on Linux | no | yes |
| Input methods under Wayland | no | yes |
| Ready controls | 31 of the 65 kinds that we looked for. Only it has a rolling number | 41 of them. Only it has a table, a tree, a combobox, a number field, a calendar, a date picker, a split pane and a command palette |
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

These numbers are Blood's own, from [blood-benchmarks](https://github.com/anomalyco/blood-benchmarks) (Blood v0.0.17, Rust
1.100.1, a shared cloud machine with Linux). Its authors call them exploratory. We did not run them again.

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

Blood's way is easier to reason about: the page follows from the state. In Organza the app says which node changes, and
a frame then does only that work.
