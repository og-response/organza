# Contributing to Organza

Thank you for helping. This file says how to build Organza, how to test a change
and how to send it.

## Before you start

For a bug fix or a small change, open a pull request. For a new feature or a
change of the public API, open an issue first, so that we can agree on the
shape before you write the code. [ROADMAP.md](ROADMAP.md) says what comes next.

## Build and test

You need Rust 1.90 or newer.

```sh
cargo build --workspace
cargo test --workspace
```

- `organza` and `organza-widgets` test headless with a fake text backend, on any system.
- `organza-macos` tests need macOS with a Metal device.
- `organza-desktop` and `organza-linux` tests need a GPU. On Linux without one, install Mesa's software
  Vulkan driver (`mesa-vulkan-drivers` on Debian and Ubuntu). The text tests also want HarfBuzz,
  FreeType, fontconfig, Noto Sans, a Chinese font and Noto Color Emoji (`fonts-noto-core`,
  `fonts-noto-cjk` and `fonts-noto-color-emoji`), as CI installs them.
- **A test shows nothing on the screen** and leaves the keyboard, the pointer and the Dock alone, so the tests can
  run while someone works at the computer. The two that need a real window of macOS, `window` and `guest_window`, open
  it wholly transparent. A new test with a window does the same with `crates/organza-macos/tests/unseen/mod.rs`. CI sets
  `ORGANZA_SHOW_WINDOWS`, which shows the windows; do not set it on a computer that someone uses.
- `organza-perf --auto` opens a window. `organza-perf --headless --auto` does not.
- The windows of Linux are tested in a server that shows nothing: `sh .github/linux-windows.sh`,
  with Xvfb, Sway, grim and wl-clipboard.

Before you push, run what CI runs:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

## What a change needs

- **Tests.** A bug fix comes with a test that fails without the fix. Where it
  fits, write a property test that states a rule and checks it on random
  input; see `crates/organza/src/props.rs` for the existing ones and the
  shared generators.
- **The invariants.** [docs/INVARIANTS.md](docs/INVARIANTS.md) lists what the
  core relies on; `check_invariants` checks it after every frame of the fuzz
  test. A change must keep them, or update the row and its check.
- **No `unsafe` outside `organza-macos`, `organza-windows`, `organza-linux`, `organza-files`, `organza-terminal` and
  `organza-reload`.** `organza`, `organza-shell`, `organza-widgets`, `organza-devtools` and `organza-desktop` are `#![forbid(unsafe_code)]`. The
  first five of the others call the system through FFI, and `organza-reload` loads an app's new code; keep that code small and
  say why it is sound.
- **The system is declared in one place.** `crates/organza-macos/src/sys` holds
  every Objective-C message, C function, struct and constant that Organza uses
  on macOS, and nothing that it does not use. A new message goes into
  `messages!` there, with the types of the SDK's header: a test asks the running
  system for the types of each one. A new constant or struct gets its row in
  `sys/tests.rs`, with the number that the header gives. `organza-files`, which
  works without a window, keeps its own few in `src/macos/sys.rs` by the same
  rules, those that Linux has too in `src/unix/sys.rs`, and `localtime_r`, which
  all Unix systems have, in `src/time.rs`.
- **Docs.** Public items have doc comments. A new feature gets a section in
  [docs/GUIDE.md](docs/GUIDE.md).
- **The skill.** After a change of the public API run `node skills/api.mjs` and `node skills/check.mjs`: AI agents write
  apps from [skills/organza](skills/organza/SKILL.md), and its list of names and its examples must stay true.
- **Speed.** A change on a hot path (layout, encoding, patching, text) says what
  it costs. `organza-perf` measures it; see [BENCHMARKS.md](BENCHMARKS.md).

## A look at it in a real window

A pull request that changes `crates/` is also used in real windows on macOS and Windows, by `.github/workflows/live.yml`. It
moves the pointer and presses the keys of the system, and takes pictures of the screen. Something new to see or to use gets a
case of its own, a file in `.github/live/cases`:

```json
{
  "package": "organza-desktop",
  "example": "glass",
  "steps": [
    { "picture": "before" },
    { "scroll": [0, 300], "at": [200, 200] },
    { "picture": "after", "differs": "before" }
  ]
}
```

| Step | What it does |
| --- | --- |
| `picture` | A picture of the window. `"screen": true` takes the whole screen. It fails when all of it has one colour, and with `differs` when it looks the same as an earlier one, without the title bar. `in` compares only a part of the page, its left and upper edge, width and height in points: for a page on which something always moves |
| `click`, `move`, `drag` with `to` | The pointer, in points from the top left of the page. `click` also takes `count`, `button` and `held`, the keys held down with it such as `["cmd"]`, and `drag` takes `carried`, the name of a picture before the button is let go |
| `scroll` | The wheel, to the right and down, with the pointer `at` a place |
| `press`, `type` | A key such as `f12` or `cmd-shift-i`, and text |
| `opens`, `closes` | Waits until a window with this title is there, or is gone |
| `top` | Fails when the window with this title is not before the others of the program. Not on Linux |
| `wait` | Seconds to wait. The steps above take it too, and wait half a second without it |
| `tool` with `args` | With `"agent": true` beside `steps`, for an example that calls `organza_devtools::run`: a tool of `organza-mcp`. The step fails when the answer does not hold what `says` has. A place can then be the label of an element |
| `sees` | With `"tells": true` beside `steps`, for an example that answers a line on its standard input with what the page shows, as `tables` does. The labels of the items: `order` from the top, all that are `selected` or `checked`, what is `gone`, and the `values` of some, such as `{ "Air": "Text(\"5:12\")" }`. A place can then be a label, or a label and how far from its middle: `["Air", 0, 12]` |
| `bar` | The titles on the way to an item of the menu bar of macOS, which it clicks. With `marked` it leaves the menus open, and fails when the item has a check mark and should not, or the other way round |

`"on": "darwin"` or `"win32"` keeps a step to one system. `"title_bar": false` beside `steps` is for a window without the title bar of the
system: on macOS the page then begins at the top of it.

A step takes `window`, the title of another window of the program. The pictures are artifacts of the run, and
`git fetch origin refs/live/pr-<number>/macos-26` (or `windows-2025`) gets them too. Look at them: a case only knows that
something was drawn, not that it is right.

## Commits and pull requests

- A commit subject names the part it changes, then what it does, in plain
  words: `Text: the glyphs of a page have room from the first one on`.
- Keep a pull request to one change. Pull requests are squash-merged.
- Add a line to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md) when
  users will notice the change.

## A release

1. Give the new version to `Cargo.toml`, under `[workspace.package]` and to each crate of `[workspace.dependencies]`, and to
   the starter project in `skills/organza/assets/starter`. In `CHANGELOG.md` turn `Unreleased` into a section of the
   version with its day: `## 0.2.0, 14 March 2027`. The page on GitHub shows what stands there before the first `###`.
   Before 1.0 a change that can break an app raises the second number, and any other the third.
2. When that is on `main`, start the workflow [release](.github/workflows/release.yml) there with the version. It
   rehearses: it builds each crate from its package and says which ones are new.
3. Start it again with `publish`. It puts the crates on crates.io, and makes the tag and the page of the version on GitHub.
   **What is published stays for good.** When it stops halfway, start it again: it goes on where it was.

## Licence

Organza is under the Apache License 2.0. Unless you say otherwise, a contribution
you submit is under the same licence, as section 5 of the licence says.
