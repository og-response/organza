# Results: 2026-12-30-0204

date: 2026-12-30T02:04:33Z
model: VirtualMac2,1
cpu: Apple M1 (Virtual)
cores: 3 performance,  efficiency
memory: 7 GB
macos: 26.7.3 (25G342)
power: AC Power
displays: 
rounds: 3, frames per scenario: 240, warm-up: 30
organza: cf1b063


## fps (frames drawn a second), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 60.00 | 60.00 | 59.00 | - | - |
| ScrollSidebar | 60.00 | 60.00 | 60.00 | - | - |
| ScrollPage | 60.00 | 60.00 | 60.00 | - | - |
| ScrollTable | 60.00 | 60.00 | 60.00 | - | - |
| RefreshTable | 32.00 | 18.00 | 7.00 | - | - |
| ScrollList | 60.00 | 60.00 | 60.00 | - | - |
| WorkspaceQuotes | 60.00 | 10.00 | 9.00 | - | - |
| WorkspaceScroll | 60.00 | 44.00 | 10.00 | - | - |
| WorkspaceHover | 59.00 | 18.00 | 19.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.35 | 2.54 | 10.61 | 7.3x | 30.3x |
| ScrollSidebar | 0.35 | 2.05 | 10.06 | 5.9x | 28.7x |
| ScrollPage | 0.34 | 1.01 | 9.35 | 3.0x | 27.5x |
| ScrollTable | 0.66 | 2.09 | 6.24 | 3.2x | 9.5x |
| RefreshTable | 0.44 | 0.27 | 0.09 | 0.6x | 0.2x |
| ScrollList | 0.47 | 1.49 | 5.90 | 3.2x | 12.6x |
| WorkspaceQuotes | 1.20 | 0.22 | 0.10 | 0.2x | 0.1x |
| WorkspaceScroll | 1.08 | 4.92 | 0.14 | 4.6x | 0.1x |
| WorkspaceHover | 1.10 | 0.31 | 0.19 | 0.3x | 0.2x |

## cpu p95 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.59 | 3.88 | 15.90 | 6.6x | 26.9x |
| ScrollSidebar | 0.61 | 3.11 | 15.83 | 5.1x | 26.0x |
| ScrollPage | 0.58 | 1.50 | 15.60 | 2.6x | 26.9x |
| ScrollTable | 0.94 | 2.92 | 11.08 | 3.1x | 11.8x |
| RefreshTable | 0.78 | 3.11 | 10.44 | 4.0x | 13.4x |
| ScrollList | 0.78 | 2.64 | 9.74 | 3.4x | 12.5x |
| WorkspaceQuotes | 2.21 | 8.22 | 19.56 | 3.7x | 8.9x |
| WorkspaceScroll | 2.13 | 9.86 | 20.07 | 4.6x | 9.4x |
| WorkspaceHover | 2.11 | 7.68 | 18.90 | 3.6x | 9.0x |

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
| Spinner | 5.00 | 19.00 | 68.00 | 3.8x | 13.6x |
| ScrollSidebar | 6.00 | 17.00 | 67.00 | 2.8x | 11.2x |
| ScrollPage | 6.00 | 10.00 | 67.00 | 1.7x | 11.2x |
| ScrollTable | 8.00 | 16.00 | 45.00 | 2.0x | 5.6x |
| RefreshTable | 5.00 | 7.00 | 8.00 | 1.4x | 1.6x |
| ScrollList | 6.00 | 13.00 | 39.00 | 2.2x | 6.5x |
| WorkspaceQuotes | 11.00 | 9.00 | 17.00 | 0.8x | 1.5x |
| WorkspaceScroll | 11.00 | 32.00 | 17.00 | 2.9x | 1.5x |
| WorkspaceHover | 11.00 | 10.00 | 25.00 | 0.9x | 2.3x |

## memory (MB), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 30.00 | 41.00 | 44.00 | 1.4x | 1.5x |
| ScrollSidebar | 30.00 | 60.00 | 44.00 | 2.0x | 1.5x |
| ScrollPage | 30.00 | 68.00 | 44.00 | 2.3x | 1.5x |
| ScrollTable | 31.00 | 66.00 | 45.00 | 2.1x | 1.5x |
| RefreshTable | 31.00 | 66.00 | 45.00 | 2.1x | 1.5x |
| ScrollList | 32.00 | 71.00 | 48.00 | 2.2x | 1.5x |
| WorkspaceQuotes | 39.00 | 83.00 | 60.00 | 2.1x | 1.5x |
| WorkspaceScroll | 39.00 | 115.00 | 60.00 | 2.9x | 1.5x |
| WorkspaceHover | 39.00 | 117.00 | 61.00 | 3.0x | 1.6x |
