# Results: 2026-12-02-2244

date: 2026-12-02T21:44:05Z
rounds: 5, frames per scenario: 240, warm-up: 30
organza: ffbb968


## fps (frames drawn a second), median of 5 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 60.00 | 60.00 | 60.00 | - | - |
| ScrollSidebar | 60.00 | 60.00 | 60.00 | - | - |
| ScrollPage | 60.00 | 60.00 | 60.00 | - | - |
| ScrollTable | 60.00 | 60.00 | 60.00 | - | - |
| RefreshTable | 31.00 | 30.00 | 30.00 | - | - |
| ScrollList | 60.00 | 60.00 | 60.00 | - | - |
| WorkspaceQuotes | 52.00 | 60.00 | 59.00 | - | - |
| WorkspaceScroll | 59.00 | 60.00 | 60.00 | - | - |
| WorkspaceHover | 58.00 | 60.00 | 60.00 | - | - |

## cpu p50 (ms), median of 5 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.09 | 0.64 | 3.57 | 7.1x | 39.7x |
| ScrollSidebar | 0.07 | 0.86 | 3.75 | 12.3x | 53.6x |
| ScrollPage | 0.15 | 0.36 | 3.78 | 2.4x | 25.2x |
| ScrollTable | 0.28 | 0.64 | 2.57 | 2.3x | 9.2x |
| RefreshTable | 0.18 | 0.33 | 2.40 | 1.8x | 13.3x |
| ScrollList | 0.16 | 0.37 | 1.87 | 2.3x | 11.7x |
| WorkspaceQuotes | 0.67 | 2.11 | 6.89 | 3.1x | 10.3x |
| WorkspaceScroll | 0.87 | 2.47 | 6.97 | 2.8x | 8.0x |
| WorkspaceHover | 0.41 | 2.04 | 6.75 | 5.0x | 16.5x |

## cpu p95 (ms), median of 5 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.16 | 0.87 | 3.94 | 5.4x | 24.6x |
| ScrollSidebar | 0.15 | 0.98 | 4.09 | 6.5x | 27.3x |
| ScrollPage | 0.23 | 0.97 | 4.09 | 4.2x | 17.8x |
| ScrollTable | 0.35 | 0.85 | 2.72 | 2.4x | 7.8x |
| RefreshTable | 0.28 | 0.85 | 2.83 | 3.0x | 10.1x |
| ScrollList | 0.30 | 0.67 | 2.19 | 2.2x | 7.3x |
| WorkspaceQuotes | 1.71 | 2.79 | 7.77 | 1.6x | 4.5x |
| WorkspaceScroll | 2.24 | 3.17 | 8.15 | 1.4x | 3.6x |
| WorkspaceHover | 1.93 | 2.94 | 8.04 | 1.5x | 4.2x |

## instr p50 (M), median of 5 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 0.30 | 8.00 | 77.90 | 26.7x | 259.7x |
| ScrollSidebar | 0.50 | 9.20 | 78.40 | 18.4x | 156.8x |
| ScrollPage | 0.60 | 2.50 | 78.40 | 4.2x | 130.7x |
| ScrollTable | 1.30 | 5.80 | 44.60 | 4.5x | 34.3x |
| RefreshTable | 1.20 | 4.10 | 42.20 | 3.4x | 35.2x |
| ScrollList | 0.50 | 3.20 | 34.90 | 6.4x | 69.8x |
| WorkspaceQuotes | 6.40 | 29.70 | 147.90 | 4.6x | 23.1x |
| WorkspaceScroll | 2.60 | 30.80 | 150.50 | 11.8x | 57.9x |
| WorkspaceHover | 0.90 | 28.30 | 144.80 | 31.4x | 160.9x |

## proc (%), median of 5 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 2.00 | 5.00 | 23.00 | 2.5x | 11.5x |
| ScrollSidebar | 1.00 | 7.00 | 24.00 | 7.0x | 24.0x |
| ScrollPage | 2.00 | 5.00 | 25.00 | 2.5x | 12.5x |
| ScrollTable | 3.00 | 5.00 | 17.00 | 1.7x | 5.7x |
| RefreshTable | 2.00 | 3.00 | 10.00 | 1.5x | 5.0x |
| ScrollList | 2.00 | 4.00 | 13.00 | 2.0x | 6.5x |
| WorkspaceQuotes | 5.00 | 14.00 | 37.00 | 2.8x | 7.4x |
| WorkspaceScroll | 8.00 | 16.00 | 39.00 | 2.0x | 4.9x |
| WorkspaceHover | 7.00 | 15.00 | 37.00 | 2.1x | 5.3x |

## memory (MB), median of 5 rounds

| scenario | organza | gpui-fast | gpui | gpui-fast / organza | gpui / organza |
|---|---|---|---|---|---|
| Spinner | 193.00 | 197.00 | 199.00 | 1.0x | 1.0x |
| ScrollSidebar | 194.00 | 210.00 | 199.00 | 1.1x | 1.0x |
| ScrollPage | 194.00 | 236.00 | 199.00 | 1.2x | 1.0x |
| ScrollTable | 195.00 | 231.00 | 201.00 | 1.2x | 1.0x |
| RefreshTable | 196.00 | 231.00 | 201.00 | 1.2x | 1.0x |
| ScrollList | 196.00 | 235.00 | 203.00 | 1.2x | 1.0x |
| WorkspaceQuotes | 204.00 | 286.00 | 228.00 | 1.4x | 1.1x |
| WorkspaceScroll | 215.00 | 317.00 | 231.00 | 1.5x | 1.1x |
| WorkspaceHover | 212.00 | 289.00 | 231.00 | 1.4x | 1.1x |
