# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#2be6ca2d, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 20 / 117 | 173.21 / 0.20 | 342 / 2 | 71 / 16 | 886.92 |
| Scroll the sidebar | 20 / 116 | 176.12 / 10.61 | 349 / 127 | 71 / 19 | 16.60 |
| Scroll a page | 20 / 116 | 179.85 / 11.23 | 360 / 130 | 70 / 19 | 16.02 |
| Scroll a table | 15 / 115 | 256.94 / 14.02 | 371 / 168 | 59 / 20 | 18.32 |
| Refresh a table | 15 / 32 | 252.77 / 1.25 | 372 / 4 | 60 / 18 | 202.56 |
| Scroll a list | 25 / 116 | 141.48 / 8.09 | 358 / 94 | 59 / 20 | 17.50 |
| Trading: quotes | 14 / 63 | 259.43 / 16.85 | 363 / 107 | 76 / 28 | 15.39 |
| Trading: scroll | 14 / 116 | 253.29 / 9.11 | 355 / 105 | 97 / 29 | 27.79 |
| Trading: hover | 14 / 112 | 256.94 / 9.58 | 362 / 108 | 77 / 28 | 26.82 |

Geometric mean of the CPU time, Blood ÷ Organza: 38.26. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.88 MB, Organza 1.36 MB. Blood built it in 22.9 s (release, from nothing), 0.9 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 3764 / 4659 | 201 / 369 | 213 / 367 |
| Development build | 6430 / 10720 | 977 / 1692 | 1200 / 1754 |
