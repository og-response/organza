---
title: Card and group box
group: Widgets
order: 7.6
about: A box around what belongs together, with a title or without.
alt: A box with the title Delivery, an address and a checked checkbox
guide: widgets-and-themes
---
- `theme.group_box("Delivery")` has a title, and `theme.card()` is the same box without one. Chain what is in it with `child`.
- The children stand under each other, 12 px apart.
- A screen reader says the title when it enters the box.
- A card with an `on_click` is a button. Add `focusable`, `focus_ring` and `hover_bg`, so that it looks and works like one.
