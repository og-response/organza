---
title: Ahead on the GPU too
about: New measurements against GPUI Fast and GPUI on Windows, macOS and Linux, and what is still behind.
---
Until now Organza saved the processor's time and not the GPU's. That has changed. This is the GPU time of one frame in the nine scenes, in µs. Lower is better.

| Scene | Mac, Organza | Mac, GPUI Fast | Windows, Organza | Windows, GPUI Fast |
| --- | --: | --: | --: | --: |
| Spinner | 55 | 57 | 23 | 40 |
| ScrollSidebar | 50 | 61 | 24 | 42 |
| ScrollPage | 51 | 79 | 25 | 31 |
| ScrollTable | 57 | 93 | 31 | 68 |
| RefreshTable | 54 | 88 | 35 | 69 |
| ScrollList | 46 | 58 | 29 | 39 |
| WorkspaceQuotes | 66 | 76 | 49 | 114 |
| WorkspaceScroll | 67 | 75 | 36 | 98 |
| WorkspaceHover | 65 | 73 | 33 | 113 |

The Mac is an M5 Max at Retina scale, on 29 December 2026. The PC has a graphics card of its own, on 22 December. Spinner on the Mac counts as level: single runs differ by more than 2 µs. In RefreshTable on Windows GPUI Fast drew 23 frames a second and Organza 32, so the two do not compare.

## What we did

- **macOS** leaves out what is scrolled out of view, and draws each plain panel once. Panels cover 89 % of the busiest page, and they were drawn twice.
- **Windows and Linux** draw only the rectangle around what changed.
- **Without a graphics card** the pixels of a scrolled list or table are moved, and only the strip that came into view is drawn.

## Where Organza is still behind

- On Windows without a graphics card a scrolled list took 1,191 µs a frame and 898 with GPUI Fast, and a table drew 51 frames a second and not 59. Measured again on 30 December, the table draws 63 frames and GPUI Fast 57. The list draws 63 against 55.
- On Linux without a graphics card Organza drew 56 to 59 frames a second, and the other two 60 to 63. On 30 December it was 58 to 59 of the 60 that are asked for.
- Nobody has measured Linux with a real graphics card, or an integrated one on Windows since these changes.

The method and the raw reports are in [the benchmarks](https://github.com/og-response/organza/blob/main/BENCHMARKS.md).
