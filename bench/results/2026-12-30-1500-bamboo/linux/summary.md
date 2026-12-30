# Organza and BamboUI: 2026-12-30

- BamboUI at ed4e365, rustc 1.101.0 (4fe83d837 2026-12-22)
- Linux, x86_64, 4 threads
- the median of 5 rounds of 6 s, with the smallest and the largest

## 25 cards and 32 bars

| | BamboUI | Organza |
| --- | --- | --- |
| Frames a second, of 60 that are due | 59.8 (59.8–59.9) | 59.5 (59.3–59.5) |
| CPU time for a frame, ms | 4.91 (4.83–5.09) | 1.71 (1.60–1.79) |
| CPU while it moves, % of a core | 29.4 (28.9–30.4) | 10.1 (9.5–10.6) |
| CPU of the display server meanwhile, % of a core | 7.8 (7.5–16.5) | 5.8 (5.0–6.3) |
| Private memory while it moves, MB | 44.2 (43.9–70.6) | 23.6 (23.5–27.0) |
| Memory with a part of what is shared (PSS), MB | 141.1 (140.8–174.8) | 76.5 (76.3–82.3) |
| CPU at rest, % of a core | 0.00 (0.00–0.17) | 0.00 (0.00–0.00) |
| Private memory at rest, MB | 40.8 (40.6–41.0) | 23.3 (23.3–23.4) |
| PSS at rest, MB | 131.4 (131.2–131.6) | 69.8 (69.8–69.9) |
| From the start to the window, ms | 214 (200–227) | 28 (21–29) |

## A tree of 12 levels

| | BamboUI | Organza |
| --- | --- | --- |
| Frames a second, of 60 that are due | 59.8 (59.8–59.9) | 59.5 (59.2–59.5) |
| CPU time for a frame, ms | 45.46 (45.07–45.88) | 14.06 (13.92–14.24) |
| CPU while it moves, % of a core | 271.9 (269.8–274.8) | 83.6 (82.7–84.6) |
| CPU of the display server meanwhile, % of a core | 8.1 (7.5–8.6) | 5.7 (4.8–6.0) |
| Private memory while it moves, MB | 50.8 (50.7–53.1) | 24.5 (24.1–24.5) |
| Memory with a part of what is shared (PSS), MB | 147.6 (147.6–147.7) | 77.3 (76.9–77.4) |
| CPU at rest, % of a core | 0.17 (0.00–0.17) | 0.00 (0.00–0.00) |
| Private memory at rest, MB | 44.0 (43.8–44.1) | 23.2 (23.2–23.3) |
| PSS at rest, MB | 134.5 (134.3–134.7) | 69.7 (69.6–69.8) |
| From the start to the window, ms | 214 (207–221) | 21 (20–29) |

What an app ships, without the tables for a debugger: BamboUI 30.35 MB, Organza 1.76 MB.

BamboUI names these libraries of the system: ld-linux-x86-64.so.2, libc.so.6, libcrypto.so.3, libgcc_s.so.1, libgio-2.0.so.0, libglib-2.0.so.0, libgobject-2.0.so.0, libicuuc.so.74, libm.so.6, libssl.so.3, libstdc++.so.6.

Organza names these libraries of the system: libc.so.6, libgcc_s.so.1, libm.so.6.
