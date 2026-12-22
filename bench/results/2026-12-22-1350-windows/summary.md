# Windows, from outside the process: 2026-12-22

a desktop PC's discrete GPU, a 240 Hz display; 5 rounds, 660 ticks a scene, 8 starts. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

## Start, rest, peak and size

|  | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Start to the first present, ms | 786 ±4 % | 207 ±6 % | 280 ±6 % | 0.26× (0.24–0.28) | 0.36× (0.33–0.40) |
| Private bytes at rest, MB | 124 ±1 % | 80.3 ±1 % | 100.0 ±0 % | 0.64× (0.64–0.65) | 0.81× (0.80–0.81) |
| Working set at rest, MB | 96.6 ±0 % | 63.4 ±0 % | 65.2 ±0 % | 0.66× (0.65–0.66) | 0.68× (0.67–0.68) |
| Dedicated GPU memory at rest, MB | 45.5 ±0 % | 34.1 ±0 % | 29.8 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| Shared GPU memory at rest, MB | 27.9 ±0 % | 1.47 ±4 % | 1.21 ±1 % | 0.05× (0.05–0.06) | 0.04× (0.04–0.04) |
| CPU at rest, cycles a second | 9.18M ±8 % | 38.6M ±4 % | 137M ±2 % | 4.33× (3.87–4.71) | 14.93× (14.09–17.23) |
| Frames at rest, a second | 2.01 ±0 % | 2.52 ±0 % | 2.52 ±0 % | other rate | other rate |
| Peak private bytes over the nine scenes, MB | 157 ±1 % | 238 ±0 % | 126 ±0 % | 1.51× (1.50–1.53) | 0.80× (0.79–0.81) |
| Peak working set over the nine scenes, MB | 113 ±1 % | 176 ±0 % | 91.4 ±0 % | 1.55× (1.54–1.56) | 0.81× (0.80–0.81) |
| Program file, MB | 8.44 | 21.8 | 10.1 | 2.59× (2.59–2.59) | 1.19× (1.19–1.19) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 240 (240) | 240 (240) | 171 (171) | 1.00× | 0.71× |
| ScrollSidebar | 240 (240) | 240 (240) | 170 (169) | 1.00× | 0.71× |
| ScrollPage | 240 (240) | 240 (240) | 170 (169) | 1.00× | 0.71× |
| ScrollTable | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× |
| RefreshTable | 31 (31) | 23 (23) | 22 (23) | 0.73× | 0.72× |
| ScrollList | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× |
| WorkspaceQuotes | 62 (62) | 63 (63) | 63 (63) | 1.01× | 1.01× |
| WorkspaceScroll | 240 (240) | 240 (240) | 170 (170) | 1.00× | 0.71× |
| WorkspaceHover | 228 (227) | 240 (228) | 177 (168) | 1.05× | 0.77× |

## CPU per frame, the whole process, million cycles

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 1.24 ±3 % | 4.78 ±1 % | 25.3 ±1 % | 3.90× (3.84–4.04) | other rate |
| ScrollSidebar | 1.24 ±2 % | 4.26 ±1 % | 25.5 ±1 % | 3.43× (3.36–3.58) | other rate |
| ScrollPage | 1.17 ±4 % | 2.61 ±2 % | 25.4 ±1 % | 2.20× (2.15–2.37) | other rate |
| ScrollTable | 1.60 ±2 % | 4.68 ±1 % | 15.4 ±1 % | 2.89× (2.85–2.94) | 9.56× (9.36–9.69) |
| RefreshTable | 3.06 ±7 % | 8.06 ±2 % | 18.5 ±2 % | other rate | other rate |
| ScrollList | 1.36 ±3 % | 2.94 ±2 % | 12.7 ±1 % | 2.14× (2.13–2.33) | 9.33× (9.15–9.92) |
| WorkspaceQuotes | 4.23 ±14 % | 13.9 ±2 % | 36.1 ±1 % | 3.27× (2.99–4.04) | 8.53× (7.88–10.62) |
| WorkspaceScroll | 2.25 ±2 % | 10.6 ±1 % | 25.7 ±0 % | 4.72× (4.66–4.94) | other rate |
| WorkspaceHover | 1.88 ±1 % | 8.64 ±1 % | 24.5 ±1 % | other rate | other rate |

## CPU per frame, the window's thread, million cycles

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 1.19 ±2 % | 4.03 ±1 % | 24.4 ±1 % | 3.43× (3.37–3.52) | other rate |
| ScrollSidebar | 1.20 ±2 % | 3.42 ±1 % | 24.6 ±1 % | 2.86× (2.79–2.98) | other rate |
| ScrollPage | 1.12 ±4 % | 1.75 ±2 % | 24.6 ±1 % | 1.53× (1.49–1.65) | other rate |
| ScrollTable | 1.55 ±2 % | 3.74 ±1 % | 14.7 ±1 % | 2.37× (2.34–2.42) | 9.36× (9.19–9.52) |
| RefreshTable | 2.90 ±7 % | 5.67 ±3 % | 16.6 ±2 % | other rate | other rate |
| ScrollList | 1.32 ±3 % | 2.09 ±2 % | 12.0 ±1 % | 1.58× (1.57–1.73) | 9.13× (8.95–9.69) |
| WorkspaceQuotes | 4.14 ±14 % | 12.3 ±2 % | 34.4 ±1 % | 2.97× (2.70–3.66) | 8.33× (7.70–10.34) |
| WorkspaceScroll | 2.21 ±2 % | 9.61 ±1 % | 24.5 ±0 % | 4.36× (4.29–4.57) | other rate |
| WorkspaceHover | 1.83 ±1 % | 7.66 ±1 % | 23.3 ±1 % | other rate | other rate |

## GPU time per frame, all engines, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 37.5 ±4 % | 27.2 ±14 % | 31.3 ±16 % | 0.72× (0.68–0.93) | other rate |
| ScrollSidebar | 38.6 ±5 % | 27.9 ±16 % | 32.3 ±13 % | 0.77× (0.70–0.95) | other rate |
| ScrollPage | 36.5 ±8 % | 27.1 ±4 % | 31.3 ±9 % | 0.74× (0.72–0.86) | other rate |
| ScrollTable | 40.0 ±8 % | 63.3 ±8 % | 46.3 ±13 % | 1.59× (1.31–1.68) | 1.17× (0.83–1.20) |
| RefreshTable | 45.1 ±9 % | 62.8 ±5 % | 48.9 ±6 % | other rate | other rate |
| ScrollList | 27.8 ±16 % | 30.2 ±18 % | 36.8 ±8 % | 1.09× (0.78–1.20) | 1.33× (0.92–1.37) |
| WorkspaceQuotes | 50.2 ±7 % | 84.8 ±13 % | 149 ±6 % | 1.69× (1.35–1.93) | 2.95× (2.72–2.97) |
| WorkspaceScroll | 44.7 ±10 % | 75.8 ±18 % | 157 ±4 % | 1.70× (1.47–2.17) | other rate |
| WorkspaceHover | 43.0 ±9 % | 86.3 ±16 % | 145 ±9 % | other rate | other rate |

## GPU work per frame, time × clock, thousand cycles

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 92.4 ±3 % | 70.6 ±13 % | 80.3 ±13 % | 0.79× (0.73–0.97) | other rate |
| ScrollSidebar | 91.8 ±2 % | 72.7 ±14 % | 82.8 ±9 % | 0.79× (0.77–0.98) | other rate |
| ScrollPage | 87.8 ±4 % | 69.8 ±3 % | 80.4 ±8 % | 0.80× (0.76–0.87) | other rate |
| ScrollTable | 103 ±4 % | 164 ±6 % | 115 ±12 % | 1.59× (1.40–1.64) | 1.12× (0.88–1.17) |
| RefreshTable | 111 ±7 % | 156 ±5 % | 121 ±7 % | other rate | other rate |
| ScrollList | 72.2 ±7 % | 78.5 ±13 % | 95.7 ±8 % | 1.09× (0.90–1.16) | 1.33× (1.02–1.35) |
| WorkspaceQuotes | 126 ±3 % | 212 ±11 % | 376 ±5 % | 1.68× (1.54–1.86) | 2.97× (2.95–3.44) |
| WorkspaceScroll | 116 ±3 % | 197 ±16 % | 404 ±4 % | 1.79× (1.68–2.13) | other rate |
| WorkspaceHover | 111 ±4 % | 223 ±15 % | 374 ±7 % | other rate | other rate |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 151 ±0 % | 81.1 ±1 % | 102 ±1 % | 0.54× (0.54–0.54) | 0.67× (0.67–0.68) |
| ScrollSidebar | 150 ±1 % | 103 ±0 % | 102 ±0 % | 0.69× (0.69–0.70) | 0.69× (0.68–0.69) |
| ScrollPage | 149 ±1 % | 113 ±0 % | 101 ±0 % | 0.76× (0.75–0.76) | 0.68× (0.67–0.68) |
| ScrollTable | 143 ±1 % | 106 ±0 % | 101 ±0 % | 0.74× (0.73–0.74) | 0.70× (0.70–0.72) |
| RefreshTable | 142 ±1 % | 84.1 ±1 % | 101 ±0 % | 0.59× (0.58–0.61) | 0.72× (0.71–0.72) |
| ScrollList | 141 ±1 % | 89.6 ±0 % | 101 ±0 % | 0.64× (0.63–0.64) | 0.72× (0.71–0.72) |
| WorkspaceQuotes | 169 ±1 % | 139 ±0 % | 120 ±1 % | 0.82× (0.82–0.83) | 0.72× (0.71–0.72) |
| WorkspaceScroll | 169 ±0 % | 174 ±0 % | 119 ±0 % | 1.03× (1.03–1.04) | 0.71× (0.70–0.71) |
| WorkspaceHover | 168 ±1 % | 137 ±0 % | 121 ±1 % | 0.81× (0.81–0.82) | 0.72× (0.71–0.73) |

## Working set 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 96.8 ±0 % | 64.3 ±1 % | 67.0 ±1 % | 0.67× (0.66–0.67) | 0.69× (0.68–0.70) |
| ScrollSidebar | 96.8 ±0 % | 70.3 ±0 % | 67.7 ±1 % | 0.73× (0.72–0.73) | 0.70× (0.70–0.70) |
| ScrollPage | 96.5 ±0 % | 71.8 ±0 % | 66.3 ±0 % | 0.74× (0.74–0.75) | 0.69× (0.68–0.69) |
| ScrollTable | 99.1 ±0 % | 88.4 ±0 % | 66.6 ±0 % | 0.89× (0.89–0.89) | 0.67× (0.67–0.68) |
| RefreshTable | 96.9 ±0 % | 68.4 ±1 % | 65.9 ±1 % | 0.70× (0.70–0.71) | 0.68× (0.68–0.68) |
| ScrollList | 96.3 ±0 % | 73.7 ±0 % | 67.2 ±0 % | 0.77× (0.76–0.77) | 0.70× (0.70–0.70) |
| WorkspaceQuotes | 103 ±1 % | 123 ±0 % | 85.6 ±1 % | 1.19× (1.17–1.19) | 0.83× (0.81–0.84) |
| WorkspaceScroll | 105 ±0 % | 152 ±1 % | 85.0 ±1 % | 1.45× (1.43–1.45) | 0.81× (0.81–0.82) |
| WorkspaceHover | 105 ±1 % | 121 ±0 % | 86.6 ±1 % | 1.16× (1.15–1.18) | 0.82× (0.82–0.84) |

## Dedicated GPU memory 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 45.5 ±0 % | 34.1 ±0 % | 29.8 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| ScrollSidebar | 45.5 ±0 % | 50.2 ±0 % | 29.8 ±0 % | 1.10× (1.10–1.10) | 0.65× (0.65–0.65) |
| ScrollPage | 45.5 ±0 % | 58.2 ±0 % | 29.8 ±0 % | 1.28× (1.28–1.28) | 0.65× (0.65–0.65) |
| ScrollTable | 45.5 ±0 % | 34.1 ±0 % | 29.7 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| RefreshTable | 45.5 ±0 % | 34.1 ±0 % | 29.8 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| ScrollList | 45.5 ±0 % | 34.1 ±0 % | 29.7 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| WorkspaceQuotes | 45.5 ±0 % | 34.2 ±0 % | 50.4 ±0 % | 0.75× (0.75–0.75) | 1.11× (1.11–1.11) |
| WorkspaceScroll | 45.5 ±0 % | 34.2 ±0 % | 50.4 ±0 % | 0.75× (0.75–0.75) | 1.11× (1.11–1.11) |
| WorkspaceHover | 45.5 ±0 % | 34.2 ±0 % | 50.4 ±0 % | 0.75× (0.75–0.75) | 1.11× (1.11–1.11) |

## Where organza is worse or less than 10 % better, the worst first

- Shared GPU memory at rest, MB, against gpui, worse: 0.04× (0.04–0.04)
- Shared GPU memory at rest, MB, against gpui-fast, worse: 0.05× (0.05–0.06)
- Start to the first present, ms, against gpui-fast, worse: 0.26× (0.24–0.28)
- Start to the first present, ms, against gpui, worse: 0.36× (0.33–0.40)
- Private bytes 2.5 s into a scene, against gpui-fast, worse: Spinner 0.54× (0.54–0.54), RefreshTable 0.59× (0.58–0.61), ScrollList 0.64× (0.63–0.64), ScrollSidebar 0.69× (0.69–0.70), ScrollTable 0.74× (0.73–0.74), ScrollPage 0.76× (0.75–0.76), WorkspaceHover 0.81× (0.81–0.82), WorkspaceQuotes 0.82× (0.82–0.83)
- Private bytes at rest, MB, against gpui-fast, worse: 0.64× (0.64–0.65)
- Dedicated GPU memory 2.5 s into a scene, against gpui, worse: ScrollTable 0.65× (0.65–0.65), ScrollList 0.65× (0.65–0.65), Spinner 0.65× (0.65–0.65), ScrollSidebar 0.65× (0.65–0.65), ScrollPage 0.65× (0.65–0.65), RefreshTable 0.65× (0.65–0.65)
- Dedicated GPU memory at rest, MB, against gpui, worse: 0.65× (0.65–0.65)
- Working set at rest, MB, against gpui-fast, worse: 0.66× (0.65–0.66)
- Working set 2.5 s into a scene, against gpui-fast, worse: Spinner 0.67× (0.66–0.67), RefreshTable 0.70× (0.70–0.71), ScrollSidebar 0.73× (0.72–0.73), ScrollPage 0.74× (0.74–0.75), ScrollList 0.77× (0.76–0.77), ScrollTable 0.89× (0.89–0.89)
- Working set 2.5 s into a scene, against gpui, worse: ScrollTable 0.67× (0.67–0.68), RefreshTable 0.68× (0.68–0.68), ScrollPage 0.69× (0.68–0.69), Spinner 0.69× (0.68–0.70), ScrollList 0.70× (0.70–0.70), ScrollSidebar 0.70× (0.70–0.70), WorkspaceScroll 0.81× (0.81–0.82), WorkspaceHover 0.82× (0.82–0.84), WorkspaceQuotes 0.83× (0.81–0.84)
- Private bytes 2.5 s into a scene, against gpui, worse: Spinner 0.67× (0.67–0.68), ScrollPage 0.68× (0.67–0.68), ScrollSidebar 0.69× (0.68–0.69), ScrollTable 0.70× (0.70–0.72), WorkspaceScroll 0.71× (0.70–0.71), WorkspaceQuotes 0.72× (0.71–0.72), RefreshTable 0.72× (0.71–0.72), ScrollList 0.72× (0.71–0.72), WorkspaceHover 0.72× (0.71–0.73)
- Working set at rest, MB, against gpui, worse: 0.68× (0.67–0.68)
- GPU time per frame, all engines, against gpui-fast, worse: Spinner 0.72× (0.68–0.93), ScrollPage 0.74× (0.72–0.86), ScrollSidebar 0.77× (0.70–0.95)
- Dedicated GPU memory 2.5 s into a scene, against gpui-fast, worse: Spinner 0.75× (0.75–0.75), ScrollList 0.75× (0.75–0.75), ScrollTable 0.75× (0.75–0.75), RefreshTable 0.75× (0.75–0.75), WorkspaceScroll 0.75× (0.75–0.75), WorkspaceHover 0.75× (0.75–0.75), WorkspaceQuotes 0.75× (0.75–0.75)
- Dedicated GPU memory at rest, MB, against gpui-fast, worse: 0.75× (0.75–0.75)
- GPU work per frame, time × clock, against gpui-fast, worse: Spinner 0.79× (0.73–0.97), ScrollSidebar 0.79× (0.77–0.98), ScrollPage 0.80× (0.76–0.87)
- Peak private bytes over the nine scenes, MB, against gpui, worse: 0.80× (0.79–0.81)
- Peak working set over the nine scenes, MB, against gpui, worse: 0.81× (0.80–0.81)
- Private bytes at rest, MB, against gpui, worse: 0.81× (0.80–0.81)
- Private bytes 2.5 s into a scene, against gpui-fast, better, by little: WorkspaceScroll 1.03× (1.03–1.04)
- GPU time per frame, all engines, against gpui-fast, equal within the noise: ScrollList 1.09× (0.78–1.20)
- GPU work per frame, time × clock, against gpui-fast, equal within the noise: ScrollList 1.09× (0.90–1.16)
