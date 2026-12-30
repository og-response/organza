# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, 3 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 58 / 48\* | 1.01 / 0.42 | 7 / 2 | 37 / 17 | 2.39 |
| Scroll the sidebar | 55 / 49\* | 1.67 / 0.46 | 11 / 2 | 37 / 18 | 3.61 |
| Scroll a page | 57 / 54\* | 1.57 / 0.45 | 10 / 2 | 37 / 17 | 3.52 |
| Scroll a table | 56 / 46\* | 2.56 / 0.87\* | 14 / 4\* | 25 / 18 | 2.94 |
| Refresh a table | 19 / 18\* | 1.50 / 0.74 | 3 / 2 | 23 / 18 | 2.02 |
| Scroll a list | 57 / 52\* | 1.86 / 0.56 | 11 / 3 | 22 / 18 | 3.33 |
| Trading: quotes | 18 / 41 | 6.28 / 2.18 | 11 / 8\* | 43 / 25 | 2.88 |
| Trading: scroll | 52 / 52\* | 6.90 / 1.87 | 36 / 9 | 51 / 25 | 3.69 |
| Trading: hover | 49 / 45\* | 5.74 / 1.88 | 29 / 9 | 44 / 25 | 3.05 |

Geometric mean of the CPU time, Blood ÷ Organza: 2.99. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.80 MB, Organza 1.23 MB. Blood built it in 27.5 s (release, from nothing), 0.8 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 2630 / 3796 | 45 / 275 | 52 / 274 |
| Development build | 10230 / 6820 | 913 / 986 | 1078 / 1051 |
