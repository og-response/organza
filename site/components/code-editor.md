---
title: Code editor
group: Widgets
order: 7.05
about: Code with colours and line numbers, which the user edits.
alt: An editor with a Rust program, in which a part of three lines is selected
guide: widgets-and-themes
---
- `code_editor` gives a handle. Keep it in the state of the app, and put its `el()` on the page with a height.
- Only the lines in view are nodes, so a file of a hundred thousand lines types and scrolls as a short one does.
- Tab and Shift+Tab move the selected lines, Cmd+/ makes them comments, and Option with Up or Down moves them. On Windows and Linux Cmd is Control.
- A new line keeps the indent, and a bracket gets its other half. Escape and then Tab leaves the editor.
- `CodeOptions` has the font, the colours, the width of a tab, and `read_only`.
