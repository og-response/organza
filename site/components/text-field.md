---
title: Text field
group: Widgets
order: 2
about: One line of text that the user edits.
alt: Two text fields, one empty with the placeholder Name, one with the text Ada Lovelace
guide: input-and-focus
home: 2
---
- It is 200 px wide unless you set a width, and it can shrink in a narrow row.
- `placeholder` shows a hint while the field is empty.
- `on_change` runs at each edit and `on_submit` at Enter. Both get the field's id, and `Ui::input_text` reads its text.
- Undo and redo, word and line moves, the system clipboard, accents and input methods work without more code.
