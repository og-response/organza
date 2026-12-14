# Third-party crates

The three library crates, `organza`, `organza-macos` and `organza-widgets`, depend on the
crates below when they are built for macOS. Each row is a crate the library
compiles or links, with the version Cargo resolved and the licence the crate
declares. Dev-dependencies and the benchmark app are not listed. The system's
frameworks are not crates: `organza-macos` calls them through its own
declarations, in `crates/organza-macos/src/sys`.

| Crate | Version | Licence |
| --- | --- | --- |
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
