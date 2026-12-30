# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 20 / 117 | 176.64 / 0.26 | 352 / 3 | 71 / 16 | 678.51 |
| Scroll the sidebar | 20 / 116 | 176.19 / 10.75 | 354 / 127 | 70 / 19 | 16.39 |
| Scroll a page | 20 / 116 | 177.99 / 10.62 | 357 / 123 | 70 / 19 | 16.77 |
| Scroll a table | 15 / 115 | 254.57 / 15.86 | 371 / 180 | 59 / 20 | 16.06 |
| Refresh a table | 15 / 32 | 247.70 / 1.23 | 362 / 4 | 60 / 18 | 201.68 |
| Scroll a list | 26 / 116 | 138.17 / 8.72 | 351 / 101 | 59 / 20 | 15.84 |
| Trading: quotes | 14 / 63 | 257.85 / 16.41 | 361 / 105 | 76 / 29 | 15.72 |
| Trading: scroll | 14 / 115 | 262.16 / 9.71 | 361 / 116 | 97 / 30 | 26.99 |
| Trading: hover | 14 / 112 | 257.83 / 8.34 | 366 / 97 | 76 / 28 | 30.92 |

Geometric mean of the CPU time, Blood ÷ Organza: 36.85. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.88 MB, Organza 1.36 MB. Blood built it in 31.0 s (release, from nothing), 1.2 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 3636 / 4176 | 194 / 364 | 213 / 363 |
| Development build | 6719 / 10645 | 998 / 1718 | 1196 / 1698 |
