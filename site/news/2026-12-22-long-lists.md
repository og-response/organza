---
title: Lists of 100,000 rows
about: VirtualGrid fills the same few cells again as you scroll, so a longer list costs no more.
---
`VirtualList` adds up the heights of all its rows, which it must when they differ. When all rows are equal there is nothing to add up. The new `VirtualGrid` uses that: it has only the cells in view, and a cell that scrolls out is filled again for the item that comes in.

In a list of 100,000 rows, a scroll by one row takes 4 µs of a frame, and 57 µs with `VirtualList`.

It shows items in as many columns as fit, or in one column as a list. [See the code](../components/virtual-grid.html).
