---
title: Button
group: Widgets
order: 1
about: Runs something when it is pressed.
alt: Three buttons: Cancel, Save in the accent colour, and Archive, which is off
guide: widgets-and-themes
home: 1
---
Use `primary_button` for the main action of a view, `danger_button` for what cannot be taken back, and `button` for the rest.

- A press, Enter or Space runs `on_click`. The click fires on release, when the press and the release hit the same button.
- `transition` eases the colour from one state to the next. Without it the colour changes at once.
- `disabled(true)` turns it off for the pointer, the keyboard and a screen reader. It is dimmed by half then. A lower `opacity` dims it more, as here.
- The label is centred when the button is wider than the label.
- `toggle_button` stays pressed until the next press, and `toggle_group` puts some of these side by side.
- `menu_button` opens a menu under it. `split_button` does the usual thing and has an arrow for the other ways to do it.
