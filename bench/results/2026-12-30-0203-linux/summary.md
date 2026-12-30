# Results: 2026-12-30-0203

date: 2026-12-30T02:03:35Z
cpu: Intel(R) Xeon(R) 6975P-C
threads: 4
memory: 15 GB
linux: Ubuntu 24.04.5 LTS, kernel 7.0.0-1018-aws
session: ?, DISPLAY=:99, WAYLAND_DISPLAY=
gpu: llvmpipe (LLVM 20.1.2, 256 bits)
rounds: 3, frames per scenario: 240, warm-up: 30
organza: cf1b063


## fps (frames drawn a second), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 59.00 | 62.00 | 31.00 | - | - |
| ScrollSidebar | 59.00 | 63.00 | 31.00 | - | - |
| ScrollPage | 59.00 | 62.00 | 31.00 | - | - |
| ScrollTable | 59.00 | 63.00 | 31.00 | - | - |
| RefreshTable | 31.00 | 31.00 | 29.00 | - | - |
| ScrollList | 59.00 | 62.00 | 63.00 | - | - |
| WorkspaceQuotes | 59.00 | 60.00 | 14.00 | - | - |
| WorkspaceScroll | 59.00 | 63.00 | 15.00 | - | - |
| WorkspaceHover | 58.00 | 62.00 | 14.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.13 | 1.34 | 9.48 | 10.3x | 72.9x |
| ScrollSidebar | 0.12 | 1.55 | 9.56 | 12.9x | 79.7x |
| ScrollPage | 0.12 | 0.59 | 9.60 | 4.9x | 80.0x |
| ScrollTable | 0.28 | 1.22 | 5.85 | 4.4x | 20.9x |
| RefreshTable | 0.35 | 0.90 | 6.35 | 2.6x | 18.1x |
| ScrollList | 0.18 | 0.81 | 4.61 | 4.5x | 25.6x |
| WorkspaceQuotes | 0.87 | 4.64 | 16.00 | 5.3x | 18.4x |
| WorkspaceScroll | 0.86 | 4.95 | 14.87 | 5.8x | 17.3x |
| WorkspaceHover | 0.74 | 4.65 | 15.31 | 6.3x | 20.7x |

## cpu p95 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.20 | 1.42 | 10.15 | 7.1x | 50.8x |
| ScrollSidebar | 0.17 | 1.69 | 9.73 | 9.9x | 57.2x |
| ScrollPage | 0.16 | 1.82 | 9.80 | 11.4x | 61.2x |
| ScrollTable | 0.35 | 1.66 | 6.09 | 4.7x | 17.4x |
| RefreshTable | 0.51 | 1.57 | 6.99 | 3.1x | 13.7x |
| ScrollList | 0.26 | 1.35 | 5.01 | 5.2x | 19.3x |
| WorkspaceQuotes | 1.04 | 5.48 | 17.22 | 5.3x | 16.6x |
| WorkspaceScroll | 1.04 | 5.76 | 15.77 | 5.5x | 15.2x |
| WorkspaceHover | 0.87 | 5.28 | 16.14 | 6.1x | 18.6x |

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
| Spinner | 9.00 | 77.00 | 144.00 | 8.6x | 16.0x |
| ScrollSidebar | 54.00 | 82.00 | 146.00 | 1.5x | 2.7x |
| ScrollPage | 53.00 | 115.00 | 149.00 | 2.2x | 2.8x |
| ScrollTable | 75.00 | 144.00 | 207.00 | 1.9x | 2.8x |
| RefreshTable | 20.00 | 80.00 | 195.00 | 4.0x | 9.8x |
| ScrollList | 45.00 | 78.00 | 206.00 | 1.7x | 4.6x |
| WorkspaceQuotes | 108.00 | 149.00 | 270.00 | 1.4x | 2.5x |
| WorkspaceScroll | 106.00 | 155.00 | 280.00 | 1.5x | 2.6x |
| WorkspaceHover | 103.00 | 153.00 | 267.00 | 1.5x | 2.6x |

## memory (MB), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 126.00 | 171.00 | 156.00 | 1.4x | 1.2x |
| ScrollSidebar | 126.00 | 178.00 | 156.00 | 1.4x | 1.2x |
| ScrollPage | 126.00 | 203.00 | 156.00 | 1.6x | 1.2x |
| ScrollTable | 127.00 | 214.00 | 158.00 | 1.7x | 1.2x |
| RefreshTable | 127.00 | 215.00 | 158.00 | 1.7x | 1.2x |
| ScrollList | 128.00 | 218.00 | 160.00 | 1.7x | 1.2x |
| WorkspaceQuotes | 138.00 | 257.00 | 195.00 | 1.9x | 1.4x |
| WorkspaceScroll | 139.00 | 273.00 | 195.00 | 2.0x | 1.4x |
| WorkspaceHover | 139.00 | 279.00 | 195.00 | 2.0x | 1.4x |
