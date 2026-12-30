# Results: 2026-12-30-1237

date: 2026-12-30T12:37:13Z
cpu: AMD EPYC 9V74 80-Core Processor
threads: 4
memory: 15 GB
linux: Ubuntu 24.04.5 LTS, kernel 7.0.0-1020-azure
session: ?, DISPLAY=:99, WAYLAND_DISPLAY=
gpu: llvmpipe (LLVM 20.1.2, 256 bits)
rounds: 3, frames per scenario: 240, warm-up: 30
organza: d981484


## fps (frames drawn a second), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 60.00 | 62.00 | 31.00 | - | - |
| ScrollSidebar | 60.00 | 62.00 | 31.00 | - | - |
| ScrollPage | 60.00 | 62.00 | 31.00 | - | - |
| ScrollTable | 60.00 | 62.00 | 31.00 | - | - |
| RefreshTable | 31.00 | 31.00 | 29.00 | - | - |
| ScrollList | 60.00 | 63.00 | 31.00 | - | - |
| WorkspaceQuotes | 60.00 | 39.00 | 10.00 | - | - |
| WorkspaceScroll | 60.00 | 38.00 | 10.00 | - | - |
| WorkspaceHover | 59.00 | 41.00 | 10.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.17 | 2.54 | 14.10 | 14.9x | 82.9x |
| ScrollSidebar | 0.16 | 2.85 | 14.37 | 17.8x | 89.8x |
| ScrollPage | 0.15 | 1.07 | 14.14 | 7.1x | 94.3x |
| ScrollTable | 0.37 | 2.10 | 8.53 | 5.7x | 23.1x |
| RefreshTable | 0.43 | 1.57 | 8.77 | 3.7x | 20.4x |
| ScrollList | 0.23 | 1.40 | 7.15 | 6.1x | 31.1x |
| WorkspaceQuotes | 1.19 | 8.14 | 22.72 | 6.8x | 19.1x |
| WorkspaceScroll | 1.28 | 8.46 | 22.99 | 6.6x | 18.0x |
| WorkspaceHover | 1.11 | 8.34 | 22.69 | 7.5x | 20.4x |

## cpu p95 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.23 | 2.71 | 14.62 | 11.8x | 63.6x |
| ScrollSidebar | 0.20 | 3.02 | 14.83 | 15.1x | 74.1x |
| ScrollPage | 0.19 | 2.94 | 14.38 | 15.5x | 75.7x |
| ScrollTable | 0.42 | 2.80 | 8.92 | 6.7x | 21.2x |
| RefreshTable | 0.62 | 2.72 | 9.16 | 4.4x | 14.8x |
| ScrollList | 0.34 | 2.07 | 7.48 | 6.1x | 22.0x |
| WorkspaceQuotes | 1.37 | 9.03 | 23.96 | 6.6x | 17.5x |
| WorkspaceScroll | 1.42 | 9.65 | 24.58 | 6.8x | 17.3x |
| WorkspaceHover | 1.22 | 9.84 | 24.16 | 8.1x | 19.8x |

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
| Spinner | 8.00 | 101.00 | 185.00 | 12.6x | 23.1x |
| ScrollSidebar | 61.00 | 109.00 | 187.00 | 1.8x | 3.1x |
| ScrollPage | 59.00 | 161.00 | 184.00 | 2.7x | 3.1x |
| ScrollTable | 83.00 | 182.00 | 257.00 | 2.2x | 3.1x |
| RefreshTable | 21.00 | 102.00 | 226.00 | 4.9x | 10.8x |
| ScrollList | 51.00 | 98.00 | 138.00 | 1.9x | 2.7x |
| WorkspaceQuotes | 131.00 | 134.00 | 282.00 | 1.0x | 2.2x |
| WorkspaceScroll | 130.00 | 131.00 | 284.00 | 1.0x | 2.2x |
| WorkspaceHover | 126.00 | 137.00 | 283.00 | 1.1x | 2.2x |

## memory (MB), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 126.00 | 171.00 | 157.00 | 1.4x | 1.2x |
| ScrollSidebar | 126.00 | 178.00 | 157.00 | 1.4x | 1.2x |
| ScrollPage | 126.00 | 203.00 | 157.00 | 1.6x | 1.2x |
| ScrollTable | 127.00 | 214.00 | 159.00 | 1.7x | 1.3x |
| RefreshTable | 127.00 | 215.00 | 158.00 | 1.7x | 1.2x |
| ScrollList | 128.00 | 218.00 | 160.00 | 1.7x | 1.2x |
| WorkspaceQuotes | 138.00 | 257.00 | 195.00 | 1.9x | 1.4x |
| WorkspaceScroll | 139.00 | 273.00 | 195.00 | 2.0x | 1.4x |
| WorkspaceHover | 140.00 | 279.00 | 195.00 | 2.0x | 1.4x |
