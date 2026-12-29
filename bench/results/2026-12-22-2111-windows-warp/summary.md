# Windows, from outside the process: 2026-12-22

WARP, the software adapter of Windows; 3 rounds, 780 ticks a scene, 4 starts. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

## Start, rest, peak and size

|  | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Start to the first frame shown, ms | 69.9 ±3 % | 70.4 ±2 % | 138 ±4 % | 204 ±2 % | 1.01× (0.96–1.05) | 2.01× (1.90–2.07) | 2.91× (2.82–3.05) |
| Private bytes at rest, MB | 18.5 ±3 % | 17.4 ±1 % | 50.7 ±0 % | 55.4 ±0 % | 0.94× (0.92–0.96) | 2.75× (2.68–2.82) | 3.00× (2.92–3.08) |
| Working set at rest, MB | 38.3 ±0 % | 38.6 ±0 % | 74.1 ±1 % | 58.5 ±0 % | 1.01× (1.00–1.01) | 1.93× (1.93–1.94) | 1.53× (1.52–1.53) |
| Dedicated GPU memory at rest, MB | 0.00 | 0.00 | 0.00 | 0.00 | - | - | - |
| Shared GPU memory at rest, MB | 0.00 | 0.00 | 0.00 | 0.00 | - | - | - |
| CPU time at rest, ms a second | 2.09 ±1 % | 2.94 ±8 % | 14.8 ±0 % | 127 ±0 % | 1.41× (1.30–1.51) | 7.11× (7.07–7.14) | 60.77× (60.18–61.36) |
| Frames at rest, a second | 2.01 ±0 % | 2.02 ±0 % | 2.02 ±0 % | 2.01 ±0 % | other rate | other rate | other rate |
| Peak private bytes over the nine scenes, MB | 34.5 | 35.3 | 217 | 88.3 | 1.02× (1.02–1.02) | 6.30× (6.30–6.30) | 2.56× (2.56–2.56) |
| Peak working set over the nine scenes, MB | 50.7 | 51.2 | 236 | 109 | 1.01× (1.01–1.01) | 4.64× (4.64–4.64) | 2.16× (2.16–2.16) |
| Program file, MB | 2.08 | 2.06 | 21.8 | 10.1 | 0.99× (0.99–0.99) | 10.49× (10.49–10.49) | 4.84× (4.84–4.84) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 240 (240) | 240 (240) | 240 (240) | 113 (112) | 1.00× | 1.00× | 0.47× |
| ScrollSidebar | 240 (240) | 240 (240) | 240 (240) | 112 (112) | 1.00× | 1.00× | 0.47× |
| ScrollPage | 240 (240) | 240 (240) | 240 (240) | 114 (114) | 1.00× | 1.00× | 0.48× |
| ScrollTable | 240 (240) | 240 (240) | 240 (240) | 96 (96) | 1.00× | 1.00× | 0.40× |
| RefreshTable | 32 (32) | 32 (32) | 24 (23) | 23 (23) | 0.99× | 0.73× | 0.71× |
| ScrollList | 240 (240) | 240 (240) | 240 (240) | 122 (123) | 1.00× | 1.00× | 0.51× |
| WorkspaceQuotes | 64 (64) | 64 (64) | 63 (63) | 43 (43) | 1.01× | 0.99× | 0.68× |
| WorkspaceScroll | 240 (240) | 240 (240) | 213 (214) | 55 (55) | 1.00× | 0.89× | 0.23× |
| WorkspaceHover | 240 (240) | 240 (240) | 209 (200) | 56 (53) | 1.00× | 0.87× | 0.23× |

## CPU time per frame, the whole process, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 205 ±1 % | 207 ±2 % | 3363 ±1 % | 53152 ±0 % | 1.02× (1.01–1.04) | 16.49× (16.31–16.51) | other rate |
| ScrollSidebar | 974 ±0 % | 6624 ±0 % | 6672 ±3 % | 53300 ±0 % | 6.82× (6.80–6.84) | 6.85× (6.85–7.25) | other rate |
| ScrollPage | 891 ±1 % | 6492 ±0 % | 9117 ±1 % | 52792 ±0 % | 7.26× (7.23–7.35) | 10.28× (10.16–10.46) | other rate |
| ScrollTable | 8561 ±0 % | 8532 ±1 % | 15709 ±0 % | 62285 ±0 % | 1.00× (0.98–1.00) | 1.84× (1.83–1.85) | other rate |
| RefreshTable | 1895 ±1 % | 2968 ±0 % | 15124 ±1 % | 64181 ±0 % | 1.56× (1.56–1.58) | other rate | other rate |
| ScrollList | 3986 ±0 % | 5596 ±0 % | 5771 ±0 % | 47776 ±0 % | 1.40× (1.40–1.41) | 1.45× (1.45–1.45) | other rate |
| WorkspaceQuotes | 9008 ±1 % | 13458 ±1 % | 16696 ±1 % | 104046 ±1 % | 1.49× (1.49–1.50) | 1.85× (1.82–1.90) | other rate |
| WorkspaceScroll | 4047 ±0 % | 5757 ±1 % | 14694 ±0 % | 101995 ±1 % | 1.42× (1.41–1.43) | other rate | other rate |
| WorkspaceHover | 2994 ±0 % | 5207 ±0 % | 8945 ±1 % | 100891 ±0 % | 1.73× (1.73–1.75) | other rate | other rate |

## CPU time per frame, the window's thread, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 130 ±2 % | 130 ±3 % | 1310 ±1 % | 6004 ±1 % | 1.01× (0.99–1.05) | 10.12× (10.10–10.21) | other rate |
| ScrollSidebar | 237 ±1 % | 130 ±1 % | 1016 ±0 % | 6063 ±1 % | 0.55× (0.55–0.55) | 4.27× (4.26–4.35) | other rate |
| ScrollPage | 166 ±1 % | 122 ±1 % | 544 ±1 % | 6023 ±1 % | 0.74× (0.73–0.74) | 3.28× (3.24–3.35) | other rate |
| ScrollTable | 346 ±0 % | 341 ±2 % | 1268 ±0 % | 3422 ±1 % | 0.99× (0.95–0.99) | 3.69× (3.67–3.70) | other rate |
| RefreshTable | 613 ±3 % | 819 ±2 % | 1950 ±1 % | 3980 ±2 % | 1.33× (1.28–1.40) | other rate | other rate |
| ScrollList | 211 ±1 % | 215 ±1 % | 1474 ±1 % | 2820 ±1 % | 1.02× (1.00–1.02) | 6.96× (6.92–6.99) | other rate |
| WorkspaceQuotes | 757 ±4 % | 826 ±2 % | 5172 ±1 % | 9192 ±1 % | 1.09× (1.08–1.11) | 6.77× (6.71–7.29) | other rate |
| WorkspaceScroll | 541 ±0 % | 528 ±1 % | 3644 ±1 % | 7733 ±1 % | 0.98× (0.97–0.99) | other rate | other rate |
| WorkspaceHover | 355 ±0 % | 430 ±0 % | 3235 ±2 % | 7715 ±2 % | 1.21× (1.20–1.21) | other rate | other rate |

## GPU time per frame, all engines, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 71.6 ±3 % | 69.6 ±1 % | 473 ±18 % | 8847 ±0 % | 0.98× (0.97–1.02) | 6.58× (6.34–9.15) | other rate |
| ScrollSidebar | 318 ±0 % | 1668 ±0 % | 1176 ±3 % | 8907 ±1 % | 5.27× (5.23–5.27) | 3.70× (3.65–3.91) | other rate |
| ScrollPage | 413 ±1 % | 1687 ±0 % | 1696 ±3 % | 8738 ±1 % | 4.08× (4.07–4.13) | 4.13× (4.11–4.32) | other rate |
| ScrollTable | 1781 ±0 % | 1790 ±1 % | 2400 ±0 % | 10416 ±1 % | 1.01× (1.00–1.01) | 1.35× (1.34–1.36) | other rate |
| RefreshTable | 337 ±1 % | 456 ±2 % | 2179 ±1 % | 10086 ±2 % | 1.35× (1.33–1.39) | other rate | other rate |
| ScrollList | 1191 ±0 % | 1455 ±0 % | 898 ±1 % | 8168 ±1 % | 1.22× (1.22–1.23) | 0.75× (0.74–0.76) | other rate |
| WorkspaceQuotes | 1636 ±1 % | 2345 ±7 % | 2521 ±1 % | 17124 ±1 % | 1.43× (1.41–1.65) | 1.55× (1.53–1.57) | other rate |
| WorkspaceScroll | 825 ±0 % | 1066 ±1 % | 2119 ±1 % | 17664 ±1 % | 1.30× (1.28–1.30) | other rate | other rate |
| WorkspaceHover | 666 ±0 % | 981 ±1 % | 1196 ±1 % | 17700 ±3 % | 1.48× (1.47–1.49) | other rate | other rate |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 15.4 ±8 % | 15.6 ±5 % | 55.9 ±1 % | 58.6 ±1 % | 1.07× (0.99–1.16) | 3.55× (3.54–4.13) | 3.85× (3.70–4.32) |
| ScrollSidebar | 16.1 ±5 % | 17.8 ±3 % | 82.2 ±2 % | 59.1 ±0 % | 1.13× (1.03–1.18) | 5.24× (4.72–5.25) | 3.69× (3.43–3.77) |
| ScrollPage | 15.8 ±3 % | 18.3 ±2 % | 79.9 ±1 % | 58.1 ±1 % | 1.16× (1.06–1.18) | 5.06× (4.81–5.19) | 3.74× (3.51–3.74) |
| ScrollTable | 22.1 ±5 % | 21.8 ±6 % | 78.6 ±1 % | 57.1 ±0 % | 0.99× (0.92–1.12) | 3.56× (3.37–3.61) | 2.58× (2.45–2.67) |
| RefreshTable | 18.9 ±2 % | 21.9 ±8 % | 58.1 ±1 % | 55.9 ±0 % | 1.16× (1.06–1.20) | 3.07× (2.98–3.12) | 2.95× (2.90–2.98) |
| ScrollList | 21.9 ±4 % | 21.5 ±5 % | 69.0 ±0 % | 56.5 ±0 % | 0.97× (0.89–1.06) | 3.14× (3.12–3.39) | 2.58× (2.56–2.78) |
| WorkspaceQuotes | 30.5 ±1 % | 30.4 ±1 % | 118 ±0 % | 82.5 ±1 % | 1.00× (0.99–1.02) | 3.91× (3.87–3.98) | 2.71× (2.67–2.81) |
| WorkspaceScroll | 30.8 ±5 % | 31.7 ±2 % | 156 ±1 % | 84.9 ±1 % | 1.03× (1.00–1.05) | 5.06× (4.69–5.26) | 2.81× (2.54–2.85) |
| WorkspaceHover | 31.1 ±2 % | 31.7 ±1 % | 118 ±1 % | 84.5 ±1 % | 1.01× (1.00–1.03) | 3.75× (3.69–3.89) | 2.70× (2.65–2.73) |

## Working set 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 37.9 ±1 % | 38.4 ±1 % | 75.1 ±1 % | 60.6 ±1 % | 1.01× (1.01–1.01) | 1.97× (1.96–2.00) | 1.61× (1.57–1.61) |
| ScrollSidebar | 38.8 ±1 % | 38.8 ±0 % | 103 ±1 % | 61.4 ±0 % | 1.00× (1.00–1.01) | 2.67× (2.63–2.68) | 1.58× (1.58–1.60) |
| ScrollPage | 38.6 ±0 % | 38.6 ±1 % | 104 ±1 % | 60.6 ±1 % | 1.00× (0.99–1.02) | 2.70× (2.66–2.73) | 1.55× (1.55–1.57) |
| ScrollTable | 40.8 ±0 % | 40.8 ±1 % | 102 ±1 % | 60.4 ±0 % | 1.00× (0.99–1.00) | 2.50× (2.46–2.50) | 1.48× (1.48–1.48) |
| RefreshTable | 39.7 ±1 % | 41.1 ±1 % | 80.2 ±0 % | 58.9 ±0 % | 1.03× (1.03–1.05) | 2.03× (2.00–2.04) | 1.48× (1.47–1.48) |
| ScrollList | 40.4 ±1 % | 40.0 ±0 % | 91.7 ±1 % | 61.0 ±0 % | 0.99× (0.99–1.01) | 2.27× (2.26–2.31) | 1.51× (1.50–1.53) |
| WorkspaceQuotes | 48.4 ±0 % | 49.3 ±1 % | 145 ±0 % | 104 ±1 % | 1.02× (1.01–1.03) | 2.98× (2.98–3.00) | 2.14× (2.13–2.16) |
| WorkspaceScroll | 50.0 ±0 % | 50.4 ±1 % | 175 ±0 % | 105 ±0 % | 1.01× (0.99–1.01) | 3.50× (3.50–3.52) | 2.11× (2.11–2.12) |
| WorkspaceHover | 48.9 ±0 % | 49.4 ±1 % | 144 ±1 % | 105 ±0 % | 1.01× (1.00–1.02) | 2.95× (2.91–3.00) | 2.14× (2.14–2.16) |

## Where organza is worse or less than 10 % better, the worst first

- GPU time per frame, all engines, against gpui-fast, worse: ScrollList 0.75× (0.74–0.76)
