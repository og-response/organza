# Windows, from outside the process: 2026-12-22

the integrated GPU of the same PC, whose display hangs on the discrete one; 3 rounds, 660 ticks a scene, 4 starts. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

## Start, rest, peak and size

|  | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Start to the first present, ms | 901 ±11 % | 263 ±6 % | 340 ±7 % | 0.29× (0.26–0.30) | 0.38× (0.31–0.42) |
| Private bytes at rest, MB | 195 ±0 % | 134 ±0 % | 158 ±0 % | 0.69× (0.69–0.69) | 0.81× (0.81–0.81) |
| Working set at rest, MB | 187 ±0 % | 93.5 ±0 % | 96.7 ±1 % | 0.50× (0.50–0.50) | 0.52× (0.51–0.52) |
| Dedicated GPU memory at rest, MB | 32.9 ±0 % | 56.6 ±0 % | 51.6 ±0 % | 1.72× (1.72–1.72) | 1.57× (1.57–1.57) |
| Shared GPU memory at rest, MB | 87.1 ±0 % | 28.3 ±0 % | 28.3 ±0 % | 0.32× (0.32–0.32) | 0.32× (0.32–0.32) |
| CPU time at rest, ms a second | 768 ±29 % | 8.26 ±1 % | 30.8 ±3 % | 0.01× (0.01–0.02) | 0.04× (0.03–0.06) |
| Frames at rest, a second | 2.01 ±0 % | 2.50 ±0 % | 2.26 ±11 % | other rate | other rate |
| Program file, MB | 8.44 | 21.8 | 10.1 | 2.59× (2.59–2.59) | 1.19× (1.19–1.19) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 240 (240) | 240 (240) | 153 (154) | 1.00× | 0.64× |
| ScrollSidebar | 240 (240) | 240 (240) | 153 (154) | 1.00× | 0.64× |
| ScrollPage | 240 (240) | 240 (240) | 154 (154) | 1.00× | 0.64× |
| ScrollTable | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× |
| RefreshTable | 31 (31) | 23 (23) | 23 (23) | 0.73× | 0.74× |
| ScrollList | 240 (240) | 240 (240) | 240 (240) | 1.00× | 1.00× |
| WorkspaceQuotes | 63 (63) | 63 (63) | 63 (63) | 1.00× | 1.00× |
| WorkspaceScroll | 240 (240) | 240 (240) | 149 (149) | 1.00× | 0.62× |
| WorkspaceHover | 213 (214) | 240 (228) | 158 (148) | 1.12× | 0.74× |

## CPU time per frame, the whole process, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 2144 ±3 % | 1205 ±1 % | 6617 ±1 % | 0.56× (0.54–0.56) | other rate |
| ScrollSidebar | 2131 ±2 % | 1110 ±1 % | 6695 ±1 % | 0.52× (0.51–0.52) | other rate |
| ScrollPage | 2124 ±4 % | 762 ±9 % | 6669 ±1 % | 0.36× (0.36–0.40) | other rate |
| ScrollTable | 2064 ±1 % | 1221 ±0 % | 3598 ±0 % | 0.59× (0.59–0.60) | 1.73× (1.73–1.75) |
| RefreshTable | 31966 ±0 % | 2112 ±3 % | 4536 ±1 % | other rate | other rate |
| ScrollList | 2301 ±1 % | 826 ±1 % | 2979 ±1 % | 0.36× (0.36–0.36) | 1.30× (1.29–1.31) |
| WorkspaceQuotes | 15736 ±1 % | 3489 ±1 % | 8528 ±0 % | 0.22× (0.22–0.22) | 0.54× (0.54–0.55) |
| WorkspaceScroll | 1789 ±0 % | 2675 ±1 % | 6941 ±1 % | 1.49× (1.49–1.51) | other rate |
| WorkspaceHover | 2429 ±2 % | 2141 ±1 % | 6449 ±3 % | other rate | other rate |

## CPU time per frame, the window's thread, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 1178 ±0 % | 900 ±1 % | 6307 ±1 % | 0.76× (0.75–0.78) | other rate |
| ScrollSidebar | 1167 ±0 % | 789 ±1 % | 6389 ±1 % | 0.68× (0.67–0.68) | other rate |
| ScrollPage | 1167 ±2 % | 425 ±16 % | 6365 ±1 % | 0.36× (0.36–0.49) | other rate |
| ScrollTable | 1131 ±1 % | 887 ±1 % | 3313 ±0 % | 0.79× (0.77–0.79) | 2.91× (2.89–2.95) |
| RefreshTable | 1825 ±3 % | 1424 ±3 % | 3929 ±2 % | other rate | other rate |
| ScrollList | 1339 ±1 % | 504 ±1 % | 2709 ±1 % | 0.38× (0.37–0.38) | 2.04× (2.02–2.04) |
| WorkspaceQuotes | 1645 ±2 % | 2986 ±1 % | 7995 ±0 % | 1.84× (1.78–1.84) | 4.86× (4.76–4.93) |
| WorkspaceScroll | 860 ±1 % | 2311 ±0 % | 6511 ±1 % | 2.67× (2.67–2.74) | other rate |
| WorkspaceHover | 1133 ±1 % | 1785 ±1 % | 6031 ±2 % | other rate | other rate |

## GPU time per frame, all engines, µs

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 1844 ±1 % | 1800 ±1 % | 2221 ±2 % | 0.98× (0.98–0.99) | other rate |
| ScrollSidebar | 1846 ±1 % | 1850 ±3 % | 2162 ±3 % | 1.00× (0.95–1.00) | other rate |
| ScrollPage | 1836 ±1 % | 1810 ±2 % | 2204 ±0 % | 0.98× (0.98–1.02) | other rate |
| ScrollTable | 1946 ±1 % | 1865 ±1 % | 1827 ±1 % | 0.96× (0.95–0.97) | 0.93× (0.93–0.94) |
| RefreshTable | 2699 ±1 % | 2534 ±4 % | 2525 ±4 % | other rate | other rate |
| ScrollList | 1831 ±2 % | 1762 ±2 % | 1760 ±1 % | 0.96× (0.93–1.00) | 0.95× (0.93–0.97) |
| WorkspaceQuotes | 2498 ±2 % | 2436 ±4 % | 4081 ±0 % | 0.98× (0.97–1.01) | 1.62× (1.59–1.65) |
| WorkspaceScroll | 2014 ±2 % | 1821 ±1 % | 3666 ±0 % | 0.91× (0.89–0.92) | other rate |
| WorkspaceHover | 1931 ±3 % | 1854 ±2 % | 3627 ±1 % | other rate | other rate |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 256 ±1 % | 135 ±0 % | 159 ±0 % | 0.52× (0.52–0.53) | 0.62× (0.61–0.62) |
| ScrollSidebar | 260 ±1 % | 162 ±2 % | 159 ±0 % | 0.63× (0.62–0.65) | 0.61× (0.61–0.61) |
| ScrollPage | 258 ±1 % | 173 ±0 % | 159 ±0 % | 0.67× (0.67–0.68) | 0.61× (0.61–0.62) |
| ScrollTable | 253 ±0 % | 161 ±0 % | 158 ±0 % | 0.64× (0.63–0.64) | 0.63× (0.62–0.63) |
| RefreshTable | 252 ±1 % | 139 ±0 % | 158 ±0 % | 0.55× (0.55–0.55) | 0.63× (0.62–0.63) |
| ScrollList | 250 ±1 % | 144 ±0 % | 159 ±0 % | 0.57× (0.57–0.58) | 0.63× (0.63–0.64) |
| WorkspaceQuotes | 280 ±1 % | 192 ±2 % | 176 ±2 % | 0.69× (0.68–0.71) | 0.63× (0.63–0.65) |
| WorkspaceScroll | 279 ±1 % | 230 ±0 % | 176 ±0 % | 0.83× (0.81–0.84) | 0.63× (0.63–0.64) |
| WorkspaceHover | 281 ±1 % | 192 ±1 % | 178 ±0 % | 0.68× (0.68–0.69) | 0.63× (0.63–0.64) |

## Working set 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 189 ±0 % | 94.4 ±0 % | 97.1 ±0 % | 0.50× (0.50–0.50) | 0.51× (0.51–0.51) |
| ScrollSidebar | 189 ±0 % | 99.7 ±6 % | 97.1 ±0 % | 0.53× (0.53–0.59) | 0.51× (0.51–0.52) |
| ScrollPage | 189 ±0 % | 100.0 ±0 % | 97.0 ±1 % | 0.53× (0.53–0.53) | 0.51× (0.51–0.51) |
| ScrollTable | 184 ±0 % | 118 ±0 % | 97.1 ±0 % | 0.64× (0.64–0.64) | 0.53× (0.53–0.53) |
| RefreshTable | 181 ±1 % | 97.3 ±0 % | 96.0 ±0 % | 0.54× (0.53–0.54) | 0.53× (0.53–0.53) |
| ScrollList | 181 ±0 % | 104 ±0 % | 97.7 ±0 % | 0.57× (0.57–0.57) | 0.54× (0.54–0.54) |
| WorkspaceQuotes | 209 ±0 % | 148 ±5 % | 111 ±6 % | 0.71× (0.70–0.77) | 0.53× (0.53–0.59) |
| WorkspaceScroll | 210 ±0 % | 179 ±0 % | 111 ±0 % | 0.85× (0.85–0.85) | 0.53× (0.53–0.53) |
| WorkspaceHover | 209 ±0 % | 147 ±0 % | 111 ±0 % | 0.70× (0.70–0.71) | 0.53× (0.53–0.53) |

## Dedicated GPU memory 2.5 s into a scene, MB

| Scene | organza | gpui-fast | gpui | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 32.9 ±0 % | 56.6 ±0 % | 51.6 ±0 % | 1.72× (1.72–1.72) | 1.56× (1.56–1.56) |
| ScrollSidebar | 32.9 ±0 % | 78.0 ±6 % | 52.0 ±0 % | 2.37× (2.07–2.37) | 1.58× (1.58–1.58) |
| ScrollPage | 32.9 ±0 % | 88.2 ±0 % | 51.6 ±0 % | 2.68× (2.68–2.68) | 1.56× (1.56–1.56) |
| ScrollTable | 32.9 ±0 % | 58.1 ±0 % | 51.5 ±0 % | 1.76× (1.76–1.78) | 1.56× (1.56–1.56) |
| RefreshTable | 32.9 ±0 % | 58.1 ±0 % | 51.5 ±0 % | 1.76× (1.76–1.76) | 1.56× (1.56–1.56) |
| ScrollList | 32.9 ±0 % | 56.5 ±0 % | 51.5 ±0 % | 1.72× (1.72–1.72) | 1.56× (1.56–1.56) |
| WorkspaceQuotes | 32.9 ±0 % | 60.4 ±0 % | 78.3 ±0 % | 1.83× (1.83–1.83) | 2.38× (2.38–2.38) |
| WorkspaceScroll | 32.9 ±0 % | 60.4 ±1 % | 78.3 ±0 % | 1.83× (1.83–1.88) | 2.38× (2.38–2.38) |
| WorkspaceHover | 32.9 ±0 % | 62.1 ±0 % | 79.9 ±0 % | 1.88× (1.88–1.88) | 2.43× (2.43–2.43) |

## Where organza is worse or less than 10 % better, the worst first

- CPU time at rest, ms a second, against gpui-fast, worse: 0.01× (0.01–0.02)
- CPU time at rest, ms a second, against gpui, worse: 0.04× (0.03–0.06)
- CPU time per frame, the whole process, against gpui-fast, worse: WorkspaceQuotes 0.22× (0.22–0.22), ScrollPage 0.36× (0.36–0.40), ScrollList 0.36× (0.36–0.36), ScrollSidebar 0.52× (0.51–0.52), Spinner 0.56× (0.54–0.56), ScrollTable 0.59× (0.59–0.60)
- Start to the first present, ms, against gpui-fast, worse: 0.29× (0.26–0.30)
- Shared GPU memory at rest, MB, against gpui-fast, worse: 0.32× (0.32–0.32)
- Shared GPU memory at rest, MB, against gpui, worse: 0.32× (0.32–0.32)
- CPU time per frame, the window's thread, against gpui-fast, worse: ScrollPage 0.36× (0.36–0.49), ScrollList 0.38× (0.37–0.38), ScrollSidebar 0.68× (0.67–0.68), Spinner 0.76× (0.75–0.78), ScrollTable 0.79× (0.77–0.79)
- Start to the first present, ms, against gpui, worse: 0.38× (0.31–0.42)
- Working set 2.5 s into a scene, against gpui-fast, worse: Spinner 0.50× (0.50–0.50), ScrollSidebar 0.53× (0.53–0.59), ScrollPage 0.53× (0.53–0.53), RefreshTable 0.54× (0.53–0.54), ScrollList 0.57× (0.57–0.57), ScrollTable 0.64× (0.64–0.64), WorkspaceHover 0.70× (0.70–0.71), WorkspaceQuotes 0.71× (0.70–0.77), WorkspaceScroll 0.85× (0.85–0.85)
- Working set at rest, MB, against gpui-fast, worse: 0.50× (0.50–0.50)
- Working set 2.5 s into a scene, against gpui, worse: ScrollPage 0.51× (0.51–0.51), Spinner 0.51× (0.51–0.51), ScrollSidebar 0.51× (0.51–0.52), WorkspaceScroll 0.53× (0.53–0.53), ScrollTable 0.53× (0.53–0.53), WorkspaceHover 0.53× (0.53–0.53), RefreshTable 0.53× (0.53–0.53), WorkspaceQuotes 0.53× (0.53–0.59), ScrollList 0.54× (0.54–0.54)
- Working set at rest, MB, against gpui, worse: 0.52× (0.51–0.52)
- Private bytes 2.5 s into a scene, against gpui-fast, worse: Spinner 0.52× (0.52–0.53), RefreshTable 0.55× (0.55–0.55), ScrollList 0.57× (0.57–0.58), ScrollSidebar 0.63× (0.62–0.65), ScrollTable 0.64× (0.63–0.64), ScrollPage 0.67× (0.67–0.68), WorkspaceHover 0.68× (0.68–0.69), WorkspaceQuotes 0.69× (0.68–0.71), WorkspaceScroll 0.83× (0.81–0.84)
- CPU time per frame, the whole process, against gpui, worse: WorkspaceQuotes 0.54× (0.54–0.55)
- Private bytes 2.5 s into a scene, against gpui, worse: ScrollSidebar 0.61× (0.61–0.61), ScrollPage 0.61× (0.61–0.62), Spinner 0.62× (0.61–0.62), ScrollTable 0.63× (0.62–0.63), RefreshTable 0.63× (0.62–0.63), WorkspaceScroll 0.63× (0.63–0.64), WorkspaceHover 0.63× (0.63–0.64), WorkspaceQuotes 0.63× (0.63–0.65), ScrollList 0.63× (0.63–0.64)
- Private bytes at rest, MB, against gpui-fast, worse: 0.69× (0.69–0.69)
- Private bytes at rest, MB, against gpui, worse: 0.81× (0.81–0.81)
- GPU time per frame, all engines, against gpui-fast, worse: WorkspaceScroll 0.91× (0.89–0.92), ScrollList 0.96× (0.93–1.00), ScrollTable 0.96× (0.95–0.97), Spinner 0.98× (0.98–0.99)
- GPU time per frame, all engines, against gpui, worse: ScrollTable 0.93× (0.93–0.94), ScrollList 0.95× (0.93–0.97)
- Frames a second, against gpui-fast, worse: WorkspaceHover 0.94× (0.94–0.94)
- GPU time per frame, all engines, against gpui-fast, equal within the noise: ScrollPage 0.98× (0.98–1.02), WorkspaceQuotes 0.98× (0.97–1.01), ScrollSidebar 1.00× (0.95–1.00)
