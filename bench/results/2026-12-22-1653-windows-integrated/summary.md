# Windows, from outside the process: 2026-12-22

the integrated GPU of the same PC, whose display hangs on the discrete one; 3 rounds, 780 ticks a scene, 4 starts. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

## Start, rest, peak and size

|  | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Start to the first frame shown, ms | 223 ±4 % | 913 ±2 % | 274 ±3 % | 362 ±6 % | 4.03× (3.88–4.18) | 1.23× (1.17–1.28) | 1.62× (1.58–1.65) |
| Private bytes at rest, MB | 110 ±0 % | 198 ±2 % | 134 ±0 % | 158 ±0 % | 1.81× (1.77–1.85) | 1.22× (1.22–1.23) | 1.44× (1.43–1.44) |
| Working set at rest, MB | 78.1 ±0 % | 187 ±0 % | 93.3 ±0 % | 96.0 ±0 % | 2.39× (2.39–2.40) | 1.19× (1.19–1.19) | 1.23× (1.23–1.23) |
| Dedicated GPU memory at rest, MB | 37.4 ±0 % | 32.9 ±0 % | 56.6 ±0 % | 51.6 ±0 % | 0.88× (0.88–0.88) | 1.51× (1.51–1.51) | 1.38× (1.38–1.38) |
| Shared GPU memory at rest, MB | 20.4 ±0 % | 87.1 ±0 % | 28.3 ±0 % | 28.3 ±0 % | 4.28× (4.26–4.29) | 1.39× (1.39–1.39) | 1.39× (1.39–1.39) |
| CPU time at rest, ms a second | 2.38 ±2 % | 999 ±0 % | 8.89 ±2 % | 29.1 ±2 % | 419.32× (410.08–428.56) | 3.73× (3.59–3.88) | 12.19× (12.10–12.28) |
| Frames at rest, a second | 2.01 ±0 % | 2.00 ±0 % | 2.51 ±0 % | 2.01 ±0 % | other rate | other rate | other rate |
| Program file, MB | 2.05 | 8.44 | 21.8 | 10.1 | 4.11× (4.11–4.11) | 10.63× (10.63–10.63) | 4.91× (4.91–4.91) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 240 (240) | 240 (240) | 240 (240) | 154 (154) | 1.00× | 1.00× | 0.64× |
| ScrollSidebar | 240 (240) | 240 (240) | 240 (240) | 154 (154) | 1.00× | 1.00× | 0.64× |
| ScrollPage | 240 (240) | 240 (240) | 240 (240) | 153 (153) | 1.00× | 1.00× | 0.64× |
| ScrollTable | 240 (240) | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× | 1.00× |
| RefreshTable | 32 (32) | 31 (31) | 23 (22) | 23 (22) | 0.97× | 0.72× | 0.73× |
| ScrollList | 240 (240) | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× | 1.00× |
| WorkspaceQuotes | 64 (64) | 63 (63) | 63 (63) | 63 (63) | 0.98× | 0.99× | 0.99× |
| WorkspaceScroll | 240 (240) | 240 (240) | 240 (240) | 151 (150) | 1.00× | 1.00× | 0.63× |
| WorkspaceHover | 240 (240) | 216 (214) | 240 (229) | 152 (146) | 0.90× | 1.00× | 0.63× |

## CPU time per frame, the whole process, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 340 ±1 % | 2128 ±1 % | 1211 ±1 % | 6655 ±0 % | 6.25× (6.25–6.26) | 3.56× (3.54–3.66) | other rate |
| ScrollSidebar | 347 ±1 % | 2130 ±1 % | 1107 ±2 % | 6669 ±0 % | 6.12× (6.11–6.24) | 3.18× (3.09–3.22) | other rate |
| ScrollPage | 343 ±0 % | 2110 ±1 % | 754 ±0 % | 6693 ±0 % | 6.15× (6.10–6.18) | 2.20× (2.20–2.21) | other rate |
| ScrollTable | 418 ±1 % | 2070 ±0 % | 1206 ±0 % | 3573 ±0 % | 4.95× (4.91–4.98) | 2.90× (2.87–2.90) | 8.57× (8.50–8.59) |
| RefreshTable | 679 ±17 % | 31678 ±1 % | 2092 ±1 % | 4502 ±1 % | 46.62× (37.97–53.59) | other rate | other rate |
| ScrollList | 381 ±1 % | 2281 ±10 % | 819 ±1 % | 2967 ±0 % | 5.99× (4.72–6.02) | 2.15× (2.10–2.18) | 7.79× (7.67–7.82) |
| WorkspaceQuotes | 801 ±7 % | 15744 ±0 % | 3499 ±0 % | 8498 ±0 % | 19.71× (17.98–20.97) | 4.37× (4.01–4.66) | 10.63× (9.76–11.32) |
| WorkspaceScroll | 535 ±0 % | 1779 ±1 % | 2672 ±0 % | 6851 ±1 % | 3.33× (3.26–3.34) | 4.98× (4.96–5.01) | other rate |
| WorkspaceHover | 436 ±0 % | 2419 ±1 % | 2146 ±2 % | 6690 ±1 % | other rate | 4.92× (4.90–5.06) | other rate |

## CPU time per frame, the window's thread, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 94.6 ±2 % | 1175 ±1 % | 907 ±2 % | 6348 ±1 % | 12.34× (12.34–12.86) | 9.59× (9.40–10.32) | other rate |
| ScrollSidebar | 106 ±1 % | 1184 ±0 % | 780 ±2 % | 6359 ±1 % | 11.16× (11.03–11.31) | 7.27× (7.07–7.41) | other rate |
| ScrollPage | 105 ±1 % | 1176 ±1 % | 422 ±1 % | 6385 ±0 % | 11.29× (11.18–11.30) | 4.06× (4.02–4.11) | other rate |
| ScrollTable | 165 ±1 % | 1147 ±1 % | 874 ±1 % | 3290 ±0 % | 6.96× (6.87–7.06) | 5.28× (5.25–5.35) | 19.94× (19.76–20.04) |
| RefreshTable | 294 ±19 % | 1892 ±17 % | 1401 ±1 % | 3910 ±1 % | 6.44× (3.48–7.45) | other rate | other rate |
| ScrollList | 135 ±1 % | 1340 ±17 % | 497 ±2 % | 2701 ±0 % | 9.90× (6.50–9.98) | 3.68× (3.58–3.75) | 19.96× (19.71–20.05) |
| WorkspaceQuotes | 463 ±7 % | 1647 ±0 % | 2997 ±0 % | 7965 ±0 % | 3.56× (3.31–3.79) | 6.47× (6.00–6.93) | 17.23× (15.98–18.40) |
| WorkspaceScroll | 267 ±0 % | 878 ±2 % | 2305 ±0 % | 6425 ±1 % | 3.29× (3.19–3.31) | 8.63× (8.60–8.66) | other rate |
| WorkspaceHover | 176 ±1 % | 1134 ±1 % | 1790 ±3 % | 6262 ±1 % | other rate | 10.18× (10.16–10.54) | other rate |

## GPU time per frame, all engines, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 1859 ±0 % | 1835 ±1 % | 1769 ±0 % | 2259 ±3 % | 0.99× (0.99–1.00) | 0.96× (0.95–0.96) | other rate |
| ScrollSidebar | 1833 ±1 % | 1836 ±1 % | 1768 ±0 % | 2189 ±3 % | 1.00× (0.99–1.01) | 0.96× (0.95–0.97) | other rate |
| ScrollPage | 1825 ±1 % | 1841 ±0 % | 1792 ±0 % | 2168 ±2 % | 1.01× (1.00–1.01) | 0.98× (0.97–0.99) | other rate |
| ScrollTable | 1822 ±0 % | 1944 ±0 % | 1871 ±0 % | 1821 ±1 % | 1.07× (1.05–1.07) | 1.03× (1.02–1.03) | 1.00× (1.00–1.00) |
| RefreshTable | 2335 ±4 % | 2608 ±2 % | 2580 ±3 % | 2485 ±3 % | 1.12× (1.09–1.14) | other rate | other rate |
| ScrollList | 1679 ±1 % | 1828 ±1 % | 1760 ±1 % | 1762 ±1 % | 1.09× (1.06–1.10) | 1.04× (1.03–1.06) | 1.05× (1.03–1.06) |
| WorkspaceQuotes | 2407 ±1 % | 2443 ±0 % | 2475 ±2 % | 4146 ±1 % | 1.02× (1.01–1.03) | 1.04× (1.00–1.04) | 1.74× (1.71–1.74) |
| WorkspaceScroll | 1774 ±0 % | 1956 ±1 % | 1809 ±2 % | 3663 ±0 % | 1.10× (1.08–1.12) | 1.02× (1.02–1.05) | other rate |
| WorkspaceHover | 1742 ±1 % | 1975 ±2 % | 1818 ±2 % | 3651 ±1 % | other rate | 1.05× (1.03–1.07) | other rate |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 109 ±0 % | 259 ±0 % | 135 ±0 % | 159 ±0 % | 2.37× (2.36–2.38) | 1.24× (1.23–1.24) | 1.45× (1.45–1.45) |
| ScrollSidebar | 109 ±0 % | 259 ±0 % | 162 ±1 % | 159 ±0 % | 2.37× (2.36–2.37) | 1.48× (1.47–1.48) | 1.45× (1.45–1.46) |
| ScrollPage | 108 ±1 % | 259 ±1 % | 173 ±0 % | 159 ±0 % | 2.40× (2.36–2.41) | 1.59× (1.58–1.59) | 1.46× (1.45–1.47) |
| ScrollTable | 110 ±0 % | 254 ±1 % | 160 ±0 % | 158 ±0 % | 2.32× (2.27–2.32) | 1.46× (1.46–1.47) | 1.44× (1.44–1.45) |
| RefreshTable | 110 ±0 % | 248 ±1 % | 139 ±0 % | 158 ±0 % | 2.26× (2.26–2.31) | 1.26× (1.26–1.27) | 1.44× (1.44–1.44) |
| ScrollList | 109 ±1 % | 252 ±0 % | 144 ±0 % | 159 ±0 % | 2.31× (2.29–2.32) | 1.32× (1.31–1.32) | 1.46× (1.45–1.46) |
| WorkspaceQuotes | 123 ±0 % | 281 ±1 % | 192 ±1 % | 176 ±0 % | 2.28× (2.28–2.30) | 1.56× (1.56–1.56) | 1.43× (1.43–1.44) |
| WorkspaceScroll | 120 ±0 % | 280 ±1 % | 230 ±1 % | 176 ±0 % | 2.32× (2.31–2.35) | 1.92× (1.91–1.92) | 1.47× (1.46–1.47) |
| WorkspaceHover | 120 ±0 % | 278 ±1 % | 193 ±0 % | 178 ±0 % | 2.33× (2.31–2.35) | 1.61× (1.60–1.62) | 1.48× (1.48–1.49) |

## Working set 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 78.2 ±0 % | 189 ±0 % | 94.3 ±0 % | 97.1 ±0 % | 2.42× (2.41–2.42) | 1.21× (1.20–1.21) | 1.24× (1.24–1.24) |
| ScrollSidebar | 78.5 ±0 % | 189 ±0 % | 99.6 ±1 % | 97.2 ±0 % | 2.41× (2.41–2.41) | 1.27× (1.26–1.27) | 1.24× (1.24–1.24) |
| ScrollPage | 78.2 ±0 % | 189 ±0 % | 100 ±0 % | 96.9 ±0 % | 2.42× (2.41–2.42) | 1.28× (1.28–1.29) | 1.24× (1.24–1.24) |
| ScrollTable | 81.9 ±0 % | 184 ±0 % | 117 ±0 % | 97.0 ±0 % | 2.24× (2.23–2.25) | 1.43× (1.43–1.44) | 1.18× (1.18–1.19) |
| RefreshTable | 79.0 ±0 % | 181 ±0 % | 97.0 ±0 % | 96.0 ±0 % | 2.30× (2.29–2.30) | 1.23× (1.23–1.23) | 1.22× (1.21–1.22) |
| ScrollList | 80.1 ±0 % | 181 ±0 % | 104 ±0 % | 97.7 ±0 % | 2.26× (2.25–2.27) | 1.30× (1.29–1.30) | 1.22× (1.22–1.22) |
| WorkspaceQuotes | 91.4 ±0 % | 210 ±0 % | 148 ±0 % | 110 ±0 % | 2.29× (2.29–2.30) | 1.62× (1.61–1.62) | 1.21× (1.21–1.21) |
| WorkspaceScroll | 89.2 ±0 % | 210 ±0 % | 178 ±0 % | 111 ±0 % | 2.36× (2.35–2.36) | 2.00× (1.99–2.00) | 1.24× (1.24–1.25) |
| WorkspaceHover | 88.4 ±0 % | 209 ±0 % | 147 ±0 % | 111 ±0 % | 2.36× (2.36–2.37) | 1.67× (1.66–1.67) | 1.25× (1.25–1.26) |

## Dedicated GPU memory 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 37.4 ±0 % | 32.9 ±0 % | 56.6 ±0 % | 51.6 ±0 % | 0.88× (0.88–0.88) | 1.51× (1.50–1.51) | 1.38× (1.37–1.38) |
| ScrollSidebar | 37.4 ±0 % | 32.9 ±0 % | 78.0 ±1 % | 52.0 ±0 % | 0.88× (0.88–0.88) | 2.07× (2.07–2.09) | 1.39× (1.38–1.39) |
| ScrollPage | 37.4 ±0 % | 32.9 ±0 % | 88.2 ±0 % | 51.6 ±0 % | 0.88× (0.88–0.88) | 2.36× (2.36–2.36) | 1.38× (1.38–1.38) |
| ScrollTable | 37.6 ±0 % | 32.9 ±0 % | 58.1 ±0 % | 51.5 ±0 % | 0.88× (0.88–0.88) | 1.54× (1.54–1.55) | 1.37× (1.37–1.38) |
| RefreshTable | 37.4 ±0 % | 32.9 ±0 % | 58.1 ±0 % | 51.5 ±0 % | 0.88× (0.88–0.88) | 1.55× (1.54–1.55) | 1.38× (1.37–1.38) |
| ScrollList | 37.4 ±0 % | 32.9 ±0 % | 56.7 ±0 % | 51.5 ±0 % | 0.88× (0.88–0.88) | 1.52× (1.51–1.52) | 1.38× (1.38–1.38) |
| WorkspaceQuotes | 39.4 ±0 % | 32.9 ±0 % | 60.4 ±0 % | 78.3 ±0 % | 0.84× (0.84–0.84) | 1.53× (1.53–1.53) | 1.99× (1.99–1.99) |
| WorkspaceScroll | 39.6 ±0 % | 32.9 ±0 % | 60.4 ±1 % | 78.3 ±0 % | 0.83× (0.83–0.83) | 1.52× (1.52–1.57) | 1.98× (1.98–1.98) |
| WorkspaceHover | 39.6 ±0 % | 32.9 ±0 % | 62.1 ±0 % | 79.9 ±0 % | 0.83× (0.83–0.83) | 1.57× (1.57–1.57) | 2.02× (2.02–2.02) |

## Where organza is worse or less than 10 % better, the worst first

- GPU time per frame, all engines, against gpui-fast, worse: Spinner 0.96× (0.95–0.96), ScrollSidebar 0.96× (0.95–0.97), ScrollPage 0.98× (0.97–0.99)
- GPU time per frame, all engines, against gpui, worse: ScrollTable 1.00× (1.00–1.00)
- GPU time per frame, all engines, against gpui-fast, better, by little: WorkspaceScroll 1.02× (1.02–1.05), ScrollTable 1.03× (1.02–1.03), ScrollList 1.04× (1.03–1.06), WorkspaceHover 1.05× (1.03–1.07)
- GPU time per frame, all engines, against gpui-fast, equal within the noise: WorkspaceQuotes 1.04× (1.00–1.04)
- GPU time per frame, all engines, against gpui, better, by little: ScrollList 1.05× (1.03–1.06)
