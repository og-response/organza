# Benchmarks

Organza is measured against GPUI Fast (longbridge/gpui-fast, retained views on)
and upstream GPUI (Zed's) with the showcase benchmark of GPUI Fast,
`gpui_perf --auto`. `organza-perf --auto` rebuilds that showcase in Organza and
runs the same scenarios the same way. The numbers below come from
`bench/compare.sh`, which runs the three in turn, several rounds, on one
machine, and `bench/results/` keeps a summary of each measurement. The report of every single run of
29 and 30 December is in the history, [at d3414a5](https://github.com/og-response/organza/tree/d3414a5/bench/results).

## Results

Measured on 2 December 2026 on the owner's Mac (Apple silicon),
one display at 60 Hz. Organza is tag v0.10.0 (ffbb968). Five rounds; each round runs the three
frameworks in a different order, with a 5 s pause between runs. Other programs
ran on the machine at the same time (load 15 at the start, 7 at the end); the
rotation spreads them over all three. Each cell is the median of the five.
Raw reports: [`bench/results/2026-12-02-2244/`](bench/results/2026-12-02-2244/).

### Main-thread CPU per frame, median (p50) and p95, in ms

| Scenario | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 0.09 / 0.16 | 0.64 / 0.87 | 3.57 / 3.94 | 7.1× / 5.4× | 40× / 25× |
| ScrollSidebar | 0.07 / 0.15 | 0.86 / 0.98 | 3.75 / 4.09 | 12× / 6.5× | 54× / 27× |
| ScrollPage | 0.15 / 0.23 | 0.36 / 0.97 | 3.78 / 4.09 | 2.4× / 4.2× | 25× / 18× |
| ScrollTable | 0.28 / 0.35 | 0.64 / 0.85 | 2.57 / 2.72 | 2.3× / 2.4× | 9.2× / 7.8× |
| RefreshTable | 0.18 / 0.28 | 0.33 / 0.85 | 2.40 / 2.83 | 1.8× / 3.0× | 13× / 10× |
| ScrollList | 0.16 / 0.30 | 0.37 / 0.67 | 1.87 / 2.19 | 2.3× / 2.2× | 12× / 7.3× |
| WorkspaceQuotes | 0.67 / 1.71 | 2.11 / 2.79 | 6.89 / 7.77 | 3.1× / 1.6× | 10× / 4.5× |
| WorkspaceScroll | 0.87 / 2.24 | 2.47 / 3.17 | 6.97 / 8.15 | 2.8× / 1.4× | 8.0× / 3.6× |
| WorkspaceHover | 0.41 / 1.93 | 2.04 / 2.94 | 6.75 / 8.04 | 5.0× / 1.5× | 16× / 4.2× |

### Main-thread instructions per frame (p50, millions) and whole-process CPU

| Scenario | Organza | GPUI Fast | GPUI | Process CPU: Organza / GPUI Fast / GPUI |
| --- | --- | --- | --- | --- |
| Spinner | 0.3M | 8.0M | 77.9M | 2% / 5% / 23% |
| ScrollSidebar | 0.5M | 9.2M | 78.4M | 1% / 7% / 24% |
| ScrollPage | 0.6M | 2.5M | 78.4M | 2% / 5% / 25% |
| ScrollTable | 1.3M | 5.8M | 44.6M | 3% / 5% / 17% |
| RefreshTable | 1.2M | 4.1M | 42.2M | 2% / 3% / 10% |
| ScrollList | 0.5M | 3.2M | 34.9M | 2% / 4% / 13% |
| WorkspaceQuotes | 6.4M | 29.7M | 147.9M | 5% / 14% / 37% |
| WorkspaceScroll | 2.6M | 30.8M | 150.5M | 8% / 16% / 39% |
| WorkspaceHover | 0.9M | 28.3M | 144.8M | 7% / 15% / 37% |

### Frames drawn a second and memory footprint

| Scenario | fps: Organza / GPUI Fast / GPUI | Memory: Organza / GPUI Fast / GPUI |
| --- | --- | --- |
| Spinner | 60 / 60 / 60 | 193 / 197 / 199 MB |
| ScrollSidebar | 60 / 60 / 60 | 194 / 210 / 199 MB |
| ScrollPage | 60 / 60 / 60 | 194 / 236 / 199 MB |
| ScrollTable | 60 / 60 / 60 | 195 / 231 / 201 MB |
| RefreshTable | 31 / 30 / 30 | 196 / 231 / 201 MB |
| ScrollList | 60 / 60 / 60 | 196 / 235 / 203 MB |
| WorkspaceQuotes | 52 / 60 / 59 | 204 / 286 / 228 MB |
| WorkspaceScroll | 59 / 60 / 60 | 215 / 317 / 231 MB |
| WorkspaceHover | 58 / 60 / 60 | 212 / 289 / 231 MB |

### What the numbers say

- **Better: main-thread CPU**, in all nine scenarios. At the median Organza takes
  1.8–12× less than GPUI Fast and 8–54× less than GPUI. At p95 it takes
  1.4–6.5× and 3.6–27× less. Instructions, which do not depend on the clock or
  the core, show the same order: 3.4–31× fewer than GPUI Fast and 23–260×
  fewer than GPUI.
- **Better: process CPU**, 1.5–7× less than GPUI Fast and 5–24× less than GPUI.
  Organza has no render thread: it encodes on the main thread and the GPU does
  the rest.
- **Equal: frames a second** in seven of the nine scenarios (within one frame).
- **Worse: frames a second in WorkspaceQuotes** (52 against 59–60) and
  WorkspaceHover (58 against 60). In WorkspaceQuotes the likely cause is the
  benchmark's quote timer: it started its next 16 ms only after the frame's
  work, so on a 60 Hz display (16.7 ms) it missed every second frame when that
  work took over 0.7 ms. A test that replays the timer shows it. The timer now
  counts from the time the tick was due; the scene has not been measured
  again. The cause in WorkspaceHover was not looked into.
- **Single rounds were lower still**: WorkspaceQuotes drew 33 fps in round 1
  and WorkspaceScroll 34 in round 3. GPUI and GPUI Fast had no such round.
- **The workspace ran on slow cores.** macOS kept Organza's main thread mostly on
  efficiency cores there (P-core share 47–61 % in WorkspaceQuotes, 0–7 % in the
  other two) and GPUI's and GPUI Fast's on performance cores (83–100 %). That
  raises Organza's CPU times in those three scenes; by how much is not known. The
  instructions are not affected.
- **Memory** is the window's floor in all three; see below. Organza takes 2–32 %
  less than GPUI Fast, and 3–11 % less than GPUI.

### Frame-time tail

Organza also prints the 99th percentile and the worst frame of each run. Over
all five rounds, the worst p99 is 0.30–0.44 ms in the six showcase scenarios
and 2.4–2.8 ms in the three workspace ones. The worst frame in 10,800 is
3.74 ms, under a quarter of a 60 Hz frame. `gpui_perf` does not print p99 or
the worst frame.

## Without a window

Measured on 3 December 2026 on the same machine with Organza 23b8c8f, GPUI Fast and
upstream GPUI (gpui-pre 0.3.7), each in a patched copy that runs the showcase
with no window, with CoreText, at scale 2. Instructions of one frame's CPU work
(timers, the scenario's event, layout, text, and the scene or instance buffers).
30 warm-up frames, 240 measured, median of five processes run in turn, which
differ by under 1 %. **Left out on all sides: GPU commands, atlas upload and
present.** The workspace frames come in two sizes, so the mean is given too:

| Scenario | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza, median / mean | GPUI ÷ Organza, median / mean |
| --- | --- | --- | --- | --- | --- |
| ScrollTable | 0.82M | 5.17M | 44.17M | 6.3× / 6.6× | 54× / 53× |
| RefreshTable | 0.94M | 5.45M | 45.55M | 5.8× / 6.0× | 48× / 46× |
| ScrollList | 0.08M | 2.64M | 34.38M | 32× / 18× | 421× / 189× |
| WorkspaceQuotes | 6.02M | 29.71M | 147.01M | 4.9× / 5.7× | 24× / 27× |
| WorkspaceScroll | 6.13M | 31.04M | 149.23M | 5.1× / 5.5× | 24× / 24× |
| WorkspaceHover | 5.70M | 29.71M | 146.01M | 5.2× / 6.1× | 26× / 28× |

Spinner, ScrollSidebar and ScrollPage are left out of the table: Organza's share is
8 to 21 thousand instructions there, so the ratio says little. What a user pays in
those scenes is mostly the part that is left out; use the table with windows.

- The GPUI Fast and GPUI numbers agree with the windowed ones within 6 %, where the
  workspace is busy. GPUI Fast's RefreshTable is 33 % higher than with a window.
- Organza's WorkspaceScroll and WorkspaceHover are higher than with a window (6.1M and
  5.7M against 2.6M and 0.9M). The reason was not found. The likely one is the old
  quote timer, which skipped frames there.
- Node counts were not compared between the frameworks.
- Memory without a window is not comparable with the table above: Organza's number
  includes a Metal device and the atlases, GPUI's includes neither.
- The patches to the other two frameworks are not in this repository.

## With the GPU, without a window

Measured on 3 December 2026 on the same machine (nobody logged in, load average about
1 at the start), Organza fae5efe and the same two others, each in a patched copy that draws
every frame with its real Metal renderer into one kept 2560 × 1640 texture. One frame in
flight; the wait for the GPU is left out of the CPU numbers. 30 warm-up frames, 240
measured, median of seven processes, the programs in rotating order. **Left out on all
sides: the window, the drawable and the compositor.**

Instructions per frame, whole process (they differ by at most 1 % between processes):

| Scenario | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 0.09M | 7.81M | 78.0M | 83.0× | 829× |
| ScrollSidebar | 0.11M | 8.96M | 78.5M | 82.4× | 721× |
| ScrollPage | 0.10M | 2.20M | 78.2M | 21.1× | 750× |
| ScrollTable | 1.01M | 5.37M | 44.4M | 5.3× | 44× |
| RefreshTable | 1.11M | 5.65M | 45.7M | 5.1× | 41× |
| ScrollList | 0.20M | 2.83M | 34.6M | 14.4× | 176× |
| WorkspaceQuotes | 6.33M | 30.2M | 148.3M | 4.8× | 23× |
| WorkspaceScroll | 6.42M | 31.4M | 150.4M | 4.9× | 23× |
| WorkspaceHover | 6.00M | 30.1M | 147.2M | 5.0× | 25× |

GPU time per drawn frame in µs, median of the per-process medians, with the lowest and
the highest process in brackets:

| Scenario | Organza | GPUI Fast | GPUI |
| --- | --- | --- | --- |
| Spinner | 184 (183–184) | 46 (46–67) | 158 (157–175) |
| ScrollSidebar | 187 (186–187) | 47 (46–194) | 157 (156–401) |
| ScrollPage | 183 (183–185) | 60 (60–247) | 158 (155–397) |
| ScrollTable | 258 (258–350) | 73 (73–326) | 108 (108–494) |
| RefreshTable | 257 (256–288) | 72 (71–316) | 166 (107–487) |
| ScrollList | 156 (155–196) | 45 (45–47) | 86 (86–86) |
| WorkspaceQuotes | 249 (248–619) | 61 (61–62) | 1129 (1025–1590) |
| WorkspaceScroll | 249 (249–815) | 62 (61–261) | 1346 (1116–1630) |
| WorkspaceHover | 249 (248–809) | 61 (61–260) | 1150 (1117–1615) |

- **Worse: GPU time against GPUI Fast in all nine scenarios**, 2.6–4.2 times on these
  medians, and against GPUI in six of nine; in the workspace Organza takes 4.5–5.4 times less
  than GPUI. The GPU changes its clock on its own: the same program's median jumps by up
  to 4 times between processes, so no GPU ratio here is exact. In another run of the
  same binaries on a busier machine GPUI Fast read 185–326 µs and Organza 177–560 µs.
  "Drawing less on the GPU" and "Less GPU time on Apple's GPU" below cut part of the gap.
  This was 3 December. The renderer has changed three times since: see
  [the comparison of 29 December](#against-gpui-fast-of-29-december).
- Organza writes 2–169 KiB a frame to instance buffers, GPUI Fast 76–543 and GPUI 116–651.
- Process memory at the end is 194–204 MiB for Organza, 194–276 for GPUI Fast and 195–239
  for GPUI. In Spinner GPUI Fast is 0.5 MiB lower; in the eight others Organza is lowest.
- GPUI Fast ran with retained views on. RefreshTable drew 124 frames of 240 in Organza and
  126 in the other two; every other scene drew 240 in all three.

## Heap only, against GPUI

A footprint with a window is the window's floor in all three frameworks (see
above). To compare what each one holds itself, this counts the bytes that Rust
code allocates, with a counting global allocator in each framework's headless
copy, and takes the peak over the run. Peak heap, MiB:

| Scenario | Organza | GPUI Fast | GPUI |
| --- | --- | --- | --- |
| Spinner | 4.9 | 11.5 | 14.3 |
| ScrollSidebar | 4.7 | 12.9 | 14.0 |
| ScrollPage | 4.7 | 16.2 | 13.8 |
| ScrollTable | 4.9 | 28.5 | 14.4 |
| RefreshTable | 4.9 | 13.1 | 14.3 |
| ScrollList | 4.7 | 19.8 | 15.2 |
| WorkspaceQuotes | 10.4 | 64.5 | 26.7 |
| WorkspaceScroll | 10.3 | 90.8 | 27.5 |
| WorkspaceHover | 10.4 | 64.8 | 26.7 |

What it leaves out, for all three: CoreText, CoreFoundation, Metal and
Objective-C allocations (they do not go through Rust's allocator), and all GPU
memory. It is not the footprint, and the table above is not comparable with it.
The patches to the other two frameworks are not in this repository.

## On Windows, without a window

Measured on 3 December 2026 on a Windows PC with an integrated GPU
(DirectX 12). The
same no-window harness as above: each frame is one step of a 60 Hz virtual
clock, the scenario's timers and event, layout, text, and the instance buffers.
**Left out on all sides: GPU commands, atlas upload and present.** 30 warm-up
frames, 240 measured. Unit: CPU cycles of the main thread per frame
(`QueryThreadCycleTime`), median over the 240 frames. All programs ran in the
same rotating rounds: six rounds, one process per cell. Organza is fae5efe and GPUI
Fast f0a91cf with retained views on; both run with a harness patch. Organza and GPUI are
built with Rust 1.99.1, GPUI Fast with 1.100, which it needs. Cells are the median of
six processes; the spread is (highest − lowest) ÷ median.

| Scenario | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza, median / mean | GPUI ÷ Organza, median | spread % (Organza / Fast / GPUI) |
| --- | --- | --- | --- | --- | --- | --- |
| ScrollTable | 0.26M | 2.75M | 14.98M | 10.5× / 10.9× | 57× | 7 / 6 / 4 |
| RefreshTable | 0.22M | 2.50M | 14.44M | 11.4× / 11.9× | 66× | 6 / 4 / 1 |
| ScrollList | 44.1K | 1.18M | 11.89M | 26.7× / 18.2× | 270× | 7 / 17 / 2 |
| WorkspaceQuotes | 1.96M | 16.13M | 47.52M | 8.2× / 9.7× | 24× | 6 / 2 / 1 |
| WorkspaceScroll | 2.20M | 17.87M | 47.13M | 8.1× / 9.0× | 21× | 6 / 2 / 1 |
| WorkspaceHover | 1.89M | 16.20M | 47.26M | 8.6× / 10.4× | 25× | 5 / 3 / 1 |

- Spinner, ScrollSidebar and ScrollPage are left out: Organza's share is 1.2K to
  6.3K cycles, a few steps of the counter.
- At p95 GPUI Fast takes 7.1–11.4 times Organza's cycles in these six.
- Organza and GPUI were also built with 1.100. Organza's medians in these six changed by −2.5 to
  +3.1 %, GPUI's by −1.8 to 0 %.
- **Worse: peak working set** in all nine scenarios. Organza 145–188 MiB, GPUI Fast
  27–131 MiB, GPUI 42–56 MiB. Organza's process holds a DX12 device (111 MiB after
  `Renderer::new`) and the other two do not, so the gap is not like for like. How much of
  it is Organza's own was not measured.
- **Start was not compared.** Organza needs 250–270 ms to its first frame, about 200 ms
  of it in `Renderer::new`, which makes that device. The other harnesses have no such mark.
- The PC was under 11 % CPU before each round, but not isolated during it.
- Since then the DX12 device asks for a smaller descriptor heap and for device memory in
  blocks of 1 to 4 MiB. With a heap of 65,536 descriptors `Renderer::new` left the process
  at 50 MiB instead of 111. The heap holds 16,384 now, so a window takes about 3 MB less;
  `Renderer::new` was not measured again.

## On Linux, macOS and Windows, in CI

`organza-perf --headless --auto` runs the nine scenarios with no window on every system,
through `organza-desktop` (Vulkan on Linux, Metal on macOS, Direct3D 11 on
Windows). Frames are paced at 60 Hz of real time, so the showcase's timers fire as in a
window; each frame runs the scenario's event, layout, text and the instance buffers.
**Left out: GPU commands, atlas upload, present and the compositor.** The GPU device is
made, so its memory is counted. Besides CPU per frame it prints the time to start (a GPU
device and the built showcase), the first frame, and memory: the footprint on macOS, the
resident set on Linux and the working set on Windows, at the end of each scenario and at
its peak. `--json PATH` writes the same as JSON.

The `bench` workflow (`.github/workflows/bench.yml`) builds it on Ubuntu 24.04, macOS 26
and Windows Server 2025, runs it three times on each and puts the medians
(`bench/ci_summary.py`) in the job summary; the reports are kept as artifacts. It runs on
pushes to `main` that touch the code, on pull requests that touch `organza-perf` or
`bench/`, and by hand. Hosted runners share their machines and have no real GPU (Linux
draws with Mesa's software Vulkan, Windows with WARP), so compare a system with itself
over time, not with another system or with the tables above.

First CI run, 4 December 2026 (6356a84), hosted runners, median of three runs of 240
frames per scenario. CPU is main-thread CPU per frame in ms, p50 / p95; memory is in MiB
at the end of the scenario.

| Scenario | Linux CPU | macOS CPU | Windows CPU | Linux mem | macOS mem | Windows mem |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 0.05 / 0.07 | 0.01 / 0.03 | 0.02 / 0.04 | 100 | 20 | 34 |
| ScrollSidebar | 0.06 / 0.08 | 0.01 / 0.03 | 0.02 / 0.04 | 100 | 20 | 34 |
| ScrollPage | 0.06 / 0.07 | 0.01 / 0.03 | 0.02 / 0.04 | 100 | 20 | 34 |
| ScrollTable | 0.20 / 0.26 | 0.06 / 0.12 | 0.16 / 0.23 | 101 | 23 | 36 |
| RefreshTable | 0.13 / 0.19 | 0.03 / 0.08 | 0.10 / 0.17 | 102 | 23 | 37 |
| ScrollList | 0.11 / 0.25 | 0.03 / 0.12 | 0.07 / 0.23 | 102 | 24 | 38 |
| WorkspaceQuotes | 0.83 / 1.02 | 0.28 / 0.55 | 0.82 / 1.29 | 109 | 38 | 48 |
| WorkspaceScroll | 0.93 / 1.12 | 0.34 / 0.58 | 0.99 / 1.36 | 110 | 39 | 49 |
| WorkspaceHover | 0.80 / 0.98 | 0.26 / 0.46 | 0.79 / 1.02 | 110 | 39 | 50 |
| Start (device + showcase / first frame, ms) | 43 / 6.4 | 28 / 24.2 | 137 / 81.1 | | | |
| Peak memory | | | | 110 | 39 | 50 |

- Linux draws with lavapipe, a software GPU in the process, so its memory holds the
  driver's own buffers; that is most of the gap to the other two.
- On Windows CPU per frame comes from the thread's cycles (`QueryThreadCycleTime`) at a
  rate measured once, since `GetThreadTimes` moves in 15.6 ms steps.
- The same Linux job read WorkspaceQuotes at 0.56 ms one run earlier: shared runners
  move by a third between runs, so look for steps larger than that.

## With windows on Linux, macOS and Windows, against GPUI Fast and GPUI

Since 7 December 2026 `organza-perf --auto` opens a winit window on Linux and Windows as
it does on macOS, and `bench/compare.sh` runs on all three systems. The `compare`
workflow (`.github/workflows/compare.yml`) builds `gpui_perf` from longbridge/gpui-fast
(0790213) twice, as GPUI Fast and with `--features upstream` as GPUI (gpui-pre 0.3.7),
and runs the three in turn, three rounds, on hosted runners. The runners have no real
GPU, so compare the frameworks within one table, not the tables with each other.

### Linux once more, 30 December 2026

The Linux part of the workflow at d981484, three rounds
([run 52750430127](https://github.com/og-response/organza/actions/runs/52750430127)), on 4 threads of an AMD EPYC 9V74
with llvmpipe. Until then a frame that came a little late moved all later ones, so Organza missed one or two of the 60
that it is asked for. A cell is Organza / GPUI Fast / GPUI:

| Scenario | Frames a second | Main thread, CPU p50, ms | Process CPU, % | Memory, MB |
| --- | --- | --- | --- | --- |
| Spinner | 60 / 62 / 31 | 0.17 / 2.54 / 14.10 | 8 / 101 / 185 | 126 / 171 / 157 |
| ScrollSidebar | 60 / 62 / 31 | 0.16 / 2.85 / 14.37 | 61 / 109 / 187 | 126 / 178 / 157 |
| ScrollPage | 60 / 62 / 31 | 0.15 / 1.07 / 14.14 | 59 / 161 / 184 | 126 / 203 / 157 |
| ScrollTable | 60 / 62 / 31 | 0.37 / 2.10 / 8.53 | 83 / 182 / 257 | 127 / 214 / 159 |
| RefreshTable | 31 / 31 / 29 | 0.43 / 1.57 / 8.77 | 21 / 102 / 226 | 127 / 215 / 158 |
| ScrollList | 60 / 63 / 31 | 0.23 / 1.40 / 7.15 | 51 / 98 / 138 | 128 / 218 / 160 |
| WorkspaceQuotes | 60 / 39 / 10 | 1.19 / 8.14 / 22.72 | 131 / 134 / 282 | 138 / 257 / 195 |
| WorkspaceScroll | 60 / 38 / 10 | 1.28 / 8.46 / 22.99 | 130 / 131 / 284 | 139 / 273 / 195 |
| WorkspaceHover | 59 / 41 / 10 | 1.11 / 8.34 / 22.69 | 126 / 137 / 283 | 140 / 279 / 195 |

- Organza draws every frame that it is asked for, but for one a second in WorkspaceHover. The display under Xvfb has no
  rate. There GPUI waits 16 ms after each frame, which makes 62, and Organza keeps to the 60 of the benchmark.
- In the workspace GPUI Fast draws 38–41, and Organza 59–60 with as much CPU.
- Summaries: [`2026-12-30-1237-linux`](bench/results/2026-12-30-1237-linux/).

### All three again, 30 December 2026

The same workflow at cf1b063, three rounds
([run 52658788477](https://github.com/og-response/organza/actions/runs/52658788477)). Since the table below a frame is
timed from the last one and not after it is drawn, and a table that scrolls on a software adapter draws a tenth of its
pixels. Linux: 4 threads of an Intel Xeon 6975P-C and llvmpipe, 240 frames a scene. macOS: a virtual Apple M1, 240
frames. Windows: 4 threads of an AMD EPYC 7763 and WARP, 60 frames. A cell is Organza / GPUI Fast / GPUI:

| Scenario | Linux, fps | Linux, process CPU, % | Linux, MB | macOS, fps | macOS, MB | Windows, fps |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 59 / 62 / 31 | 9 / 77 / 144 | 126 / 171 / 156 | 60 / 60 / 59 | 30 / 41 / 44 | 64 / 58 / 36 |
| ScrollSidebar | 59 / 63 / 31 | 54 / 82 / 146 | 126 / 178 / 156 | 60 / 60 / 60 | 30 / 60 / 44 | 63 / 57 / 36 |
| ScrollPage | 59 / 62 / 31 | 53 / 115 / 149 | 126 / 203 / 156 | 60 / 60 / 60 | 30 / 68 / 44 | 63 / 57 / 35 |
| ScrollTable | 59 / 63 / 31 | 75 / 144 / 207 | 127 / 214 / 158 | 60 / 60 / 60 | 31 / 66 / 45 | 63 / 57 / 33 |
| RefreshTable | 31 / 31 / 29 | 20 / 80 / 195 | 127 / 215 / 158 | 32 / 18 / 7 | 31 / 66 / 45 | 30 / 23 / 21 |
| ScrollList | 59 / 62 / 63 | 45 / 78 / 206 | 128 / 218 / 160 | 60 / 60 / 60 | 32 / 71 / 48 | 63 / 55 / 41 |
| WorkspaceQuotes | 59 / 60 / 14 | 108 / 149 / 270 | 138 / 257 / 195 | 60 / 10 / 9 | 39 / 83 / 60 | 62 / 32 / 21 |
| WorkspaceScroll | 59 / 63 / 15 | 106 / 155 / 280 | 139 / 273 / 195 | 60 / 44 / 10 | 39 / 115 / 60 | 63 / 34 / 21 |
| WorkspaceHover | 58 / 62 / 14 | 103 / 153 / 267 | 139 / 279 / 195 | 59 / 18 / 19 | 39 / 117 / 61 | 62 / 36 / 21 |

- **Windows.** Organza draws the most frames in all nine scenes, 62–64 where 60 are asked for. ScrollTable, which was
  behind on 29 December, has 63 against 57 and 33.
- **Linux.** Organza draws 58–59 of the 60 frames it is asked for, up to two more than the day before. **GPUI Fast
  still counts 60–63.** The process takes 1.4 to 8.6 times less CPU than GPUI Fast's, and 26–50 % less memory.
- **macOS.** Organza draws every frame it is asked for. GPUI Fast falls to 10–44 in the workspace and GPUI to 9–19.
- The machines are not those of the day before, so only the numbers of one table compare with each other.
- Summaries: [`2026-12-30-0203-linux`](bench/results/2026-12-30-0203-linux/),
  [`2026-12-30-0204-virtual-mac`](bench/results/2026-12-30-0204-virtual-mac/) and
  [`2026-12-30-0206-windows-warp`](bench/results/2026-12-30-0206-windows-warp/).

### All three again, 29 December 2026

The same workflow on main at 7bfd57a, three rounds
([run 52618100575](https://github.com/og-response/organza/actions/runs/52618100575)). Since the tables
below Organza draws with its own Vulkan, Metal and Direct3D 11 code instead of wgpu, and on a
software adapter only the pixels that changed. Linux: 4 threads of an AMD EPYC 9V45 and llvmpipe,
240 frames a scene. macOS: a virtual Apple M1, 240 frames. Windows: 4 threads of an AMD EPYC 7763
and WARP, 60 frames. A cell is Organza / GPUI Fast / GPUI:

| Scenario | Linux, fps | Linux, process CPU, % | Linux, MB | macOS, fps | macOS, MB | Windows, fps |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 59 / 62 / 63 | 6 / 58 / 58 | 126 / 170 / 159 | 60 / 60 / 60 | 30 / 41 / 40 | 60 / 60 / 59 |
| ScrollSidebar | 59 / 63 / 63 | 39 / 62 / 59 | 126 / 178 / 160 | 60 / 60 / 60 | 30 / 48 / 40 | 58 / 57 / 57 |
| ScrollPage | 59 / 62 / 62 | 38 / 100 / 59 | 126 / 202 / 160 | 60 / 60 / 60 | 30 / 65 / 40 | 56 / 57 / 59 |
| ScrollTable | 59 / 62 / 63 | 53 / 111 / 65 | 127 / 213 / 161 | 60 / 60 / 60 | 31 / 65 / 41 | 51 / 59 / 59 |
| RefreshTable | 31 / 31 / 31 | 18 / 63 / 59 | 127 / 214 / 161 | 31 / 9 / 17 | 31 / 65 / 41 | 32 / 23 / 23 |
| ScrollList | 59 / 63 / 62 | 33 / 57 / 54 | 127 / 215 / 162 | 60 / 60 / 60 | 31 / 69 / 44 | 59 / 57 / 59 |
| WorkspaceQuotes | 58 / 60 / 60 | 82 / 129 / 127 | 139 / 255 / 172 | 60 / 10 / 10 | 40 / 83 / 50 | 49 / 33 / 35 |
| WorkspaceScroll | 58 / 61 / 62 | 82 / 132 / 126 | 139 / 270 / 172 | 60 / 48 / 11 | 40 / 115 / 50 | 51 / 32 / 34 |
| WorkspaceHover | 56 / 62 / 62 | 79 / 132 / 128 | 139 / 277 / 172 | 60 / 19 / 18 | 40 / 118 / 50 | 51 / 37 / 37 |

- **Linux.** The main thread takes 6–22 times less time at p50 than GPUI Fast's, and the whole
  process, which holds the work of llvmpipe, 1.6–10 times less, also in the workspace, where it was
  level or behind before. **Behind: frames a second**, 56–59 against 60–63. Without a frame clock the time to
  draw was added to the wait for the next frame. That is changed since: see above.
- **macOS.** Organza draws every frame it is asked for. GPUI Fast falls to 9–19 frames a second
  in three scenes and GPUI to 10–18 in four, so their CPU time per tick there says nothing.
- **Windows.** Organza is ahead in the workspace and in RefreshTable, about level in four scenes and
  **behind in ScrollTable**, 51 frames against 59: it drew the whole table in every frame. That is
  changed since: see above.
- Summaries: [`2026-12-29-2140-linux`](bench/results/2026-12-29-2140-linux/),
  [`2026-12-29-2138-virtual-mac`](bench/results/2026-12-29-2138-virtual-mac/) and
  [`2026-12-29-2147-windows-warp`](bench/results/2026-12-29-2147-windows-warp/).

### Linux

A 4-thread Xeon container, Xvfb at 1920 × 1080, Mesa's software Vulkan (lavapipe),
three rounds of 240 frames (GPUI: 30, it draws 1–6 frames a second here). Xvfb has
no vsync, so Organza ran with `--fps 60`. Each cell is the median of the rounds.
"Before" is main (fb0fadc) with windows on Linux; "after" adds the change below.
Raw reports: [`bench/results/2026-12-07-1528/`](bench/results/2026-12-07-1528/) (before) and
[`bench/results/2026-12-07-1607/`](bench/results/2026-12-07-1607/) (after).

| Scenario | fps: Organza / GPUI Fast / GPUI | CPU p50 ms: Organza / GPUI Fast / GPUI | Process CPU before → after / GPUI Fast / GPUI | Memory MB: Organza / GPUI Fast / GPUI |
| --- | --- | --- | --- | --- |
| Spinner | 58 / 62 / 3 | 0.33 / 2.13 / 310 | 125 → 79 % / 101 % / 104 % | 130 / 164 / 150 |
| ScrollSidebar | 59 / 62 / 3 | 0.36 / 2.28 / 300 | 131 → 84 % / 103 % / 104 % | 131 / 171 / 151 |
| ScrollPage | 58 / 62 / 3 | 0.38 / 0.99 / 301 | 128 → 86 % / 130 % / 104 % | 131 / 195 / 151 |
| ScrollTable | 58 / 63 / 5 | 0.49 / 1.80 / 176 | 162 → 118 % / 149 % / 115 % | 133 / 207 / 152 |
| RefreshTable | 31 / 31 / 5 | 0.48 / 0.76 / 174 | 98 → 67 % / 81 % / 115 % | 133 / 208 / 152 |
| ScrollList | 58 / 62 / 6 | 0.44 / 1.33 / 138 | 125 → 71 % / 99 % / 107 % | 133 / 209 / 154 |
| WorkspaceQuotes | 58 / 47 / 1 | 1.33 / 7.05 / 775 | 199 → 156 % / 141 % / 117 % | 141 / 250 / 188 |
| WorkspaceScroll | 58 / 52 / 1 | 1.54 / 7.16 / 766 | 180 → 157 % / 149 % / 117 % | 142 / 266 / 189 |
| WorkspaceHover | 57 / 50 / 1 | 1.20 / 7.31 / 771 | 185 → 143 % / 143 % / 117 % | 142 / 272 / 189 |

- **Better: main-thread CPU**, 1.6–7× less than GPUI Fast; GPUI shades on the main
  thread here and takes 140–775 ms a frame. **Better: memory**, 20–48 % less than GPUI
  Fast and 13–25 % less than GPUI.
- **Was worse: process CPU.** lavapipe rasterizes in the process, so process CPU is the
  GPU's work. Organza drew the same frames for 25–45 % more than GPUI Fast. After the
  change it takes less than GPUI Fast in six scenes; in the workspace it takes as much or
  more a second but draws 58 frames against 47–52, so less a frame.

On the ubuntu-24.04 runner (2 threads of an AMD EPYC 7763, llvmpipe), after the change,
three rounds: Organza draws 40–60 frames a second, GPUI Fast 30–63 and GPUI 6–21; in the
workspace 40–41 against 31 and 6. Main-thread CPU at p50 is 3–8× less than GPUI Fast and
14–50× less than GPUI; memory is 132–143 MB against 171–280 and 156–195. Process CPU is
higher than GPUI Fast's in ScrollTable (170 % against 105 %) and the workspace (154–156 %
against 122–125 %), where Organza also draws 30–70 % more frames.

### macOS

The macos-26 runner: a virtual Apple M2 Pro, 14 GB. Three rounds of 240 frames.
Two runs of the compare after the change, against one before.

| Scenario | fps: Organza / GPUI Fast / GPUI | CPU p95 ms, Organza before / after (2 runs) | CPU p95 ms: GPUI Fast / GPUI | Memory MB: Organza / GPUI Fast / GPUI |
| --- | --- | --- | --- | --- |
| Spinner | 60 / 60 / 60 | 0.35 / 0.46, 0.34 | 1.91 / 8.52 | 31 / 41 / 44 |
| ScrollSidebar | 60 / 60 / 60 | 0.40 / 0.40, 0.41 | 2.03 / 7.30 | 31 / 60 / 44 |
| ScrollPage | 60 / 60 / 60 | 0.34 / 0.43, 0.33 | 1.62 / 7.89 | 31 / 70 / 44 |
| ScrollTable | 60 / 60 / 60 | 0.69 / 1.02, 0.72 | 2.06 / 4.92 | 32 / 66 / 45 |
| RefreshTable | 31 / 9–21 / 8 | 0.39 / 0.57, 0.46 | 1.34 / 3.94 | 32 / 66 / 45 |
| ScrollList | 60 / 60 / 60 | 0.58 / 0.92, 0.55 | 1.23 / 3.84 | 33 / 71 / 47 |
| WorkspaceQuotes | 60 / 10 / 9 | 1.64 / 2.42, 1.89 | 4.26 / 11.88 | 41 / 84 / 60 |
| WorkspaceScroll | 60 / 48 / 10 | 1.20 / 2.24, 1.38 | 4.27 / 12.13 | 41 / 116 / 60 |
| WorkspaceHover | 60 / 18 / 19 | 1.09 / 2.11, 1.64 | 3.68 / 12.00 | 41 / 118 / 61 |

- **Better everywhere on this runner.** Organza draws 60 frames a second in every scene;
  GPUI Fast and GPUI fall to 9–19 in WorkspaceQuotes and WorkspaceHover, and GPUI to 10 in
  WorkspaceScroll. Main-thread CPU at p95 is 2–5× less than GPUI Fast and 6–24× less than
  GPUI; memory 24–65 % less than GPUI Fast and 30–33 % less than GPUI.
- The p50 of a framework that skips frames is not comparable: `gpui_perf` samples CPU
  per display tick, drawn or not, so 10 frames a second read as 0.05–0.2 ms.
- Organza's two runs after the change differ from each other by up to 1.6×, as runs on
  hosted macOS runners do (see above); the change adds one function call a frame on the
  CPU.

### Windows

The windows-2025 runner: 4 threads of an AMD EPYC 7763, 16 GB, no GPU. Organza draws
through DX12 on WARP, Microsoft's software rasterizer, and both GPUIs through Direct3D 11
on WARP. Three rounds of 60 frames a scene, after "Drawing faster on a software adapter"
below. `gpui_perf` reports no CPU time or memory on Windows, so only frames a second
compare here; "On Windows, with a window and a GPU" measures the rest from outside.

| Scenario | fps: Organza / GPUI Fast / GPUI | Organza: CPU p50 ms, process CPU, memory MB |
| --- | --- | --- |
| Spinner | **63** / 59 / 37 | 1.20, 33 %, 71 |
| ScrollSidebar | 20 / 59 / 36 | 1.59, 195 %, 71 |
| ScrollPage | 44 / 57 / 38 | 0.61, 315 %, 70 |
| ScrollTable | 31 / 57 / 34 | 1.77, 318 %, 77 |
| RefreshTable | **32** / 22 / 21 | 0.02, 34 %, 75 |
| ScrollList | 41 / 57 / 42 | 1.07, 340 %, 78 |
| WorkspaceQuotes | 17 / 32 / 22 | 4.15, 221 %, 94 |
| WorkspaceScroll | 17 / 32 / 22 | 4.26, 258 %, 95 |
| WorkspaceHover | 17 / 36 / 21 | 3.97, 231 %, 96 |

- **Better than before, still worse than GPUI Fast in seven scenes of nine.** Organza
  draws more frames than GPUI Fast only where little changes (Spinner, RefreshTable).
  The workspace scenes, full of text, draw about half as many.
- The earlier run (2 threads of an AMD EPYC 9V74, 8 GB) gave Organza 3–11 frames a second
  against GPUI Fast's 22–31. Runners differ from run to run, so the fair before and after
  is the table in "Drawing faster on a software adapter", from runners of one kind.

### Drawing faster on a software adapter

On a software adapter (WARP, lavapipe, llvmpipe) the CPU shades every pixel. Timing each
frame on WARP (`organza-perf --headless --auto --gpu`) found where the time went:

- **Not the backend.** wgpu has only DX12 on the runner: Vulkan and GL find no adapter.
  DXC instead of FXC, and every present mode, changed nothing.
- **Texture reads.** The fragment shader reads three textures (glyph masks, emoji,
  pictures) in branches. The compiler hoists the reads out of the branches, so WARP ran
  all three for every pixel of every quad. Without them a Spinner frame took 8 ms
  instead of 115, and a WorkspaceQuotes frame 56 instead of 262.
- **Draw calls.** Each costs about 25 µs on WARP.

What changed, on software adapters only (`ORGANZA_SOFTWARE=0|1` turns it off or on
anywhere):

- Quads, shadows, lines and arcs draw with a second entry point, `fs_shape`, that reads
  no texture.
- Each draw call's instances are reordered into batches of one pipeline. An instance
  moves past another only where their bounds do not meet, so each pixel blends in the
  same order. Most calls become 2–3 draws instead of hundreds.
- A frame whose damage covers 15 % of the window or less is drawn over the last one,
  in that damage only, as GPUI Fast does on a software adapter
  (`ORGANZA_PARTIAL_REDRAW=0|1`). Above that, one whole pass costs WARP less than many
  clipped ones: a scrolled table drew 37 frames a second whole and 11 in parts.

No pixel changes: tests compare frames drawn each way with whole frames, byte by byte.

Frames a second on windows-2025 runners of one kind (4 threads of an AMD EPYC 9V45),
two runs with each mode in turn, the mean of two rounds. "Before" is main:

| Scenario | Before | Split pipelines | + batches | + partial redraw |
| --- | --- | --- | --- | --- |
| Spinner | 8 | 42 | 52 | 59 |
| ScrollSidebar | 7 | 19 | 21 | 15 |
| ScrollPage | 8 | 40 | 48 | 46 |
| ScrollTable | 4 | 33 | 37 | 11 |
| RefreshTable | 4 | 31 | 31 | 32 |
| ScrollList | 12 | 37 | 39 | 41 |
| WorkspaceQuotes | 4 | 14 | 15 | 17 |
| WorkspaceScroll | 4 | 15 | 16 | 12 |
| WorkspaceHover | 4 | 15 | 15 | 18 |

Partial redraw here was still on up to 60 % of the window; the 15 % limit keeps it only
for Spinner and RefreshTable, which the compare run above shows.

What is left: the workspace scenes still shade every glyph through the shader that reads
textures, and scrolling redraws the whole scrolled area. GPUI Fast also skips pixels
that opaque quads cover (`occlusion.rs`) and copies scrolled pixels instead of drawing
them again (`partial.rs`).

### Drawing less on the GPU

Where Organza lost was the GPU's work: on Linux the process CPU above, on the Mac the GPU
time per frame (see "With the GPU, without a window": 2.6–4.2× GPUI Fast's). Two things
in every frame cost the most:

- The page's background, an opaque quad over the whole window, was drawn over a clear of
  another colour, so every pixel was shaded twice. `Ui::backdrop` finds such a quad; the
  wgpu and Metal renderers clear to its colour and start at the next instance.
- A card with a border and no fill ran the inner edge's distance and a blend on every
  pixel inside it. The shader now returns the fill, or discards when there is none, once
  a pixel is well inside the inner edge.

No pixel changes: a test draws a page of such cards at three scales and three
backgrounds with each shortcut on and off and compares every byte, on lavapipe, WARP
and Apple's GPU. The window's outermost pixels may differ by 1/255 where the GPU computed
the background quad's coverage a hair under 1; drawn by the clear they are exact.

GPU time per frame, `organza-perf --headless --auto --gpu` (each frame drawn into a
2560 × 1640 texture and waited for), lavapipe on the 4-thread container, p50 in ms,
the mean of two runs of 120 frames:

| Scenario | Before | After | |
| --- | --- | --- | --- |
| Spinner | 15.7 | 9.8 | −37 % |
| ScrollSidebar | 16.7 | 9.5 | −43 % |
| ScrollPage | 17.2 | 10.0 | −42 % |
| ScrollTable | 23.7 | 15.9 | −33 % |
| RefreshTable | 23.8 | 15.9 | −33 % |
| ScrollList | 14.0 | 7.5 | −47 % |
| WorkspaceQuotes | 24.0 | 18.3 | −24 % |
| WorkspaceScroll | 24.9 | 18.5 | −26 % |
| WorkspaceHover | 24.9 | 18.9 | −24 % |

### Less GPU time on Apple's GPU

Measured on 8 December 2026 on the owner's Mac (Apple GPU), with
`organza-perf --headless --auto --gpu --metal`: each frame drawn by `organza-macos`'s Metal
renderer, the one a window uses, into one kept 2560 × 1640 texture, and waited for. The
time is the GPU's own, the command buffer's end on the GPU less its start, so the CPU's
encoding and the wait are left out. 30 warm-up frames, 240 measured; the median of each
process's p50, over seven processes of each build, run in turn. The processes agreed
within 1 % on this machine, but the GPU sets its clock on its own, so the absolute numbers
are not comparable with the table of 3 December above, only with each other.

Where the GPU time went, from variants of the shader timed the same way (Spinner and
ScrollTable, before):

- The clear and the store of the target alone: 25 µs. A shader that returns the colour at
  once: 160–240 µs. The rest, more than half, is the work of the fragment shader.
- The size of the shader. One shader draws all nine kinds of instance. With the quads'
  code returning at its top, the code of the other eight still cost 150 µs, though no
  pixel ran it: the GPU pays for the largest path on every pixel.
- The values passed from the vertex to each pixel. Each one read costs every pixel that
  reads it: one more `float4`, with a test on it, cost 30–90 µs. Values that are passed but
  not read cost nothing.
- Borders with no fill. A card is a quad with a border and a clear fill, and the shader
  ran on every pixel of its empty middle to discard it: 140 µs in Spinner and 240 µs in
  ScrollTable, whose table is one large card.
- Little: text (under 10 µs), and the shader's `discard`s, which cost about what
  returning a clear colour costs. One render pass draws each frame; the target is cleared
  on load and stored once. Blending, the instance buffers and the number of draw calls
  were not measured apart.

What changed:

- **Smaller pipelines.** The fragment shader takes the kinds it draws as a function
  constant and leaves out the code of the others. There are four pipelines: boxes and
  text; with shadows; with lines, polygons and arcs; every kind. Each layer's buffer keeps
  the kinds in it, found when its instances are copied, and a draw call runs the first
  pipeline that holds them.
- **Fewer values per pixel.** The colours are passed packed and faded in the shader, the
  scale comes from the uniforms, and the instance's clip is read only when it can cut the
  box: the vertex shader marks that in the kind.
- **A depth pass for borders with no fill.** When a layer holds one whose middle is 128 ×
  128 logical pixels or more, a depth-only pass first draws the middle of each such
  border at a depth of its own. In the colour pass the depth test then rejects that
  border's own pixels there before the shader runs, and no pixel of anything else. The
  middle is inset by the border or the largest corner and one more device pixel, so every
  pixel it covers is one the shader discarded. A frame without such a border has no depth
  target, since the test costs up to 30 µs across the target.

No pixel changes: a test draws a page with every kind of instance, in layers that run
each pipeline, with borders with no fill of every shape, at four scales on two
backgrounds, with each change on and off, and compares every byte.

GPU time per frame in µs, the median of the per-process medians, with the lowest and the
highest process in brackets:

| Scenario | Before | After | |
| --- | --- | --- | --- |
| Spinner | 446 (446–447) | 272 (272–272) | −39 % |
| ScrollSidebar | 461 (460–461) | 277 (276–277) | −40 % |
| ScrollPage | 456 (456–456) | 275 (274–276) | −40 % |
| ScrollTable | 797 (797–799) | 396 (395–396) | −50 % |
| RefreshTable | 794 (793–795) | 394 (393–394) | −50 % |
| ScrollList | 341 (340–341) | 235 (235–236) | −31 % |
| WorkspaceQuotes | 740 (740–741) | 461 (460–461) | −38 % |
| WorkspaceScroll | 742 (741–742) | 461 (461–462) | −38 % |
| WorkspaceHover | 739 (739–740) | 453 (452–454) | −39 % |

- **Against GPUI Fast, estimated, not measured.** Other people's code is not run here, so
  GPUI Fast was not measured again. Applied to Organza's numbers of 3 December, these drops
  would put it at 1.8–2.5 times GPUI Fast's GPU time there, from 2.6–4.2 times.
- Main-thread CPU time per frame did not change beyond the noise. Instructions per frame
  rose by up to 0.2M (ScrollTable 1.0M to 1.1M, WorkspaceQuotes 6.4M to 6.5M): the kinds are
  found when a layer is copied, and the calls are listed once for both passes. Process
  memory at the end was 8 MiB lower in every scenario; why was not looked into.
- **Not done.** The wgpu renderer (`organza-desktop`, `shader.wgsl`) has none of this: the
  shared shader code is unchanged. What is left on the Mac is mostly the shading of filled
  boxes, about 100–150 µs of the remaining time in these scenes, and the pixels drawn more
  than once, where boxes lie on boxes.

### Opaque boxes first, and no pixel for nothing

Measured on 14 December 2026 on an Apple GPU, in windows, with no change to any of the
three programs: a small library loaded into each reads the GPU's start and end time of
every command buffer. Before each frame it runs one fixed compute job and waits for it, and
the frame's time is given relative to that job's, scaled to the job's time at the highest
clock seen. So the GPU's changes of clock, up to 2 times between processes, mostly cancel
out. GPUI Fast is 0790213 with retained views on, GPUI is gpui-pre 0.3.7. All are built
with Rust 1.100.1; both GPUIs compile their shaders at run time, as Organza does.

GPU time per frame in µs at one clock, the median of the processes' medians: five processes
at 2560 × 1640 (scale 2), three at 1280 × 820 (scale 1):

| Scenario | Organza before → after, 2× | GPUI Fast | GPUI | before → after, 1× | GPUI Fast | GPUI |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 80 → 59 | 56 | 112 | 42 → 36 | 29 | 46 |
| ScrollSidebar | 81 → 60 | 57 | 109 | 48 → 37 | 29 | 48 |
| ScrollPage | 81 → 64 | 72 | 110 | 43 → 40 | 29 | 48 |
| ScrollTable | 118 → 67 | 89 | 139 | 50 → 38 | 38 | 61 |
| RefreshTable | 104 → 62 | 86 | 135 | 42 → 36 | 38 | 57 |
| ScrollList | 77 → 58 | 54 | 106 | 37 → 33 | 30 | 49 |
| WorkspaceQuotes | 126 → 80 | 73 | 458 | 57 → 50 | 56 | 167 |
| WorkspaceScroll | 124 → 81 | 74 | 461 | 57 → 50 | 54 | 166 |
| WorkspaceHover | 145 → 99 | 71 | 466 | 88 → 83 | 55 | 165 |

- **Better than GPUI in all nine scenes at both scales**: GPUI takes 1.7–5.8 times as long
  at scale 2 and 1.2–3.3 times at scale 1.
- **Against GPUI Fast, mixed.** At scale 2 Organza is faster in three scenes and slower in
  six; at scale 1 it is faster in three, the same in one and slower in five. WorkspaceHover
  is the worst, and its processes differ the most (85–147 µs at scale 2).
- **The tool counted some frames twice.** It gave a command buffer to the frame before it in
  the log, and in scenes that draw on every tick the GPU often ends a frame after the next
  one began. Found on 29 December: a new run of Organza at scale 2 gives 106 µs for
  WorkspaceHover in the old way and 89 µs by frame, and 0–14 µs less in the other scenes. The
  logs of this table are gone, so its numbers, those of both GPUIs too, may be too high.
  "Against GPUI Fast of 29 December" below has a new comparison.

What changed:

- **A solid pass** draws the middle of each box with an opaque fill first, with a shader
  that returns a colour, keeping the nearest. The colour pass then skips those pixels and
  all that lie under them. It runs when a box has an opaque middle of 128 × 128 logical
  pixels or more.
- **Large borders with no fill** are cut to the four sides of their ring by the scissor. This
  replaces the depth pass for them described above.
- **Boxes that show nothing** get no size. A node with a hover fill keeps an instance for it
  while it is not hovered, and the shader blended nothing over all of its pixels: one page
  had 244 of them. `shader.wgsl` has this change too; it has not been timed on Windows.

No pixel changes: 288 pictures of the showcase (48 pages, light and dark, scales 1, 1.5 and
2) are byte for byte those of the commit before.

Measured again on 22 December 2026 on an M5 Max, after the change was moved onto a `main`
with rotation and inset shadows: `organza-perf --headless --auto --gpu --metal --frames 60`,
four runs of each build in turn, the median of the runs' medians. The clock of the GPU was
not held, and single runs differ by 2 times and more, so read the ratios as rough.

| Scenario | GPU, before → after, µs | Main thread CPU, before → after, µs |
| --- | --- | --- |
| Spinner | 298 → 215 | 55 → 70 |
| ScrollSidebar | 312 → 196 | 45 → 65 |
| ScrollPage | 311 → 220 | 45 → 65 |
| ScrollTable | 452 → 249 | 185 → 205 |
| RefreshTable | 452 → 254 | 130 → 135 |
| ScrollList | 258 → 182 | 85 → 80 |
| WorkspaceQuotes | 531 → 302 | 555 → 610 |
| WorkspaceScroll | 533 → 300 | 570 → 610 |
| WorkspaceHover | 532 → 298 | 475 → 480 |

- **Less GPU time in all nine scenes**, by 28–45 %.
- **It costs CPU time**: up to 0.2 million more instructions per frame, 15–20 µs in the
  lightest scenes, since a large border with no fill is four draw calls and not one.
- Memory is the same.
- A turned call takes no part in the solid pass, and its borders are drawn whole.
- 336 pictures of the showcase through Metal, 336 through wgpu on the same Mac and 18 of the
  gallery are byte for byte those of `main`.

### Nothing drawn that the clip hides

Measured on 29 December 2026 on an M5 Max, in invisible windows, with the tool of the section
above, which now adds up the buffers by the frame they were committed in. GPU time per frame
in µs at one clock, the median of the medians of three processes; other programs ran.

| Scenario | 2×, before → after | | 1×, before → after | |
| --- | --- | --- | --- | --- |
| Spinner | 56 → 52 | −7 % | 35 → 29 | −18 % |
| ScrollSidebar | 56 → 57 | +1 % | 37 → 32 | −13 % |
| ScrollPage | 58 → 54 | −7 % | 34 → 30 | −9 % |
| ScrollTable | 72 → 69 | −4 % | 37 → 38 | +3 % |
| RefreshTable | 61 → 59 | −3 % | 32 → 33 | +1 % |
| ScrollList | 51 → 47 | −9 % | 35 → 32 | −8 % |
| WorkspaceQuotes | 81 → 73 | −10 % | 47 → 46 | −2 % |
| WorkspaceScroll | 82 → 77 | −6 % | 50 → 48 | −4 % |
| WorkspaceHover | 87 → 77 | −12 % | 51 → 48 | −5 % |

Single processes differ by up to 13 µs, so read a change of 1–3 % as none.

What changed:

- **What the clip hides is left out.** A frame of the workspace has 11,469 instances, and about
  8,000 of them lie outside their scissor: the GPU ran their vertices for nothing, 22 % of
  the frame. The renderer keeps the bounds of every 16 instances, found when they are
  uploaded, and a draw call skips the groups out of view.
- **The shader is chosen for each run of groups**, no longer for the whole layer: one line in a layer
  made all of its text run the shader of lines.
- **An arc covers its own part of the ring**, no longer the ring's whole box, and its shader
  finds the angle only for pixels on the ring.

What it costs: the main thread runs 2.5 % more instructions per frame in the workspace
(2.77M to 2.84M in WorkspaceQuotes), since a change of one instance finds the bounds of its group
again. In Spinner and ScrollPage it runs 20–27 % fewer.

288 pictures of the showcase (48 pages, light and dark, scales 1, 1.5 and 2) are byte for byte
those of the commit before. Trading workspace was not among them; for all 54 pages see the
[section on panels](#each-panel-drawn-once).

- **What is left** of a frame at scale 2: a third is what any draw at all costs on this GPU,
  which grows with the size of the window. A tiny program of its own pays the same.
- The renderers of Windows and Linux do not have this change.

### Against GPUI Fast of 29 December

Measured on 29 December 2026 on an M5 Max with a 120 Hz display, both in invisible windows of
1280 × 820, run in turn. GPUI Fast is df5eb78, that day's `main`, with retained views on, built
with Rust 1.100.1; its scenes are those of 0790213. Organza is 08ca68f with the change of the
section above. Raw numbers: [`bench/results/2026-12-29-2201-gpu/`](bench/results/2026-12-29-2201-gpu/).
The renderer became faster after this: see [the next section](#each-panel-drawn-once).

GPU time per frame in µs at one clock, the median of the medians of five processes. The ratio is
GPUI Fast ÷ Organza, so above 1 Organza is ahead:

| Scenario | Organza, 2× | GPUI Fast, 2× | Ratio | Organza, 1× | GPUI Fast, 1× | Ratio |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 53 | 57 | 1.08 | 29 | 30 | 1.03 |
| ScrollSidebar | 56 | 61 | 1.09 | 32 | 32 | 0.99 |
| ScrollPage | 54 | 79 | 1.46 | 30 | 30 | 1.00 |
| ScrollTable | 68 | 93 | 1.37 | 39 | 43 | 1.11 |
| RefreshTable | 57 | 88 | 1.53 | 28 | 39 | 1.39 |
| ScrollList | 47 | 58 | 1.23 | 33 | 31 | 0.94 |
| WorkspaceQuotes | 78 | 76 | 0.97 | 45 | 58 | 1.28 |
| WorkspaceScroll | 75 | 75 | 0.99 | 49 | 56 | 1.13 |
| WorkspaceHover | 79 | 73 | 0.92 | 49 | 55 | 1.11 |

- **At scale 2 Organza is ahead in six scenes, level in two and behind in WorkspaceHover**, where
  no process of Organza (76–82 µs) was as fast as the slowest of GPUI Fast (69–75).
- **At scale 1 it is ahead in five, level in three and behind in ScrollList**, by 2 µs.
- A difference of 3 % or less counts as level: single processes of one build differ by more.
- A first try at scale 2, with another program on the GPU for three of its five rounds, gave the
  same order in the workspace (0.99, 0.97, 0.94) and 1.02–1.37 in the other six scenes.

The main thread, frames and memory at scale 2, the median of three processes, with a library
that only hides the windows. Organza / GPUI Fast:

| Scenario | Frames a second | CPU p95, ms | Instructions p50, millions | Process CPU | Memory, MB |
| --- | --- | --- | --- | --- | --- |
| Spinner | 120 / 120 | 0.20 / 0.82 | 0.5 / 8.1 | 3 % / 10 % | 240 / 237 |
| ScrollSidebar | 120 / 120 | 0.30 / 1.08 | 0.5 / 9.3 | 4 % / 12 % | 257 / 255 |
| ScrollPage | 120 / 120 | 0.26 / 1.28 | 0.5 / 2.5 | 4 % / 6 % | 256 / 317 |
| ScrollTable | 120 / 121 | 0.27 / 1.24 | 0.9 / 13.1 | 4 % / 12 % | 257 / 272 |
| RefreshTable | 33 / 32 | 0.17 / 0.81 | – | 2 % / 6 % | 257 / 273 |
| ScrollList | 120 / 120 | 0.26 / 0.49 | 0.5 / 2.5 | 4 % / 5 % | 253 / 293 |
| WorkspaceQuotes | 64 / 47 | 0.50 / 3.16 | – | 5 % / 15 % | 260 / 321 |
| WorkspaceScroll | 120 / 120 | 0.44 / 3.46 | 1.3 / 17.4 | 4 % / 26 % | 261 / 366 |
| WorkspaceHover | 120 / 114 | 0.35 / 2.68 | 0.6 / 13.1 | 4 % / 19 % | 261 / 366 |

- **The main thread does 2–8 times less** at p95 than GPUI Fast's, and the whole process takes
  1.3–6.5 times less CPU.
- **Memory** is the same in two scenes and 6–29 % lower in seven.
- A dash: both draw fewer frames than the display has ticks there, and a median over ticks
  says nothing of a frame.
- Not measured: GPUI (Zed's). Why GPUI Fast was ahead in WorkspaceHover: see the next section,
  after which it no longer is.

### Each panel drawn once

Measured on 29 December 2026 on the same M5 Max, half an hour after the section above and in the
same way: invisible windows, GPU time per frame in µs at one clock, the median of the medians of
five processes. "Before" is the Organza of that section. GPUI Fast was not run again: its column
is the one above. Raw numbers: [`bench/results/2026-12-29-2227-gpu/`](bench/results/2026-12-29-2227-gpu/).

| Scenario | 2×, before → after | | GPUI Fast | 1×, before → after | | GPUI Fast |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 53 → 55 | +4 % | 57 | 30 → 27 | −10 % | 30 |
| ScrollSidebar | 53 → 50 | −6 % | 61 | 32 → 28 | −12 % | 32 |
| ScrollPage | 54 → 51 | −5 % | 79 | 31 → 28 | −8 % | 30 |
| ScrollTable | 67 → 57 | −14 % | 93 | 37 → 33 | −11 % | 43 |
| RefreshTable | 64 → 54 | −15 % | 88 | 26 → 23 | −14 % | 39 |
| ScrollList | 48 → 46 | −4 % | 58 | 32 → 29 | −9 % | 31 |
| WorkspaceQuotes | 76 → 66 | −14 % | 76 | 46 → 49 | +6 % | 58 |
| WorkspaceScroll | 77 → 67 | −13 % | 75 | 48 → 49 | +2 % | 56 |
| WorkspaceHover | 76 → 65 | −15 % | 73 | 49 → 51 | +5 % | 55 |

- **At scale 2 WorkspaceHover is now ahead of GPUI Fast**: its five processes took 64–67 µs, those
  of GPUI Fast 69–75. Spinner is level, 55 against 57, less than its own processes differ. The other
  eight scenes are ahead by their medians, though in ScrollPage, ScrollList and WorkspaceScroll a slow process
  of Organza took as long as a quick one of GPUI Fast.
- **At scale 1 every scene is ahead of GPUI Fast by its median**, ScrollList too: it was behind, 33
  against 31, and is now at 29. The workspace did not get faster there. See below.

What was wrong: 44 panels of the workspace, which cover 89 % of the window, were drawn twice.
The solid pass drew their middles, and the colour pass went over each whole panel again, where
the depth test threw away all but its outermost pixel. What changed:

- **A panel with straight corners, no border and edges along the pixels** is drawn to its
  edges in the solid pass, and the colour pass leaves it out.
- **The depth has 16 bits**, no longer 32. Each box of a call of the solid pass takes a number of its
  own and every other call takes one, so no two calls share a depth. A frame has 65,535 numbers, and
  a call they do not suffice for is drawn without the solid pass.
- **The clip cuts a box in the vertex shader**, not each of its pixels, the shader never discards a
  pixel, and only turned calls run the code for the smoothed cut of a turned clip.

The first pass itself is near its floor: one box over the whole window costs 134 µs where the
pass costs 141, at the GPU's low clock.

Pixels, against 08ca68f, so with the change of "Nothing drawn that the clip hides" too: 318 of
324 pictures of the showcase (54 pages, light and dark, scales 1, 1.5 and 2) are byte for byte
the same. In the other six, all of Trading workspace, 139–638 pixels differ, each by 1 of 255.

The same renderer once more, measured against 08ca68f, so for both changes together. GPU: with no
window, 60 frames a second, in µs at the clock the GPU chooses, the mean of two processes, which
differ by 5 µs at most. These times are not those of the table above, whose clock is higher. CPU: the main
thread in hidden windows at scale 2 with a 120 Hz display, the median of three processes.

| Scenario | GPU 2×, µs | | GPU 1×, µs | | CPU p50, ms | CPU p95, ms | Instructions p50, millions |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 192 → 172 | −10 % | 120 → 94 | −21 % | 0.07 → 0.06 | 0.09 → 0.09 | 0.5 → 0.4 |
| ScrollSidebar | 194 → 174 | −10 % | 124 → 98 | −21 % | 0.07 → 0.06 | 0.09 → 0.1 | 0.5 → 0.4 |
| ScrollPage | 205 → 176 | −14 % | 120 → 96 | −20 % | 0.06 → 0.06 | 0.1 → 0.09 | 0.5 → 0.4 |
| ScrollTable | 250 → 195 | −22 % | 135 → 118 | −13 % | 0.08 → 0.08 | 0.12 → 0.13 | 0.8 → 0.8 |
| RefreshTable | 246 → 194 | −21 % | 130 → 108 | −17 % | 0.02 → 0.02 | 0.08 → 0.08 | 0.1 → 0.1 |
| ScrollList | 174 → 154 | −11 % | 124 → 100 | −19 % | 0.07 → 0.08 | 0.11 → 0.12 | 0.5 → 0.5 |
| WorkspaceQuotes | 296 → 230 | −22 % | 177 → 176 | −1 % | 0.02 → 0.02 | 0.31 → 0.32 | 0.1 → 0.1 |
| WorkspaceScroll | 296 → 230 | −22 % | 188 → 176 | −6 % | 0.12 → 0.13 | 0.31 → 0.34 | 1.2 → 1.3 |
| WorkspaceHover | 294 → 230 | −22 % | 178 → 176 | −1 % | 0.07 → 0.07 | 0.24 → 0.25 | 0.6 → 0.6 |

The main thread's time per frame moves by 0.01 ms at p50 and by up to 0.03 ms at p95, the most in
WorkspaceScroll, which also runs 0.1 million more instructions. In RefreshTable and WorkspaceQuotes the p50 is that of a
tick without a frame. The table of five processes above
was measured before each call had a depth number of its own; this one has that too.

**What is not explained: scale 1.** With no window and one frame every 16 ms, a run repeats to
1 µs (`organza-perf --headless --gpu --auto --only WorkspaceHover`): 268 → 230 µs at scale 2 but
168 → 176 at scale 1. There the GPU draws the same frame at one of two speeds, 1.2–1.4 times apart, and
goes to the faster one by itself some frames after the start. The old renderer began at 203 µs
and got there after about 15 frames; the new one begins at 176 and stayed there for 1,300. So
at the same speed the new one is ahead, but a frame does not take less time. It is not the
clock of the compute units, the memory's clock, the place in memory or the window: each was
tried. Shaders that read the clip at each pixel do get the faster speed at scale 1 (138 µs) but cost
4–8 % more at scale 2, so they were not taken.

## On Windows, with a window and a GPU, against GPUI Fast and GPUI

Measured on 22 December 2026 on a desktop PC with a discrete GPU and a 240 Hz display, at
scale 1. Organza draws with its own window, Direct3D 11 renderer and text (`organza-windows`,
at ebbbc3e). *Before* is main at 2a8f49b, which drew with wgpu, winit and cosmic-text, with
two changes to `organza-perf` alone: its window opens without taking the focus, and it does
not spin for 50 ms before its first frame to set its own clock. The new build has both.
GPUI Fast is 0790213 with retained views on, GPUI is gpui-pre 0.3.7 from the same source.
Organza is built with Rust 1.98.0, the other two with 1.100.1, since they need 1.100. No
framework is patched. One command makes the tables:

```sh
python bench/windows_compare.py path/to/organza-perf.exe
```

`gpui_perf` reports no CPU time and no memory on Windows, so
[`bench/windows_compare.py`](bench/windows_compare.py) reads all programs from outside, by
the same calls:

- **One process per scene and program**, the programs taking turns within a scene, five
  rounds. A scene is read for 2 s, from 0.5 s after its first present.
- **CPU time**: `QueryProcessCycleTime`, all threads. Its cycles tick at a fixed rate, by
  which the script turns them into time.
- **Frames**: the presents of the process as the graphics kernel counts them
  (`D3DKMTQueryStatistics`). They agree with what the programs report, but for WorkspaceHover,
  where the two GPUIs present more frames than they draw.
- **GPU time**: the running time of the process on all engines, from the same call.
- **Memory**: private bytes, working set, and the GPU memory of the process.
- **Start**: from `CreateProcess` until a frame was presented and the window is shown, eight
  starts after one that does not count. A picture of the window 0.1–0.2 s later holds
  the whole page, in all four.
- The windows are 1280 × 820, not minimised, and behind the others. Their lowest 8 rows lie
  below the screen, where nothing covers them: the new window stops drawing when it is
  covered whole. Each process is told to run at full speed there.

A cell is the median of the rounds. A ratio is the median of the rounds' ratios, with the
lowest and the highest in brackets. Above 1 Organza is better. "–" means that the two draw at
different rates, so a cost per frame does not compare. All took turns in the same rounds
([`bench/results/2026-12-22-1745-windows/`](bench/results/2026-12-22-1745-windows/)). A fifth
program there is Organza at bca71db, an hour newer: it differs from ebbbc3e in nothing but
noise. An earlier run is of 5e23925, whose program has the same code as ebbbc3e
([`bench/results/2026-12-22-1641-windows/`](bench/results/2026-12-22-1641-windows/)).

| | Before | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- | --- |
| Start to the first frame shown, ms | 784 | 185 | 246 | 305 | 1.29× (1.15–1.38) | 1.65× (1.53–1.76) |
| Private bytes at rest, MB | 134 | 62.1 | 80.5 | 100 | 1.29× (1.28–1.31) | 1.61× (1.59–1.63) |
| Working set at rest, MB | 96.6 | 51.9 | 63.6 | 65.4 | 1.22× (1.22–1.23) | 1.26× (1.26–1.26) |
| Dedicated GPU memory at rest, MB | 45.5 | 22.0 | 34.1 | 29.8 | 1.55× (1.55–1.55) | 1.35× (1.35–1.35) |
| Shared GPU memory at rest, MB | 27.9 | 1.47 | 1.47 | 1.21 | 1.00× (0.96–1.04) | 0.82× (0.82–0.82) |
| CPU time at rest, ms a second | 2.34 | 2.14 | 8.76 | 28.6 | 4.10× (3.84–4.31) | 13.47× (12.52–13.79) |
| Peak private bytes over the nine scenes, MB | 157 | 69.6 | 227 | 126 | 3.26× (3.23–3.28) | 1.82× (1.80–1.83) |
| Peak working set over the nine scenes, MB | 114 | 60.4 | 168 | 91.6 | 2.78× (2.77–2.79) | 1.52× (1.52–1.52) |
| Program file, MB | 8.44 | 2.05 | 21.8 | 10.1 | 10.64× | 4.91× |

CPU time per frame, the whole process, in µs. Frames a second are Before / Organza /
GPUI Fast / GPUI:

| Scenario | Frames a second | Before | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Spinner | 240 / 240 / 240 / 168 | 295 | 209 | 1036 | 6118 | 4.94× (4.89–5.06) | – |
| ScrollSidebar | 240 / 240 / 240 / 168 | 301 | 216 | 941 | 6121 | 4.39× (4.23–4.45) | – |
| ScrollPage | 240 / 240 / 240 / 169 | 288 | 202 | 594 | 6105 | 2.94× (2.91–2.96) | – |
| ScrollTable | 240 / 240 / 240 / 240 | 393 | 272 | 1046 | 3485 | 3.87× (3.76–3.88) | 12.82× (12.53–12.95) |
| RefreshTable | 31 / 32 / 23 / 23 | 745 | 462 | 1925 | 4421 | – | – |
| ScrollList | 240 / 240 / 240 / 240 | 331 | 252 | 665 | 2871 | 2.65× (2.61–2.66) | 11.37× (11.32–11.45) |
| WorkspaceQuotes | 63 / 64 / 63 / 63 | 1059 | 610 | 3301 | 8463 | 5.43× (5.33–5.54) | 13.88× (13.60–13.91) |
| WorkspaceScroll | 240 / 240 / 240 / 169 | 547 | 380 | 2441 | 6191 | 6.41× (6.33–6.48) | – |
| WorkspaceHover | 228 / 240 / 240 / 175 | 454 | 296 | 1960 | 5891 | 6.63× (6.60–6.73) | – |

GPU time per frame, all engines, in µs:

| Scenario | Before | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 31.9 | 28.4 | 27.1 | 35.1 | 0.97× (0.89–1.06) | – |
| ScrollSidebar | 32.4 | 28.5 | 28.6 | 35.6 | 1.00× (0.98–1.27) | – |
| ScrollPage | 35.9 | 28.7 | 28.9 | 33.2 | 0.98× (0.98–1.08) | – |
| ScrollTable | 43.4 | 31.7 | 66.1 | 37.4 | 2.08× (1.80–2.20) | 1.18× (1.05–1.21) |
| RefreshTable | 50.6 | 37.0 | 66.1 | 42.3 | – | – |
| ScrollList | 34.4 | 26.6 | 30.5 | 37.5 | 1.15× (1.05–1.39) | 1.41× (1.17–1.60) |
| WorkspaceQuotes | 53.7 | 51.0 | 98.2 | 174 | 1.94× (1.53–2.09) | 3.50× (3.39–3.67) |
| WorkspaceScroll | 46.3 | 40.5 | 91.4 | 163 | 2.13× (1.92–2.81) | – |
| WorkspaceHover | 44.6 | 38.1 | 87.4 | 165 | 2.35× (2.02–2.61) | – |

Memory 2.5 s into a scene, in MB, Before / Organza / GPUI Fast / GPUI:

| Scenario | Private bytes | Working set | Dedicated GPU memory | Shared GPU memory |
| --- | --- | --- | --- | --- |
| Spinner | 149 / 62.0 / 81.0 / 101 | 96.3 / 52.0 / 64.5 / 66.7 | 45.5 / 22.0 / 34.1 / 29.8 | 27.9 / 1.35 / 1.54 / 1.39 |
| ScrollSidebar | 150 / 62.2 / 103 / 102 | 96.8 / 51.9 / 70.4 / 67.5 | 45.5 / 22.0 / 50.2 / 29.8 | 27.9 / 1.49 / 2.81 / 2.04 |
| ScrollPage | 150 / 62.3 / 113 / 101 | 96.4 / 51.9 / 72.1 / 66.5 | 45.5 / 22.0 / 58.2 / 29.8 | 27.9 / 0.86 / 2.07 / 1.33 |
| ScrollTable | 144 / 61.7 / 105 / 102 | 99.3 / 52.3 / 87.6 / 67.2 | 45.5 / 22.0 / 34.1 / 29.7 | 27.9 / 1.54 / 2.21 / 1.57 |
| RefreshTable | 141 / 61.7 / 84.0 / 101 | 96.8 / 52.1 / 68.4 / 66.1 | 45.5 / 22.0 / 34.1 / 29.8 | 27.9 / 1.41 / 2.21 / 1.57 |
| ScrollList | 141 / 62.7 / 89.8 / 102 | 96.3 / 52.2 / 74.4 / 67.4 | 45.5 / 22.3 / 34.1 / 29.8 | 27.9 / 1.31 / 1.70 / 1.54 |
| WorkspaceQuotes | 169 / 70.6 / 138 / 120 | 103 / 59.4 / 123 / 85.4 | 45.5 / 22.7 / 34.2 / 50.4 | 30.2 / 2.04 / 5.79 / 5.02 |
| WorkspaceScroll | 169 / 70.1 / 175 / 120 | 105 / 59.0 / 153 / 85.2 | 45.5 / 22.8 / 34.2 / 50.4 | 27.9 / 2.07 / 5.55 / 5.40 |
| WorkspaceHover | 169 / 69.2 / 137 / 121 | 105 / 58.0 / 121 / 87.0 | 45.5 / 22.8 / 34.2 / 50.4 | 28.9 / 1.80 / 5.55 / 6.18 |

### What the numbers say on Windows

- **Start** takes 185 ms against 784 before, 1.29 times less than GPUI Fast's and 1.65 times
  less than GPUI's.
- **Memory** at rest is less than half of what it was: 62 MB of private bytes against 134, and
  22 MB of dedicated GPU memory against 45.5. Both are less than either GPUI's, at rest and in
  every scene.
- **CPU time per frame** is 2.6–6.6 times less than GPUI Fast's in the eight scenes that
  compare, and 24–42 % less than before in all nine. In WorkspaceHover GPUI Fast shows about 12
  frames a second that it did not draw anew, which makes its cost look smaller.
- **Frames a second**: Organza holds 240 in all seven scenes that ask for it. WorkspaceHover
  drew 228 before.
- **GPU time** is about half of GPUI Fast's in ScrollTable and the workspace. It is less than
  before in every scene, by 5–27 %.
- **The program file** is 2.05 MB against 8.44, since wgpu, winit and cosmic-text are gone.

### Where Organza is not ahead

1. **Shared GPU memory at rest**: 1.47 MB against GPUI's 1.21, the same in every round of both
   runs. It equals GPUI Fast's. The build of 099c5a1 takes **0.7 MB**, and is ahead: it asks the
   driver for no threads of its own. Six starts of each program, read by
   `bench/windows_memory.py` with the display off
   ([`bench/results/2026-12-22-1935-windows-rest/`](bench/results/2026-12-22-1935-windows-rest/)):
   private bytes 60.2 / 80.4 / 99.6 MB, dedicated GPU memory 22.0 / 34.1 / 29.8, shared
   0.7 / 1.4 / 1.2 for Organza / GPUI Fast / GPUI. The two GPUIs read there as in the table above.
2. **GPU time in Spinner, ScrollSidebar and ScrollPage** equals GPUI Fast's: 28.4 µs against
   27.1, 28.5 against 28.6, and 28.7 against 28.9. Of the ten rounds of both runs Organza was
   ahead in four, eight and three. **It is ahead in all three since**: see the next section.

Not behind, but the largest part of what is left to save: in Spinner and ScrollTable more than
half of Organza's CPU time is a thread of the GPU's driver, 0.14 and 0.15 ms a frame, where
the window's own thread takes 0.07 and 0.12. GPUI Fast has the same thread, at 0.15 and 0.19.
It was read in one run of each scene.

### Once a GPU draws only what changed

Three hours later on the same PC and the discrete GPU, four rounds. Since 099c5a1 the driver has no
threads of its own, and since 58b38ac a frame draws only the rectangle around what changed. The run
does not name its commit, which is one after those two. The two GPUIs are the same programs
([`bench/results/2026-12-22-2058-windows/`](bench/results/2026-12-22-2058-windows/)). A cell is
Organza / GPUI Fast / GPUI:

| Scenario | CPU time per frame, µs | GPU time per frame, µs | GPU time, GPUI Fast ÷ Organza |
| --- | --- | --- | --- |
| Spinner | 149 / 1040 / 6077 | 23.1 / 39.8 / 40.2 | 1.74× (1.40–1.88) |
| ScrollSidebar | 163 / 940 / 6110 | 24.3 / 41.9 / 44.3 | 1.61× (1.46–1.89) |
| ScrollPage | 155 / 603 / 6099 | 25.3 / 31.0 / 41.4 | 1.22× (1.02–1.40) |
| ScrollTable | 214 / 1035 / 3485 | 30.9 / 68.3 / 41.6 | 2.19× (2.14–2.27) |
| RefreshTable | 408 / 1947 / 4362 | 34.9 / 69.1 / 50.1 | – |
| ScrollList | 189 / 661 / 2878 | 29.1 / 38.9 / 40.9 | 1.34× (1.17–1.59) |
| WorkspaceQuotes | 568 / 3315 / 8376 | 49.1 / 114 / 180 | 2.30× (1.97–2.41) |
| WorkspaceScroll | 328 / 2452 / 6390 | 35.6 / 98.4 / 186 | 2.56× (2.41–3.34) |
| WorkspaceHover | 250 / 1940 / 6058 | 32.7 / 113 / 182 | 3.43× (3.16–3.59) |

- **GPU time is less than GPUI Fast's in all eight scenes that compare**, by 1.22 to 3.43 times, and
  less than GPUI's in the three that compare. CPU time is 3.5–7.8 times less than GPUI Fast's.
- Start takes 190 ms against 252 and 350, private bytes at rest are 59.9 MB against 80.2 and 100,
  and shared GPU memory is 0.71 MB against 1.47 and 1.20.
- Drawing the rectangle takes 5–9 % more CPU time than drawing the whole frame, which the same run
  measured too, for up to 23 % less GPU time.

### The integrated GPU and WARP

The same script on throwaway builds of the four, which take the adapter that an environment
variable names and are otherwise the same. Organza's is of 5e23925, the same code. Four starts,
three rounds on the integrated GPU and two on WARP, the software adapter of Windows
([`bench/results/2026-12-22-1653-windows-integrated/`](bench/results/2026-12-22-1653-windows-integrated/),
[`bench/results/2026-12-22-1703-windows-warp/`](bench/results/2026-12-22-1703-windows-warp/)).
A cell is Before / Organza / GPUI Fast / GPUI.

The integrated GPU. The display hangs on the discrete one, so every frame is copied across,
for all four, and the GPU time holds that copy:

| Scenario | Frames a second | CPU time per frame, ms | GPU time per frame, µs |
| --- | --- | --- | --- |
| Spinner | 240 / 240 / 240 / 154 | 2.13 / 0.34 / 1.21 / 6.66 | 1835 / 1859 / 1769 / 2259 |
| ScrollSidebar | 240 / 240 / 240 / 154 | 2.13 / 0.35 / 1.11 / 6.67 | 1836 / 1833 / 1768 / 2189 |
| ScrollPage | 240 / 240 / 240 / 153 | 2.11 / 0.34 / 0.75 / 6.69 | 1841 / 1825 / 1792 / 2168 |
| ScrollTable | 240 / 240 / 240 / 240 | 2.07 / 0.42 / 1.21 / 3.57 | 1944 / 1822 / 1871 / 1821 |
| RefreshTable | 31 / 32 / 23 / 23 | 31.7 / 0.68 / 2.09 / 4.50 | 2608 / 2335 / 2580 / 2485 |
| ScrollList | 240 / 240 / 240 / 240 | 2.28 / 0.38 / 0.82 / 2.97 | 1828 / 1679 / 1760 / 1762 |
| WorkspaceQuotes | 63 / 64 / 63 / 63 | 15.7 / 0.80 / 3.50 / 8.50 | 2443 / 2407 / 2475 / 4146 |
| WorkspaceScroll | 240 / 240 / 240 / 151 | 1.78 / 0.53 / 2.67 / 6.85 | 1956 / 1774 / 1809 / 3663 |
| WorkspaceHover | 216 / 240 / 240 / 152 | 2.42 / 0.44 / 2.15 / 6.69 | 1975 / 1742 / 1818 / 3651 |

- Start takes 223 ms against 913 before, 274 for GPUI Fast and 362 for GPUI. Private bytes at
  rest are 110 MB against 198, 134 and 158.
- At rest the old Organza kept a core busy. The new one takes 2.4 ms a second, 3.7 times
  less than GPUI Fast.
- **Behind: GPU time in Spinner, ScrollSidebar and ScrollPage**, 2–4 % more than GPUI Fast's,
  in every round. In ScrollTable it equals GPUI's.

WARP:

| Scenario | Frames a second | CPU time per frame, ms | GPU time per frame, µs |
| --- | --- | --- | --- |
| Spinner | 238 / 240 / 240 / 113 | 3.05 / 0.21 / 3.34 / 53.1 | 2324 / 68.5 / 459 / 8818 |
| ScrollSidebar | 34 / 240 / 240 / 111 | 71.0 / 6.60 / 6.72 / 53.3 | 29361 / 1672 / 1191 / 8989 |
| ScrollPage | 123 / 240 / 240 / 113 | 44.1 / 6.46 / 9.27 / 52.8 | 8148 / 1688 / 1734 / 8858 |
| ScrollTable | 76 / 240 / 240 / 96 | 78.7 / 8.55 / 15.7 / 62.3 | 13107 / 1779 / 2403 / 10463 |
| RefreshTable | 31 / 32 / 22 / 23 | 12.1 / 2.78 / 15.5 / 63.8 | 4498 / 452 / 2437 / 10069 |
| ScrollList | 79 / 240 / 239 / 122 | 78.2 / 5.59 / 5.70 / 47.7 | 12741 / 1462 / 986 / 8196 |
| WorkspaceQuotes | 32 / 64 / 63 / 43 | 111 / 13.4 / 16.9 / 104 | 31477 / 2320 / 2591 / 17248 |
| WorkspaceScroll | 30 / 240 / 215 / 53 | 130 / 5.75 / 14.6 / 102 | 33434 / 1059 / 2129 / 18194 |
| WorkspaceHover | 32 / 240 / 211 / 54 | 113 / 5.20 / 8.73 / 101 | 31448 / 986 / 1171 / 18069 |

- Organza holds 240 frames a second in all seven scenes that ask for it, where it drew 30–123
  in six of them before. GPUI Fast draws 215 in WorkspaceScroll and 211 in WorkspaceHover.
- Start takes 71 ms against 985 before, 117 for GPUI Fast and 181 for GPUI. Private bytes at
  rest are 17 MB against 90, 51 and 56.
- **Behind: the adapter's time in ScrollList and ScrollSidebar**, 1.5 and 1.4 times GPUI
  Fast's. The CPU time of the whole process, which holds that work, is about equal there.

WARP again the same evening, three rounds, once a scroll moves the pixels that are there (4cfced0 and
7f6ca4c; [`bench/results/2026-12-22-2111-windows-warp/`](bench/results/2026-12-22-2111-windows-warp/)).
A cell is Organza / GPUI Fast / GPUI:

| Scenario | Frames a second | CPU time per frame, ms | GPU time per frame, µs |
| --- | --- | --- | --- |
| Spinner | 240 / 240 / 113 | 0.20 / 3.36 / 53.2 | 71.6 / 473 / 8847 |
| ScrollSidebar | 240 / 240 / 112 | 0.97 / 6.67 / 53.3 | 318 / 1176 / 8907 |
| ScrollPage | 240 / 240 / 114 | 0.89 / 9.12 / 52.8 | 413 / 1696 / 8738 |
| ScrollTable | 240 / 240 / 96 | 8.56 / 15.7 / 62.3 | 1781 / 2400 / 10416 |
| RefreshTable | 32 / 24 / 23 | 1.90 / 15.1 / 64.2 | 337 / 2179 / 10086 |
| ScrollList | 240 / 240 / 122 | 3.99 / 5.77 / 47.8 | 1191 / 898 / 8168 |
| WorkspaceQuotes | 64 / 63 / 43 | 9.01 / 16.7 / 104.0 | 1636 / 2521 / 17124 |
| WorkspaceScroll | 240 / 213 / 55 | 4.05 / 14.7 / 102.0 | 825 / 2119 / 17664 |
| WorkspaceHover | 240 / 209 / 56 | 2.99 / 8.95 / 100.9 | 666 / 1196 / 17700 |

- Of the two scenes that were behind, ScrollSidebar is 3.7 times ahead. **Still behind: the adapter's time
  in ScrollList**, 1191 µs against 898. The CPU time of the whole process is 1.45 times less there.
- Since 29 December a scrolled list draws half as many pixels, and a scrolled table, which was
  drawn whole, a tenth: 32,000 and 105,000 of the window's 1,050,000 in a frame. This was counted
  on a Mac by the code that all systems share. The next section has the time on WARP.

### WARP and a discrete GPU, 30 December 2026

The same script on a PC with 16 threads and a discrete GPU, through a remote session: 6c79934
against main at 7bfd57a, GPUI Fast (0790213) and GPUI (gpui-pre 0.3.7). Three rounds of 180 ticks
a scene, six starts. All four are throwaway builds that take the adapter which an environment
variable names. Three things make these numbers no match for the tables above:

- The remote session shows 32 frames a second, so no program draws more. The tables tell what a
  frame costs, not how many a program could draw.
- Another program used about a third of the GPU all the time, and it could not be stopped.
- With the GPU, Windows counts two presents in this session for each frame that a program draws,
  for all four alike. The table below has the cost of a drawn frame, which is twice the number in
  the raw report.

The tables were read from the screen of that PC, so there is a summary and no report of single runs:
[`2026-12-30-0246-windows-warp`](bench/results/2026-12-30-0246-windows-warp/) and, with the GPU,
[`2026-12-30-0302-windows`](bench/results/2026-12-30-0302-windows/) and two repeats,
[`2026-12-30-0321-windows`](bench/results/2026-12-30-0321-windows/) and
[`2026-12-30-0341-windows`](bench/results/2026-12-30-0341-windows/). A cell is
Organza / GPUI Fast / GPUI.

WARP, without a video card:

| Scenario | Frames a second | CPU time per frame, ms | GPU time per frame, µs | Private bytes, MB |
| --- | --- | --- | --- | --- |
| Spinner | 32 / 32 / 32 | 0.28 / 5.29 / 77.0 | 116 / 539 / 5758 | 20 / 59 / 58 |
| ScrollSidebar | 32 / 32 / 32 | 0.98 / 10.8 / 77.6 | 363 / 851 / 6070 | 18 / 73 / 56 |
| ScrollPage | 32 / 32 / 32 | 0.90 / 14.1 / 77.2 | 528 / 1490 / 6013 | 16 / 77 / 57 |
| ScrollTable | 32 / 32 / 32 | 2.42 / 23.0 / 91.3 | 697 / 1981 / 7282 | 19 / 67 / 56 |
| RefreshTable | 31 / 22 / 22 | 1.56 / 25.0 / 91.8 | 297 / 2009 / 7361 | 20 / 59 / 56 |
| ScrollList | 32 / 32 / 32 | 1.07 / 9.65 / 70.7 | 566 / 951 / 5762 | 21 / 66 / 56 |
| WorkspaceQuotes | 32 / 32 / 32 | 13.7 / 25.5 / 164.3 | 1855 / 3496 / 13472 | 36 / 108 / 86 |
| WorkspaceScroll | 32 / 32 / 32 | 14.1 / 21.9 / 164.6 | 2016 / 2228 / 13541 | 38 / 131 / 88 |
| WorkspaceHover | 32 / 32 / 32 | 14.8 / 25.8 / 172.3 | 2189 / 3383 / 14638 | 38 / 107 / 86 |

- Organza is ahead in every scene, in the processor's time, the adapter's time and memory. The two
  scenes that were behind are ahead: the adapter's time in ScrollList is 566 µs against 951, and
  ScrollTable takes 2.4 ms of the processor against 12.7 on main.
- The smallest leads: WorkspaceScroll, 1.11 times in the adapter's time, and the start, 71 ms
  against GPUI Fast's 76 and GPUI's 141.
- Private bytes at rest are 17 MB against 57 and 56. At the peak of a tour through all scenes they
  are 48 against 180 and 92.

The discrete GPU:

| Scenario | Frames a second | CPU time per frame, ms | GPU time per frame, µs | Private bytes, MB |
| --- | --- | --- | --- | --- |
| Spinner | 32 / 32 / 32 | 0.19 / 1.35 / 6.95 | 170 / 190 / 195 | 57 / 79 / 100 |
| ScrollSidebar | 32 / 32 / 32 | 0.21 / 1.82 / 7.22 | 193 / 210 / 212 | 58 / 86 / 99 |
| ScrollPage | 32 / 32 / 32 | 0.20 / 1.08 / 6.88 | 190 / 192 / 196 | 57 / 107 / 99 |
| ScrollTable | 32 / 32 / 32 | 0.28 / 1.70 / 4.06 | 202 / 304 / 210 | 57 / 91 / 100 |
| RefreshTable | 31 / 22 / 22 | 0.24 / 1.67 / 4.13 | 188 / 256 / 212 | 57 / 83 / 100 |
| ScrollList | 32 / 32 / 32 | 0.23 / 1.03 / 3.38 | 194 / 202 / 204 | 58 / 87 / 100 |
| WorkspaceQuotes | 32 / 32 / 32 | 0.56 / 4.49 / 10.0 | 236 / 316 / 470 | 64 / 133 / 118 |
| WorkspaceScroll | 32 / 32 / 32 | 0.69 / 5.09 / 10.6 | 266 / 318 / 482 | 65 / 154 / 119 |
| WorkspaceHover | 32 / 32 / 32 | 0.58 / 4.31 / 9.93 | 250 / 312 / 476 | 64 / 130 / 118 |

- Organza takes 4.5–9 times less of the processor than GPUI Fast in the eight scenes that compare,
  and 15–36 times less than GPUI. The start takes 156 ms against 193 and 262. Private bytes at
  rest are 57 MB against 79 and 98, dedicated GPU memory 22 against 34 and 30.
- **About level: GPU time in ScrollPage, ScrollList and ScrollSidebar**, 3–9 % less than GPUI
  Fast's and 4–10 % less than GPUI's. Five more rounds of six scenes gave 4–14 % and 4–11 %, and in
  ScrollSidebar some of them went the other way.
- Against main nothing changed on a GPU. The first run had 7 % more processor time in ScrollSidebar
  and 6 % more GPU time in WorkspaceScroll. The repeats, five and eight rounds, have 1 % less and
  4 % more, with rounds on both sides.

### What this does not show

- **Different rates.** GPUI's timers land on the system's 15.6 ms grid, so `gpui_perf` gets its
  33 ms refresh at 23 a second and Organza at 32. For the quotes the script sets
  `GPUI_PERF_STREAM_MS=15`, and all draw 63 a second. At its own 16 ms `gpui_perf` draws 35.
- **The GPU's clock.** Where little is drawn, as in RefreshTable and at rest, it falls to
  under a fifth about three seconds after the first frame, whichever program draws. A frame
  then takes up to ten times as long. The reading ends before that.
- **Memory of a window that nobody sees.** The new Organza gives memory back when its window
  is covered or minimised. The numbers here are of a window that counts as seen.
- The system's compositor draws the window to the screen for all, and its share is not
  counted. Nor is the energy.
- The time per frame has no p50 and p95 here: `gpui_perf` does not report them on Windows, and
  from outside only sums can be read.
- Organza's compiler is older than the other two's. In the test without a window above,
  the newer one changed its CPU time by 3 % at most.
- **Start differs between runs by 6 to 13 %**. Compare within one run only.
- One PC, with its usual programs open. No build and no other measurement ran beside this one,
  and the script waits while the screen is locked or off, where GPUI Fast draws nothing.

### Before: wgpu, winit and cosmic-text

What the losses of the *Before* column came from, measured on the same day on throwaway
builds with time marks or by sampling the process from outside. Two runs of all nine scenes
before the change, with the windows covered:
[`bench/results/2026-12-22-1350-windows/`](bench/results/2026-12-22-1350-windows/) and
[`bench/results/2026-12-22-1521-windows/`](bench/results/2026-12-22-1521-windows/). The other
two adapters:
[`bench/results/2026-12-22-1550-windows-integrated/`](bench/results/2026-12-22-1550-windows-integrated/)
and [`bench/results/2026-12-22-1558-windows-warp/`](bench/results/2026-12-22-1558-windows-warp/).

1. **Start.** The median of five starts; nearly all of it is CPU time.

   | Step | ms |
   | --- | --- |
   | Until the window is made | 23 |
   | `wgpu::Instance` | 13 |
   | `request_adapter` | 305 |
   | `request_device` | 26 |
   | Shader module, pipelines and atlases | 293 |
   | Swap chain | 3 |
   | System fonts | 19 |
   | Page | 11 |
   | First layout | 40 |
   | First present | 12 |

   - `request_adapter` makes a Direct3D 12 device on each of the three adapters, WARP among
     them. The same calls alone take 195 + 110 + 3 ms. On the discrete GPU alone a Direct3D 12
     device takes 178 ms and a Direct3D 11 one 148.
   - The pipelines are compiled from source on every start: 36 % of the samples of a whole
     start fall into `d3dcompiler_47.dll`, about 280 ms. Both GPUIs carry compiled shaders.
   - Of the last 60 ms before the first frame about a third goes into opening and mapping files
     and a third into the graphics kernel, which makes and frees GPU memory: the process grows
     from 45 to 73 MB of it and comes back.
2. **Memory.** The device and what wgpu keeps with it make up the gap:

   | MB | Private | Dedicated GPU | Shared GPU |
   | --- | --- | --- | --- |
   | A bare Direct3D 12 device on the discrete GPU | 69 | 14.8 | 7.6 |
   | A bare Direct3D 11 device there | 49 | 12.5 | 0.7 |
   | What wgpu's `request_device` adds to the first | 37 | 17.5 | 16.4 |
   | The swap chain, the same in GPUI Fast | 0 | 13 | 0 |

   About 26 MB of Organza's private bytes go back to the system three seconds after the first
   frame. The table at rest is read after that, the one in the scenes before.
3. **Frames a second in WorkspaceHover.** The window waited 16.7 ms after a step that drew
   nothing, on any display. With 4.2 ms the scene drew 239.6 frames a second at the same cost
   per frame.
4. **A busy core on the integrated GPU.** One thread of that GPU's Direct3D 12 driver waited
   and slept in turns without end: at rest it took 0.99 of a core and Organza's own thread less
   than 0.01. A bare Direct3D 12 device with a queue and a swap chain without a window, which
   presents empty frames, does not start it. What in wgpu's or Organza's use of it did was not
   found.
5. **WARP.** The whole layer that scrolled was drawn again, and the whole window once more than
   15 % of it changed, where GPUI Fast copies what a scroll moved. How much of the gap that
   made was not measured.

## Size

`bench/size.sh`, with Organza at tag v0.10.0 and the same two `gpui_perf`
binaries as above. The line counts include tests:

| Binary | As built | Stripped | Crates linked (macOS) | Framework lines |
| --- | --- | --- | --- | --- |
| organza-perf | 1.49 MB | 1.19 MB | 22 | 20,602 (organza, organza-macos) |
| gpui_perf, GPUI Fast | 19.47 MB | 15.61 MB | 358 | 207,062 (gpui, gpui_macos, gpui_apple, gpui_platform, gpui_wgpu) |
| gpui_perf, upstream GPUI | 8.82 MB | 6.73 MB | 342 | not counted |

The two showcases hold the same pages, so the binaries compare like for
like: Organza's is 13× smaller than GPUI Fast's and 5.7× smaller than GPUI's,
stripped.

## Effects: what a polished page costs

`organza-perf --gallery` is a landing page in the style of a React and
Tailwind site: 65 nodes with soft shadows, linear gradients, and buttons
and cards whose shadow and border ease over 200 ms on hover.
`--gallery --auto` moves the pointer to the next button or card every 12
frames, so a transition runs on every frame, and measures 600 frames after
30 warm-up frames. `--plain` is the same layout with flat colours, no
shadows and no transitions: it redraws only when the hover changes. Both
modes tick at the display's rate, as the showcase scenarios do. Medians of
three rounds, in [`gallery-2026-12-02`](bench/results/gallery-2026-12-02/):

| mode | frames drawn a second | main-thread CPU | CPU per frame p50 / p95 / p99 (ms) | patches per drawn frame |
|---|---|---|---|---|
| effects | 237 | 1.2% | 0.043 / 0.082 / 0.103 | 5 |
| plain | 20 | 1.0% | 0.030 / 0.121 / 0.145 | 2 |

Animating the page on every frame at 240 Hz costs 0.013 ms per frame more
than ticking the flat page, about 0.3% of the 4.2 ms frame budget. Hover
and transitions are patches of a few instances: no layout, no re-encode.

## Stability

- **Soak.** `bench/soak.sh` runs each showcase with `--demo` for 10 minutes
  and samples its footprint and CPU time from outside every 15 s. `--demo`
  scrolls the sidebar, a page, the table and the list in turn, 6 s each,
  building and dropping the table and the list, in both showcases. Raw
  samples: [`bench/results/soak-2026-12-02/`](bench/results/soak-2026-12-02/).

  | | Footprint min–max | First third → last third | CPU |
  | --- | --- | --- | --- |
  | Organza | 206–213 MB | 212 → 213 MB (+1.0 MB) | 7.2% of a core |
  | GPUI Fast | 220–288 MB | 253 → 272 MB (+18.8 MB) | 17.9% |
  | GPUI | 201–207 MB | 206 → 207 MB (+1.6 MB) | 57.4% |

  Organza's footprint reaches 212.7 MB in the first minute and stays within
  0.5 MB of it for the other nine. GPUI Fast's swings by 20 MB as pages
  change, and its low points rise from 243 to 267 MB.
- **Differential fuzz.** `incremental_frames_match_a_full_rebuild` builds a
  random tree, applies 40 random edits (colours, opacity, sizes, padding,
  text, appended and removed subtrees, display toggles, scrolling, hover,
  clips) and after each frame checks that the incremental result, instance
  by instance, equals laying out and encoding everything from scratch. It
  runs 60 seeds in `cargo test`; 20,000 seeds pass with
  `ORGANZA_FUZZ_SEEDS=20000`.
- **No unsafe code in the core.** `organza` is `#![forbid(unsafe_code)]`. The
  unsafe calls are in `organza-macos`, at the AppKit, Metal and Core Text
  boundary.

## How the runs match

| | `gpui_perf --auto` | `organza-perf --auto` |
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
| Timers | status bar 500 ms, unread count 2 s, table refresh 33 ms, spinner 800 ms, quote stream 16 ms (sleep, then tick) | same; the next quote tick counts from when the last was due |
| Content | 245 sidebar pages, 24 component sections, 5,000 table rows of 8 columns, 5,000 messages; a workspace of 200 symbols, 6 panels and the same quote formulas | same text, sizes and colours |
| Table and watchlist cells | `overflow_hidden`, `whitespace_nowrap` | same |
| Workspace hover | the pointer walks the watchlist rows and back | same |

## Known differences

- **Tooltips** are not built in Organza's showcase. No scenario shows one.
- **Retention toggle.** GPUI Fast can turn its retained views off
  (`--retention off`). Organza has no such switch: the tree is always retained.
- **Workspace.** Organza builds what the workspace draws. It leaves out what
  `gpui_perf` builds but does not draw: 16 hidden tab panels, which only
  count events there, and empty canvases (selection, overlay, bounds and the
  search field's input handler). Panels grow from a zero basis where
  `gpui_perf` fixes `flex_basis`; the layout is the same. Panel contents and
  the status bar get `.layer()` where `gpui_perf` uses `cached()`. Tabs do
  not switch. The stream ticks with the frames, at most one tick a frame:
  60 ticks a second on a 60 Hz display, where `gpui_perf` gets about 62.
- **Memory floor.** An empty Organza window that draws frames already has a
  180 MB footprint, 145 MB of it the system's graphics memory for the window
  and its drawables. GPUI's footprint has the same floor, so memory differs
  by tens of MB at most in these scenes and is not a claim.

## Run it yourself

```sh
cargo build --release -p organza-perf
# gpui_perf from https://github.com/longbridge/gpui-fast (measured at f0a91cf),
# built twice: as is (GPUI Fast), and with `--no-default-features --features
# upstream` (Zed's GPUI, the gpui-pre snapshot of zed a36d4850).
ORGANZA=target/release/organza-perf \
GPUI_FAST=path/to/gpui_perf_fast \
GPUI_UPSTREAM=path/to/gpui_perf_upstream \
ROUNDS=5 bench/compare.sh
# Sizes: the same variables, plus GPUI_SRC=path/to/gpui-fast.
bench/size.sh
# On macOS: the Metal renderer's own GPU time per frame, no window.
target/release/organza-perf --headless --auto --gpu
# No window, on Linux, macOS or Windows; also writes JSON.
target/release/organza-perf --headless --auto --json report.json
python3 bench/ci_summary.py report.json
# On Windows, with windows: all three from outside the process. DIR holds the two
# gpui_perf as gpui-fast.exe and gpui.exe; further builds of organza-perf may follow.
python bench/windows_compare.py target/release/organza-perf.exe --rivals DIR
# Ten-minute soak of one showcase.
bench/soak.sh organza target/release/organza-perf 10 15
# The effects gallery, with and without effects, and a PNG of it.
target/release/organza-perf --gallery --auto --frames 600
target/release/organza-perf --gallery --auto --frames 600 --plain
target/release/organza-perf --gallery --shoot gallery.png --light --hover card2
```

Each run opens a window and must be able to draw on screen. On macOS, a
binary started from a terminal can open windows; if it cannot, put it in an
app bundle. Leave the machine idle and on power while it runs.
