# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, 3 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 54 / 49\* | 1.03 / 0.42\* | 6 / 2\* | 37 / 16 | 2.46 |
| Scroll the sidebar | 56 / 47\* | 1.38 / 0.47 | 7 / 2 | 37 / 17 | 2.95 |
| Scroll a page | 55 / 48\* | 1.19 / 0.47 | 6 / 2\* | 36 / 16 | 2.56 |
| Scroll a table | 60 / 51\* | 1.57 / 0.80 | 11 / 4 | 25 / 17 | 1.96 |
| Refresh a table | 16 / 17\* | 2.52 / 0.76 | 4 / 1 | 24 / 17 | 3.29 |
| Scroll a list | 55 / 50\* | 1.53 / 0.50 | 9 / 3 | 22 / 17 | 3.05 |
| Trading: quotes | 20 / 40 | 5.48 / 1.61 | 11 / 7\* | 43 / 22 | 3.40 |
| Trading: scroll | 57 / 54\* | 5.30 / 1.58 | 30 / 9 | 51 / 23 | 3.35 |
| Trading: hover | 53 / 53\* | 3.46 / 1.31 | 20 / 7 | 43 / 22 | 2.65 |

Geometric mean of the CPU time, Blood ÷ Organza: 2.81. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.80 MB, Organza 1.25 MB. Blood built it in 19.8 s (release, from nothing), 0.6 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 3575 / 5424 | 56 / 440 | 78 / 456 |
| Development build | 12049 / 9427 | 1341 / 1449 | 1284 / 1427 |
