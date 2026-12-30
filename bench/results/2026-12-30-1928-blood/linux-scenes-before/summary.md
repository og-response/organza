# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 48 / 120 | 79.22 / 0.33 | 382 / 4\* | 56 / 34\* | 237.70 |
| Scroll the sidebar | 47 / 120 | 80.03 / 10.87 | 379 / 130 | 56 / 35 | 7.36 |
| Scroll a page | 48 / 120 | 79.17 / 10.33 | 380 / 124 | 56 / 34 | 7.66 |
| Scroll a table | 34 / 120 | 112.77 / 14.83 | 383 / 178 | 48 / 35 | 7.60 |
| Refresh a table | 28 / 32 | 109.79 / 2.37 | 305 / 7 | 48 / 35 | 46.27 |
| Scroll a list | 58 / 120 | 64.33 / 8.62 | 373 / 103 | 48 / 35 | 7.46 |
| Trading: quotes | 30 / 63 | 120.91 / 14.28 | 361 / 90 | 64 / 45 | 8.47 |
| Trading: scroll | 30 / 114 | 121.16 / 9.40 | 357 / 107 | 67 / 45 | 12.89 |
| Trading: hover | 30 / 112 | 120.78 / 8.13 | 360 / 91 | 64 / 45 | 14.85 |

Geometric mean of the CPU time, Blood ÷ Organza: 15.67. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.73 MB, Organza 1.70 MB. Blood built it in 15.1 s (release, from nothing), 0.8 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 2468 / 3778 | 34 / 285 | 51 / 284 |
| Development build | 6898 / 8200 | 806 / 1017 | 1021 / 1023 |

Blood's program needs libwgpu_native.so beside it, 9.33 MB.
