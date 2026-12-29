# Windows, from outside the process: 2026-12-22

WARP, the software adapter of Windows, on the same PC; 2 rounds, 780 ticks a scene, 4 starts. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

## Start, rest, peak and size

|  | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Start to the first frame shown, ms | 70.9 ±3 % | 985 ±1 % | 117 ±4 % | 181 ±3 % | 13.89× (13.64–14.12) | 1.63× (1.62–1.70) | 2.54× (2.50–2.59) |
| Private bytes at rest, MB | 16.6 ±3 % | 90.3 ±0 % | 51.1 ±1 % | 55.5 ±0 % | 5.45× (5.32–5.59) | 3.09× (2.99–3.18) | 3.35× (3.26–3.44) |
| Working set at rest, MB | 38.0 ±0 % | 94.0 ±0 % | 74.0 ±1 % | 58.1 ±1 % | 2.47× (2.46–2.48) | 1.95× (1.93–1.96) | 1.53× (1.52–1.54) |
| Dedicated GPU memory at rest, MB | 0.00 | 0.00 | 0.00 | 0.00 | - | - | - |
| Shared GPU memory at rest, MB | 0.00 | 28.4 ±0 % | 0.00 | 0.00 | - | - | - |
| CPU time at rest, ms a second | 2.65 ±6 % | 20.2 ±1 % | 19.8 ±1 % | 126 ±1 % | 7.64× (7.27–8.01) | 7.51× (7.17–7.84) | 47.55× (44.62–50.49) |
| Frames at rest, a second | 2.01 ±0 % | 2.01 ±0 % | 2.51 ±0 % | 2.01 ±0 % | other rate | other rate | other rate |
| Program file, MB | 2.05 | 8.44 | 21.8 | 10.1 | 4.11× (4.11–4.11) | 10.63× (10.63–10.63) | 4.91× (4.91–4.91) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 240 (240) | 238 (239) | 240 (240) | 113 (112) | 0.99× | 1.00× | 0.47× |
| ScrollSidebar | 240 (240) | 34 (34) | 240 (240) | 111 (110) | 0.14× | 1.00× | 0.46× |
| ScrollPage | 240 (240) | 123 (124) | 240 (240) | 113 (111) | 0.51× | 1.00× | 0.47× |
| ScrollTable | 240 (240) | 76 (76) | 240 (240) | 96 (96) | 0.32× | 1.00× | 0.40× |
| RefreshTable | 32 (32) | 31 (31) | 22 (23) | 23 (22) | 0.98× | 0.70× | 0.71× |
| ScrollList | 240 (240) | 79 (78) | 239 (240) | 122 (118) | 0.33× | 1.00× | 0.51× |
| WorkspaceQuotes | 64 (64) | 32 (31) | 63 (63) | 43 (43) | 0.50× | 0.98× | 0.67× |
| WorkspaceScroll | 240 (240) | 30 (30) | 215 (216) | 53 (55) | 0.13× | 0.89× | 0.22× |
| WorkspaceHover | 240 (240) | 32 (32) | 211 (202) | 54 (52) | 0.13× | 0.88× | 0.23× |

## CPU time per frame, the whole process, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 210 ±1 % | 3051 ±0 % | 3342 ±0 % | 53070 ±0 % | 14.50× (14.36–14.65) | 15.89× (15.78–16.00) | other rate |
| ScrollSidebar | 6596 ±0 % | 71024 ±0 % | 6716 ±1 % | 53268 ±0 % | other rate | 1.02× (1.00–1.03) | other rate |
| ScrollPage | 6459 ±0 % | 44077 ±1 % | 9270 ±2 % | 52759 ±0 % | other rate | 1.44× (1.40–1.47) | other rate |
| ScrollTable | 8553 ±0 % | 78705 ±0 % | 15677 ±0 % | 62322 ±0 % | other rate | 1.83× (1.83–1.84) | other rate |
| RefreshTable | 2780 ±1 % | 12138 ±0 % | 15548 ±1 % | 63774 ±0 % | 4.37× (4.34–4.39) | other rate | other rate |
| ScrollList | 5588 ±0 % | 78205 ±0 % | 5697 ±1 % | 47743 ±0 % | other rate | 1.02× (1.02–1.02) | other rate |
| WorkspaceQuotes | 13389 ±0 % | 110834 ±1 % | 16905 ±0 % | 103729 ±0 % | other rate | 1.26× (1.26–1.27) | other rate |
| WorkspaceScroll | 5755 ±0 % | 130303 ±0 % | 14604 ±0 % | 101978 ±0 % | other rate | other rate | other rate |
| WorkspaceHover | 5201 ±1 % | 112612 ±1 % | 8726 ±0 % | 101221 ±0 % | other rate | other rate | other rate |

## CPU time per frame, the window's thread, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 134 ±1 % | 586 ±0 % | 1309 ±0 % | 6035 ±0 % | 4.39× (4.35–4.43) | 9.81× (9.72–9.90) | other rate |
| ScrollSidebar | 129 ±0 % | 802 ±3 % | 1014 ±1 % | 6074 ±0 % | other rate | 7.87× (7.85–7.89) | other rate |
| ScrollPage | 122 ±1 % | 265 ±0 % | 557 ±0 % | 6044 ±0 % | other rate | 4.57× (4.54–4.60) | other rate |
| ScrollTable | 341 ±1 % | 720 ±1 % | 1282 ±0 % | 3395 ±0 % | other rate | 3.76× (3.75–3.77) | other rate |
| RefreshTable | 764 ±0 % | 911 ±1 % | 2099 ±4 % | 3937 ±2 % | 1.19× (1.17–1.21) | other rate | other rate |
| ScrollList | 214 ±1 % | 427 ±0 % | 1480 ±0 % | 2798 ±0 % | other rate | 6.93× (6.89–6.96) | other rate |
| WorkspaceQuotes | 778 ±0 % | 1605 ±0 % | 5231 ±0 % | 9247 ±0 % | other rate | 6.72× (6.68–6.77) | other rate |
| WorkspaceScroll | 526 ±0 % | 1804 ±1 % | 3600 ±1 % | 7893 ±1 % | other rate | other rate | other rate |
| WorkspaceHover | 425 ±1 % | 1624 ±1 % | 3185 ±0 % | 7584 ±0 % | other rate | other rate | other rate |

## GPU time per frame, all engines, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 68.5 ±0 % | 2324 ±0 % | 459 ±1 % | 8818 ±0 % | 33.94× (33.73–34.15) | 6.70× (6.59–6.81) | other rate |
| ScrollSidebar | 1672 ±0 % | 29361 ±0 % | 1191 ±2 % | 8989 ±1 % | other rate | 0.71× (0.70–0.72) | other rate |
| ScrollPage | 1688 ±0 % | 8148 ±2 % | 1734 ±2 % | 8858 ±0 % | other rate | 1.03× (1.01–1.05) | other rate |
| ScrollTable | 1779 ±0 % | 13107 ±0 % | 2403 ±0 % | 10463 ±0 % | other rate | 1.35× (1.35–1.35) | other rate |
| RefreshTable | 452 ±1 % | 4498 ±1 % | 2437 ±10 % | 10069 ±2 % | 9.95× (9.79–10.11) | other rate | other rate |
| ScrollList | 1462 ±1 % | 12741 ±0 % | 986 ±4 % | 8196 ±0 % | other rate | 0.67× (0.66–0.69) | other rate |
| WorkspaceQuotes | 2320 ±0 % | 31477 ±1 % | 2591 ±0 % | 17248 ±0 % | other rate | 1.12× (1.11–1.12) | other rate |
| WorkspaceScroll | 1059 ±1 % | 33434 ±1 % | 2129 ±1 % | 18194 ±1 % | other rate | other rate | other rate |
| WorkspaceHover | 986 ±1 % | 31448 ±1 % | 1171 ±0 % | 18069 ±0 % | other rate | other rate | other rate |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 14.6 ±6 % | 88.5 ±0 % | 52.5 ±1 % | 58.6 ±0 % | 6.08× (5.71–6.44) | 3.60× (3.37–3.84) | 4.03× (3.78–4.27) |
| ScrollSidebar | 18.8 ±1 % | 91.9 ±0 % | 82.8 ±0 % | 59.6 ±1 % | 4.90× (4.85–4.96) | 4.41× (4.34–4.49) | 3.18× (3.16–3.20) |
| ScrollPage | 18.1 ±2 % | 91.1 ±1 % | 79.4 ±1 % | 58.1 ±0 % | 5.03× (4.98–5.07) | 4.39× (4.27–4.50) | 3.21× (3.15–3.26) |
| ScrollTable | 20.0 ±7 % | 89.8 ±0 % | 80.0 ±0 % | 57.1 ±0 % | 4.50× (4.22–4.78) | 4.01× (3.75–4.28) | 2.86× (2.68–3.05) |
| RefreshTable | 20.7 ±7 % | 85.7 ±1 % | 58.1 ±1 % | 56.2 ±0 % | 4.16× (3.83–4.49) | 2.82× (2.60–3.05) | 2.73× (2.54–2.92) |
| ScrollList | 21.8 ±1 % | 88.9 ±1 % | 69.1 ±2 % | 56.9 ±1 % | 4.07× (3.98–4.17) | 3.17× (3.07–3.27) | 2.61× (2.59–2.63) |
| WorkspaceQuotes | 31.2 ±2 % | 126 ±1 % | 119 ±1 % | 82.0 ±0 % | 4.05× (3.95–4.15) | 3.80× (3.71–3.89) | 2.63× (2.57–2.69) |
| WorkspaceScroll | 33.7 ±1 % | 126 ±0 % | 155 ±0 % | 83.1 ±0 % | 3.75× (3.74–3.75) | 4.59× (4.58–4.61) | 2.46× (2.45–2.48) |
| WorkspaceHover | 32.4 ±2 % | 126 ±0 % | 116 ±1 % | 83.9 ±0 % | 3.90× (3.84–3.96) | 3.57× (3.54–3.60) | 2.59× (2.54–2.65) |

## Working set 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 37.9 ±0 % | 93.3 ±0 % | 74.6 ±1 % | 60.8 ±0 % | 2.46× (2.45–2.47) | 1.97× (1.96–1.98) | 1.61× (1.60–1.61) |
| ScrollSidebar | 38.8 ±0 % | 95.2 ±0 % | 104 ±1 % | 61.4 ±0 % | 2.45× (2.45–2.46) | 2.67× (2.65–2.70) | 1.58× (1.58–1.59) |
| ScrollPage | 38.7 ±0 % | 92.8 ±0 % | 104 ±1 % | 60.1 ±1 % | 2.40× (2.39–2.41) | 2.69× (2.67–2.70) | 1.55× (1.54–1.57) |
| ScrollTable | 40.6 ±0 % | 98.8 ±1 % | 102 ±1 % | 60.4 ±0 % | 2.43× (2.43–2.44) | 2.52× (2.49–2.55) | 1.49× (1.48–1.50) |
| RefreshTable | 40.7 ±0 % | 95.3 ±0 % | 82.0 ±1 % | 59.1 ±0 % | 2.34× (2.33–2.35) | 2.02× (2.01–2.03) | 1.45× (1.45–1.46) |
| ScrollList | 40.1 ±0 % | 97.0 ±1 % | 91.7 ±1 % | 61.0 ±0 % | 2.42× (2.41–2.42) | 2.29× (2.26–2.31) | 1.52× (1.51–1.53) |
| WorkspaceQuotes | 49.0 ±1 % | 118 ±0 % | 145 ±1 % | 103 ±0 % | 2.41× (2.39–2.43) | 2.96× (2.92–3.01) | 2.11× (2.09–2.14) |
| WorkspaceScroll | 50.2 ±0 % | 119 ±0 % | 175 ±0 % | 105 ±0 % | 2.37× (2.36–2.38) | 3.49× (3.47–3.51) | 2.09× (2.08–2.09) |
| WorkspaceHover | 49.6 ±0 % | 117 ±0 % | 143 ±1 % | 105 ±0 % | 2.37× (2.35–2.38) | 2.88× (2.87–2.89) | 2.12× (2.12–2.12) |

## Where organza is worse or less than 10 % better, the worst first

- GPU time per frame, all engines, against gpui-fast, worse: ScrollList 0.67× (0.66–0.69), ScrollSidebar 0.71× (0.70–0.72)
- CPU time per frame, the whole process, against gpui-fast, better, by little: ScrollSidebar 1.02× (1.00–1.03), ScrollList 1.02× (1.02–1.02)
- GPU time per frame, all engines, against gpui-fast, better, by little: ScrollPage 1.03× (1.01–1.05)
