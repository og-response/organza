# Third-party crates

The library crates `organza`, `organza-shell`, `organza-macos`, `organza-windows`,
`organza-linux`, `organza-desktop`, `organza-files`, `organza-widgets`, `organza-markdown` and `organza-shaders` depend on no other
crate, on any system.
What they need of the system they call through their own declarations, in
`crates/organza-macos/src/sys`, `crates/organza-windows/src/sys`, `crates/organza-linux/src/sys` and
`crates/organza-files/src`.

Dev-dependencies and the benchmark app are not counted here.

The map on the globe of `organza-widgets` (`src/live/land.bin`) was made from the land of
[Natural Earth](https://www.naturalearthdata.com) at 1:50,000,000, which is in the public domain.

## How to check this

Run this from the repository root. It prints nothing:

```sh
cargo tree -p organza-desktop -p organza-files -p organza-widgets -p organza-markdown -p organza-shaders \
  --target all -e normal,build --prefix none --format "{p} {l}" | sed 's/ (\*)//' | sort -u | grep -v '^organza'
```

`organza-desktop` depends on the crate of each system. `cargo tree` reads the resolved graph for
the packages named, so features that other workspace members switch on do not add crates here.
