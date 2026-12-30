# Results: 2026-12-29-2138

date: 2026-12-29T21:38:35Z
model: VirtualMac2,1
cpu: Apple M1 (Virtual)
cores: 3 performance,  efficiency
memory: 7 GB
macos: 26.7.3 (25G342)
power: AC Power
displays: 
rounds: 3, frames per scenario: 240, warm-up: 30
organza: 7bfd57a


## fps (frames drawn a second), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 60.00 | 60.00 | 60.00 | - | - |
| ScrollSidebar | 60.00 | 60.00 | 60.00 | - | - |
| ScrollPage | 60.00 | 60.00 | 60.00 | - | - |
| ScrollTable | 60.00 | 60.00 | 60.00 | - | - |
| RefreshTable | 31.00 | 9.00 | 17.00 | - | - |
| ScrollList | 60.00 | 60.00 | 60.00 | - | - |
| WorkspaceQuotes | 60.00 | 10.00 | 10.00 | - | - |
| WorkspaceScroll | 60.00 | 48.00 | 11.00 | - | - |
| WorkspaceHover | 60.00 | 19.00 | 18.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.24 | 1.40 | 2.25 | 5.8x | 9.4x |
| ScrollSidebar | 0.20 | 1.61 | 2.42 | 8.1x | 12.1x |
| ScrollPage | 0.21 | 0.50 | 2.28 | 2.4x | 10.9x |
| ScrollTable | 0.38 | 1.04 | 2.05 | 2.7x | 5.4x |
| RefreshTable | 0.18 | 0.07 | 0.15 | 0.4x | 0.8x |
| ScrollList | 0.27 | 0.65 | 1.76 | 2.4x | 6.5x |
| WorkspaceQuotes | 0.69 | 0.10 | 0.12 | 0.1x | 0.2x |
| WorkspaceScroll | 0.62 | 3.17 | 0.12 | 5.1x | 0.2x |
| WorkspaceHover | 0.63 | 0.10 | 0.13 | 0.2x | 0.2x |

## cpu p95 (ms), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.31 | 1.95 | 2.78 | 6.3x | 9.0x |
| ScrollSidebar | 0.36 | 2.07 | 3.01 | 5.8x | 8.4x |
| ScrollPage | 0.30 | 1.53 | 3.06 | 5.1x | 10.2x |
| ScrollTable | 0.49 | 1.34 | 2.57 | 2.7x | 5.2x |
| RefreshTable | 0.34 | 1.24 | 1.65 | 3.6x | 4.9x |
| ScrollList | 0.43 | 1.25 | 2.14 | 2.9x | 5.0x |
| WorkspaceQuotes | 0.99 | 3.80 | 5.51 | 3.8x | 5.6x |
| WorkspaceScroll | 0.88 | 4.26 | 5.37 | 4.8x | 6.1x |
| WorkspaceHover | 0.90 | 3.29 | 5.68 | 3.7x | 6.3x |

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
| Spinner | 3.00 | 11.00 | 14.00 | 3.7x | 4.7x |
| ScrollSidebar | 3.00 | 12.00 | 16.00 | 4.0x | 5.3x |
| ScrollPage | 3.00 | 5.00 | 16.00 | 1.7x | 5.3x |
| ScrollTable | 4.00 | 8.00 | 15.00 | 2.0x | 3.8x |
| RefreshTable | 2.00 | 2.00 | 4.00 | 1.0x | 2.0x |
| ScrollList | 3.00 | 6.00 | 13.00 | 2.0x | 4.3x |
| WorkspaceQuotes | 5.00 | 4.00 | 6.00 | 0.8x | 1.2x |
| WorkspaceScroll | 5.00 | 17.00 | 6.00 | 3.4x | 1.2x |
| WorkspaceHover | 5.00 | 4.00 | 7.00 | 0.8x | 1.4x |

## memory (MB), median of 3 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 30.00 | 41.00 | 40.00 | 1.4x | 1.3x |
| ScrollSidebar | 30.00 | 48.00 | 40.00 | 1.6x | 1.3x |
| ScrollPage | 30.00 | 65.00 | 40.00 | 2.2x | 1.3x |
| ScrollTable | 31.00 | 65.00 | 41.00 | 2.1x | 1.3x |
| RefreshTable | 31.00 | 65.00 | 41.00 | 2.1x | 1.3x |
| ScrollList | 31.00 | 69.00 | 44.00 | 2.2x | 1.4x |
| WorkspaceQuotes | 40.00 | 83.00 | 50.00 | 2.1x | 1.2x |
| WorkspaceScroll | 40.00 | 115.00 | 50.00 | 2.9x | 1.2x |
| WorkspaceHover | 40.00 | 118.00 | 50.00 | 3.0x | 1.2x |
