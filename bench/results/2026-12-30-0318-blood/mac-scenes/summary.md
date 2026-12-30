# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, 3 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 47 / 43\* | 1.23 / 0.50 | 7 / 2 | 37 / 18 | 2.45 |
| Scroll the sidebar | 57 / 51\* | 1.53 / 0.41 | 8 / 2 | 36 / 18 | 3.72 |
| Scroll a page | 54 / 53\* | 1.37 / 0.54 | 8 / 2 | 37 / 18 | 2.55 |
| Scroll a table | 60 / 52\* | 2.07 / 0.94 | 12 / 5 | 25 / 18 | 2.20 |
| Refresh a table | 18 / 18\* | 1.71 / 0.73 | 4 / 1 | 23 / 18 | 2.35 |
| Scroll a list | 58 / 48\* | 2.48 / 0.48 | 14 / 3 | 22 / 18 | 5.19 |
| Trading: quotes | 20 / 42 | 6.27 / 2.10 | 12 / 9\* | 43 / 25 | 2.99 |
| Trading: scroll | 53 / 57\* | 5.92 / 1.80 | 35 / 10 | 50 / 26 | 3.29 |
| Trading: hover | 54 / 52\* | 4.88 / 1.47 | 28 / 8 | 44 / 25 | 3.32 |

Geometric mean of the CPU time, Blood ÷ Organza: 3.01. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.80 MB, Organza 1.68 MB. Blood built it in 22.8 s (release, from nothing), 0.7 s (release, one line changed).
