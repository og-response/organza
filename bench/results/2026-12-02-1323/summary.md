# Results: 2026-12-02-1323

date: 2026-12-02T12:23:12Z
rounds: 5, frames per scenario: 240, warm-up: 30
weft: b5e6165


## fps (frames drawn a second), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 197.00 | 239.00 | 211.00 | - | - |
| ScrollSidebar | 238.00 | 240.00 | 205.00 | - | - |
| ScrollPage | 239.00 | 238.00 | 239.00 | - | - |
| ScrollTable | 227.00 | 228.00 | 219.00 | - | - |
| RefreshTable | 32.00 | 27.00 | 28.00 | - | - |
| ScrollList | 240.00 | 240.00 | 239.00 | - | - |
| WorkspaceQuotes | 62.00 | 55.00 | 60.00 | - | - |
| WorkspaceScroll | 220.00 | 223.00 | 230.00 | - | - |
| WorkspaceHover | 227.00 | 226.00 | 226.00 | - | - |

## cpu p50 (ms), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.04 | 0.42 | 3.12 | 10.5x | 78.0x |
| ScrollSidebar | 0.03 | 0.36 | 3.18 | 12.0x | 106.0x |
| ScrollPage | 0.05 | 0.16 | 3.16 | 3.2x | 63.2x |
| ScrollTable | 0.08 | 0.37 | 1.91 | 4.6x | 23.9x |
| RefreshTable | 0.02 | 0.03 | 0.03 | 1.5x | 1.5x |
| ScrollList | 0.05 | 0.25 | 1.49 | 5.0x | 29.8x |
| WorkspaceQuotes | 0.02 | 0.07 | 0.13 | 3.5x | 6.5x |
| WorkspaceScroll | 0.11 | 1.15 | 3.31 | 10.5x | 30.1x |
| WorkspaceHover | 0.05 | 0.83 | 3.04 | 16.6x | 60.8x |

## cpu p95 (ms), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.06 | 0.63 | 3.52 | 10.5x | 58.7x |
| ScrollSidebar | 0.04 | 0.51 | 3.40 | 12.8x | 85.0x |
| ScrollPage | 0.05 | 0.22 | 3.24 | 4.4x | 64.8x |
| ScrollTable | 0.10 | 0.50 | 2.04 | 5.0x | 20.4x |
| RefreshTable | 0.11 | 0.37 | 2.23 | 3.4x | 20.3x |
| ScrollList | 0.09 | 0.35 | 1.61 | 3.9x | 17.9x |
| WorkspaceQuotes | 0.53 | 2.38 | 6.83 | 4.5x | 12.9x |
| WorkspaceScroll | 0.47 | 2.37 | 6.84 | 5.0x | 14.6x |
| WorkspaceHover | 0.35 | 1.90 | 6.60 | 5.4x | 18.9x |

## instr p50 (M), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 0.20 | 7.50 | 76.80 | 37.5x | 384.0x |
| ScrollSidebar | 0.30 | 5.80 | 78.40 | 19.3x | 261.3x |
| ScrollPage | 0.40 | 2.50 | 78.40 | 6.2x | 196.0x |
| ScrollTable | 1.10 | 5.70 | 44.60 | 5.2x | 40.5x |
| RefreshTable | 0.10 | 0.30 | 0.30 | 3.0x | 3.0x |
| ScrollList | 0.40 | 3.30 | 34.90 | 8.2x | 87.2x |
| WorkspaceQuotes | 0.10 | 0.60 | 1.50 | 6.0x | 15.0x |
| WorkspaceScroll | 1.70 | 16.20 | 71.10 | 9.5x | 41.8x |
| WorkspaceHover | 0.40 | 13.10 | 65.00 | 32.8x | 162.5x |

## proc (%), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 4.00 | 15.00 | 70.00 | 3.8x | 17.5x |
| ScrollSidebar | 4.00 | 14.00 | 69.00 | 3.5x | 17.2x |
| ScrollPage | 4.00 | 8.00 | 79.00 | 2.0x | 19.8x |
| ScrollTable | 5.00 | 12.00 | 45.00 | 2.4x | 9.0x |
| RefreshTable | 1.00 | 5.00 | 9.00 | 5.0x | 9.0x |
| ScrollList | 5.00 | 10.00 | 39.00 | 2.0x | 7.8x |
| WorkspaceQuotes | 4.00 | 15.00 | 42.00 | 3.8x | 10.5x |
| WorkspaceScroll | 7.00 | 33.00 | 95.00 | 4.7x | 13.6x |
| WorkspaceHover | 6.00 | 27.00 | 89.00 | 4.5x | 14.8x |

## memory (MB), median of 5 rounds

| scenario | weft | gpui-fast | gpui | gpui-fast / weft | gpui / weft |
|---|---|---|---|---|---|
| Spinner | 206.00 | 199.00 | 201.00 | 1.0x | 1.0x |
| ScrollSidebar | 206.00 | 225.00 | 202.00 | 1.1x | 1.0x |
| ScrollPage | 206.00 | 238.00 | 202.00 | 1.2x | 1.0x |
| ScrollTable | 208.00 | 236.00 | 203.00 | 1.1x | 1.0x |
| RefreshTable | 208.00 | 234.00 | 203.00 | 1.1x | 1.0x |
| ScrollList | 209.00 | 241.00 | 206.00 | 1.2x | 1.0x |
| WorkspaceQuotes | 217.00 | 264.00 | 233.00 | 1.2x | 1.1x |
| WorkspaceScroll | 217.00 | 313.00 | 234.00 | 1.4x | 1.1x |
| WorkspaceHover | 218.00 | 313.00 | 234.00 | 1.4x | 1.1x |
