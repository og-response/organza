# Results: 2026-12-29-2140

date: 2026-12-29T21:40:21Z
cpu: AMD EPYC 9V45 96-Core Processor
threads: 4
memory: 15 GB
linux: Ubuntu 24.04.5 LTS, kernel 7.0.0-1020-azure
session: ?, DISPLAY=:99, WAYLAND_DISPLAY=
gpu: llvmpipe (LLVM 20.1.2, 256 bits)
rounds: 3, frames per scenario: 240, warm-up: 30
organza: 7bfd57a


## fps (frames drawn a second), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 59.00 | 62.00 | 63.00 | - | - |
| ScrollSidebar | 59.00 | 63.00 | 63.00 | - | - |
| ScrollPage | 59.00 | 62.00 | 62.00 | - | - |
| ScrollTable | 59.00 | 62.00 | 63.00 | - | - |
| RefreshTable | 31.00 | 31.00 | 31.00 | - | - |
| ScrollList | 59.00 | 63.00 | 62.00 | - | - |
| WorkspaceQuotes | 58.00 | 60.00 | 60.00 | - | - |
| WorkspaceScroll | 58.00 | 61.00 | 62.00 | - | - |
| WorkspaceHover | 56.00 | 62.00 | 62.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.06 | 1.14 | 1.93 | 19.0x | 32.2x |
| ScrollSidebar | 0.06 | 1.30 | 1.99 | 21.7x | 33.2x |
| ScrollPage | 0.06 | 0.51 | 2.00 | 8.5x | 33.3x |
| ScrollTable | 0.12 | 1.01 | 1.61 | 8.4x | 13.4x |
| RefreshTable | 0.11 | 0.69 | 1.82 | 6.3x | 16.5x |
| ScrollList | 0.09 | 0.63 | 1.49 | 7.0x | 16.6x |
| WorkspaceQuotes | 0.59 | 4.53 | 5.78 | 7.7x | 9.8x |
| WorkspaceScroll | 0.62 | 4.90 | 6.84 | 7.9x | 11.0x |
| WorkspaceHover | 0.51 | 4.76 | 6.20 | 9.3x | 12.2x |

## cpu p95 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.11 | 1.59 | 2.07 | 14.5x | 18.8x |
| ScrollSidebar | 0.08 | 1.60 | 2.19 | 20.0x | 27.4x |
| ScrollPage | 0.10 | 1.93 | 2.15 | 19.3x | 21.5x |
| ScrollTable | 0.20 | 1.65 | 2.58 | 8.2x | 12.9x |
| RefreshTable | 0.36 | 1.43 | 2.09 | 4.0x | 5.8x |
| ScrollList | 0.17 | 1.10 | 1.69 | 6.5x | 9.9x |
| WorkspaceQuotes | 0.88 | 5.50 | 6.95 | 6.2x | 7.9x |
| WorkspaceScroll | 0.89 | 5.88 | 9.90 | 6.6x | 11.1x |
| WorkspaceHover | 0.74 | 5.76 | 7.68 | 7.8x | 10.4x |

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
| Spinner | 6.00 | 58.00 | 58.00 | 9.7x | 9.7x |
| ScrollSidebar | 39.00 | 62.00 | 59.00 | 1.6x | 1.5x |
| ScrollPage | 38.00 | 100.00 | 59.00 | 2.6x | 1.6x |
| ScrollTable | 53.00 | 111.00 | 65.00 | 2.1x | 1.2x |
| RefreshTable | 18.00 | 63.00 | 59.00 | 3.5x | 3.3x |
| ScrollList | 33.00 | 57.00 | 54.00 | 1.7x | 1.6x |
| WorkspaceQuotes | 82.00 | 129.00 | 127.00 | 1.6x | 1.5x |
| WorkspaceScroll | 82.00 | 132.00 | 126.00 | 1.6x | 1.5x |
| WorkspaceHover | 79.00 | 132.00 | 128.00 | 1.7x | 1.6x |

## memory (MB), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 126.00 | 170.00 | 159.00 | 1.3x | 1.3x |
| ScrollSidebar | 126.00 | 178.00 | 160.00 | 1.4x | 1.3x |
| ScrollPage | 126.00 | 202.00 | 160.00 | 1.6x | 1.3x |
| ScrollTable | 127.00 | 213.00 | 161.00 | 1.7x | 1.3x |
| RefreshTable | 127.00 | 214.00 | 161.00 | 1.7x | 1.3x |
| ScrollList | 127.00 | 215.00 | 162.00 | 1.7x | 1.3x |
| WorkspaceQuotes | 139.00 | 255.00 | 172.00 | 1.8x | 1.2x |
| WorkspaceScroll | 139.00 | 270.00 | 172.00 | 1.9x | 1.2x |
| WorkspaceHover | 139.00 | 277.00 | 172.00 | 2.0x | 1.2x |
