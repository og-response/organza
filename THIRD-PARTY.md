# Third-party crates

The three library crates, `organza`, `organza-macos` and `organza-widgets`, depend on the
crates below when they are built for macOS. Each row is a crate the library
compiles or links, with the version Cargo resolved and the licence the crate
declares. Dev-dependencies and the benchmark app are not listed.

| Crate | Version | Licence |
| --- | --- | --- |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 |
| `block2` | 0.6.2 | MIT |
| `dispatch2` | 0.3.1 | Zlib OR Apache-2.0 OR MIT |
| `libc` | 0.2.191 | MIT OR Apache-2.0 |
| `objc2` | 0.6.5 | MIT |
| `objc2-app-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-cloud-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-core-data` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-core-foundation` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-core-graphics` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-core-image` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-core-text` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-core-video` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-encode` | 4.1.0 | MIT |
| `objc2-foundation` | 0.3.2 | MIT |
| `objc2-metal` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `objc2-quartz-core` | 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| `rustc-hash` | 2.1.3 | Apache-2.0 OR MIT |
| `taffy` | 0.15.1 | MIT |

## How this list is made

Run this from the repository root, then replace the table with the output:

```sh
cargo tree -p organza-macos --target aarch64-apple-darwin -e normal,build --prefix none --format "{p} {l}" \
  | sed 's/ (\*)//' | sort -u | grep -v '^organza'
```

`cargo tree` reads the resolved graph from `cargo metadata`, for the package
alone, so features that other workspace members switch on do not add crates
here. The `organza` and `organza-widgets` dependencies are a subset of `organza-macos`'s.
The list is the same for `x86_64-apple-darwin`. When a dependency changes, run
the command again and update the table in the same commit.
