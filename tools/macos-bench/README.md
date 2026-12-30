# macOS measuring tools

The tools behind the numbers in BENCHMARKS.md. None of them opens a visible window or takes focus: each is a small
library inserted with `DYLD_INSERT_LIBRARIES`, so the benchmark itself is not changed.

They expect this layout, one folder up from the repository: `gpubench/` with these files and the built libraries,
`organza/` (this repository), and for the comparison with Zed `target-up/` (GPUI) and `target-fast/` (GPUI Fast) built
from their own sources.

Build the libraries:

```sh
clang -O2 -dynamiclib -fobjc-arc -framework AppKit -framework Metal -framework QuartzCore gputime.m -o libgputime.dylib
clang -O2 -dynamiclib -fobjc-arc -framework AppKit -framework QuartzCore launch.m -o liblaunch.dylib
clang -O2 -dynamiclib -fobjc-arc -framework AppKit -framework QuartzCore allocs.m -o liballocs.dylib
clang -O2 -dynamiclib perframe.c -o libperframe.dylib
```

| Tool | What it measures |
|---|---|
| `gputime.m`, `run.py`, `norm.py`, `go.sh` | GPU time of every frame, divided by a fixed compute job's time, so the clock speed does not matter. A buffer counts for the frame it was committed in, also when the GPU ends it after the next one began. `go.sh <out> <rounds> <scales> name=binary ...` |
| `launch.m` | Time from start to the first frame, and every frame's time. |
| `allocs.m`, `allocs.py` | Who allocates on the main thread between frames 60 and 160, symbolised. |
| `perframe.c`, `perframe.sh` | Main-thread mallocs per second in a headless Metal run (`--headless`), which works with the display asleep. |
| `shots.sh <old> <new>` | Every showcase page, light and dark, at scales 1, 1.5 and 2, compared byte for byte. |

`docs/research/text-*.md` are the notes the text work was built from: where shaping allocated, which fonts Organza
can shape itself exactly, and what the CTLine path costs.
