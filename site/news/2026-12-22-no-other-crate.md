---
title: No other crate on macOS
about: Markdown was the last part of the macOS libraries that needed a crate from somebody else.
---
The libraries for macOS now depend on nothing but Rust and the system. Three steps led here:

- Since 14 December, flexbox, block and absolute layout are Organza's own, and give the same boxes as `taffy` did. A pass over a page that was laid out before allocates nothing.
- Since the same day, Organza calls AppKit, Metal and Core Text through its own declarations, without `objc2`.
- Since today, `organza-markdown` reads Markdown itself, without `pulldown-cmark`.

For you that means fewer crates to build and to check. If your code used `organza::taffy`, use `organza::style` now: `taffy::Dimension::length(1.)` is `style::Dimension::Length(1.)`.
