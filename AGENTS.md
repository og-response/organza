# For AI agents that change Organza

This file is for work **on** Organza. To write an app **with** it, read [skills/organza/SKILL.md](skills/organza/SKILL.md)
instead.

Organza is a retained GPU UI framework: a tree of nodes is mounted once, setters (or a `View`, which compares two descriptions) change single nodes, and a frame then does
only the work for what changed. No library crate depends on a crate from somebody else.

## Run

```sh
cargo check -p organza --all-targets                       # while you work, for the crate you change
cargo test -p organza                                      # needs no GPU, no window and no fonts
cargo fmt --all --check                                    # these four are what CI runs
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

**Show nothing on the screen.** Somebody works at this computer. Tests with a window open it wholly transparent, with
`crates/organza-macos/tests/unseen/mod.rs`. Do not set `ORGANZA_SHOW_WINDOWS`, and do not start an app or `organza-perf`
without `--headless`. To see what you changed, draw it with `Headless` and look at the picture.
CI opens real windows: add a case to `.github/live/cases` for what is new to see or to use, and look at its pictures from
macOS and Windows before you call it done. [CONTRIBUTING.md](CONTRIBUTING.md) says how.

## Where things are

| Path | What it holds |
| --- | --- |
| `crates/organza` | The core: tree, styles, layout, text, input, scene. `#![forbid(unsafe_code)]` |
| `crates/organza-widgets` | Buttons, fields and the rest, drawn from a `Theme` |
| `crates/organza-markdown`, `crates/organza-files` | Markdown as selectable text, and folders |
| `crates/organza-terminal` | A terminal: what programs write (`parser.rs`, `screen.rs`), the programs (`process`), and the page (`view.rs`) |
| `crates/organza-shaders` | Moving backgrounds: the WGSL of each, and what a test makes of it for each system |
| `crates/organza-reload` | A change of an app's code in the running app: the build, the check of the types, the library |
| `crates/organza-devtools` | The inspector (`inspector.rs`), what an agent does with a running app (`drive.rs`), and the server it speaks to (`mcp.rs`) |
| `crates/organza-shell` | What the windows of all systems share |
| `crates/organza-macos`, `-windows`, `-linux`, `-web` | One system each: window, renderer, text. The FFI is here. iOS is in `-macos`, and Android in `-linux` |
| `crates/organza-desktop` | What an app uses: the crate of the system it runs on |
| `skills/organza` | The skill for people who write apps |

The website has a [repository of its own](https://github.com/og-response/organza-site), which reads the guide and the
numbers from here.

[docs/DESIGN.md](docs/DESIGN.md) says how it works and why. [docs/INVARIANTS.md](docs/INVARIANTS.md) lists what the core
relies on: read it before you change layout, layers or text.

## What a change needs

- A bug fix has a test that fails without the fix. A rule that always holds is a property test: `crates/organza/src/props.rs`.
- A public item has a doc comment whose first sentence says what it does. The skill shows that sentence alone.
- A new feature has a section in [docs/GUIDE.md](docs/GUIDE.md) and a line under `Unreleased` in [CHANGELOG.md](CHANGELOG.md).
- `unsafe` only in the crates of the systems, in `organza-files`, `organza-terminal` and `organza-reload`, small, and with the
  reason why it is sound.
- No new dependency.
- A change on a hot path says what it costs, measured with `organza-perf --headless --auto`.

After a change of the public API, also bring the skill up to date and prove that its examples still build:

```sh
node skills/api.mjs       # writes references/api.md from the compiler; --check only compares
node skills/check.mjs     # builds every example of the skill and the starter project, and runs their tests
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the rest, and how to write a commit.
