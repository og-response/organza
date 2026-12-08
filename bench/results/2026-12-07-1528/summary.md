# Results: 2026-12-07-1528

date: 2026-12-07T15:28:47Z
cpu: Intel(R) Xeon(R) Processor @ 2.30GHz
threads: 4
memory: 15 GB
linux: Ubuntu 24.04.5 LTS, kernel 6.18.44-fc-v1300
session: ?, DISPLAY=:99, WAYLAND_DISPLAY=
gpu: ?
rounds: 3, frames per scenario: 240, warm-up: 30
organza: e6df40e


## fps (frames drawn a second), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 58.00 | 63.00 | 3.00 | - | - |
| ScrollSidebar | 58.00 | 62.00 | 3.00 | - | - |
| ScrollPage | 58.00 | 62.00 | 3.00 | - | - |
| ScrollTable | 59.00 | 62.00 | 5.00 | - | - |
| RefreshTable | 32.00 | 30.00 | 5.00 | - | - |
| ScrollList | 59.00 | 62.00 | 6.00 | - | - |
| WorkspaceQuotes | 58.00 | 41.00 | 1.00 | - | - |
| WorkspaceScroll | 58.00 | 42.00 | 1.00 | - | - |
| WorkspaceHover | 57.00 | 46.00 | 2.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.30 | 2.20 | 304.58 | 7.3x | 1015.3x |
| ScrollSidebar | 0.37 | 2.23 | 300.27 | 6.0x | 811.5x |
| ScrollPage | 0.32 | 0.95 | 302.73 | 3.0x | 946.0x |
| ScrollTable | 0.46 | 1.99 | 177.58 | 4.3x | 386.0x |
| RefreshTable | 0.47 | 1.60 | 177.08 | 3.4x | 376.8x |
| ScrollList | 0.45 | 1.56 | 140.39 | 3.5x | 312.0x |
| WorkspaceQuotes | 1.34 | 7.34 | 772.11 | 5.5x | 576.2x |
| WorkspaceScroll | 1.26 | 8.07 | 771.52 | 6.4x | 612.3x |
| WorkspaceHover | 1.24 | 7.10 | 761.62 | 5.7x | 614.2x |

## cpu p95 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.46 | 2.78 | 379.67 | 6.0x | 825.4x |
| ScrollSidebar | 0.49 | 3.23 | 366.13 | 6.6x | 747.2x |
| ScrollPage | 0.43 | 2.82 | 344.57 | 6.6x | 801.3x |
| ScrollTable | 0.64 | 3.14 | 212.42 | 4.9x | 331.9x |
| RefreshTable | 0.78 | 3.53 | 205.64 | 4.5x | 263.6x |
| ScrollList | 0.70 | 2.60 | 181.51 | 3.7x | 259.3x |
| WorkspaceQuotes | 2.14 | 10.94 | 890.75 | 5.1x | 416.2x |
| WorkspaceScroll | 2.06 | 12.21 | 873.10 | 5.9x | 423.8x |
| WorkspaceHover | 1.83 | 11.13 | 854.55 | 6.1x | 467.0x |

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
| Spinner | 125.00 | 102.00 | 104.00 | 0.8x | 0.8x |
| ScrollSidebar | 131.00 | 100.00 | 104.00 | 0.8x | 0.8x |
| ScrollPage | 128.00 | 126.00 | 104.00 | 1.0x | 0.8x |
| ScrollTable | 162.00 | 152.00 | 114.00 | 0.9x | 0.7x |
| RefreshTable | 98.00 | 88.00 | 115.00 | 0.9x | 1.2x |
| ScrollList | 125.00 | 97.00 | 106.00 | 0.8x | 0.8x |
| WorkspaceQuotes | 199.00 | 134.00 | 117.00 | 0.7x | 0.6x |
| WorkspaceScroll | 180.00 | 135.00 | 117.00 | 0.8x | 0.7x |
| WorkspaceHover | 185.00 | 142.00 | 118.00 | 0.8x | 0.6x |

## memory (MB), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 130.00 | 166.00 | 152.00 | 1.3x | 1.2x |
| ScrollSidebar | 130.00 | 174.00 | 153.00 | 1.3x | 1.2x |
| ScrollPage | 130.00 | 197.00 | 153.00 | 1.5x | 1.2x |
| ScrollTable | 132.00 | 209.00 | 154.00 | 1.6x | 1.2x |
| RefreshTable | 133.00 | 210.00 | 154.00 | 1.6x | 1.2x |
| ScrollList | 132.00 | 213.00 | 156.00 | 1.6x | 1.2x |
| WorkspaceQuotes | 141.00 | 253.00 | 190.00 | 1.8x | 1.3x |
| WorkspaceScroll | 141.00 | 267.00 | 191.00 | 1.9x | 1.4x |
| WorkspaceHover | 141.00 | 275.00 | 191.00 | 2.0x | 1.4x |
