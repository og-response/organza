# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 76 / 120 | 49.60 / 0.29 | 379 / 3 | 56 / 34 | 170.08 |
| Scroll the sidebar | 75 / 120 | 49.84 / 8.37 | 373 / 100 | 57 / 35 | 5.95 |
| Scroll a page | 75 / 120 | 49.66 / 8.00 | 372 / 96 | 56 / 34 | 6.21 |
| Scroll a table | 55 / 120 | 68.79 / 11.46 | 379 / 137 | 49 / 35 | 6.00 |
| Refresh a table | 30 / 32 | 68.99 / 2.04 | 205 / 6 | 48 / 35 | 33.76 |
| Scroll a list | 90 / 120 | 40.71 / 6.71 | 366 / 80 | 48 / 35 | 6.07 |
| Trading: quotes | 45 / 64 | 76.66 / 11.20 | 348 / 71 | 64 / 45 | 6.85 |
| Trading: scroll | 44 / 120 | 77.65 / 7.16 | 346 / 86 | 67 / 46 | 10.85 |
| Trading: hover | 46 / 116 | 77.23 / 6.17 | 351 / 71 | 64 / 45 | 12.52 |

Geometric mean of the CPU time, Blood ÷ Organza: 12.45. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.73 MB, Organza 2.49 MB. Blood built it in 11.8 s (release, from nothing), 0.7 s (release, one line changed).

Blood's program needs libwgpu_native.so beside it, 9.33 MB.
