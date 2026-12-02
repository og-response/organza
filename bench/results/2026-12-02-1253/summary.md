# Results: 2026-12-02-1253

date: 2026-12-02T11:53:04Z
rounds: 3, frames per scenario: 240, warm-up: 30
weft: c00a915


## fps (frames drawn a second), median of 3 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 236.00 | 237.00 | 234.00 | - | - |
| ScrollSidebar | 238.00 | 240.00 | 239.00 | - | - |
| ScrollPage | 226.00 | 227.00 | 238.00 | - | - |
| ScrollTable | 201.00 | 239.00 | 196.00 | - | - |
| RefreshTable | 32.00 | 29.00 | 27.00 | - | - |
| ScrollList | 217.00 | 228.00 | 240.00 | - | - |
| WorkspaceQuotes | - | 53.00 | 60.00 | - | - |
| WorkspaceScroll | - | 240.00 | 234.00 | - | - |
| WorkspaceHover | - | 214.00 | 216.00 | - | - |

## cpu p50 (ms), median of 3 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.04 | 0.43 | 3.14 | 10.8x | 78.5x |
| ScrollSidebar | 0.03 | 0.36 | 3.17 | 12.0x | 105.7x |
| ScrollPage | 0.03 | 0.17 | 3.18 | 5.7x | 106.0x |
| ScrollTable | 0.08 | 0.37 | 1.93 | 4.6x | 24.1x |
| RefreshTable | 0.02 | 0.04 | 0.03 | 2.0x | 1.5x |
| ScrollList | 0.06 | 0.25 | 1.50 | 4.2x | 25.0x |
| WorkspaceQuotes | - | 0.07 | 0.13 | - | - |
| WorkspaceScroll | - | 1.19 | 3.34 | - | - |
| WorkspaceHover | - | 0.92 | 3.12 | - | - |

## cpu p95 (ms), median of 3 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.07 | 0.65 | 3.53 | 9.3x | 50.4x |
| ScrollSidebar | 0.05 | 0.51 | 3.38 | 10.2x | 67.6x |
| ScrollPage | 0.06 | 0.24 | 3.42 | 4.0x | 57.0x |
| ScrollTable | 0.12 | 0.48 | 2.13 | 4.0x | 17.8x |
| RefreshTable | 0.14 | 0.42 | 2.21 | 3.0x | 15.8x |
| ScrollList | 0.12 | 0.38 | 1.66 | 3.2x | 13.8x |
| WorkspaceQuotes | - | 2.22 | 6.98 | - | - |
| WorkspaceScroll | - | 2.39 | 6.86 | - | - |
| WorkspaceHover | - | 2.10 | 6.88 | - | - |

## instr p50 (M), median of 3 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.30 | 7.50 | 76.70 | 25.0x | 255.7x |
| ScrollSidebar | 0.30 | 5.80 | 78.40 | 19.3x | 261.3x |
| ScrollPage | 0.30 | 2.40 | 78.40 | 8.0x | 261.3x |
| ScrollTable | 1.10 | 5.70 | 44.60 | 5.2x | 40.5x |
| RefreshTable | 0.10 | 0.30 | 0.30 | 3.0x | 3.0x |
| ScrollList | 0.40 | 3.30 | 34.90 | 8.2x | 87.2x |
| WorkspaceQuotes | - | 0.60 | 1.50 | - | - |
| WorkspaceScroll | - | 16.50 | 71.10 | - | - |
| WorkspaceHover | - | 13.20 | 65.00 | - | - |

## proc (%), median of 3 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 5.00 | 14.00 | 79.00 | 2.8x | 15.8x |
| ScrollSidebar | 4.00 | 14.00 | 80.00 | 3.5x | 20.0x |
| ScrollPage | 4.00 | 8.00 | 79.00 | 2.0x | 19.8x |
| ScrollTable | 5.00 | 13.00 | 41.00 | 2.6x | 8.2x |
| RefreshTable | 1.00 | 5.00 | 10.00 | 5.0x | 10.0x |
| ScrollList | 5.00 | 10.00 | 40.00 | 2.0x | 8.0x |
| WorkspaceQuotes | - | 15.00 | 42.00 | - | - |
| WorkspaceScroll | - | 36.00 | 98.00 | - | - |
| WorkspaceHover | - | 27.00 | 87.00 | - | - |

## memory (MB), median of 3 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 198.00 | 199.00 | 201.00 | 1.0x | 1.0x |
| ScrollSidebar | 198.00 | 225.00 | 202.00 | 1.1x | 1.0x |
| ScrollPage | 198.00 | 247.00 | 202.00 | 1.2x | 1.0x |
| ScrollTable | 199.00 | 235.00 | 203.00 | 1.2x | 1.0x |
| RefreshTable | 199.00 | 233.00 | 203.00 | 1.2x | 1.0x |
| ScrollList | 201.00 | 240.00 | 206.00 | 1.2x | 1.0x |
| WorkspaceQuotes | - | 263.00 | 233.00 | - | - |
| WorkspaceScroll | - | 308.00 | 233.00 | - | - |
| WorkspaceHover | - | 309.00 | 233.00 | - | - |
