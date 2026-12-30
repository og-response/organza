# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, 3 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 50 / 50\* | 1.30 / 0.33 | 6 / 2 | 37 / 17 | 3.89 |
| Scroll the sidebar | 58 / 48\* | 1.51 / 0.46 | 9 / 2 | 37 / 18 | 3.31 |
| Scroll a page | 60 / 50\* | 1.27 / 0.47 | 8 / 2 | 37 / 17 | 2.68 |
| Scroll a table | 60 / 55\* | 1.75 / 0.94 | 11 / 5 | 25 / 18 | 1.87 |
| Refresh a table | 17 / 18\* | 2.70 / 0.86 | 4 / 2 | 23 / 18 | 3.16 |
| Scroll a list | 58 / 47 | 1.04 / 0.61 | 7 / 3 | 22 / 18 | 1.70 |
| Trading: quotes | 21 / 42 | 7.71 / 1.37\* | 13 / 6\* | 43 / 25 | 5.62 |
| Trading: scroll | 56 / 51\* | 5.25 / 1.58\* | 30 / 8 | 51 / 25 | 3.32 |
| Trading: hover | 53 / 50\* | 4.70 / 1.81\* | 26 / 9 | 44 / 25 | 2.60 |

Geometric mean of the CPU time, Blood ÷ Organza: 2.95. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.80 MB, Organza 1.23 MB. Blood built it in 22.2 s (release, from nothing), 0.6 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 2004 / 4048 | 35 / 310 | 45 / 281 |
| Development build | 8358 / 7252 | 828 / 1224 | 920 / 1106 |
