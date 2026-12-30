---
title: Button
group: Widgets
order: 1
about: Runs something when it is pressed.
alt: Three buttons: Cancel, Save in the accent colour, and Archive, which is off
guide: widgets-and-themes
home: 1
---
Use `primary_button` for the main action of a view, and `button` for the rest.

- A press, Enter or Space runs `on_click`. The click fires on release, when the press and the release hit the same button.
- `transition` eases the colour from one state to the next. Without it the colour changes at once.
- `disabled(true)` turns it off for the pointer, the keyboard and a screen reader. It does not change the look, so dim it yourself, as here with `opacity`.
- The label is centred when the button is wider than the label.
