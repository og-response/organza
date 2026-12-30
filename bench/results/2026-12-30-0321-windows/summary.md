# Windows, from outside the process: 2026-12-30

The six scenes of 2026-12-30-0302-windows that something had disturbed or that were close, again: a discrete GPU, a remote session that shows 32 frames a second, 5 rounds, 180 ticks a scene, 1 start. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

In this session Windows counts two presents for each frame that a program draws, for all alike. The numbers per frame are per present, so a frame costs twice as much. The ratios hold as they are. Organza is 6c79934 and "before" is main at 7bfd57a; GPUI Fast is 0790213 and GPUI its build on gpui-pre 0.3.7. The tables were copied from the screen of the computer that was measured, so there is no runs.json.

## Start, rest, peak and size

|  | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Start to the first frame shown, ms | 147 | 161 | 194 | 231 | 1.10× (1.10–1.10) | 1.33× (1.33–1.33) | 1.58× (1.58–1.58) |
| Private bytes at rest, MB | 56.4 | 58.1 | 78.8 | 97.6 | 1.03× (1.03–1.03) | 1.40× (1.40–1.40) | 1.73× (1.73–1.73) |
| Working set at rest, MB | 47.1 | 47.1 | 61.5 | 62.8 | 1.00× (1.00–1.00) | 1.31× (1.31–1.31) | 1.33× (1.33–1.33) |
| Dedicated GPU memory at rest, MB | 21.9 | 21.9 | 34.0 | 29.6 | 1.00× (1.00–1.00) | 1.55× (1.55–1.55) | 1.35× (1.35–1.35) |
| Shared GPU memory at rest, MB | 0.71 | 0.71 | 1.41 | 1.29 | 1.00× (1.00–1.00) | 1.99× (1.99–1.99) | 1.82× (1.82–1.82) |
| CPU time at rest, ms a second | 1.30 | 1.23 | 7.88 | 27.7 | 0.94× (0.94–0.94) | 6.04× (6.04–6.04) | 21.28× (21.28–21.28) |
| Frames at rest, a second | 4.03 | 4.03 | 5.04 | 5.04 | other rate | other rate | other rate |
| Program file, MB | 2.20 | 2.16 | 21.8 | 10.0 | 0.98× (0.98–0.98) | 9.93× (9.93–9.93) | 4.57× (4.57–4.57) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ScrollSidebar | 64 (32) | 64 (32) | 64 (32) | 64 (32) | 1.00× | 0.99× | 1.00× |
| ScrollPage | 64 (32) | 65 (32) | 64 (32) | 64 (32) | 1.00× | 0.98× | 1.00× |
| ScrollTable | 64 (32) | 64 (32) | 64 (32) | 64 (32) | 1.00× | 1.00× | 1.00× |
| RefreshTable | 62 (30) | 60 (30) | 43 (22) | 43 (22) | 0.98× | 0.70× | 0.70× |
| ScrollList | 65 (32) | 64 (32) | 64 (32) | 64 (32) | 1.00× | 1.00× | 1.00× |
| WorkspaceQuotes | 64 (32) | 64 (32) | 63 (32) | 63 (32) | 1.00× | 0.98× | 0.98× |

## CPU time per frame, the whole process, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ScrollSidebar | 105 ±6 % | 106 ±4 % | 834 ±6 % | 3704 ±7 % | 1.01× (0.98–1.04) | 8.17× (7.00–8.39) | 35.34× (31.93–38.80) |
| ScrollPage | 102 ±7 % | 102 ±7 % | 522 ±3 % | 3816 ±5 % | 0.98× (0.86–1.14) | 5.10× (4.64–5.39) | 35.70× (32.66–41.32) |
| ScrollTable | 142 ±6 % | 134 ±4 % | 929 ±12 % | 2172 ±7 % | 0.94× (0.89–1.03) | 6.20× (5.14–6.98) | 16.06× (14.35–17.23) |
| RefreshTable | 112 ±2 % | 114 ±6 % | 826 ±2 % | 2180 ±13 % | 1.02× (0.97–1.08) | other rate | other rate |
| ScrollList | 125 ±6 % | 123 ±2 % | 552 ±17 % | 1851 ±9 % | 1.01× (0.96–1.06) | 4.58× (4.20–5.67) | 15.60× (14.45–17.73) |
| WorkspaceQuotes | 285 ±5 % | 280 ±11 % | 2363 ±13 % | 5175 ±1 % | 0.98× (0.88–1.20) | 8.34× (7.51–10.48) | 18.15× (17.18–19.27) |

## CPU time per frame, the window's thread, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ScrollSidebar | 99.1 ±7 % | 101 ±5 % | 666 ±7 % | 3571 ±7 % | 1.01× (0.97–1.04) | 6.95× (5.88–7.26) | 36.12× (32.33–39.70) |
| ScrollPage | 96.1 ±8 % | 96.0 ±7 % | 343 ±3 % | 3683 ±5 % | 0.98× (0.85–1.14) | 3.56× (3.21–3.86) | 36.53× (33.17–42.40) |
| ScrollTable | 137 ±6 % | 128 ±4 % | 754 ±13 % | 2054 ±7 % | 0.94× (0.88–1.03) | 5.25× (4.24–5.95) | 15.85× (14.09–17.00) |
| RefreshTable | 106 ±2 % | 108 ±6 % | 643 ±3 % | 2011 ±14 % | 1.02× (0.97–1.08) | other rate | other rate |
| ScrollList | 119 ±6 % | 117 ±2 % | 394 ±18 % | 1725 ±9 % | 1.01× (0.95–1.06) | 3.43× (3.15–4.36) | 15.32× (14.19–17.45) |
| WorkspaceQuotes | 279 ±5 % | 274 ±11 % | 2156 ±13 % | 4930 ±1 % | 0.98× (0.88–1.20) | 7.75× (6.97–9.89) | 17.67× (16.72–18.82) |

## GPU time per frame, all engines, µs

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ScrollSidebar | 96.4 ±9 % | 92.4 ±5 % | 98.3 ±3 % | 102 ±15 % | 1.01× (0.85–1.02) | 1.04× (0.87–1.11) | 1.04× (0.94–1.36) |
| ScrollPage | 91.6 ±8 % | 95.0 ±4 % | 106 ±1 % | 100 ±9 % | 1.00× (0.93–1.04) | 1.14× (1.01–1.17) | 1.09× (0.95–1.29) |
| ScrollTable | 102 ±8 % | 100 ±2 % | 131 ±11 % | 107 ±12 % | 1.01× (0.90–1.02) | 1.34× (1.14–1.54) | 1.06× (1.02–1.26) |
| RefreshTable | 91.9 ±2 % | 92.5 ±3 % | 128 ±2 % | 106 ±11 % | 1.01× (0.98–1.03) | other rate | other rate |
| ScrollList | 95.2 ±5 % | 97.5 ±3 % | 103 ±14 % | 104 ±9 % | 0.99× (0.93–1.05) | 1.08× (1.01–1.39) | 1.11× (1.05–1.17) |
| WorkspaceQuotes | 117 ±3 % | 117 ±10 % | 158 ±8 % | 238 ±2 % | 1.02× (0.94–1.12) | 1.38× (1.28–1.52) | 2.04× (1.93–2.11) |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ScrollSidebar | 57.3 ±2 % | 57.9 ±1 % | 85.7 ±0 % | 99.3 ±0 % | 1.02× (0.97–1.02) | 1.50× (1.47–1.51) | 1.74× (1.70–1.75) |
| ScrollPage | 56.6 ±1 % | 57.1 ±1 % | 107 ±0 % | 99.4 ±0 % | 1.00× (0.99–1.02) | 1.90× (1.87–1.90) | 1.76× (1.72–1.76) |
| ScrollTable | 57.9 ±1 % | 57.0 ±1 % | 91.6 ±1 % | 99.4 ±0 % | 0.98× (0.98–0.99) | 1.58× (1.57–1.60) | 1.72× (1.71–1.72) |
| RefreshTable | 57.9 ±2 % | 58.2 ±1 % | 82.7 ±1 % | 99.5 ±0 % | 1.01× (1.00–1.02) | 1.43× (1.41–1.46) | 1.72× (1.70–1.76) |
| ScrollList | 57.9 ±1 % | 56.9 ±1 % | 87.2 ±1 % | 99.8 ±0 % | 0.99× (0.97–1.00) | 1.51× (1.49–1.52) | 1.72× (1.72–1.74) |
| WorkspaceQuotes | 63.5 ±1 % | 64.4 ±1 % | 132 ±1 % | 118 ±1 % | 1.01× (0.99–1.01) | 2.08× (2.03–2.08) | 1.86× (1.82–1.88) |

## Working set 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ScrollSidebar | 47.2 ±0 % | 47.2 ±0 % | 64.7 ±0 % | 64.3 ±0 % | 1.00× (1.00–1.01) | 1.37× (1.37–1.38) | 1.36× (1.36–1.37) |
| ScrollPage | 47.1 ±0 % | 47.0 ±0 % | 69.1 ±1 % | 64.3 ±0 % | 1.00× (1.00–1.00) | 1.47× (1.46–1.48) | 1.37× (1.36–1.37) |
| ScrollTable | 47.2 ±0 % | 47.1 ±0 % | 74.5 ±1 % | 64.5 ±0 % | 1.00× (0.99–1.00) | 1.58× (1.56–1.59) | 1.37× (1.36–1.37) |
| RefreshTable | 47.4 ±0 % | 47.4 ±0 % | 66.5 ±0 % | 64.0 ±0 % | 1.00× (1.00–1.01) | 1.40× (1.40–1.41) | 1.35× (1.35–1.35) |
| ScrollList | 47.1 ±0 % | 47.0 ±0 % | 70.0 ±1 % | 65.0 ±0 % | 1.00× (1.00–1.00) | 1.49× (1.47–1.50) | 1.38× (1.37–1.38) |
| WorkspaceQuotes | 52.7 ±0 % | 52.5 ±0 % | 115 ±1 % | 83.2 ±1 % | 1.00× (0.99–1.00) | 2.19× (2.18–2.20) | 1.58× (1.58–1.60) |

## Dedicated GPU memory 2.5 s into a scene, MB

| Scene | organza | before | gpui-fast | gpui | before ÷ organza | gpui-fast ÷ organza | gpui ÷ organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| ScrollSidebar | 21.9 ±0 % | 21.9 ±0 % | 38.1 ±0 % | 29.6 ±0 % | 1.00× (1.00–1.00) | 1.74× (1.74–1.74) | 1.35× (1.35–1.35) |
| ScrollPage | 21.9 ±0 % | 21.9 ±0 % | 58.1 ±0 % | 29.6 ±0 % | 1.00× (1.00–1.00) | 2.65× (2.65–2.65) | 1.35× (1.35–1.35) |
| ScrollTable | 21.8 ±0 % | 21.8 ±0 % | 34.0 ±0 % | 29.6 ±0 % | 1.00× (1.00–1.00) | 1.56× (1.56–1.56) | 1.36× (1.36–1.36) |
| RefreshTable | 21.8 ±0 % | 21.8 ±0 % | 34.0 ±0 % | 29.6 ±0 % | 1.00× (1.00–1.00) | 1.56× (1.56–1.56) | 1.36× (1.36–1.36) |
| ScrollList | 22.1 ±0 % | 22.1 ±0 % | 34.0 ±0 % | 29.6 ±0 % | 1.00× (1.00–1.00) | 1.54× (1.54–1.54) | 1.34× (1.34–1.34) |
| WorkspaceQuotes | 22.5 ±0 % | 22.5 ±0 % | 34.1 ±0 % | 50.3 ±0 % | 1.00× (1.00–1.00) | 1.52× (1.52–1.52) | 2.24× (2.24–2.24) |

## Where organza is worse or less than 10 % better, the worst first

- GPU time per frame, all engines, against gpui-fast, equal within the noise: ScrollSidebar 1.04× (0.87–1.11)
- GPU time per frame, all engines, against gpui, equal within the noise: ScrollSidebar 1.04× (0.94–1.36), ScrollPage 1.09× (0.95–1.29)
- GPU time per frame, all engines, against gpui, better, by little: ScrollTable 1.06× (1.02–1.26)
- GPU time per frame, all engines, against gpui-fast, better, by little: ScrollList 1.08× (1.01–1.39)
