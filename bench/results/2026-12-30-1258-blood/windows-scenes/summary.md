# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 18 / 120 | 194.08 / 0.26 | 349 / 3 | 71 / 17 | 745.50 |
| Scroll the sidebar | 18 / 120 | 197.42 / 12.77 | 353 / 153 | 71 / 19 | 15.47 |
| Scroll a page | 18 / 120 | 196.74 / 12.37 | 359 / 148 | 70 / 19 | 15.91 |
| Scroll a table | 13 / 120 | 295.12 / 17.78 | 370 / 208 | 60 / 21 | 16.59 |
| Refresh a table | 13 / 32 | 281.24 / 0.74 | 357 / 2 | 60 / 19 | 379.33 |
| Scroll a list | 23 / 120 | 156.76 / 11.72 | 353 / 141 | 59 / 21 | 13.38 |
| Trading: quotes | 12 / 64 | 292.87 / 18.78 | 357 / 118 | 76 / 30 | 15.60 |
| Trading: scroll | 12 / 116 | 299.37 / 11.51 | 358 / 134 | 97 / 32 | 26.00 |
| Trading: hover | 12 / 112 | 302.37 / 10.98 | 365 / 124 | 76 / 29 | 27.53 |

Geometric mean of the CPU time, Blood ÷ Organza: 38.18. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.88 MB, Organza 1.32 MB. Blood built it in 25.8 s (release, from nothing), 1.1 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 4459 / 5050 | 219 / 465 | 242 / 468 |
| Development build | 7870 / 12646 | 1176 / 2172 | 1482 / 2168 |
