# Third-party crates

The library crates `organza`, `organza-shell`, `organza-macos`, `organza-windows`,
`organza-linux`, `organza-widgets` and `organza-markdown` depend on no other crate, on any system.
What they need of the system they call through their own declarations, in
`crates/organza-macos/src/sys` and `crates/organza-windows/src/sys`.

On Windows `organza-desktop` is `organza-windows` and depends on no other crate either.
On Linux it still depends on crates:
`wgpu`, `winit`, `cosmic-text`, `harfrust`, `unicode-script`, `arboard`, `pollster`
and what these need. Dev-dependencies and the benchmark app are not counted here.

## How to check this

Run this from the repository root. It prints nothing:

```sh
cargo tree -p organza-shell -p organza-macos -p organza-windows -p organza-linux -p organza-widgets -p organza-markdown \
  --target all -e normal,build --prefix none --format "{p} {l}" | sed 's/ (\*)//' | sort -u | grep -v '^organza'
```

With `-p organza-desktop` alone, it prints the crates of the Linux window with their
versions and licences. With `--target x86_64-pc-windows-msvc` in place of `--target all` it
prints nothing for that crate either. `cargo tree` reads the resolved graph for the packages
named, so features that other workspace members switch on do not add crates here.
