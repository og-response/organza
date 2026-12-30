# Organza and BamboUI: 2026-12-30

- BamboUI at ed4e365, rustc 1.101.0 (4fe83d837 2026-12-22)
- Windows, AMD64, 4 threads
- the median of 5 rounds of 6 s, with the smallest and the largest

## 25 cards and 32 bars

| | BamboUI | Organza |
| --- | --- | --- |
| Frames a second, of 60 that are due | 51.3 (51.1–53.4) | 58.8 (58.7–58.8) |
| CPU time for a frame, ms | 5.50 (4.92–6.00) | 1.06 (0.62–1.11) |
| CPU while it moves, % of a core | 28.1 (25.3–32.0) | 6.2 (3.6–6.5) |
| Private memory while it moves, MB | 80.5 (80.0–84.4) | 9.8 (8.9–10.3) |
| CPU at rest, % of a core | 0.00 (0.00–0.26) | 0.00 (0.00–0.00) |
| Private memory at rest, MB | 75.5 (75.3–76.9) | 5.4 (5.4–6.2) |
| From the start to the window, ms | 106 (104–109) | 46 (45–54) |

## A tree of 12 levels

| | BamboUI | Organza |
| --- | --- | --- |
| Frames a second, of 60 that are due | 48.2 (47.4–48.5) | 57.2 (56.5–58.6) |
| CPU time for a frame, ms | 71.64 (70.39–74.32) | 19.53 (19.08–22.77) |
| CPU while it moves, % of a core | 346.7 (339.3–352.3) | 113.8 (111.7–128.9) |
| Private memory while it moves, MB | 97.8 (96.7–99.4) | 10.8 (10.6–13.0) |
| CPU at rest, % of a core | 0.00 (0.00–0.00) | 0.00 (0.00–0.00) |
| Private memory at rest, MB | 81.4 (80.3–82.0) | 5.5 (5.4–5.9) |
| From the start to the window, ms | 110 (107–115) | 50 (48–60) |

What an app ships, without the tables for a debugger: BamboUI 63.29 MB, Organza 1.15 MB.
