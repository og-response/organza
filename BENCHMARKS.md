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
  to 4 times between processes, so no GPU ratio here is exact. In an earlier run of the
  same binaries on a busier machine GPUI Fast read 185–326 µs and Organza 177–560 µs. The
  cause of the gap is not known yet.
- Organza writes 2–169 KiB a frame to instance buffers, GPUI Fast 76–543 and GPUI 116–651.
- Process memory at the end is 194–204 MiB for Organza, 194–276 for GPUI Fast and 195–239
  for GPUI. In Spinner GPUI Fast is 0.5 MiB lower; in the eight others Organza is lowest.
- GPUI Fast ran with retained views on. RefreshTable drew 124 frames of 240 in Organza and
  126 in the other two; every other scene drew 240 in all three.

## Memory while a tree is built

Measured on 3 December 2026 with Organza 4cb2742 (main) and this change, in a copy
that runs the page with no window, with CoreText, at scale 2, 1280 × 820.
30 warm-up frames, 240 measured. The plain page is 8000 rows of 5 nodes (a row
and four cells with text) in a scroll box: 40 001 nodes.

| | main | now | |
| --- | --- | --- | --- |
| `El` | 1560 bytes | 648 bytes | |
| `Node` | 952 bytes | 952 bytes | |
| Plain page, footprint of the process when it is mounted | 127.2 MiB | 66.4 MiB | −48 % |
| Plain page, peak footprint of the process | 165.3 MiB | 88.6 MiB | −46 % |
| Plain page, live heap after the first frame | 97.4 MiB | 71.1 MiB | −27 % |
| WorkspaceQuotes, heap peak | 12.11 MiB | 10.39 MiB | −14.2 % |
| WorkspaceScroll, heap peak | 11.96 MiB | 10.26 MiB | −14.2 % |
| WorkspaceHover, heap peak | 12.14 MiB | 10.43 MiB | −14.1 % |

An independent run of the same page with `FakeText`, no window and no GPU,
counting the drawn plan only, reads the footprint of the process at the mount as
62.6 MB, from 117.1 MB (−46.5 %), and after the first frame as 111.3 MB, from
175.9 MB (−36.7 %). So the drop is 37 % to 47 %, by when it is read.

The workspace page with `FakeText` in an 800 × 600 window, after the mount and two
frames: the heap the allocator holds is 2.52 MB, from 2.94 MB (−14.3 %). While the
page is built the heap it asks for peaks at 3.37 MB, from 2.94 MB (+14.8 %): the
arena is reserved when the whole `El` tree is still alive.

Footprint is the process's lifetime peak `phys_footprint` (`proc_pid_rusage`,
version 4), so it includes the Metal device and the atlases. Heap is the peak of
live bytes in a counting global allocator, by the size malloc really gives, and
it counts room that is reserved and never written to.

Instructions retired of one operation, the lowest of 15 rounds in 4 to 6 processes
(a plain page of 8000 rows, fake text backend), now ÷ main:

| Operation | Instructions |
| --- | --- |
| Build the `El` | 0.622 |
| Mount | 0.650 |
| First layout | 0.966 |
| First encode | 0.968 |
| Resize: layout / encode | 0.987 / 0.904 |
| Full re-encode | 1.000 |
| 1000 × `set_text` / `set_paint` / `set_style`, frame | 0.995 / 1.000 / 0.989 |
| Drop of the `Ui` | 0.916 |

Build and mount of the showcase scenes: WorkspaceQuotes 0.974, Spinner 0.952.
A warm frame, median, in the nine scenarios: 0.9915 to 1.0007; the plain page
reads 1.0008. No warm frame allocates more than before: the count a frame
allocates is the same or lower, and the plain page and idle frames allocate
nothing, as before.

**The first update after a mount.** On a page of 1000 rows, 40 `set_text` and a
`prepare` right after the warm-up read 9.32 M instructions on main and 10.47 M
now (+12 %), with 3 page faults on main and 163 now. The second and the third
update read the same as on main (0.99 and 0.99). With the `El` change alone the
first update reads +8.8 %, with the reserve +12.3 %, and the shape cache adds
nothing to either. The instruction counter of the process counts the kernel's work
for a page fault, about 7 000 instructions each. Main faults the memory in during
the mount and then reuses it, because the freed `El` tree leaves it resident; now
the memory is first touched by the update. The whole run takes fewer faults (2208
page reclaims against 2536 for the same run).

**What a whole app sees.** The real organza-perf pages, drawn with `--shoot` (525 pictures,
all identical to main's, byte for byte): the process peaks at about 239 MB on main and is 0.4 to
0.8 MB lower now (0.3 %), less than some runs differ. Graphics memory of the system hides the rest.
So the saving shows on a page of tens of thousands of nodes, and not on an ordinary one.

The workspace saving in the heap is mostly arena room that was reserved and never written to. The
tighter growth has a price: a loop that inserts children one by one moves the arena twice as
often (66 reallocations against 33 for 8 000 inserts).

### Heap only, against GPUI

A footprint with a window is the window's floor in all three frameworks (see
above). To compare what each one holds itself, this counts the bytes that Rust
code allocates, with a counting global allocator in each framework's headless
copy, and takes the peak over the run. Peak heap, MiB:

| Scenario | Organza before | Organza now | GPUI Fast | GPUI |
| --- | --- | --- | --- | --- |
| Spinner | 5.3 | 4.9 | 11.5 | 14.3 |
| ScrollSidebar | 5.3 | 4.7 | 12.9 | 14.0 |
| ScrollPage | 5.3 | 4.7 | 16.2 | 13.8 |
| ScrollTable | 5.8 | 4.9 | 28.5 | 14.4 |
| RefreshTable | 5.8 | 4.9 | 13.1 | 14.3 |
| ScrollList | 5.1 | 4.7 | 19.8 | 15.2 |
| WorkspaceQuotes | 12.1 | 10.4 | 64.5 | 26.7 |
| WorkspaceScroll | 12.0 | 10.3 | 90.8 | 27.5 |
| WorkspaceHover | 12.1 | 10.4 | 64.8 | 26.7 |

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
frames, 240 measured, one process per cell.

Unit: CPU cycles of the main thread per frame (`QueryThreadCycleTime`, steps of
about 310 cycles, the cost of the counter removed), median over the 240 frames.
Each cell is the median of eight rounds (Organza) or six rounds (GPUI). The
spread is (highest − lowest) ÷ median over the rounds. Organza main is 4cb2742;
Organza branch has the changes of this section: memory hints, the fast hasher
and kept shaping buffers. In each round the builds ran in a rotating order with
the CPU under 15 % and no `cargo` or `rustc` running. The column "branch ÷ main"
is the median of the eight in-round ratios.

| Scenario | Organza main | Organza branch | spread % (main / branch) | branch ÷ main | GPUI | GPUI ÷ Organza branch |
| --- | --- | --- | --- | --- | --- | --- |
| ScrollTable | 306K | 277K | 9.0 / 9.8 | 0.90 | 15.74M | 57× |
| RefreshTable | 263K | 220K | 8.1 / 7.3 | 0.83 | 14.79M | 67× |
| ScrollList | 45.2K | 44.7K | 8.2 / 7.6 | 1.00 | 12.61M | 282× |
| WorkspaceQuotes | 2.31M | 2.00M | 10.5 / 5.4 | 0.87 | 49.57M | 25× |
| WorkspaceScroll | 2.57M | 2.23M | 8.1 / 6.7 | 0.88 | 48.55M | 22× |
| WorkspaceHover | 2.23M | 1.94M | 17.4 / 6.0 | 0.87 | 47.86M | 25× |

- GPUI Fast was not part of this run; it is in the next section. The GPUI column is upstream GPUI (gpui-pre
  0.3.7) in a patched copy that runs the showcase with no window and no GPU
  commands. Its spread over six rounds was 12–34 %. It was run in an earlier
  session than the Organza rounds, so the last column compares two runs, not one round.
- Spinner, ScrollSidebar and ScrollPage are left out, as above: Organza's share is
  1.2K to 6.3K cycles, a few steps of the counter, so the ratio says little.
- The text engines differ. Organza shapes with cosmic-text (harfrust) and draws
  with swash; GPUI uses DirectWrite. Shaping was about a quarter of Organza's
  WorkspaceQuotes cycles in an earlier profile, so the engine moves that row most.
- Allocation count per frame, Organza main → branch (a counting build): WorkspaceQuotes
  2658 → 2143, WorkspaceScroll 2873 → 2353, WorkspaceHover 2455 → 1989,
  ScrollTable 496 → 383, RefreshTable 360 → 262.
- Rounds 1 to 3 of the earlier GPUI run were 10–25 % slower than rounds 4 to 6
  because other test runs used the PC. Use the in-round ratios, not single cells.

### Against GPUI Fast on Windows

Measured on 3 December 2026 on the same PC with the same harness, all programs in the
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

- Spinner, ScrollSidebar and ScrollPage are left out again: Organza's share is 1.2K to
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

### Memory on Windows

Working set of the process, in MiB, median of 72 runs (a run is one scenario in
one process). Organza main → branch, and GPUI:

| When | Organza main | Organza branch | GPUI |
| --- | --- | --- | --- |
| After `Renderer::new` | 291 | 111 (−62 %) | not made |
| After the first frame | 302 | 146 (−52 %) | |
| At the end of a scenario, peak | 302 | 178 (145–189) | 42–55 |

- The saving is one setting: the DX12 device is asked for memory over speed
  (`MemoryHints::MemoryUsage`). Without it, wgpu reserves about 180 MB of device memory in
  `request_device`. Only Windows has the setting; macOS and Linux keep wgpu's default.
- A second step, measured on the PC on 4 December 2026 (median of seven processes; MiB):
  the DX12 device is asked for a descriptor heap of 65,536 (`max_non_sampler_bindings`,
  wgpu's default is 1,000,000) and device memory in blocks of 1 to 4 MiB
  (`MemoryHints::Manual`) in place of `MemoryUsage`. The shader reads four bind groups with
  one texture each (the two atlases, the picture, and the uniforms with the sampler), so an
  image takes one descriptor, and no atlas change makes an image group again. The renderer
  allows 65,280 images alive at once (256 descriptors are kept for other groups). An image
  past that is not drawn and is tried again later, and the device and the other images are
  not affected. The instance also stops validating
  indirect draws, which Organza does not use, so fewer shaders are compiled at start.

  | When | `MemoryUsage` (before) | heap 65,536 and Manual blocks |
  | --- | --- | --- |
  | After `Renderer::new` | 111 | 50 |
  | After the first frame of 17 000 live images of 1 × 1 | 3709 | 1720 |

  Start time and GPU time are not measured. The last row is still about 100 KiB an image.

- The fragment shader skips the clip test when the clip holds the whole target, and
  returns at once for a pixel well inside a box with no border. The pictures are
  byte-equal to before (five scales, rounded corners, borders, opacity, a clip, a
  gradient, a shadow and an image).
- GPUI's number has no drawing device and no atlases in it: its harness draws nothing and
  makes only a small D3D11 device for emoji, while Organza's `Renderer::new` makes a real DX12 device. The two are not the same
  kind of memory, so do not read 111 against 42 as a like-for-like gap.
- The first frame costs the same: median in-round ratio 0.98 (range 0.76–1.19) over
  nine scenarios and eight rounds. Uploading and drawing 240 changing texts per frame
  with a capture each frame (a separate test program) took 0.98 of main's CPU cycles.
- One frame costs more. An independent check drew 20 texts of new glyphs and 600 new
  colours in one frame: 1.028 of main's thread cycles (1.022, 1.028 and 1.035 in three
  processes of 40 rounds). A frame with one new colour took 0.998 and the first frame 0.918
  (wall time).

### The same change on Linux

3 December 2026, Debian container with 2 CPUs, Mesa's software Vulkan driver, thread CPU
time of `Headless::frame` in the same test program (the first frame also counts the
window's start). Each cell is three processes of 40 rounds, as branch ÷ main. The last
column is main against a copy of itself, so it shows the noise.

| Frame | Branch ÷ main | Main ÷ main |
| --- | --- | --- |
| Heavy (new glyphs, 600 colours) | 0.966–0.984 | 1.005–1.015 |
| Light (one colour) | 0.896–1.104 | 1.005–1.133 |
| First | 1.012–1.024 | 0.976–1.016 |

The heavy frame is cheaper. The light frame is inside the noise. The first frame
is up to 1 % above the noise, too little to call either way.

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

## An earlier build at 240 Hz

The same benchmark with Organza c7bd173, from before the widgets and tag
v0.10.0, on a 240 Hz display, same machine and day.
The two runs are not comparable frame by frame: at 60 Hz every frame carries
a tick of the quote stream and four times the idle time between frames.
Raw reports: [`bench/results/2026-12-02-1403/`](bench/results/2026-12-02-1403/).

### 240 Hz: main-thread CPU per frame, median (p50) and p95, in ms

| Scenario | Organza | GPUI Fast | GPUI | GPUI Fast ÷ Organza | GPUI ÷ Organza |
| --- | --- | --- | --- | --- | --- |
| Spinner | 0.04 / 0.07 | 0.43 / 0.63 | 3.11 / 3.49 | 10.8× / 9.0× | 78× / 50× |
| ScrollSidebar | 0.04 / 0.05 | 0.36 / 0.52 | 3.17 / 3.31 | 9.0× / 10.4× | 79× / 66× |
| ScrollPage | 0.03 / 0.06 | 0.17 / 0.25 | 3.17 / 3.30 | 5.7× / 4.2× | 106× / 55× |
| ScrollTable | 0.07 / 0.09 | 0.38 / 0.53 | 1.90 / 2.07 | 5.4× / 5.9× | 27× / 23× |
| RefreshTable | 0.02 / 0.13 | 0.05 / 0.42 | 0.03 / 2.17 | 2.5× / 3.2× | 1.5× / 17× |
| ScrollList | 0.05 / 0.08 | 0.25 / 0.36 | 1.49 / 1.61 | 5.0× / 4.5× | 30× / 20× |
| WorkspaceQuotes | 0.02 / 0.49 | 0.07 / 2.18 | 0.13 / 6.93 | 3.5× / 4.4× | 6.5× / 14× |
| WorkspaceScroll | 0.12 / 0.46 | 1.15 / 2.29 | 3.32 / 6.93 | 9.6× / 5.0× | 28× / 15× |
| WorkspaceHover | 0.05 / 0.36 | 0.86 / 1.98 | 3.04 / 6.62 | 17.2× / 5.5× | 61× / 18× |

### 240 Hz: main-thread instructions per frame (p50, millions) and whole-process CPU

| Scenario | Organza | GPUI Fast | GPUI | Process CPU: Organza / GPUI Fast / GPUI |
| --- | --- | --- | --- | --- |
| Spinner | 0.3M | 7.5M | 76.7M | 5% / 15% / 80% |
| ScrollSidebar | 0.3M | 5.8M | 78.4M | 4% / 14% / 79% |
| ScrollPage | 0.3M | 2.6M | 78.4M | 4% / 8% / 80% |
| ScrollTable | 1.1M | 5.7M | 44.6M | 5% / 12% / 49% |
| RefreshTable | 0.1M | 0.4M | 0.3M | 1% / 5% / 10% |
| ScrollList | 0.4M | 3.3M | 34.9M | 4% / 10% / 39% |
| WorkspaceQuotes | 0.1M | 0.6M | 1.5M | 3% / 13% / 41% |
| WorkspaceScroll | 1.7M | 16.5M | 71.0M | 7% / 36% / 86% |
| WorkspaceHover | 0.4M | 13.1M | 65.0M | 5% / 26% / 89% |

### 240 Hz: frames drawn a second and memory footprint

| Scenario | fps: Organza / GPUI Fast / GPUI | Memory: Organza / GPUI Fast / GPUI |
| --- | --- | --- |
| Spinner | 239 / 239 / 240 | 206 / 199 / 201 MB |
| ScrollSidebar | 238 / 240 / 239 | 207 / 225 / 202 MB |
| ScrollPage | 231 / 227 / 240 | 207 / 238 / 202 MB |
| ScrollTable | 239 / 204 / 238 | 208 / 236 / 203 MB |
| RefreshTable | 32 / 29 / 28 | 208 / 234 / 203 MB |
| ScrollList | 238 / 226 / 240 | 210 / 238 / 206 MB |
| WorkspaceQuotes | 62 / 52 / 60 | 217 / 262 / 233 MB |
| WorkspaceScroll | 227 / 240 / 205 | 218 / 311 / 232 MB |
| WorkspaceHover | 218 / 220 / 226 | 218 / 311 / 234 MB |

### 240 Hz: what the numbers say

- **Main-thread CPU per frame**, in the seven scenarios that draw every
  frame, is 5–17× lower than GPUI Fast's and 27–106× lower than upstream
  GPUI's at the median, and 4–10× and 15–66× lower at p95. The
  instructions, which do not depend on the clock or the core, show the same
  order: 5–33× fewer than GPUI Fast.
- **The workspace**, 2,578 nodes with a quote stream every 16 ms, costs Organza
  0.5 ms on its worst frames (p95) where GPUI Fast takes 2.0–2.3 ms and GPUI
  6.6–6.9 ms.
- **RefreshTable and WorkspaceQuotes** draw about 30 and 60 frames a second
  while the display ticks 240 times, so their p50 is a tick that draws
  nothing in all three. Their p95, the frames that draw, is 3–4× lower than
  GPUI Fast's.
- **Process CPU** counts render threads too. Organza has no render thread: it
  encodes on the main thread and the GPU does the rest.
- **fps** is noise at 240 Hz. The compositor holds the next drawable 4–8 ms
  now and then while the GPU's own work is under 0.5 ms, and every framework
  loses frames in a random run (GPUI Fast 204 in ScrollTable here, GPUI 205
  in WorkspaceScroll, Organza 218 in WorkspaceHover). In an earlier run in a
  fixed order Organza drew 197 fps in Spinner; with the order rotated it draws
  239. The fps column is no claim either way.
- **Memory** is the window's floor in all three; see below. Upstream GPUI
  takes 4–5 MB less than Organza on the six showcase pages and 14–16 MB more
  on the workspace.

### 240 Hz: frame-time tail

Organza also prints the 99th percentile and the worst frame of each run. Over
all five rounds:

| Scenario | worst p99 | worst frame |
| --- | --- | --- |
| Spinner | 0.39 ms | 1.72 ms |
| ScrollSidebar | 0.11 ms | 0.23 ms |
| ScrollPage | 0.12 ms | 0.20 ms |
| ScrollTable | 0.13 ms | 0.19 ms |
| RefreshTable | 0.19 ms | 0.22 ms |
| ScrollList | 0.14 ms | 0.17 ms |
| WorkspaceQuotes | 0.69 ms | 0.84 ms |
| WorkspaceScroll | 0.71 ms | 0.85 ms |
| WorkspaceHover | 0.56 ms | 0.65 ms |

The worst Organza frame in 10,800 measured frames is 1.72 ms, a tenth of a
60 Hz frame. `gpui_perf` does not print p99 or the worst frame.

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

## Earlier runs

These compare with the 240 Hz run above.

[`2026-12-02-1253`](bench/results/2026-12-02-1253/) (three rounds, the six
showcase scenarios) and [`2026-12-02-1323`](bench/results/2026-12-02-1323/)
(five rounds, nine scenarios, the same order every round) gave the same
medians within 0.02 ms for Organza and 0.04 ms for GPUI Fast in every scenario.
Medians this small move the ratios: ScrollPage reads 3.2× there and 5.7×
here. They are kept as history.

[`2026-12-02-1453`](bench/results/2026-12-02-1453/) is Organza alone, three
rounds, after shadows, gradients and transitions landed (5948ce4). Every
scenario's CPU p50 is within 0.02 ms of the table above, and instructions
per frame are the same, so the new effects cost nothing when a page does
not use them.

## Run it yourself

```sh
CARGO_TARGET_DIR=/tmp/target-organza cargo build --release -p organza-perf
# gpui_perf from https://github.com/longbridge/gpui-fast (measured at f0a91cf),
# built twice: as is (GPUI Fast), and with `--no-default-features --features
# upstream` (Zed's GPUI, the gpui-pre snapshot of zed a36d4850).
ORGANZA=/tmp/target-organza/release/organza-perf \
GPUI_FAST=path/to/gpui_perf_fast \
GPUI_UPSTREAM=path/to/gpui_perf_upstream \
ROUNDS=5 bench/compare.sh
# Sizes: the same variables, plus GPUI_SRC=path/to/gpui-fast.
bench/size.sh
# No window, on Linux, macOS or Windows; also writes JSON.
/tmp/target-organza/release/organza-perf --headless --auto --json report.json
python3 bench/ci_summary.py report.json
# Ten-minute soak of one showcase.
bench/soak.sh organza /tmp/target-organza/release/organza-perf 10 15
# The effects gallery, with and without effects, and a PNG of it.
/tmp/target-organza/release/organza-perf --gallery --auto --frames 600
/tmp/target-organza/release/organza-perf --gallery --auto --frames 600 --plain
/tmp/target-organza/release/organza-perf --gallery --shoot gallery.png --light --hover card2
```

Each run opens a window and must be able to draw on screen. On macOS, a
binary started from a terminal can open windows; if it cannot, put it in an
app bundle. Leave the machine idle and on power while it runs.

## Encoding only what changed

When a layer is encoded again because of a layout or text change, each subtree
that no change reached is copied from the last encode. Only the rest is
written again. `Ui::prepare` on a page of 1200 texts (60 rows of 20, each text
in its own box), headless, release build, median of five runs of 400 frames:

| Scenario | Before (µs per frame) | After (µs per frame) |
| --- | --- | --- |
| 8 texts change, one gets longer or shorter | 110.5 | 41.5 |
| Every text gets longer or shorter | 497.7 | 499 to 501 |

The first row is 62 % lower. The second row is the author's run; a second,
independent run of old and new on the same page was 1 to 2 % slower (about 526
to 533 µs), within the 5 % this change was allowed. A second independent run of
the first row, with other texts, gave 49.4 to 15.9 µs. Measured on the owner's Mac,
macOS.

Run it again with:

```
cargo test --release -p organza prepare_bench -- --ignored --nocapture
```

It is a `#[test]` in `crates/organza/src/tests.rs`. It opens no window.

When the changed subtrees keep their number of instances and hold a quarter of
the layer or less, they are written in place, and nothing is copied. Core time
per frame (layout and encode, no GPU), headless, release build, CPU time of one
thread, best lower quartile of eight runs, the two builds in turn on a busy
machine:

| Frame | Before (bb3212e) | After (cb16d1b) |
| --- | --- | --- |
| One cell of 10 000 rows, style | 1519 µs | 1.4 µs |
| First row's height and a cell's style in each of 10 000 rows | 9850 µs | 9672 µs |
| First row's height and a cell's height in each of 10 000 rows | 11 662 µs | 11 494 µs |
| First row's height and a cell's style in each of 1000 rows of 400 glyphs | 1841 µs | 1853 µs |
| Append or remove the last of 10 000 rows | 1 | 0.55 of it |
| Height of the first, 100, 500, 1000, 2000 of 10 000 rows | 1 | 1.06, 1.05, 0.95, 0.93, 0.96 of it |
| A whole encode | 1 | 1.00 to 1.01 of it |

Some frames are slower than before:

| Frame | Before | After |
| --- | --- | --- |
| A change that draws the same picture, long texts | 10 to 430 µs | 20 to 670 µs |
| 16 widths at depth 100 | 19.3 µs | 24.9 µs |
| 16 `flex_grow` at depth 100 | 18.5 µs | 23.0 µs |
| 8 widths at depth 100 | 14.6 µs | 16.9 µs |
| 5 of 10 texts of 1800 characters, only the last glyph differs | 37.5 µs | 42.8 µs |

In the first and the last one the new instances are compared with the old ones
to the end. The GPU then gets only what differs, and nothing when the picture
is the same. A layer is still copied whole when a child without instances is
appended, or when a node is removed and an equal one is added in the same frame.

## A table of glyph places

3 December 2026, the owner's Mac, no window, scale 2, 2000 rows of 32 characters or four
boxes in one layer. A whole encode is the lowest of 15, and each cell is the lowest of
three processes, as this version ÷ the version before (2aae2b2). Every page gave the same
instances before and after. The desktop backend was measured on the Mac too, so its speed
on Windows and Linux themselves is not measured.

| Page | macOS: instructions | macOS: cycles | desktop: instructions | desktop: cycles |
| --- | --- | --- | --- | --- |
| Four short numbers a row | 0.869 | 0.803 | 0.855 | 0.765 |
| One long line of digits a row | 0.796 | 0.698 | 0.777 | 0.665 |
| Chinese, 4000 characters in turn | 1.002 | 1.009 | 1.002 | 0.998 |
| Chinese, 2000 characters, common ones often | 1.002 | 1.014 | 1.002 | 1.001 |
| Boxes, no text | 1.000 | 1.011 | 1.000 | 1.018 |
| Empty texts | 1.000 | 1.003 | 1.000 | 1.008 |

The cycles of the last four rows move by 1 to 2 % with the same instructions, which is noise.
The table holds 512 places and costs about 20 KB a `Ui`. It is only read for text of under three bytes a glyph.
Read for all text, it cost a page of 4000 Chinese characters 30 to 38 % more cycles.
The pages of the table above encode a whole layer at once. A frame that changes a few nodes gains far less.

## Room for a text that changes its glyph count

3 December 2026, the owner's Mac, no window, scale 2, instructions retired of one `prepare` (not time),
one layer of rows of four texts 100 px wide, each of 4 to 11 glyphs, as this version against the one before
(48e068b). The change flips one text or many by one glyph in each frame, after six frames of warm-up. Every
frame was also compared with a page built from scratch, and the instances that draw were the same.

A text that changes its glyph count gets spare instances up to a multiple of 8, and the next change that fits
is written in place.

| Frame | Before | After |
| --- | --- | --- |
| 8000 rows, one text in the middle gets one glyph more or less | 4 944 000 | 17 000 (291 times fewer) |
| 100 rows, the same | 81 400 | 17 000 |
| 1000 rows, the same | 636 800 | 17 100 |
| 8000 rows, one text at the start | 5 844 000 | 17 000 |
| 8000 rows, 8 texts | 5 842 000 | 128 800 |
| 8000 rows, 100 texts | 7 399 000 | 1 608 000 |
| 8000 rows, 1000 texts | 21 769 000 | 16 226 000 |

The same page costs about the same where nothing changes its count:

| Frame | Before | After |
| --- | --- | --- |
| First `prepare`, 2000 rows, median of 9 | 59 136 000 | 59 168 000 (+0.05 %) |
| First `prepare`, 8000 rows, median of 7 | 235 398 000 | 236 131 000 (+0.3 %) |
| 200 text colours patched in a frame, 2000 rows, median of 5 | 474 908 | 478 133 (+0.7 %) |

The 200-colour frame costs about 16 instructions more a patch. Runs of the same binary differ by 0.3 % in the
first `prepare`, and a frame of one patch is too small to measure this: it varies by 50 instructions.

Where it loses:

| Case | Before | After |
| --- | --- | --- |
| One text changes by 40 glyphs each frame, so it leaves its room each time | 13 631 000 | 13 620 000, and 4 instances more in the layer |
| Every text of 8000 rows changes its count in the same frame (a layer written whole) | 222 403 000 | 226 423 000 (+1.8 %) |
| The same, instances in the layer | 248 000 | 392 000 (+58 %) |
| The same, bytes a renderer copies | 17 920 000 | 25 088 000 (+40 %) |
| 8000 texts in the same frame, bytes a renderer copies | 16 384 000 | 18 176 000 (+11 %) |
| 1000 texts in the same frame, instances in the layer | 248 000 | 250 500 (+1 %) |

The pages of organza-perf, 240 headless frames with CoreText, lowest of three runs: the three Workspace pages cost
0.4 % more instructions and hold 4 % more instances, ScrollTable, RefreshTable, ScrollList and ScrollSidebar
differ by 0.2 % or less, and Spinner and ScrollPage vary by 20 % from run to run, so they say nothing. None of these pages
gains: their layers are small.

The frame that gives a text its room costs what a whole encode of the layer cost before. A text that later
needs less than a quarter of its room gives it back in a frame that encodes the layer. A text on a fade group,
or one that is hidden and shown, still encodes the layer.

## What rich text costs a plain text

Rich text (`3333731`) against the commit before it (`30c65a9`), plain texts only,
headless, fake text backend, instructions retired, lowest of nine runs. Two
copies of the same commit differed by up to 0.34 %:

| Work | Change |
| --- | --- |
| Build 10 000 texts | +0.9 % |
| First frame of 10 000 texts | +1.4 % |
| Text change, patched / with layout | +1.4 % / +0.8 % |
| Colour of one of 10 000 texts / of a one-letter text | +1.4 % / +2.7 % |
| Encode / patch underlined paragraphs | +3.2 % / +2.7 % |
| `set_text` with the same string | +10 instructions, 102 to 112 |
| Memory | 16 bytes a text |

## What grid costs

Grid (`815d9e6`) against the commit before it (`9393829`), pages without a grid,
35 000 nodes, headless, instructions retired: build +0.1 %, resize under +0.3 %,
append and remove +0.06 %, heap in use +0.4 to 0.6 %.

`Auto` tracks that fill the grid change size with it, so every cell is laid out
again. A grid of 10 000 text cells in 10 `Auto` columns takes 2.1 times the
instructions of one whose columns keep their size in a window resize, and 6 %
more in a text edit. Grids with thousands of `Auto` columns and different spans
grow with the square of the columns.

## What guarding against bad numbers costs

NaN and infinity do not reach layout or drawing. Instructions retired per call, on 10 000 children of a flat page, one call each, with no frame between, against a28c2a5 (lower quartile of 7 rounds):

| Call | Organza's release profile | Cargo's default release profile |
|---|---|---|
| `set_style` that changes a height | 137 to 214 | 165 to 239 |
| `set_paint` that changes the background | 254 to 312 | 301 to 342 |

The target for `set_paint` was 35 more instructions, and it costs 41 to 58 more. Building 40 000 nodes, the first frame and a warm frame with one change stay within 1 %. Colors are not checked, and values near the largest `f32` can still give a number that is not finite (10 of the 376 inputs of the survey).

## What many changes in one frame cost

Many nodes that change at once are laid out from the top, once. Thousands of
instructions for `Ui::layout`, headless, lower quartile of 7 to 15 rounds,
measured before the branch was moved onto today's main: "before" is main at
`86ad252`, "older" is `e05f43c`, from before the layout cache was changed:

| Frame | Older | Before | After | After ÷ older |
| --- | --- | --- | --- | --- |
| 200 nested scroll containers, all widths | 900 | 6652 | 1036 | 1.15 |
| 200 nested scroll containers, all heights | 894 | 1108 | 776 | 0.87 |
| 10 000 of 10 000 cells (2-node rows) | 117 011 | 154 065 | 114 241 | 0.98 |
| 2000 of 10 000 cells (2-node rows) | 37 455 | 30 582 | 22 613 | 0.60 |
| 1000 row heights of 10 000 (2-node rows) | 67 824 | 37 803 | 27 033 | 0.40 |
| 1000 texts grow in auto-height rows | 39 482 | 44 033 | 43 673 | 1.11 |
| 400 nested scroll containers, every third width | 1528 | 4691 | 1999 | 1.31 |

The limit for this change was 1.10 of the older build. **It is not met** in some
frames: 1.13 to 1.31 with many nested scroll containers whose widths change, and
1.10 to 1.13 when texts in auto-height rows grow or thousands of rows are
replaced. Every one of those frames is cheaper than in the build before.

## What hit testing costs

`Ui::hit_test` finds the node under the pointer, and hover, press, click, wheel,
drag, drop and the cursor all ask it. It used to visit every child of every node
it entered, so a move over a scroll layer of 8000 rows of 5 nodes (a row and four
texts) cost 2.4 to 4.8 million instructions, by where the pointer was. It now
skips what the pointer cannot be over. Against main before it (`3b8bdea`),
headless, fake text backend, release build, instructions retired by the main
thread (`proc_pid_rusage`), minimum of 15 rounds. The page is a window of
800 x 600 with a block scroller 600 high that holds 8000 rows, each a block 20
high with four texts:

| Work | Before | After |
| --- | --- | --- |
| Hit test, warm, list at the top / scrolled to the middle | 4.77 M / 2.39 M | 8.7 k / 8.7 k |
| Mouse move (`dispatch`) after `prepare`, pointer on the list, window got wider | 4.77 M | 8.9 k |
| The same after one row changed its height | 4.77 M | 9.2 k |
| `prepare` after the window got wider, pointer on the list | 179.6 M | 177.1 M |
| `prepare` after one row changed its height, pointer on the list | 83.1 M | 78.5 M |
| First `prepare` after a move made before any frame | 236.0 M | 235.9 M |
| First hit after a row changed its height, no frame yet | 4.77 M | 337 k |
| First hit, no pointer ever on the page, after the first frame | 4.77 M | 2.79 M |
| First hit after the window got wider, with a hit before it | 4.77 M | 2.47 M |

With a pointer on the page, `prepare` refreshes the hover, which used to walk the
page and now fills the extents once, so `prepare` costs the same or less and the
move after it is warm. With no pointer, nothing asks until the first hit, and
that hit works out the extents of all 40 000 nodes: **the very first hit after the
first frame costs about 59 % of the old walk.** Every hit after that is warm.

A node keeps the reach of its children, not its own extent. Its extent is that
reach, its size and its transform, put together when asked for. A change of
size therefore makes the parent out of date and not the node, because what a
node holds does not depend on how large it is. On this page a
change of one row costs the hit that row and the search of the list (one pass
over the 8000 rows, 337 k) **while the window keeps its width.** The texts of a
block row fill its width, so a window that gets wider changes all 40 000 boxes,
and the hit that follows works them all out again: 2.47 M, half of the old walk.
**On this page that price stays after the resize:** each of the next three row
changes measured cost the hit 2.47 M too, with `layout` only. With `prepare`
and no pointer it was 2.47 M in five of six tries. With a pointer on the page,
`prepare` pays for it and the move costs 8.9 k.

The second page is a flex column scroller as large as the page (`size_full`),
inside a flex column page, with rows that are flex rows (so the texts keep their
size when the row grows wider). Layout asks a list again the questions it was
asked before, and a window that got wider left one of them at the old width, so
the next layout of the list lays every row out at the old width and then at the
new one. The rows end where they were, but they were seen to change. They used
to be marked out of date for it, and with them the page above them; now only
their parent is. On this page:

| Work | Main before | `6daaa55` | Now |
| --- | --- | --- | --- |
| Mouse move after the window got wider and `layout`, with a hit before it | 4.74 M | 2.02 M | 337 k |
| Hit after one row got taller and `layout`, after the window got wider | 4.74 M | 2.02 M | 337 k |
| The same with no pointer, and `prepare` before the hit | 4.74 M | 2.02 M | 337 k |
| Hit after one row got taller and `layout`, window not changed | 4.74 M | 225 k | 337 k |
| Mouse move, warm | 4.74 M | 8.6 k | 8.9 k |
| First hit, no pointer ever on the page, after the first frame | 4.74 M | 3.20 M | 2.79 M |

All of these are under 10 % of main, except the first hit of a page, which has to
work out every extent once. A hit after one row got taller in a window that kept its size costs more than it did, 337 k and not
225 k: putting an extent together from the reach, the size and the transform is
a few instructions more than reading one, and it is done for each of the 8000
rows in two passes.

`Ui::layout` after one row changed its height, against main, the lowest of 15
runs: a block list with the first / middle / last row changed -0.96 % / -0.36 %
/ +0.28 %, and a flex column -0.57 % / -0.21 % / +0.16 %. (Before, +3.1 / +2.35
/ +1.57 % and +1.9 / +1.43 / +0.95 %.) A node whose box moves marks its parent
out of date with one comparison, and the call that does the rest is out of line.

Pages where nothing can be skipped. 300 absolute children at one place, scaled
and moved by a little each, with the point in all of them: the hit costs the same
as before (a difference of under 60 instructions). The same for 8000 overlapping
boxes, each with one or two far-off nodes so that the point is in the extent of
every box and in no box. A leaf is answered before its clip is mapped, which pays
for the work that skipping adds with one far node. **With two it does not: the
hit costs up to 5 % more than before.** The second row was measured on
this build, the other two on `9393829` (one far node still saves 8.5 % / 12.7 % here):

| Page | Before | After |
| --- | --- | --- |
| One far node in each box, all scaled / no transforms | 2.42 M / 2.09 M | 2.12 M / 1.81 M |
| Two far nodes in each box, all scaled / no transforms | 3.33 M / 3.15 M | 3.49 M / 3.18 M |
| A tree of far nodes in each box, all scaled / no transforms | 12.2 M / 10.9 M | 5.0 M / 4.3 M |

Mount, paint and text changes were measured on `9393829`, the lowest of nine runs
(two runs of the same build differ by up to 0.7 %): mount +0.3 % (measured again on the build above), `prepare` after
one text change and after a paint change of 1 or 100 nodes unchanged. A node is
16 bytes larger (952, from 936). That is about 640 kB more for 40 000 nodes, and
the page faults it costs show in the first `prepare` of a page: it reads between
+0.4 % and +1.8 % over main by the run. Adding 16 bytes of padding to main alone
reads +2.2 %, so the growth, not the hit code, is the cost.

Appending one row to the list costs about 400 instructions more (13.7 k, from 13.3 k).

The search by position needs the children in order down, or across, the page; a
child that is hidden or ignores the pointer is passed over. A column that is
reversed, or a row of boxes that overlap, is searched child by child instead,
each child skipped by its extent.

## Icon rasterizer

Measured: the mean time to rasterize one icon, over the 20 built-in icons
in `organza::icons::ALL`, at 24 and 96 device pixels. Organza's rasterizer and
CoreGraphics both draw the same outline into an alpha-only bitmap.
CoreGraphics is the reference: the accuracy test checks that every icon
differs from it by less than 4 % of full coverage at both sizes.

Command: `cargo run --release -p organza-perf -- --bench-icons`. Each figure
is the mean over enough runs to last 0.1 s and includes the bitmap's
allocation.

Mean over the 20 icons:

| px | Organza (µs) | CoreGraphics (µs) | CoreGraphics ÷ Organza |
| --- | --- | --- | --- |
| 24 | 1.69 | 3.48 | 2.06× |
| 96 | 6.54 | 6.60 | 1.01× |

Organza is twice as fast at small sizes and about equal at large ones.

The accuracy test checks two things against CoreGraphics. Over the pixels
either one covers, the mean difference is under 4 %. At 96 px, no pixel
differs by more than 60 of 255 levels. Most icons stay within 15. Only
arrow-right reaches 55, at its tip, where two outlines overlap.

## Shaping simple text on Windows and Linux (`organza-desktop`)

Measured on 3 December 2026 on the same Mac, with the wgpu text backend
(`organza-desktop`, which also builds on the Mac), headless, before and after
shaping simple text with harfrust directly. Base is fae5efe. **The speed on
Windows and Linux was not measured.** The results were compared there: the
equality tests pass on both, and a separate check of 300 000 random texts and
the fonts of the machine matches base on the Mac and on Windows. Instructions retired of one `TextBackend::shape`
call (`proc_pid_rusage`, version 4), the lowest of 7 runs of 1500 new texts,
default UI font at 14 px (Helvetica Neue), fonts and plans warm:

| Text | Base | Now | |
| --- | --- | --- | --- |
| `1234.56` (a new number each time) | 23 257 | 6 431 | −72.3 % |
| a number with groups, `12,345.6` | 21 526 | 5 671 | −73.7 % |
| an English word | 26 093 | 8 302 | −68.2 % |
| a Cyrillic word | 25 388 | 6 453 | −74.6 % |
| a line of words, 32 characters | 63 349 | 27 409 | −56.7 % |
| a line of four Cyrillic words | 80 295 | 30 305 | −62.3 % |
| `$1,234.56` (does not qualify) | 22 606 | 22 648 | +0.2 % |
| `1234.56%` | 22 604 | 22 722 | +0.5 % |
| words with `,` `:` and `.` | 97 212 | 97 326 | +0.1 % |
| a word and a trailing space | 30 575 | 30 637 | +0.2 % |
| two lines | 51 927 | 52 156 | +0.4 % |
| CJK, emoji, Arabic | | | +0.3 % at most |
| 32 000 new numbers, one after the other | 768.5 M | 216.0 M | −71.9 % |

The same run with Times New Roman at 17.5 px, Arial at 16 px, and tabular
figures at 13 px reads −57 % to −76 % for what qualifies and −0.2 % to +0.6 %
for what does not. The loss is the scan that refuses a text: it stops at the
first character that does not fit, so the dearest refusals are a long word or
number before the bad character (`1234.56%`, two lines).

First `Ui::prepare` of a page of 8000 rows of four numbers (32 000 texts, no
window, no draw), the same run three times in turn: 1.327 G, 1.322 G, 1.322 G
instructions on base and 0.776 G, 0.774 G, 0.776 G now (−41.5 %).
A second program, written separately, reads 1.549–1.573 G and 0.955–0.969 G
(−38 %), and +0.2 % for a page whose texts all take the old path.

What it does not say: a text with a trailing or leading space, or with any
other punctuation, is shaped as before, so a page of such text gains nothing.

