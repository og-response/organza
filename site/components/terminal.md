---
title: Terminal
group: Widgets
order: 7.06
about: A terminal on the page, in which the shell of the user or any other program runs.
alt: A terminal with the coloured output of a build and its tests, and a prompt below it
guide: a-terminal
---
- It is in the crate `organza-terminal`. `run` gives a handle: keep it in the state of the app, and put its `el()` on the page with a height.
- `shell()` is the command for the shell of the user. Any `Command` runs in it, on macOS, Windows and Linux.
- `Terminal::new` has no program. It shows what the app gives to `feed`, such as the output of a build or of a server.
- It has 16, 256 and all colours, the mouse, wide letters, and the rows that scrolled away. Editors such as vim run in it.
- Control+Tab leaves the terminal, as Tab goes to the program.
