# Results: 2026-12-07-1607

date: 2026-12-07T16:07:23Z
cpu: Intel(R) Xeon(R) Processor @ 2.30GHz
threads: 4
memory: 15 GB
linux: Ubuntu 24.04.5 LTS, kernel 6.18.44-fc-v1300
session: ?, DISPLAY=:99, WAYLAND_DISPLAY=
gpu: ?
rounds: 3, frames per scenario: 240, warm-up: 30
organza: 4084582


## fps (frames drawn a second), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 58.00 | 62.00 | 3.00 | - | - |
| ScrollSidebar | 59.00 | 62.00 | 3.00 | - | - |
| ScrollPage | 58.00 | 62.00 | 3.00 | - | - |
| ScrollTable | 58.00 | 63.00 | 5.00 | - | - |
| RefreshTable | 31.00 | 31.00 | 5.00 | - | - |
| ScrollList | 58.00 | 62.00 | 6.00 | - | - |
| WorkspaceQuotes | 58.00 | 47.00 | 1.00 | - | - |
| WorkspaceScroll | 58.00 | 52.00 | 1.00 | - | - |
| WorkspaceHover | 57.00 | 50.00 | 1.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.33 | 2.13 | 309.57 | 6.5x | 938.1x |
| ScrollSidebar | 0.36 | 2.28 | 300.42 | 6.3x | 834.5x |
| ScrollPage | 0.38 | 0.99 | 300.79 | 2.6x | 791.6x |
| ScrollTable | 0.49 | 1.80 | 175.66 | 3.7x | 358.5x |
| RefreshTable | 0.48 | 0.76 | 174.42 | 1.6x | 363.4x |
| ScrollList | 0.44 | 1.33 | 138.20 | 3.0x | 314.1x |
| WorkspaceQuotes | 1.33 | 7.05 | 774.73 | 5.3x | 582.5x |
| WorkspaceScroll | 1.54 | 7.16 | 766.05 | 4.6x | 497.4x |
| WorkspaceHover | 1.20 | 7.31 | 770.51 | 6.1x | 642.1x |

## cpu p95 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.46 | 3.24 | 344.03 | 7.0x | 747.9x |
| ScrollSidebar | 0.53 | 3.47 | 347.07 | 6.5x | 654.8x |
| ScrollPage | 0.49 | 2.60 | 373.24 | 5.3x | 761.7x |
| ScrollTable | 0.68 | 3.52 | 195.40 | 5.2x | 287.4x |
| RefreshTable | 0.71 | 3.11 | 199.99 | 4.4x | 281.7x |
| ScrollList | 0.70 | 2.48 | 175.12 | 3.5x | 250.2x |
| WorkspaceQuotes | 1.96 | 10.64 | 863.57 | 5.4x | 440.6x |
| WorkspaceScroll | 2.51 | 11.36 | 835.40 | 4.5x | 332.8x |
| WorkspaceHover | 1.75 | 11.77 | 937.93 | 6.7x | 536.0x |

## instr p50 (M), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | - | - | - | - | - |
| ScrollSidebar | - | - | - | - | - |
| ScrollPage | - | - | - | - | - |
| ScrollTable | - | - | - | - | - |
| RefreshTable | - | - | - | - | - |
| ScrollList | - | - | - | - | - |
| WorkspaceQuotes | - | - | - | - | - |
| WorkspaceScroll | - | - | - | - | - |
| WorkspaceHover | - | - | - | - | - |

## proc (%), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 79.00 | 101.00 | 104.00 | 1.3x | 1.3x |
| ScrollSidebar | 84.00 | 103.00 | 104.00 | 1.2x | 1.2x |
| ScrollPage | 86.00 | 130.00 | 104.00 | 1.5x | 1.2x |
| ScrollTable | 118.00 | 149.00 | 115.00 | 1.3x | 1.0x |
| RefreshTable | 67.00 | 81.00 | 115.00 | 1.2x | 1.7x |
| ScrollList | 71.00 | 99.00 | 107.00 | 1.4x | 1.5x |
| WorkspaceQuotes | 156.00 | 141.00 | 117.00 | 0.9x | 0.8x |
| WorkspaceScroll | 157.00 | 149.00 | 117.00 | 0.9x | 0.7x |
| WorkspaceHover | 143.00 | 143.00 | 117.00 | 1.0x | 0.8x |

## memory (MB), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 130.00 | 164.00 | 150.00 | 1.3x | 1.2x |
| ScrollSidebar | 131.00 | 171.00 | 151.00 | 1.3x | 1.2x |
| ScrollPage | 131.00 | 195.00 | 151.00 | 1.5x | 1.2x |
| ScrollTable | 133.00 | 207.00 | 152.00 | 1.6x | 1.1x |
| RefreshTable | 133.00 | 208.00 | 152.00 | 1.6x | 1.1x |
| ScrollList | 133.00 | 209.00 | 154.00 | 1.6x | 1.2x |
| WorkspaceQuotes | 141.00 | 250.00 | 188.00 | 1.8x | 1.3x |
| WorkspaceScroll | 142.00 | 266.00 | 189.00 | 1.9x | 1.3x |
| WorkspaceHover | 142.00 | 272.00 | 189.00 | 1.9x | 1.3x |
