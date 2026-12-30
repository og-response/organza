---
title: Cards, badges and callouts
about: Eleven small widgets that most screens are made of, from an icon button to an empty state.
---
Every app has a card, a badge and a line that says "nothing here yet", and every app drew them by hand. These eleven are ready now:

- An [icon button](../components/icon-button.html), and a [text area](../components/text-area.html) that grows with its lines.
- A [card and a group box](../components/card.html), and a [divider](../components/divider.html).
- An [avatar](../components/avatar.html), a [badge](../components/badge.html) and a [key cap](../components/key-cap.html).
- A [meter](../components/meter.html) that shows when a value leaves its good range.
- A [callout](../components/callout.html), a [skeleton](../components/skeleton.html) and an [empty state](../components/empty-state.html).

A callout has another sign for each tone, and a meter has a cut at each limit, so neither of them depends on the colour alone. The skeleton stands still: a page that waits for its data asks for no frame.

## What they cost

Measured on an M5 Max, in the time of the processor for the change and the frame after it, without the graphics processor. The words were new each time, so none of their lines was kept from before:

| | Time |
| --- | --- |
| Make a card, a divider or a skeleton | 0.6 to 0.7 µs |
| Make a badge, a key cap or an avatar | 0.8 to 1.1 µs |
| Make an icon button or a meter | 1.1 to 1.2 µs |
| Make an empty state | 2.9 µs |
| Make a callout | 5.2 µs |
| Make a text area with two lines | 9.3 µs |
| Press an icon button and let it go | 0.2 µs |
| Give a meter a new value | 0.4 µs |
| Type a letter in a text area | 12 µs |

At rest none of them asks for a frame. A frame at 120 Hz lasts 8,333 µs.

## How many there are

Of the 65 kinds of controls that we counted, Organza has 41 now, Blood 31 and gpui-component 63. [The table](https://github.com/og-response/organza/blob/main/docs/COMPONENTS.md) says which, and what comes next.
