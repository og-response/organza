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
- `organza-desktop` tests need a GPU that wgpu can use. On Linux without one,
  install Mesa's software Vulkan driver (`mesa-vulkan-drivers` on Debian and
  Ubuntu). The text tests also want fontconfig, Noto Sans, a Chinese font and
  Noto Color Emoji (`fonts-noto-core`, `fonts-noto-cjk` and
  `fonts-noto-color-emoji`), as CI installs them.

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
- **No `unsafe` outside `organza-macos` and `organza-files`.** `organza`, `organza-widgets` and
  `organza-desktop` are `#![forbid(unsafe_code)]`. The other two call the system
  through FFI; keep that code small and say why it is sound.
- **The system is declared in one place.** `crates/organza-macos/src/sys` holds
  every Objective-C message, C function, struct and constant that Organza uses
  on macOS, and nothing that it does not use. A new message goes into
  `messages!` there, with the types of the SDK's header: a test asks the running
  system for the types of each one. A new constant or struct gets its row in
  `sys/tests.rs`, with the number that the header gives. `organza-files`, which
  works without a window, keeps its own few in `src/macos/sys.rs` by the same
  rules, and `localtime_r`, which all Unix systems have, in `src/time.rs`.
- **Docs.** Public items have doc comments. A new feature gets a section in
  [docs/GUIDE.md](docs/GUIDE.md).
- **Speed.** A change on a hot path (layout, encoding, patching, text) says what
  it costs. `organza-perf` measures it; see [BENCHMARKS.md](BENCHMARKS.md).

## Commits and pull requests

- A commit subject names the part it changes, then what it does, in plain
  words: `Text: shape simple new text with harfrust directly`.
- Keep a pull request to one change. Pull requests are squash-merged.
- Add a line to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md) when
  users will notice the change.

## Licence

Organza is under the Apache License 2.0. Unless you say otherwise, a contribution
you submit is under the same licence, as section 5 of the licence says.
