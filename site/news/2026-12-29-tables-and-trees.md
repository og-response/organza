---
title: Tables, trees and dates
about: Eight widgets for apps with data, among them a table for a million rows and a command palette.
---
An app with a list of invoices had to build its table by hand. These eight are ready now:

- A [table](../components/table.html) with sorting and columns to resize, and a [tree](../components/tree.html).
- A [combobox](../components/combobox.html), a [number field](../components/number-field.html), a [calendar](../components/calendar.html) and a [date picker](../components/date-picker.html).
- A [split pane](../components/split-pane.html) and a [command palette](../components/command-palette.html).

All of them work with the keyboard alone and tell a screen reader what they are.

## What they cost

Measured on an M5 Max, in the time of the processor for the event and the frame after it, without the graphics processor:

| | Time |
| --- | --- |
| Scroll a table of 1,000 rows | 4.4 µs |
| Scroll a table of 1,000,000 rows | 4.4 µs |
| Open a folder in a tree of 1,100 items | 14 µs |
| Open a folder in a tree of 110,000 items | 61 µs |
| Type a letter in a combobox of 10,000 options | 164 µs |
| Turn the month of a calendar | 14 µs |

At rest none of them asks for a frame. A frame at 120 Hz lasts 8,333 µs.

## How many there are

We read what Blood's `ui.kit` and gpui-component have and counted 65 kinds of controls. Organza has 30 of them, Blood 31 and gpui-component 63. [The table](https://github.com/og-response/organza/blob/main/docs/COMPONENTS.md) says which, and what comes next.
