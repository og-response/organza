---
title: Scroll area
group: Widgets
order: 11
about: A column that scrolls, with a thumb you can drag.
alt: A list of threads with a scroll thumb at its right edge
guide: widgets-and-themes
---
- It scrolls down only. For a sideways or two-way scroll, put `overflow_x_scroll` or `overflow_scroll` on an element.
- At an end of the content the wheel goes on to the scroll box outside.
- It cuts what is drawn outside its box, so give the content 4 px of padding when it holds things with a focus ring.
- For thousands of rows use a [virtual list](virtual-list.html), which builds only the rows in view.
