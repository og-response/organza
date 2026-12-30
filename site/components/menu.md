---
title: Context menu
group: Widgets
order: 8
about: A list of actions at the pointer.
alt: A context menu with Open, Copy with its shortcut, and Delete in red
guide: buttons-double-presses-and-context-menus
home: 6
---
Call it from `on_press` when `press.button` is `PointerButton::Secondary`. It takes the same `Menu` as the menu bar, so one function can make the items of both.

- The arrows, Home, End and the first letter move the highlight. Enter, Space, a click or the item's own key runs the item.
- `enabled_when` turns an item off, and `danger` marks one that takes something away.
- `menu_button` is a button with such a menu under it, and `open_menu_under` opens one under any element.
- It has no menus inside menus and no check marks yet.
