---
title: Text area
group: Widgets
order: 3
about: Several lines of text that grow with what is typed.
alt: A field with two lines of text and room for a third
guide: input-and-focus
---
- It has room for three lines and grows with its text. `max_h` stops that, and from there on it scrolls to keep the caret in view. With an `h` it keeps one height.
- Enter starts a new line. With `enter_submits` it calls `on_submit` instead, as in a chat, and Shift-Enter starts a line.
- It is 320 px wide unless you set a width.
- Undo, selection, the clipboard and input methods work as in a [text field](text-field.html).
