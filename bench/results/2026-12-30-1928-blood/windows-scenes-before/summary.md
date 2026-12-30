# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 16 / 115 | 211.34 / 0.07 | 346 / 1 | 71 / 17 | 3106.27 |
| Scroll the sidebar | 16 / 114 | 214.22 / 13.04 | 347 / 156 | 70 / 19 | 16.43 |
| Scroll a page | 16 / 114 | 216.55 / 14.46 | 357 / 169 | 70 / 19 | 14.98 |
| Scroll a table | 12 / 114 | 315.08 / 18.55 | 371 / 217 | 59 / 21 | 16.99 |
| Refresh a table | 12 / 32 | 308.56 / 2.25 | 367 / 7 | 60 / 19 | 136.96 |
| Scroll a list | 21 / 114 | 172.43 / 11.86 | 351 / 135 | 59 / 21 | 14.54 |
| Trading: quotes | 11 / 63 | 320.63 / 19.53 | 364 / 123 | 76 / 30 | 16.42 |
| Trading: scroll | 11 / 108 | 318.09 / 12.71 | 356 / 137 | 97 / 30 | 25.02 |
| Trading: hover | 11 / 106 | 315.91 / 11.28 | 356 / 123 | 76 / 30 | 28.01 |

Geometric mean of the CPU time, Blood ÷ Organza: 40.56. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.88 MB, Organza 1.32 MB. Blood built it in 26.5 s (release, from nothing), 1.3 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 4951 / 5387 | 293 / 496 | 322 / 483 |
| Development build | 8614 / 13966 | 1343 / 2269 | 1652 / 2244 |
