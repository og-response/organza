---
title: Eight more widgets
about: Tabs, radio buttons, a segmented control, progress, an accordion, popovers, drawers and toasts.
---
The first page of widgets had what a form needs. These eight are what most apps built by hand after that:

- [Tabs](../components/tabs.html), a [segmented control](../components/segmented.html) and a [radio group](../components/radio-group.html), which choose one of a few.
- A [progress bar and a spinner](../components/progress.html), and an [accordion](../components/accordion.html).
- [Popovers](../components/popover.html), [drawers](../components/drawer.html) and [toasts](../components/toast.html), which open over the page.

All of them work with the keyboard, follow the theme and tell a screen reader what they are.

## What they cost

- Making one takes 2 to 12 millionths of a second on an M-series Mac, and a press on it less than 8.
- At rest none of them asks for a frame, except the spinner.
- The spinner turns in twelve steps a second and the program sleeps between them. A smooth one on a 120 Hz display asks for ten times as many frames.

A test counts the nodes, the layout and the drawing of every widget and compares them with a table, so none of them gets dearer without anyone seeing it.

## What to know

The parts for Windows and Linux screen readers are written and wait for their first run in our tests.
