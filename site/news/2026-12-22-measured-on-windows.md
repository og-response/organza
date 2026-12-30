---
title: The first frame in 185 ms on Windows
about: We measured Organza, GPUI Fast and GPUI on Windows 11, from outside each program.
---
All three ran the same nine scenes on a desktop PC with a discrete GPU and a 240 Hz display. A script read each program from outside, by the same calls.

| | Organza | GPUI Fast | GPUI |
| --- | --: | --: | --: |
| Start to the first frame shown | 185 ms | 246 ms | 305 ms |
| CPU time per frame, by scene | 0.20–0.61 ms | 0.59–3.30 ms | 2.87–8.46 ms |
| Private memory at rest | 62 MB | 81 MB | 100 MB |
| Program file | 2.1 MB | 21.8 MB | 10.1 MB |

Before this work Organza itself took 784 ms to its first frame and 134 MB at rest.

## Where Organza is not ahead

In the three simplest scenes its GPU time equals that of GPUI Fast: 28.4 µs against 27.1, 28.5 against 28.6 and 28.7 against 28.9. On an integrated GPU it takes 2 to 4 % more there.

The method, every scene and the raw reports are in [the benchmarks](https://github.com/og-response/organza/blob/main/BENCHMARKS.md).
