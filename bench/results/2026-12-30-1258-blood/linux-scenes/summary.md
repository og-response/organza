# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 75 / 120 | 49.86 / 0.29 | 376 / 3 | 56 / 34 | 170.97 |
| Scroll the sidebar | 75 / 120 | 49.66 / 8.50 | 371 / 102 | 57 / 35 | 5.84 |
| Scroll a page | 75 / 120 | 49.66 / 8.04 | 371 / 96 | 56 / 35 | 6.18 |
| Scroll a table | 55 / 120 | 69.02 / 11.50 | 378 / 138 | 49 / 35 | 6.00 |
| Refresh a table | 30 / 32 | 68.32 / 2.04 | 205 / 6 | 48 / 35 | 33.43 |
| Scroll a list | 90 / 120 | 40.58 / 6.87 | 365 / 82 | 48 / 35 | 5.90 |
| Trading: quotes | 46 / 64 | 76.80 / 11.49 | 349 / 73 | 64 / 45 | 6.69 |
| Trading: scroll | 45 / 120 | 76.94 / 7.20 | 344 / 86 | 67 / 46 | 10.69 |
| Trading: hover | 46 / 116 | 76.57 / 6.36 | 350 / 74 | 64 / 45 | 12.04 |

Geometric mean of the CPU time, Blood ÷ Organza: 12.27. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.73 MB, Organza 1.70 MB. Blood built it in 13.5 s (release, from nothing), 0.7 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 2171 / 3244 | 28 / 246 | 42 / 240 |
| Development build | 6062 / 6870 | 729 / 849 | 868 / 844 |

Blood's program needs libwgpu_native.so beside it, 9.33 MB.
