# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 16 / 115 | 217.13 / 0.07 | 352 / 1 | 72 / 17 | 3188.65 |
| Scroll the sidebar | 16 / 114 | 215.90 / 13.99 | 352 / 166 | 70 / 19 | 15.43 |
| Scroll a page | 16 / 114 | 216.47 / 13.35 | 359 / 147 | 70 / 19 | 16.21 |
| Scroll a table | 12 / 113 | 315.34 / 18.42 | 368 / 219 | 59 / 20 | 17.12 |
| Refresh a table | 12 / 32 | 306.04 / 2.47 | 362 / 8 | 60 / 18 | 123.84 |
| Scroll a list | 21 / 114 | 170.45 / 12.12 | 343 / 138 | 59 / 21 | 14.07 |
| Trading: quotes | 11 / 63 | 316.30 / 19.56 | 354 / 124 | 76 / 30 | 16.17 |
| Trading: scroll | 11 / 110 | 323.04 / 12.44 | 356 / 138 | 97 / 31 | 25.97 |
| Trading: hover | 11 / 108 | 319.02 / 11.47 | 360 / 124 | 76 / 30 | 27.82 |

Geometric mean of the CPU time, Blood ÷ Organza: 40.26. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.88 MB, Organza 1.78 MB. Blood built it in 27.3 s (release, from nothing), 1.7 s (release, one line changed).
