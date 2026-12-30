---
title: Icon button
group: Widgets
order: 1.1
about: A button with an icon and no words.
alt: Four square buttons in a row: a plus in a box with a border, a magnifying glass under the pointer, a star and an arrow down
guide: widgets-and-themes
---
- The second argument is its name. A screen reader says it, so give one that tells what the button does.
- People who look at it need the name too: `theme.tooltip` shows it under the pointer and at the focus of the keyboard.
- It has no fill and no border until the pointer is over it. Chain `bg` and `border_color` for one that stands out, like the first.
- It is as high as a button with words, so both fit in one row.
- `Ui::add_icon` reads an SVG once. Keep the `IconId` and use it for each button with that icon.
