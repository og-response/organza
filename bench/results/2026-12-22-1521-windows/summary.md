# Windows, from outside the process: 2026-12-22

a desktop PC's discrete GPU, a 240 Hz display; 5 rounds, 660 ticks a scene, 8 starts. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

## Start, rest, peak and size

|  | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Start to the first present, ms | 735 ±4 % | 234 ±4 % | 312 ±7 % | 0.31× (0.29–0.33) | 0.42× (0.39–0.47) |
| Private bytes at rest, MB | 125 ±1 % | 80.4 ±0 % | 100 ±0 % | 0.65× (0.64–0.65) | 0.80× (0.80–0.81) |
| Working set at rest, MB | 96.8 ±0 % | 63.6 ±0 % | 65.4 ±0 % | 0.66× (0.65–0.66) | 0.68× (0.67–0.68) |
| Dedicated GPU memory at rest, MB | 45.5 ±0 % | 34.1 ±0 % | 29.8 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| Shared GPU memory at rest, MB | 27.9 ±0 % | 1.54 ±0 % | 1.21 ±0 % | 0.06× (0.06–0.06) | 0.04× (0.04–0.04) |
| CPU at rest, cycles a second | 9.82M ±2 % | 36.2M ±8 % | 119M ±6 % | 3.68× (3.62–4.03) | 12.17× (11.79–13.95) |
| Frames at rest, a second | 2.01 ±0 % | 2.51 ±0 % | 2.01 ±13 % | other rate | other rate |
| Peak private bytes over the nine scenes, MB | 158 ±1 % | 226 ±1 % | 126 ±0 % | 1.44× (1.42–1.46) | 0.80× (0.79–0.80) |
| Peak working set over the nine scenes, MB | 113 ±1 % | 169 ±0 % | 91.2 ±0 % | 1.49× (1.47–1.51) | 0.81× (0.80–0.81) |
| Program file, MB | 8.44 | 21.8 | 10.1 | 2.59× (2.59–2.59) | 1.19× (1.19–1.19) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 240 (240) | 240 (240) | 169 (169) | 1.00× | 0.70× |
| ScrollSidebar | 240 (240) | 240 (240) | 168 (168) | 1.00× | 0.70× |
| ScrollPage | 240 (240) | 240 (240) | 169 (168) | 1.00× | 0.70× |
| ScrollTable | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× |
| RefreshTable | 31 (31) | 23 (23) | 23 (23) | 0.73× | 0.73× |
| ScrollList | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× |
| WorkspaceQuotes | 63 (62) | 63 (63) | 63 (63) | 1.01× | 1.01× |
| WorkspaceScroll | 240 (240) | 240 (240) | 168 (168) | 1.00× | 0.70× |
| WorkspaceHover | 228 (227) | 240 (228) | 174 (167) | 1.05× | 0.76× |

## CPU per frame, the whole process, million cycles

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 1.25 ±1 % | 4.37 ±1 % | 25.5 ±1 % | 3.49× (3.46–3.54) | other rate |
| ScrollSidebar | 1.27 ±1 % | 3.93 ±1 % | 25.6 ±1 % | 3.08× (3.07–3.15) | other rate |
| ScrollPage | 1.21 ±0 % | 2.48 ±1 % | 25.6 ±1 % | 2.04× (2.04–2.09) | other rate |
| ScrollTable | 1.64 ±1 % | 4.38 ±1 % | 14.6 ±1 % | 2.66× (2.64–2.70) | 8.89× (8.81–8.98) |
| RefreshTable | 2.93 ±7 % | 8.27 ±1 % | 18.5 ±2 % | other rate | other rate |
| ScrollList | 1.39 ±1 % | 2.79 ±1 % | 12.0 ±1 % | 2.01× (1.97–2.04) | 8.60× (8.54–8.80) |
| WorkspaceQuotes | 4.52 ±5 % | 13.9 ±1 % | 35.0 ±1 % | 3.08× (2.94–3.28) | 7.77× (7.27–8.22) |
| WorkspaceScroll | 2.30 ±1 % | 10.2 ±1 % | 26.0 ±1 % | 4.43× (4.42–4.55) | other rate |
| WorkspaceHover | 1.89 ±2 % | 8.25 ±1 % | 24.7 ±4 % | other rate | other rate |

## CPU per frame, the window's thread, million cycles

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 1.20 ±1 % | 3.57 ±1 % | 24.7 ±1 % | 2.97× (2.93–3.01) | other rate |
| ScrollSidebar | 1.23 ±1 % | 3.02 ±1 % | 24.8 ±1 % | 2.46× (2.45–2.54) | other rate |
| ScrollPage | 1.16 ±0 % | 1.54 ±2 % | 24.7 ±1 % | 1.33× (1.32–1.38) | other rate |
| ScrollTable | 1.59 ±1 % | 3.39 ±2 % | 13.9 ±1 % | 2.12× (2.09–2.15) | 8.69× (8.62–8.79) |
| RefreshTable | 2.78 ±7 % | 5.78 ±3 % | 16.5 ±2 % | other rate | other rate |
| ScrollList | 1.34 ±1 % | 1.89 ±2 % | 11.3 ±1 % | 1.40× (1.39–1.44) | 8.38× (8.32–8.60) |
| WorkspaceQuotes | 4.42 ±5 % | 12.4 ±1 % | 33.3 ±1 % | 2.79× (2.66–2.97) | 7.58× (7.07–8.01) |
| WorkspaceScroll | 2.25 ±1 % | 9.21 ±1 % | 24.8 ±1 % | 4.08× (4.07–4.19) | other rate |
| WorkspaceHover | 1.85 ±2 % | 7.29 ±1 % | 23.5 ±4 % | other rate | other rate |

## GPU time per frame, all engines, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 36.6 ±5 % | 30.3 ±21 % | 35.4 ±13 % | 0.87× (0.72–1.16) | other rate |
| ScrollSidebar | 36.2 ±10 % | 30.2 ±12 % | 33.2 ±15 % | 0.91× (0.78–1.08) | other rate |
| ScrollPage | 33.6 ±12 % | 30.2 ±8 % | 35.6 ±10 % | 0.99× (0.78–1.01) | other rate |
| ScrollTable | 40.7 ±11 % | 62.7 ±13 % | 41.9 ±14 % | 1.67× (1.27–1.84) | 0.96× (0.87–1.36) |
| RefreshTable | 51.5 ±10 % | 59.0 ±10 % | 47.7 ±8 % | other rate | other rate |
| ScrollList | 32.7 ±12 % | 34.7 ±21 % | 37.1 ±9 % | 1.19× (0.85–1.34) | 1.07× (0.98–1.45) |
| WorkspaceQuotes | 51.5 ±5 % | 104 ±11 % | 172 ±4 % | 2.03× (1.62–2.24) | 3.33× (3.28–3.35) |
| WorkspaceScroll | 46.2 ±8 % | 93.4 ±21 % | 181 ±9 % | 2.02× (1.77–2.44) | other rate |
| WorkspaceHover | 46.4 ±7 % | 91.8 ±11 % | 167 ±9 % | other rate | other rate |

## GPU work per frame, time × clock, thousand cycles

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 89.9 ±3 % | 78.8 ±17 % | 90.9 ±9 % | 0.88× (0.77–1.09) | other rate |
| ScrollSidebar | 89.5 ±6 % | 78.6 ±11 % | 85.1 ±9 % | 0.95× (0.82–1.07) | other rate |
| ScrollPage | 87.2 ±6 % | 78.0 ±7 % | 90.8 ±9 % | 0.97× (0.85–1.01) | other rate |
| ScrollTable | 105 ±4 % | 162 ±12 % | 109 ±11 % | 1.65× (1.45–1.81) | 1.08× (0.96–1.28) |
| RefreshTable | 108 ±3 % | 148 ±10 % | 119 ±8 % | other rate | other rate |
| ScrollList | 81.7 ±7 % | 90.3 ±19 % | 96.5 ±9 % | 1.19× (0.92–1.35) | 1.16× (1.06–1.44) |
| WorkspaceQuotes | 128 ±4 % | 261 ±10 % | 434 ±4 % | 2.01× (1.79–2.18) | 3.36× (3.30–3.76) |
| WorkspaceScroll | 118 ±3 % | 243 ±20 % | 460 ±5 % | 2.05× (1.80–2.62) | other rate |
| WorkspaceHover | 114 ±4 % | 239 ±11 % | 431 ±6 % | other rate | other rate |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 149 ±1 % | 81.3 ±0 % | 101 ±0 % | 0.55× (0.54–0.55) | 0.68× (0.67–0.68) |
| ScrollSidebar | 149 ±1 % | 103 ±1 % | 102 ±0 % | 0.69× (0.69–0.70) | 0.68× (0.68–0.69) |
| ScrollPage | 150 ±1 % | 113 ±1 % | 101 ±0 % | 0.75× (0.75–0.78) | 0.67× (0.67–0.68) |
| ScrollTable | 144 ±1 % | 104 ±1 % | 101 ±0 % | 0.73× (0.72–0.74) | 0.71× (0.70–0.71) |
| RefreshTable | 142 ±1 % | 84.3 ±1 % | 101 ±0 % | 0.59× (0.59–0.60) | 0.71× (0.71–0.72) |
| ScrollList | 140 ±0 % | 90.0 ±0 % | 101 ±0 % | 0.64× (0.64–0.65) | 0.72× (0.72–0.73) |
| WorkspaceQuotes | 167 ±1 % | 139 ±0 % | 120 ±0 % | 0.83× (0.82–0.84) | 0.72× (0.71–0.72) |
| WorkspaceScroll | 169 ±1 % | 176 ±1 % | 120 ±0 % | 1.04× (1.02–1.05) | 0.71× (0.70–0.71) |
| WorkspaceHover | 168 ±1 % | 137 ±0 % | 122 ±0 % | 0.82× (0.81–0.82) | 0.73× (0.71–0.73) |

## Working set 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 96.8 ±0 % | 64.6 ±0 % | 66.6 ±0 % | 0.67× (0.66–0.67) | 0.69× (0.69–0.69) |
| ScrollSidebar | 96.5 ±0 % | 70.4 ±1 % | 67.4 ±1 % | 0.73× (0.73–0.75) | 0.70× (0.69–0.70) |
| ScrollPage | 96.7 ±0 % | 72.2 ±1 % | 66.6 ±0 % | 0.75× (0.74–0.76) | 0.69× (0.69–0.69) |
| ScrollTable | 99.0 ±0 % | 87.5 ±1 % | 67.0 ±0 % | 0.89× (0.88–0.89) | 0.68× (0.67–0.68) |
| RefreshTable | 96.9 ±0 % | 68.4 ±0 % | 66.2 ±0 % | 0.71× (0.70–0.71) | 0.68× (0.67–0.68) |
| ScrollList | 96.6 ±0 % | 74.1 ±1 % | 67.3 ±0 % | 0.77× (0.76–0.77) | 0.70× (0.69–0.70) |
| WorkspaceQuotes | 103 ±0 % | 123 ±0 % | 85.6 ±0 % | 1.19× (1.18–1.20) | 0.83× (0.83–0.83) |
| WorkspaceScroll | 105 ±0 % | 153 ±1 % | 85.6 ±1 % | 1.46× (1.45–1.46) | 0.81× (0.81–0.82) |
| WorkspaceHover | 105 ±1 % | 121 ±0 % | 87.1 ±0 % | 1.16× (1.15–1.18) | 0.83× (0.82–0.85) |

## Dedicated GPU memory 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 45.5 ±0 % | 34.1 ±0 % | 29.8 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| ScrollSidebar | 45.5 ±0 % | 50.2 ±0 % | 29.8 ±0 % | 1.10× (1.10–1.10) | 0.65× (0.65–0.65) |
| ScrollPage | 45.5 ±0 % | 58.2 ±0 % | 29.8 ±0 % | 1.28× (1.28–1.28) | 0.65× (0.65–0.65) |
| ScrollTable | 45.5 ±0 % | 34.1 ±0 % | 29.7 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| RefreshTable | 45.5 ±0 % | 34.1 ±0 % | 29.8 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| ScrollList | 45.5 ±0 % | 34.1 ±0 % | 29.8 ±0 % | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| WorkspaceQuotes | 45.5 ±0 % | 34.2 ±0 % | 50.4 ±0 % | 0.75× (0.75–0.75) | 1.11× (1.11–1.11) |
| WorkspaceScroll | 45.5 ±0 % | 34.2 ±0 % | 50.4 ±0 % | 0.75× (0.75–0.75) | 1.11× (1.11–1.11) |
| WorkspaceHover | 45.5 ±0 % | 34.2 ±0 % | 50.4 ±0 % | 0.75× (0.75–0.75) | 1.11× (1.11–1.11) |

## Where organza is worse or less than 10 % better, the worst first

- Shared GPU memory at rest, MB, against gpui, worse: 0.04× (0.04–0.04)
- Shared GPU memory at rest, MB, against gpui-fast, worse: 0.06× (0.06–0.06)
- Start to the first present, ms, against gpui-fast, worse: 0.31× (0.29–0.33)
- Start to the first present, ms, against gpui, worse: 0.42× (0.39–0.47)
- Private bytes 2.5 s into a scene, against gpui-fast, worse: Spinner 0.55× (0.54–0.55), RefreshTable 0.59× (0.59–0.60), ScrollList 0.64× (0.64–0.65), ScrollSidebar 0.69× (0.69–0.70), ScrollTable 0.73× (0.72–0.74), ScrollPage 0.75× (0.75–0.78), WorkspaceHover 0.82× (0.81–0.82), WorkspaceQuotes 0.83× (0.82–0.84)
- Private bytes at rest, MB, against gpui-fast, worse: 0.65× (0.64–0.65)
- Dedicated GPU memory 2.5 s into a scene, against gpui, worse: ScrollTable 0.65× (0.65–0.65), Spinner 0.65× (0.65–0.65), ScrollSidebar 0.65× (0.65–0.65), ScrollPage 0.65× (0.65–0.65), RefreshTable 0.65× (0.65–0.65), ScrollList 0.65× (0.65–0.65)
- Dedicated GPU memory at rest, MB, against gpui, worse: 0.65× (0.65–0.65)
- Working set at rest, MB, against gpui-fast, worse: 0.66× (0.65–0.66)
- Working set 2.5 s into a scene, against gpui-fast, worse: Spinner 0.67× (0.66–0.67), RefreshTable 0.71× (0.70–0.71), ScrollSidebar 0.73× (0.73–0.75), ScrollPage 0.75× (0.74–0.76), ScrollList 0.77× (0.76–0.77), ScrollTable 0.89× (0.88–0.89)
- Private bytes 2.5 s into a scene, against gpui, worse: ScrollPage 0.67× (0.67–0.68), Spinner 0.68× (0.67–0.68), ScrollSidebar 0.68× (0.68–0.69), ScrollTable 0.71× (0.70–0.71), WorkspaceScroll 0.71× (0.70–0.71), RefreshTable 0.71× (0.71–0.72), WorkspaceQuotes 0.72× (0.71–0.72), ScrollList 0.72× (0.72–0.73), WorkspaceHover 0.73× (0.71–0.73)
- Working set at rest, MB, against gpui, worse: 0.68× (0.67–0.68)
- Working set 2.5 s into a scene, against gpui, worse: ScrollTable 0.68× (0.67–0.68), RefreshTable 0.68× (0.67–0.68), Spinner 0.69× (0.69–0.69), ScrollPage 0.69× (0.69–0.69), ScrollList 0.70× (0.69–0.70), ScrollSidebar 0.70× (0.69–0.70), WorkspaceScroll 0.81× (0.81–0.82), WorkspaceQuotes 0.83× (0.83–0.83), WorkspaceHover 0.83× (0.82–0.85)
- Dedicated GPU memory at rest, MB, against gpui-fast, worse: 0.75× (0.75–0.75)
- Dedicated GPU memory 2.5 s into a scene, against gpui-fast, worse: Spinner 0.75× (0.75–0.75), ScrollTable 0.75× (0.75–0.75), RefreshTable 0.75× (0.75–0.75), ScrollList 0.75× (0.75–0.75), WorkspaceHover 0.75× (0.75–0.75), WorkspaceQuotes 0.75× (0.75–0.75), WorkspaceScroll 0.75× (0.75–0.75)
- Peak private bytes over the nine scenes, MB, against gpui, worse: 0.80× (0.79–0.80)
- Private bytes at rest, MB, against gpui, worse: 0.80× (0.80–0.81)
- Peak working set over the nine scenes, MB, against gpui, worse: 0.81× (0.80–0.81)
- GPU time per frame, all engines, against gpui-fast, equal within the noise: Spinner 0.87× (0.72–1.16), ScrollSidebar 0.91× (0.78–1.08), ScrollPage 0.99× (0.78–1.01)
- GPU work per frame, time × clock, against gpui-fast, equal within the noise: Spinner 0.88× (0.77–1.09), ScrollSidebar 0.95× (0.82–1.07), ScrollPage 0.97× (0.85–1.01)
- GPU time per frame, all engines, against gpui, equal within the noise: ScrollTable 0.96× (0.87–1.36), ScrollList 1.07× (0.98–1.45)
- Private bytes 2.5 s into a scene, against gpui-fast, better, by little: WorkspaceScroll 1.04× (1.02–1.05)
- GPU work per frame, time × clock, against gpui, equal within the noise: ScrollTable 1.08× (0.96–1.28)
