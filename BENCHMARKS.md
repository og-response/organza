# Benchmarks

Weft is measured against GPUI Fast (longbridge/gpui-fast, retained views on)
and upstream GPUI (Zed's) with the showcase benchmark of GPUI Fast,
`gpui_perf --auto`. `weft-perf --auto` rebuilds that showcase in Weft and
runs the same scenarios the same way. The numbers below come from
`bench/compare.sh`, which runs the three in turn, several rounds, on one
machine, and keeps every report in `bench/results/`.

## Results

Measured on 2 December 2026 on an Apple silicon Mac, one display at 240 Hz (scale 1), on power. Three rounds of each framework in turn; each cell is the median of the three. Raw reports: [`bench/results/2026-12-02-1253/`](bench/results/2026-12-02-1253/).

### Main-thread CPU per frame, median (p50) and p95, in ms

| Scenario | Weft | GPUI Fast | GPUI | GPUI Fast ÷ Weft | GPUI ÷ Weft |
| --- | --- | --- | --- | --- | --- |
| Spinner | 0.04 / 0.07 | 0.43 / 0.65 | 3.14 / 3.53 | 10.8× / 9.3× | 78× / 50× |
| ScrollSidebar | 0.03 / 0.05 | 0.36 / 0.51 | 3.17 / 3.38 | 12.0× / 10.2× | 106× / 68× |
| ScrollPage | 0.03 / 0.06 | 0.17 / 0.24 | 3.18 / 3.42 | 5.7× / 4.0× | 106× / 57× |
| ScrollTable | 0.08 / 0.12 | 0.37 / 0.48 | 1.93 / 2.13 | 4.6× / 4.0× | 24× / 18× |
| RefreshTable | 0.02 / 0.14 | 0.04 / 0.42 | 0.03 / 2.21 | 2.0× / 3.0× | 2× / 16× |
| ScrollList | 0.06 / 0.12 | 0.25 / 0.38 | 1.50 / 1.66 | 4.2× / 3.2× | 25× / 14× |

### Main-thread instructions per frame (p50, millions) and whole-process CPU

| Scenario | Weft | GPUI Fast | GPUI | Process CPU: Weft / GPUI Fast / GPUI |
| --- | --- | --- | --- | --- |
| Spinner | 0.3M | 7.5M | 76.7M | 5% / 14% / 79% |
| ScrollSidebar | 0.3M | 5.8M | 78.4M | 4% / 14% / 80% |
| ScrollPage | 0.3M | 2.4M | 78.4M | 4% / 8% / 79% |
| ScrollTable | 1.1M | 5.7M | 44.6M | 5% / 13% / 41% |
| RefreshTable | 0.1M | 0.3M | 0.3M | 1% / 5% / 10% |
| ScrollList | 0.4M | 3.3M | 34.9M | 5% / 10% / 40% |

### Frames drawn a second and memory footprint

| Scenario | fps: Weft / GPUI Fast / GPUI | Memory: Weft / GPUI Fast / GPUI |
| --- | --- | --- |
| Spinner | 236 / 237 / 234 | 198 / 199 / 201 MB |
| ScrollSidebar | 238 / 240 / 239 | 198 / 225 / 202 MB |
| ScrollPage | 226 / 227 / 238 | 198 / 247 / 202 MB |
| ScrollTable | 201 / 239 / 196 | 199 / 235 / 203 MB |
| RefreshTable | 32 / 29 / 27 | 199 / 233 / 203 MB |
| ScrollList | 217 / 228 / 240 | 201 / 240 / 206 MB |

### What the numbers say

- **Main-thread CPU per frame** is 4–12× lower than GPUI Fast's and 14–106×
  lower than upstream GPUI's in every scenario that draws every frame. The
  instructions, which do not depend on the clock or the core, show the same
  order: 5–25× fewer than GPUI Fast.
- **RefreshTable** draws about 30 frames a second while the display ticks
  240 times, so its p50 is a tick that draws nothing in all three. Its p95,
  the frames that draw, is 3× lower than GPUI Fast's.
- **Process CPU** counts render threads too. Weft has no render thread: it encodes on the
  main thread and the GPU does the rest.
- **fps** is noise at 240 Hz on this machine, which was in use while it ran:
  every framework loses frames in a random round (GPUI Fast 197 in one
  ScrollList round, Weft 186 in one ScrollPage run). Alone and in turn, four
  runs each, ScrollTable drew 236–240 fps in Weft and 227–240 in GPUI Fast.
- **Memory** is the window's floor in all three; see below.

## How the runs match

| | `gpui_perf --auto` | `weft-perf --auto` |
| --- | --- | --- |
| Window | 1280 × 820 logical px | same |
| Frame rate | the display's, no cap | the display's, no cap (`--fps N` caps it) |
| Stepping | `on_next_frame`: a step every display tick, drawn or not | `Ui::request_tick`: the same |
| Warm-up, measured frames | 30, 240 per scenario | same |
| CPU per frame | main thread `CLOCK_THREAD_CPUTIME_ID` between two steps | same |
| Instructions | `thread_selfcounts` between two steps | same |
| fps | frames drawn, not ticks | same |
| Process CPU, P-core share | `proc_pid_rusage` v6 | same |
| Memory | `phys_footprint` at the end | same |
| Clock | a helper process spins at user-interactive QoS | same |
| Scrolling | 32 px a frame, a wheel event at the centre of the target, back at either end | same |
| Timers | status bar 500 ms, unread count 2 s, table refresh 33 ms, spinner 800 ms | same |
| Content | 245 sidebar pages, 24 component sections, 5,000 table rows of 8 columns, 5,000 messages | same text, sizes and colours |
| Table cells | `overflow_hidden`, `whitespace_nowrap` | same |

## Known differences

- **Tooltips** are not built in Weft's showcase. No scenario shows one.
- **Retention toggle.** GPUI Fast can turn its retained views off
  (`--retention off`). Weft has no such switch: the tree is always retained.
- **Workspace scenarios** (WorkspaceQuotes, WorkspaceScroll, WorkspaceHover)
  are not built in Weft yet, so their rows show "-".
- **Memory floor.** An empty Weft window that draws frames already has a
  180 MB footprint, 145 MB of it the system's graphics memory for the window
  and its drawables. GPUI's footprint has the same floor, so memory differs
  by tens of MB at most in these scenes and is not a claim.

## Run it yourself

```sh
CARGO_TARGET_DIR=/tmp/target-weft cargo build --release -p weft-perf
# gpui_perf from https://github.com/longbridge/gpui-fast (measured at f0a91cf),
# built twice: as is (GPUI Fast), and with `--no-default-features --features
# upstream` (Zed's GPUI, the gpui-pre snapshot of zed a36d4850).
WEFT=/tmp/target-weft/release/weft-perf \
GPUI_FAST=path/to/gpui_perf_fast \
GPUI_UPSTREAM=path/to/gpui_perf_upstream \
ROUNDS=3 bench/compare.sh
```

Each run opens a window and must be able to draw on screen. On macOS, a
binary started from a terminal can open windows; if it cannot, put it in an
app bundle. Leave the machine idle and on power while it runs.
