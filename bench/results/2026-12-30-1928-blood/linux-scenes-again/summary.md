# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 82 / 120 | 45.16 / 0.29 | 374 / 3 | 56 / 34 | 154.84 |
| Scroll the sidebar | 80 / 120 | 45.78 / 9.92 | 366 / 119 | 57 / 34 | 4.62 |
| Scroll a page | 81 / 120 | 45.53 / 9.50 | 370 / 114 | 56 / 34 | 4.79 |
| Scroll a table | 59 / 120 | 63.65 / 13.83 | 375 / 166 | 49 / 34 | 4.60 |
| Refresh a table | 32 / 32\* | 63.15 / 2.37 | 201 / 7 | 47 / 34 | 26.61 |
| Scroll a list | 96 / 120 | 37.48 / 7.83 | 358 / 94 | 49 / 35 | 4.79 |
| Trading: quotes | 48 / 63 | 71.82 / 13.84 | 342 / 87 | 64 / 44 | 5.19 |
| Trading: scroll | 47 / 115 | 72.20 / 9.01 | 336 / 104 | 67 / 44 | 8.01 |
| Trading: hover | 48 / 113 | 71.67 / 7.80 | 344 / 88 | 64 / 44 | 9.19 |

Geometric mean of the CPU time, Blood ÷ Organza: 9.71. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.73 MB, Organza 1.73 MB. Blood built it in 14.5 s (release, from nothing), 0.7 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 2453 / 3765 | 29 / 274 | 44 / 275 |
| Development build | 6425 / 8217 | 697 / 981 | 898 / 979 |

Blood's program needs libwgpu_native.so beside it, 9.33 MB.
