---
title: Virtual grid
group: Elements
order: 29
about: Cells of one size that are filled again as they scroll.
alt: The first cells of a grid of 100,000 swatches
guide: grids-and-long-lists-of-equal-rows
---
- Its cost does not depend on the number of items. In a list of 100,000 rows, a scroll by one row takes 4 µs of a frame, against 57 µs with a virtual list.
- `GridShape::columns` fits as many columns as there is room for, and `GridShape::rows` makes a list.
- What your `fill` does not set stays from the item before, so set everything that differs.
