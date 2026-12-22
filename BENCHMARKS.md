# Benchmarks

Organza is measured against GPUI Fast (longbridge/gpui-fast, retained views on)
and upstream GPUI (Zed's) with the showcase benchmark of GPUI Fast,
`gpui_perf --auto`. `organza-perf --auto` rebuilds that showcase in Organza and
runs the same scenarios the same way. The numbers below come from
`bench/compare.sh`, which runs the three in turn, several rounds, on one
machine, and keeps every report in `bench/results/`.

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
through `organza-desktop`'s wgpu renderer (Vulkan on Linux, Metal on macOS, DX12 on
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

## On Windows, with a window and a GPU, against GPUI Fast and GPUI

Measured on 22 December 2026 on a desktop PC with a discrete GPU and a 240 Hz display, at
scale 1. Organza is main (2a8f49b) with two changes to `organza-perf` alone: its window
opens without taking the focus, and it no longer spins for 50 ms before its first frame to
set its own clock. GPUI Fast is 0790213 with retained views on, GPUI is gpui-pre 0.3.7 from
the same source. Organza is built with Rust 1.98.0, the other two with 1.100.1, since they
need 1.100. No framework is patched. One command makes the tables:

```sh
python bench/windows_compare.py path/to/organza-perf.exe
```

`gpui_perf` reports no CPU time and no memory on Windows, so
[`bench/windows_compare.py`](bench/windows_compare.py) reads all three programs from outside,
by the same calls:

- **One process per scene and program**, the programs taking turns within a scene, five
  rounds. A scene is read for 2 s, from 0.5 s after its first present.
- **CPU**: `QueryProcessCycleTime`, all threads. The cycles tick at the processor's fixed
  rate, so they are time and not work: a million is about 0.24 ms here.
- **Frames**: the presents of the process as the graphics kernel counts them
  (`D3DKMTQueryStatistics`). They agree with what the programs report, but for WorkspaceHover,
  where the two GPUIs present more frames than they draw.
- **GPU time**: the running time of the process on all engines, from the same call.
- **Memory**: private bytes, working set, and the GPU memory of the process.
- **Start**: from `CreateProcess` to the first present, eight starts after one that does not
  count. A picture of the window right after that present holds the page, in all three.
- The windows are 1280 × 820, not minimised, and behind the others. Each process is told to
  run at full speed there.

A cell is the median of the rounds. A ratio is the median of the rounds' ratios, with the
lowest and the highest in brackets. Above 1 Organza is better. "–" means that the two draw at
different rates, so a cost per frame does not compare. The whole was run twice on the same
day. The tables are the second run
([`bench/results/2026-12-22-1521-windows/`](bench/results/2026-12-22-1521-windows/)); where
the first
([`bench/results/2026-12-22-1350-windows/`](bench/results/2026-12-22-1350-windows/), before the
change to the clock) said something else, the text says so.

| | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Start to the first present, ms | 735 | 234 | 312 | 0.31× (0.29–0.33) | 0.42× (0.39–0.47) |
| Private bytes at rest, MB | 125 | 80.4 | 100 | 0.65× (0.64–0.65) | 0.80× (0.80–0.81) |
| Working set at rest, MB | 96.8 | 63.6 | 65.4 | 0.66× (0.65–0.66) | 0.68× (0.67–0.68) |
| Dedicated GPU memory at rest, MB | 45.5 | 34.1 | 29.8 | 0.75× (0.75–0.75) | 0.65× (0.65–0.65) |
| Shared GPU memory at rest, MB | 27.9 | 1.54 | 1.21 | 0.06× (0.06–0.06) | 0.04× (0.04–0.04) |
| CPU at rest, million cycles a second | 9.82 | 36.2 | 119 | 3.68× (3.62–4.03) | 12.17× (11.79–13.95) |
| Peak private bytes over the nine scenes, MB | 158 | 226 | 126 | 1.44× (1.42–1.46) | 0.80× (0.79–0.80) |
| Peak working set over the nine scenes, MB | 113 | 169 | 91.2 | 1.49× (1.47–1.51) | 0.81× (0.80–0.81) |
| Program file, MB | 8.44 | 21.8 | 10.1 | 2.59× | 1.19× |

CPU per frame, the whole process, in million cycles:

| Scenario | Frames a second: Organza / GPUI Fast / GPUI | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- | --- |
| Spinner | 240 / 240 / 169 | 1.25 | 4.37 | 25.5 | 3.49× (3.46–3.54) | – |
| ScrollSidebar | 240 / 240 / 168 | 1.27 | 3.93 | 25.6 | 3.08× (3.07–3.15) | – |
| ScrollPage | 240 / 240 / 169 | 1.21 | 2.48 | 25.6 | 2.04× (2.04–2.09) | – |
| ScrollTable | 240 / 240 / 240 | 1.64 | 4.38 | 14.6 | 2.66× (2.64–2.70) | 8.89× (8.81–8.98) |
| RefreshTable | 31 / 23 / 23 | 2.93 | 8.27 | 18.5 | – | – |
| ScrollList | 240 / 240 / 240 | 1.39 | 2.79 | 12.0 | 2.01× (1.97–2.04) | 8.60× (8.54–8.80) |
| WorkspaceQuotes | 63 / 63 / 63 | 4.52 | 13.9 | 35.0 | 3.08× (2.94–3.28) | 7.77× (7.27–8.22) |
| WorkspaceScroll | 240 / 240 / 168 | 2.30 | 10.2 | 26.0 | 4.43× (4.42–4.55) | – |
| WorkspaceHover | 228 / 240 / 174 | 1.89 | 8.25 | 24.7 | – | – |

GPU time per frame, in µs:

| Scenario | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 36.6 | 30.3 | 35.4 | 0.87× (0.72–1.16) | – |
| ScrollSidebar | 36.2 | 30.2 | 33.2 | 0.91× (0.78–1.08) | – |
| ScrollPage | 33.6 | 30.2 | 35.6 | 0.99× (0.78–1.01) | – |
| ScrollTable | 40.7 | 62.7 | 41.9 | 1.67× (1.27–1.84) | 0.96× (0.87–1.36) |
| RefreshTable | 51.5 | 59.0 | 47.7 | – | – |
| ScrollList | 32.7 | 34.7 | 37.1 | 1.19× (0.85–1.34) | 1.07× (0.98–1.45) |
| WorkspaceQuotes | 51.5 | 104 | 172 | 2.03× (1.62–2.24) | 3.33× (3.28–3.35) |
| WorkspaceScroll | 46.2 | 93.4 | 181 | 2.02× (1.77–2.44) | – |
| WorkspaceHover | 46.4 | 91.8 | 167 | – | – |

Memory 2.5 s into a scene, in MB:

| Scenario | Private bytes: Organza / GPUI Fast / GPUI | Working set | Dedicated GPU memory |
| --- | --- | --- | --- |
| Spinner | 149 / 81.3 / 101 | 96.8 / 64.6 / 66.6 | 45.5 / 34.1 / 29.8 |
| ScrollSidebar | 149 / 103 / 102 | 96.5 / 70.4 / 67.4 | 45.5 / 50.2 / 29.8 |
| ScrollPage | 150 / 113 / 101 | 96.7 / 72.2 / 66.6 | 45.5 / 58.2 / 29.8 |
| ScrollTable | 144 / 104 / 101 | 99.0 / 87.5 / 67.0 | 45.5 / 34.1 / 29.7 |
| RefreshTable | 142 / 84.3 / 101 | 96.9 / 68.4 / 66.2 | 45.5 / 34.1 / 29.8 |
| ScrollList | 140 / 90.0 / 101 | 96.6 / 74.1 / 67.3 | 45.5 / 34.1 / 29.8 |
| WorkspaceQuotes | 167 / 139 / 120 | 103 / 123 / 85.6 | 45.5 / 34.2 / 50.4 |
| WorkspaceScroll | 169 / 176 / 120 | 105 / 153 / 85.6 | 45.5 / 34.2 / 50.4 |
| WorkspaceHover | 168 / 137 / 122 | 105 / 121 / 87.1 | 45.5 / 34.2 / 50.4 |

### What the numbers say on Windows

- **Better: CPU per frame** wherever it compares: 2.0–4.4 times less than GPUI Fast in seven
  scenes and 7.8–8.9 times less than GPUI in three. At rest, where only the status bar
  changes, 3.7 and 12 times less. The first run gave a little more in Organza's favour.
- **Better: frames a second than GPUI**, which draws about 170 in five of the seven scenes that
  ask for the display's 240. Organza and GPUI Fast hold 240 in six of them.
- **Better: GPU time in ScrollTable, WorkspaceQuotes and WorkspaceScroll**, 1.7–2.0 times less
  than GPUI Fast.
- **Better: the program file**, and against GPUI Fast the peak memory over all nine scenes.
- **Equal: frames a second in WorkspaceHover**, 227 new ones against GPUI Fast's 228. GPUI Fast
  presents 240, since GPUI shows the last picture again for a while after input.
- **Equal within the noise: GPU time in Spinner, ScrollSidebar, ScrollPage and ScrollList**
  against GPUI Fast. In the first run Organza was worse in the first three, 37–39 µs a frame
  against 27–28, so this is not settled.
- **Worse: start**, the largest loss: 3.1 times GPUI Fast's and 2.4 times GPUI's.
- **Worse: memory at rest and in most scenes**, against both. Against GPUI Fast it is about
  equal in WorkspaceScroll.

### Where Organza loses on this PC, and why

The heaviest first. Each cause was measured on the same day, on throwaway builds with time
marks or by sampling the process from outside.

1. **Start.** The median of five starts; nearly all of it is CPU time.

   | Step | ms |
   | --- | --- |
   | Until the window is made | 37 |
   | `wgpu::Instance` | 16 |
   | `request_adapter` | 287 |
   | `request_device` | 26 |
   | Shader module, pipelines and atlases | 288 |
   | Swap chain | 3 |
   | System fonts | 18 |
   | Page | 10 |
   | First layout, and the 50 ms spin that is gone now | 87 |
   | First present | 9 |

   - `request_adapter` makes a Direct3D 12 device on each of the three adapters, WARP among
     them. The same calls alone take 195 + 110 + 3 ms. On the discrete GPU alone a Direct3D 12
     device takes 178 ms and a Direct3D 11 one 148.
   - The pipelines are compiled from source on every start: 36 % of the samples of a whole
     start fall into `d3dcompiler_47.dll`, about 280 ms. Both GPUIs carry compiled shaders.
2. **Memory.** The device and what wgpu keeps with it make up the gap:

   | MB | Private | Dedicated GPU | Shared GPU |
   | --- | --- | --- | --- |
   | A bare Direct3D 12 device on the discrete GPU | 69 | 14.8 | 7.6 |
   | A bare Direct3D 11 device there | 49 | 12.5 | 0.7 |
   | What wgpu's `request_device` adds to the first | 37 | 17.5 | 16.4 |
   | The swap chain, the same in GPUI Fast | 0 | 13 | 0 |

   About 26 MB of Organza's private bytes go back to the system three seconds after the first
   frame. The table at rest is read after that, the one in the scenes before.
3. **GPU time in light scenes**, a loss in one run of two. It is mostly the price of a frame and
   not of its pixels: in a window with a quarter of the area a frame of Spinner takes 26 µs
   against 36, and with a sixteenth 31. What it is spent on was not found. All of it is on the
   3D engine, in two packets a frame, where the two GPUIs send three.

Not a loss, but frames that Organza leaves out: `Shell::turn` waits 16.7 ms after a step that
drew nothing, on any display. With 4.2 ms WorkspaceHover draws 239.6 frames a second instead of
228, at the same cost per frame.

### What this does not show

- **Different rates.** GPUI's timers land on the system's 15.6 ms grid, so `gpui_perf` gets its
  33 ms refresh at 23 a second and Organza at 31. For the quotes the script sets
  `GPUI_PERF_STREAM_MS=15`, and all three draw 63 a second. At its own 16 ms `gpui_perf` draws
  35.
- **The GPU's clock.** Where little is drawn, as in RefreshTable and at rest, it falls from 2500 to
  under 500 MHz about three seconds after the first frame, whichever program draws. A frame
  then takes up to ten times as long. The reading ends before that.
- The system's compositor draws the window to the screen for all three, and its share is not
  counted. Nor is the energy.
- The time per frame has no p50 and p95 here: `gpui_perf` does not report them on Windows, and
  from outside only sums can be read.
- Organza's compiler is older than the other two's. In the test without a window above,
  the newer one changed its cycles by 3 % at most.
- **Start differs between the runs by 6 to 13 %**, and not the same way for all: 786 / 207 /
  280 ms in the first run and 735 / 234 / 312 in the second. Compare within one run only. Of this, the change
  to `organza-perf`'s clock is little: 788 ms with the spin and 776 without in turns, 0.98×
  (0.96–1.01).
- One PC, with its usual programs open. No build and no other measurement ran beside this one,
  and the script waits while the screen is locked or off, where GPUI Fast draws nothing.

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
target/release/organza-perf --headless --auto --gpu --metal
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
