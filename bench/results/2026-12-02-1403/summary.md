# Results: 2026-12-02-1403

date: 2026-12-02T13:03:34Z
rounds: 5, frames per scenario: 240, warm-up: 30
weft: c7bd173


## fps (frames drawn a second), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 239.00 | 239.00 | 240.00 | - | - |
| ScrollSidebar | 238.00 | 240.00 | 239.00 | - | - |
| ScrollPage | 231.00 | 227.00 | 240.00 | - | - |
| ScrollTable | 239.00 | 204.00 | 238.00 | - | - |
| RefreshTable | 32.00 | 29.00 | 28.00 | - | - |
| ScrollList | 238.00 | 226.00 | 240.00 | - | - |
| WorkspaceQuotes | 62.00 | 52.00 | 60.00 | - | - |
| WorkspaceScroll | 227.00 | 240.00 | 205.00 | - | - |
| WorkspaceHover | 218.00 | 220.00 | 226.00 | - | - |

## cpu p50 (ms), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.04 | 0.43 | 3.11 | 10.8x | 77.8x |
| ScrollSidebar | 0.04 | 0.36 | 3.17 | 9.0x | 79.2x |
| ScrollPage | 0.03 | 0.17 | 3.17 | 5.7x | 105.7x |
| ScrollTable | 0.07 | 0.38 | 1.90 | 5.4x | 27.1x |
| RefreshTable | 0.02 | 0.05 | 0.03 | 2.5x | 1.5x |
| ScrollList | 0.05 | 0.25 | 1.49 | 5.0x | 29.8x |
| WorkspaceQuotes | 0.02 | 0.07 | 0.13 | 3.5x | 6.5x |
| WorkspaceScroll | 0.12 | 1.15 | 3.32 | 9.6x | 27.7x |
| WorkspaceHover | 0.05 | 0.86 | 3.04 | 17.2x | 60.8x |

## cpu p95 (ms), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.07 | 0.63 | 3.49 | 9.0x | 49.9x |
| ScrollSidebar | 0.05 | 0.52 | 3.31 | 10.4x | 66.2x |
| ScrollPage | 0.06 | 0.25 | 3.30 | 4.2x | 55.0x |
| ScrollTable | 0.09 | 0.53 | 2.07 | 5.9x | 23.0x |
| RefreshTable | 0.13 | 0.42 | 2.17 | 3.2x | 16.7x |
| ScrollList | 0.08 | 0.36 | 1.61 | 4.5x | 20.1x |
| WorkspaceQuotes | 0.49 | 2.18 | 6.93 | 4.4x | 14.1x |
| WorkspaceScroll | 0.46 | 2.29 | 6.93 | 5.0x | 15.1x |
| WorkspaceHover | 0.36 | 1.98 | 6.62 | 5.5x | 18.4x |

## instr p50 (M), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.30 | 7.50 | 76.70 | 25.0x | 255.7x |
| ScrollSidebar | 0.30 | 5.80 | 78.40 | 19.3x | 261.3x |
| ScrollPage | 0.30 | 2.60 | 78.40 | 8.7x | 261.3x |
| ScrollTable | 1.10 | 5.70 | 44.60 | 5.2x | 40.5x |
| RefreshTable | 0.10 | 0.40 | 0.30 | 4.0x | 3.0x |
| ScrollList | 0.40 | 3.30 | 34.90 | 8.2x | 87.2x |
| WorkspaceQuotes | 0.10 | 0.60 | 1.50 | 6.0x | 15.0x |
| WorkspaceScroll | 1.70 | 16.50 | 71.00 | 9.7x | 41.8x |
| WorkspaceHover | 0.40 | 13.10 | 65.00 | 32.8x | 162.5x |

## proc (%), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 5.00 | 15.00 | 80.00 | 3.0x | 16.0x |
| ScrollSidebar | 4.00 | 14.00 | 79.00 | 3.5x | 19.8x |
| ScrollPage | 4.00 | 8.00 | 80.00 | 2.0x | 20.0x |
| ScrollTable | 5.00 | 12.00 | 49.00 | 2.4x | 9.8x |
| RefreshTable | 1.00 | 5.00 | 10.00 | 5.0x | 10.0x |
| ScrollList | 4.00 | 10.00 | 39.00 | 2.5x | 9.8x |
| WorkspaceQuotes | 3.00 | 13.00 | 41.00 | 4.3x | 13.7x |
| WorkspaceScroll | 7.00 | 36.00 | 86.00 | 5.1x | 12.3x |
| WorkspaceHover | 5.00 | 26.00 | 89.00 | 5.2x | 17.8x |

## memory (MB), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 206.00 | 199.00 | 201.00 | 1.0x | 1.0x |
| ScrollSidebar | 207.00 | 225.00 | 202.00 | 1.1x | 1.0x |
| ScrollPage | 207.00 | 238.00 | 202.00 | 1.1x | 1.0x |
| ScrollTable | 208.00 | 236.00 | 203.00 | 1.1x | 1.0x |
| RefreshTable | 208.00 | 234.00 | 203.00 | 1.1x | 1.0x |
| ScrollList | 210.00 | 238.00 | 206.00 | 1.1x | 1.0x |
| WorkspaceQuotes | 217.00 | 262.00 | 233.00 | 1.2x | 1.1x |
| WorkspaceScroll | 218.00 | 311.00 | 232.00 | 1.4x | 1.1x |
| WorkspaceHover | 218.00 | 311.00 | 234.00 | 1.4x | 1.1x |
