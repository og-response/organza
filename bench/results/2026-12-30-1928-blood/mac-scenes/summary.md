# Organza and Blood's ui: 2026-12-30

- blood 0.0.26 (#26b18274, store vintage #33f2e756)
- rustc 1.101.0 (4fe83d837 2026-12-22)
- Darwin, arm64, 3 threads
- the median of 5 rounds of 2 s; Blood / Organza; an asterisk where the ranges overlap

| Scene | Frames a second | CPU time for a frame, ms | CPU, % of a core | Memory, MB | CPU time, Blood ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 55 / 54\* | 0.86 / 0.33 | 4 / 2 | 37 / 16 | 2.60 |
| Scroll the sidebar | 52 / 50\* | 1.03 / 0.42 | 8 / 2 | 37 / 17 | 2.45 |
| Scroll a page | 52 / 48\* | 1.53 / 0.33 | 8 / 2 | 37 / 16 | 4.66 |
| Scroll a table | 60 / 53\* | 1.63 / 0.93\* | 12 / 5\* | 25 / 17 | 1.76 |
| Refresh a table | 16 / 18\* | 3.49 / 0.80 | 6 / 1 | 24 / 17 | 4.38 |
| Scroll a list | 60 / 48\* | 1.36 / 0.65\* | 8 / 3 | 22 / 17 | 2.09 |
| Trading: quotes | 20 / 40 | 5.79 / 2.08 | 12 / 8\* | 43 / 22 | 2.78 |
| Trading: scroll | 54 / 53\* | 7.12 / 1.79 | 37 / 9 | 51 / 23 | 3.98 |
| Trading: hover | 53 / 53\* | 6.21 / 1.55 | 32 / 8 | 44 / 22 | 4.01 |

Geometric mean of the CPU time, Blood ÷ Organza: 3.03. Above 1 Organza needs less.

The program without its tables for a debugger: Blood 1.80 MB, Organza 1.25 MB. Blood built it in 20.5 s (release, from nothing), 0.5 s (release, one line changed).

The same program checked and built for development, with its library, in ms, Blood / Organza:

| | From nothing | A comment added | A text changed |
| --- | --- | --- | --- |
| Check | 2580 / 4310 | 42 / 300 | 50 / 307 |
| Development build | 10348 / 7371 | 1013 / 1108 | 1126 / 1101 |
