# Third-party crates

The library crates `organza`, `organza-macos`, `organza-widgets`, `organza-files` and `organza-markdown`
depend on the crates below when they are built for macOS. Only `organza-markdown` uses
`bitflags`, `memchr`, `pulldown-cmark` and `unicase`. Each row is a crate the library
compiles or links, with the version Cargo resolved and the licence the crate
declares. Dev-dependencies and the benchmark app are not listed. The system's
frameworks are not crates: `organza-macos` calls them through its own
declarations, in `crates/organza-macos/src/sys`, and `organza-files` through
`crates/organza-files/src/macos/sys.rs`.

| Crate | Version | Licence |
| --- | --- | --- |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 |
| `memchr` | 2.8.3 | Unlicense OR MIT |
| `pulldown-cmark` | 0.13.6 | MIT |
| `unicase` | 2.10.0 | MIT OR Apache-2.0 |

## How this list is made

Run this from the repository root, then replace the table with the output:

```sh
cargo tree -p organza-macos -p organza-files -p organza-markdown --target aarch64-apple-darwin -e normal,build --prefix none --format "{p} {l}" \
  | sed 's/ (\*)//' | sort -u | grep -v '^organza'
```

`cargo tree` reads the resolved graph from `cargo metadata`, for the package
alone, so features that other workspace members switch on do not add crates
here. The `organza` and `organza-widgets` dependencies are a subset of `organza-macos`'s.
The list is the same for `x86_64-apple-darwin`. When a dependency changes, run
the command again and update the table in the same commit.
