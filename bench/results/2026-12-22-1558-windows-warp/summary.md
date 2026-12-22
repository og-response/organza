# Windows, from outside the process: 2026-12-22

WARP, the software adapter of Windows, on the same PC; 2 rounds, 660 ticks a scene, 4 starts. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

## Start, rest, peak and size

|  | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Start to the first present, ms | 979 ±56 % | 117 ±75 % | 176 ±51 % | 0.12× (0.12–0.14) | 0.18× (0.08–0.36) |
| Private bytes at rest, MB | 89.0 ±1 % | 51.0 ±0 % | 55.2 ±0 % | 0.57× (0.57–0.57) | 0.62× (0.62–0.62) |
| Working set at rest, MB | 93.3 ±1 % | 81.2 ±8 % | 61.7 ±7 % | 0.87× (0.80–0.94) | 0.66× (0.62–0.70) |
| Dedicated GPU memory at rest, MB | 0.00 | 0.00 | 0.00 | - | - |
| Shared GPU memory at rest, MB | 28.4 ±0 % | 0.00 | 0.00 | 0.00× (0.00–0.00) | 0.00× (0.00–0.00) |
| CPU time at rest, ms a second | 20.4 ±1 % | 17.3 ±13 % | 140 ±10 % | 0.85× (0.73–0.97) | 6.85× (6.22–7.48) |
| Frames at rest, a second | 2.01 ±0 % | 2.26 ±11 % | 2.26 ±11 % | other rate | other rate |
| Program file, MB | 8.44 | 21.8 | 10.1 | 2.59× (2.59–2.59) | 1.19× (1.19–1.19) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 239 (239) | 240 (240) | 109 (110) | 1.01× | 0.46× |
| ScrollSidebar | 34 (34) | 240 (240) | 106 (108) | 7.01× | 3.10× |
| ScrollPage | 124 (125) | 239 (240) | 112 (111) | 1.93× | 0.91× |
| ScrollTable | 76 (76) | 240 (240) | 94 (94) | 3.15× | 1.23× |
| RefreshTable | 31 (31) | 22 (22) | 23 (23) | 0.72× | 0.74× |
| ScrollList | 79 (79) | 240 (240) | 119 (120) | 3.04× | 1.51× |
| WorkspaceQuotes | 32 (31) | 63 (63) | 43 (43) | 1.98× | 1.34× |
| WorkspaceScroll | 30 (30) | 213 (214) | 53 (54) | 7.02× | 1.75× |
| WorkspaceHover | 32 (32) | 208 (198) | 49 (48) | 6.56× | 1.53× |

## CPU time per frame, the whole process, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 3040 ±0 % | 3320 ±0 % | 53094 ±0 % | 1.09× (1.09–1.10) | other rate |
| ScrollSidebar | 69850 ±1 % | 6851 ±2 % | 53367 ±0 % | other rate | other rate |
| ScrollPage | 43139 ±1 % | 9146 ±1 % | 52992 ±0 % | other rate | other rate |
| ScrollTable | 76911 ±2 % | 15394 ±1 % | 62554 ±0 % | other rate | other rate |
| RefreshTable | 12187 ±1 % | 15652 ±2 % | 63819 ±0 % | other rate | other rate |
| ScrollList | 77026 ±0 % | 5762 ±0 % | 47815 ±0 % | other rate | other rate |
| WorkspaceQuotes | 112139 ±0 % | 16663 ±1 % | 103865 ±0 % | other rate | other rate |
| WorkspaceScroll | 127848 ±0 % | 14674 ±0 % | 101177 ±0 % | other rate | other rate |
| WorkspaceHover | 111573 ±0 % | 8762 ±2 % | 101018 ±0 % | other rate | other rate |

## CPU time per frame, the window's thread, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 585 ±0 % | 1314 ±0 % | 6108 ±0 % | 2.25× (2.24–2.25) | other rate |
| ScrollSidebar | 807 ±1 % | 1022 ±0 % | 6157 ±0 % | other rate | other rate |
| ScrollPage | 265 ±0 % | 556 ±0 % | 6107 ±0 % | other rate | other rate |
| ScrollTable | 729 ±0 % | 1287 ±0 % | 3421 ±0 % | other rate | other rate |
| RefreshTable | 936 ±7 % | 1983 ±1 % | 3913 ±2 % | other rate | other rate |
| ScrollList | 422 ±1 % | 1484 ±1 % | 2798 ±0 % | other rate | other rate |
| WorkspaceQuotes | 1608 ±3 % | 5220 ±0 % | 9525 ±1 % | other rate | other rate |
| WorkspaceScroll | 1777 ±0 % | 3629 ±1 % | 7931 ±0 % | other rate | other rate |
| WorkspaceHover | 1627 ±1 % | 3268 ±3 % | 7921 ±1 % | other rate | other rate |

## GPU time per frame, all engines, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 2317 ±0 % | 469 ±0 % | 9146 ±1 % | 0.20× (0.20–0.20) | other rate |
| ScrollSidebar | 29316 ±1 % | 1220 ±3 % | 9407 ±4 % | other rate | other rate |
| ScrollPage | 8081 ±0 % | 1760 ±3 % | 8897 ±2 % | other rate | other rate |
| ScrollTable | 13135 ±0 % | 2612 ±4 % | 10675 ±1 % | other rate | other rate |
| RefreshTable | 4515 ±1 % | 2220 ±1 % | 9910 ±1 % | other rate | other rate |
| ScrollList | 12689 ±0 % | 905 ±0 % | 8368 ±0 % | other rate | other rate |
| WorkspaceQuotes | 31476 ±0 % | 2535 ±1 % | 18152 ±3 % | other rate | other rate |
| WorkspaceScroll | 33043 ±0 % | 2127 ±0 % | 18147 ±0 % | other rate | other rate |
| WorkspaceHover | 31438 ±0 % | 1213 ±4 % | 20252 ±4 % | other rate | other rate |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 88.6 ±0 % | 52.2 ±1 % | 58.5 ±0 % | 0.59× (0.59–0.59) | 0.66× (0.66–0.66) |
| ScrollSidebar | 92.2 ±0 % | 83.4 ±1 % | 59.2 ±0 % | 0.91× (0.90–0.91) | 0.64× (0.64–0.64) |
| ScrollPage | 91.3 ±0 % | 80.2 ±0 % | 58.1 ±0 % | 0.88× (0.88–0.88) | 0.64× (0.64–0.64) |
| ScrollTable | 89.4 ±1 % | 79.6 ±0 % | 57.4 ±1 % | 0.89× (0.89–0.89) | 0.64× (0.64–0.64) |
| RefreshTable | 84.9 ±0 % | 57.0 ±1 % | 55.9 ±0 % | 0.67× (0.66–0.68) | 0.66× (0.66–0.66) |
| ScrollList | 87.5 ±0 % | 68.7 ±0 % | 56.6 ±0 % | 0.79× (0.78–0.79) | 0.65× (0.64–0.65) |
| WorkspaceQuotes | 126 ±0 % | 119 ±0 % | 82.9 ±0 % | 0.94× (0.94–0.94) | 0.66× (0.66–0.66) |
| WorkspaceScroll | 126 ±0 % | 153 ±0 % | 82.9 ±1 % | 1.22× (1.21–1.22) | 0.66× (0.66–0.66) |
| WorkspaceHover | 126 ±0 % | 115 ±1 % | 82.2 ±1 % | 0.91× (0.91–0.91) | 0.65× (0.64–0.66) |

## Working set 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 92.3 ±0 % | 74.8 ±0 % | 60.4 ±1 % | 0.81× (0.81–0.82) | 0.65× (0.65–0.66) |
| ScrollSidebar | 95.0 ±0 % | 103 ±0 % | 60.9 ±1 % | 1.09× (1.08–1.09) | 0.64× (0.64–0.64) |
| ScrollPage | 93.3 ±0 % | 104 ±1 % | 60.1 ±1 % | 1.11× (1.10–1.13) | 0.64× (0.64–0.65) |
| ScrollTable | 98.0 ±0 % | 101 ±1 % | 59.7 ±0 % | 1.03× (1.02–1.04) | 0.61× (0.61–0.61) |
| RefreshTable | 95.0 ±1 % | 80.4 ±1 % | 58.1 ±0 % | 0.85× (0.83–0.86) | 0.61× (0.61–0.61) |
| ScrollList | 96.9 ±0 % | 90.1 ±1 % | 61.0 ±0 % | 0.93× (0.92–0.94) | 0.63× (0.63–0.63) |
| WorkspaceQuotes | 119 ±0 % | 145 ±0 % | 104 ±0 % | 1.22× (1.21–1.23) | 0.87× (0.87–0.87) |
| WorkspaceScroll | 119 ±0 % | 174 ±0 % | 105 ±0 % | 1.46× (1.45–1.46) | 0.88× (0.88–0.88) |
| WorkspaceHover | 117 ±1 % | 142 ±0 % | 104 ±1 % | 1.21× (1.20–1.22) | 0.89× (0.89–0.89) |

## Where organza is worse or less than 10 % better, the worst first

- Shared GPU memory at rest, MB, against gpui-fast, worse: 0.00× (0.00–0.00)
- Shared GPU memory at rest, MB, against gpui, worse: 0.00× (0.00–0.00)
- Start to the first present, ms, against gpui-fast, worse: 0.12× (0.12–0.14)
- Frames a second, against gpui-fast, worse: WorkspaceScroll 0.14× (0.14–0.14), ScrollSidebar 0.14× (0.14–0.14), WorkspaceHover 0.16× (0.16–0.16), ScrollTable 0.32× (0.32–0.32), ScrollList 0.33× (0.33–0.33), WorkspaceQuotes 0.49× (0.49–0.49), ScrollPage 0.52× (0.52–0.52)
- Start to the first present, ms, against gpui, worse: 0.18× (0.08–0.36)
- GPU time per frame, all engines, against gpui-fast, worse: Spinner 0.20× (0.20–0.20)
- Frames a second, against gpui, worse: ScrollSidebar 0.32× (0.32–0.32), WorkspaceScroll 0.56× (0.56–0.56), ScrollList 0.66× (0.66–0.66), WorkspaceHover 0.67× (0.67–0.67), WorkspaceQuotes 0.73× (0.73–0.73), ScrollTable 0.81× (0.81–0.81)
- Private bytes at rest, MB, against gpui-fast, worse: 0.57× (0.57–0.57)
- Private bytes 2.5 s into a scene, against gpui-fast, worse: Spinner 0.59× (0.59–0.59), RefreshTable 0.67× (0.66–0.68), ScrollList 0.79× (0.78–0.79), ScrollPage 0.88× (0.88–0.88), ScrollTable 0.89× (0.89–0.89), ScrollSidebar 0.91× (0.90–0.91), WorkspaceHover 0.91× (0.91–0.91), WorkspaceQuotes 0.94× (0.94–0.94)
- Working set 2.5 s into a scene, against gpui, worse: ScrollTable 0.61× (0.61–0.61), RefreshTable 0.61× (0.61–0.61), ScrollList 0.63× (0.63–0.63), ScrollSidebar 0.64× (0.64–0.64), ScrollPage 0.64× (0.64–0.65), Spinner 0.65× (0.65–0.66), WorkspaceQuotes 0.87× (0.87–0.87), WorkspaceScroll 0.88× (0.88–0.88), WorkspaceHover 0.89× (0.89–0.89)
- Private bytes at rest, MB, against gpui, worse: 0.62× (0.62–0.62)
- Private bytes 2.5 s into a scene, against gpui, worse: ScrollPage 0.64× (0.64–0.64), ScrollSidebar 0.64× (0.64–0.64), ScrollTable 0.64× (0.64–0.64), ScrollList 0.65× (0.64–0.65), WorkspaceHover 0.65× (0.64–0.66), WorkspaceQuotes 0.66× (0.66–0.66), WorkspaceScroll 0.66× (0.66–0.66), RefreshTable 0.66× (0.66–0.66), Spinner 0.66× (0.66–0.66)
- Working set at rest, MB, against gpui, worse: 0.66× (0.62–0.70)
- Working set 2.5 s into a scene, against gpui-fast, worse: Spinner 0.81× (0.81–0.82), RefreshTable 0.85× (0.83–0.86), ScrollList 0.93× (0.92–0.94)
- CPU time at rest, ms a second, against gpui-fast, worse: 0.85× (0.73–0.97)
- Working set at rest, MB, against gpui-fast, worse: 0.87× (0.80–0.94)
- Working set 2.5 s into a scene, against gpui-fast, better, by little: ScrollTable 1.03× (1.02–1.04), ScrollSidebar 1.09× (1.08–1.09)
- CPU time per frame, the whole process, against gpui-fast, better, by little: Spinner 1.09× (1.09–1.10)
