---
title: Dialog
group: Widgets
order: 9
fills: yes
about: A panel in the middle of the window that waits for an answer.
alt: A dialog that asks Delete this file, with Cancel and Delete buttons
guide: overlays-and-dialogs
home: 7
---
- A press on the backdrop or Escape closes it. `Ui::close_overlay` closes it from code, with the id that `open_dialog` returns.
- The first widget in it that can take the keyboard gets the focus. The focus goes back to its place when the dialog closes.
- Content that is taller than the window scrolls inside the panel.
- A button in it does not close it by itself: call `Ui::close_overlay` in its `on_click`.
- `open_confirm` is a ready one that asks a question. It has two buttons, and both close it.
