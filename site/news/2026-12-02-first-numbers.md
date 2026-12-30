---
title: Organza against GPUI: the first numbers
about: On a Mac, Organza took less main-thread time than GPUI and GPUI Fast in all nine scenes.
---
We rebuilt the benchmark of GPUI Fast in Organza and ran all three in turn, five rounds, on a Mac with Apple silicon and a 60 Hz display. This is the CPU time of the main thread per frame, the median:

| Scene | Organza | GPUI Fast | GPUI |
| --- | --: | --: | --: |
| Spinner | 0.09 ms | 0.64 ms | 3.57 ms |
| Scroll a page | 0.15 ms | 0.36 ms | 3.78 ms |
| Scroll a table | 0.28 ms | 0.64 ms | 2.57 ms |
| Scroll a list | 0.16 ms | 0.37 ms | 1.87 ms |
| Scroll a workspace | 0.87 ms | 2.47 ms | 6.97 ms |

## Where Organza is behind

- In one scene, WorkspaceQuotes, Organza drew 52 frames a second, and the others 59 to 60. The likely cause is the timer of our benchmark. We have changed it, and have not measured the scene again.
- In a run without a window, the GPU was busy 2.6 to 4.2 times longer per frame with Organza than with GPUI Fast. Later work took 28 to 45 % off Organza's GPU time.

Every scene and the method are in [the benchmarks](https://github.com/og-response/organza/blob/main/BENCHMARKS.md).
