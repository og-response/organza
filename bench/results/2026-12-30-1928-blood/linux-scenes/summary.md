# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#9278c48e, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, 4 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 43 / 120 | 89.43 / 0.37 | 385 / 4\* | 56 / 33\* | 238.51 |
| Scroll the sidebar | 42 / 120 | 90.62 / 11.33 | 381 / 136 | 57 / 34 | 8.00 |
| Scroll a page | 42 / 120 | 89.77 / 10.91 | 381 / 131 | 56 / 34 | 8.23 |
| Scroll a table | 30 / 120 | 128.57 / 15.08 | 384 / 181 | 49 / 35 | 8.53 |
| Refresh a table | 28 / 32 | 125.05 / 2.67 | 343 / 8 | 48 / 34 | 46.79 |
| Scroll a list | 52 / 120 | 72.40 / 9.17 | 376 / 110 | 48 / 34 | 7.90 |
| Trading: quotes | 27 / 63 | 136.89 / 14.94 | 365 / 94 | 64 / 44 | 9.16 |
| Trading: scroll | 26 / 111 | 136.46 / 9.86 | 360 / 109 | 67 / 44 | 13.84 |
| Trading: hover | 27 / 108 | 136.11 / 8.79 | 364 / 95 | 64 / 44 | 15.48 |

Geometric mean of the CPU time, Blood ÷ Organza: 16.63. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.73 MB, Organza 1.73 MB. Blood built it in 16.2 s (release, from nothing), 0.8 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 2503 / 4041 | 31 / 289 | 47 / 293 |
| Development build | 7024 / 8703 | 779 / 1066 | 995 / 1076 |

Blood's program needs libwgpu_native.so beside it, 9.33 MB.
