# Benchmarks

Weft is measured against GPUI Fast (longbridge/gpui-fast, retained views on)
and upstream GPUI (Zed's) with the showcase benchmark of GPUI Fast,
`gpui_perf --auto`. `weft-perf --auto` rebuilds that showcase in Weft and
runs the same scenarios the same way. The numbers below come from
`bench/compare.sh`, which runs the three in turn, several rounds, on one
machine, and keeps every report in `bench/results/`.

## Results

RESULTS

## How the runs match

| | `gpui_perf --auto` | `weft-perf --auto` |
| --- | --- | --- |
| Window | 1280 × 820 logical px | same |
| Frame rate | 60 fps | 60 fps (`CAFrameRateRange`, also on a 120 Hz display) |
| Warm-up, measured frames | 30, 240 per scenario | same |
| CPU per frame | main thread `CLOCK_THREAD_CPUTIME_ID` between two frames drawn | same |
| Instructions | `thread_selfcounts` between two frames drawn | same |
| Process CPU, P-core share | `proc_pid_rusage` v6 | same |
| Memory | `phys_footprint` at the end | same |
| Clock | a helper process spins at user-interactive QoS | same |
| Scrolling | 32 px a frame, a wheel event at the centre of the target, back at either end | same |
| Timers | status bar 500 ms, unread count 2 s, table refresh 33 ms, spinner 800 ms | same |
| Content | 245 sidebar pages, 24 component sections, 5,000 table rows of 8 columns, 5,000 messages | same text, sizes and colours |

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
