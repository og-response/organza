# Windows, from outside the process: 2026-12-30

The two scenes left, Organza alone against its older self: a discrete GPU, a remote session that shows 32 frames a second, 8 rounds, 180 ticks a scene, 1 start. A cell is the median of the rounds and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the lowest and the highest.

In this session Windows counts two presents for each frame that a program draws, for all alike. The numbers per frame are per present, so a frame costs twice as much. The ratios hold as they are. Organza is 6c79934 and "before" is main at 7bfd57a. The tables were copied from the screen of the computer that was measured, so there is no runs.json.

## Start, rest, peak and size

|  | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| Start to the first frame shown, ms | 152 | 160 | 1.06× (1.06–1.06) |
| Private bytes at rest, MB | 58.1 | 57.8 | 1.00× (1.00–1.00) |
| Working set at rest, MB | 47.1 | 47.2 | 1.00× (1.00–1.00) |
| Dedicated GPU memory at rest, MB | 21.9 | 21.9 | 1.00× (1.00–1.00) |
| Shared GPU memory at rest, MB | 0.71 | 0.71 | 1.00× (1.00–1.00) |
| CPU time at rest, ms a second | 1.39 | 1.18 | 0.85× (0.85–0.85) |
| Frames at rest, a second | 4.04 | 4.04 | other rate |
| Program file, MB | 2.20 | 2.16 | 0.98× (0.98–0.98) |

## Frames a second: presents counted (frames the program says it drew)

| Scene | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| WorkspaceScroll | 64 (32) | 64 (32) | 1.00× |
| WorkspaceHover | 64 (32) | 65 (32) | 1.00× |

## CPU time per frame, the whole process, µs

| Scene | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| WorkspaceScroll | 330 ±14 % | 320 ±12 % | 0.96× (0.84–1.21) |
| WorkspaceHover | 276 ±17 % | 273 ±2 % | 0.98× (0.78–1.05) |

## CPU time per frame, the window's thread, µs

| Scene | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| WorkspaceScroll | 324 ±15 % | 314 ±12 % | 0.96× (0.84–1.21) |
| WorkspaceHover | 270 ±18 % | 268 ±2 % | 0.98× (0.77–1.04) |

## GPU time per frame, all engines, µs

| Scene | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| WorkspaceScroll | 128 ±18 % | 125 ±12 % | 0.96× (0.80–1.17) |
| WorkspaceHover | 128 ±17 % | 129 ±5 % | 1.02× (0.81–1.06) |

## Private bytes 2.5 s into a scene, MB

| Scene | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| WorkspaceScroll | 64.7 ±1 % | 64.7 ±1 % | 1.00× (0.98–1.02) |
| WorkspaceHover | 63.7 ±2 % | 63.3 ±2 % | 1.00× (0.97–1.03) |

## Working set 2.5 s into a scene, MB

| Scene | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| WorkspaceScroll | 52.8 ±0 % | 52.8 ±1 % | 1.00× (1.00–1.01) |
| WorkspaceHover | 52.2 ±0 % | 52.2 ±0 % | 1.00× (0.99–1.01) |

## Dedicated GPU memory 2.5 s into a scene, MB

| Scene | organza | before | before ÷ organza |
| --- | --- | --- | --- |
| WorkspaceScroll | 22.5 ±0 % | 22.5 ±0 % | 1.00× (1.00–1.00) |
| WorkspaceHover | 22.5 ±0 % | 22.5 ±0 % | 1.00× (1.00–1.00) |

## Where organza is worse or less than 10 % better, the worst first

Nowhere.
