# Third-party crates

The library crates `organza`, `organza-shell`, `organza-macos`, `organza-windows`,
`organza-linux`, `organza-widgets` and `organza-markdown` depend on no other crate, on any system.
What they need of the system they call through their own declarations, in
`crates/organza-macos/src/sys`, `crates/organza-windows/src/sys` and `crates/organza-linux/src/sys`.

`organza-desktop` is `organza-windows` on Windows and `organza-linux` on Linux, and depends on no
other crate there either. On macOS, where an app uses `organza-macos` and this crate is for tests,
it depends on `wgpu`, `winit`, `cosmic-text`, `harfrust`, `unicode-script`, `arboard`, `pollster`
and what these need. Dev-dependencies and the benchmark app are not counted here.

## How to check this

Run this from the repository root. It prints nothing:

```sh
cargo tree -p organza-shell -p organza-macos -p organza-windows -p organza-linux -p organza-widgets -p organza-markdown \
  --target all -e normal,build --prefix none --format "{p} {l}" | sed 's/ (\*)//' | sort -u | grep -v '^organza'
```

With `-p organza-desktop` alone, it prints the crates of its window on macOS with their
versions and licences. With `--target x86_64-pc-windows-msvc` or `--target x86_64-unknown-linux-gnu`
in place of `--target all` it prints nothing for that crate either. `cargo tree` reads the resolved graph for the packages
named, so features that other workspace members switch on do not add crates here.
