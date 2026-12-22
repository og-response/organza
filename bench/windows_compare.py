"""Organza against GPUI Fast and GPUI on Windows, all measured from outside the process.

    python bench/windows_compare.py [NAME=]ORGANZA_PERF.exe ... [--rivals DIR]
        [--rounds 5] [--frames 780] [--scenes Spinner,ScrollTable] [--starts 8]
        [--label "discrete GPU"] [--out DIR]

One command prints the tables and keeps them, with every reading, in
bench/results/<date>-windows/. Name several builds of organza-perf to compare
branches in the same rounds. DIR holds gpui-fast.exe and gpui.exe, both
gpui_perf from longbridge/gpui-fast (see BENCHMARKS.md); without --rivals it is
$ORGANZA_RIVALS, or \\organza-bench\\bin on the current drive. A rival that is
not there is left out.

Every scene of every program is a process of its own, and the programs take
turns within a scene, so a change of the PC's state falls on all of them. What
is read, by other means than the program's own:

  CPU time   QueryProcessCycleTime, the whole process, and QueryThreadCycleTime
             for the thread of the window. They count at a fixed rate, by which
             the script turns them into time.
  GPU time   the running time of the process on every GPU engine, from
             D3DKMTQueryStatistics.
  frames     the presents of the process, from the same call. The frames a
             second that the program itself says it drew stand beside them.
  memory     private bytes and working set, now and at their peak, and the
             dedicated and shared GPU memory of the process.
  start      from CreateProcess until a frame was presented and the window is
             shown, whichever comes last.

The windows stay behind the others and never take the focus. The lowest rows of
each reach over the bottom of the screen, where no window can cover them: a
program may stop drawing when it finds that nobody can see its window.

The machine's hardware is never written down: the results are public.

When the main checkout has .claude/build-guard/build-guard.py, its slots are
held for the whole run, from a process that waits outside this one, since the
guard lowers the priority of what it runs. While a game that it names is open
nothing is started, nor while the screen is locked or off, where Windows hides
the windows and a program may stop drawing. A run that this interrupts is made
again.
"""

import argparse
import ast
import atexit
import ctypes as C
import ctypes.wintypes as W
import datetime
import json
import os
import pathlib
import re
import statistics
import subprocess
import sys
import time

from windows_memory import (
    HWND_BOTTOM,
    MB,
    SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE,
    SWP_NOSIZE,
    Counters,
    OnWindow,
    gpu_memory,
    kernel32,
    psapi,
    user32,
)

SCENES = (
    "Spinner ScrollSidebar ScrollPage ScrollTable RefreshTable ScrollList "
    "WorkspaceQuotes WorkspaceScroll WorkspaceHover"
).split()
RIVALS = {"gpui-fast": ["--auto", "--retention", "on"], "gpui": ["--auto"]}
WINDOW = (1280, 820)
# Rows of the page that lie below the screen.
UNCOVERED = 8
SM_CYSCREEN = 1
# The window's own thread moves it, so the script never waits for a busy program.
SWP_ASYNCWINDOWPOS = 0x4000
# GPUI's timers run on the system's 15.6 ms grid, so gpui_perf's quotes, due
# every 16 ms, come every 31 ms, and Organza's every 16 ms. With 15 ms they come
# on every step of the grid, so that all programs get about 63 a second.
QUOTES = {"GPUI_PERF_STREAM_MS": "15"}
# Frames of a scene that count as drawn at the same rate, for costs per frame.
SAME_RATE = 0.05
# A scene is read from SETTLE seconds after its first present, past the warm-up
# frames, for READ seconds. The time is the same for all, not the ticks: a program
# that steps 60 times a second needs four times as long for the same ticks, and
# within those seconds the GPU lowers its clock and the driver gives memory back.
SETTLE, READ = 0.5, 2.0
# After this many seconds the memory of a window at rest no longer falls.
REST = 4.5
POWER_THROTTLING, EXECUTION_SPEED, IGNORE_TIMER_RESOLUTION = 4, 1, 4
gdi32 = C.WinDLL("gdi32")
dwmapi, wtsapi32 = C.WinDLL("dwmapi"), C.WinDLL("wtsapi32")
wtsapi32.WTSQuerySessionInformationW.argtypes = [W.HANDLE, W.DWORD, C.c_int, C.c_void_p, C.c_void_p]
wtsapi32.WTSFreeMemory.argtypes = [C.c_void_p]
user32.GetForegroundWindow.restype = W.HWND
kernel32.OpenThread.restype = W.HANDLE
kernel32.OpenProcess.restype = W.HANDLE
for query in (kernel32.QueryProcessCycleTime, kernel32.QueryThreadCycleTime):
    query.argtypes = [W.HANDLE, C.POINTER(C.c_uint64)]


class Throttling(C.Structure):
    _fields_ = [("version", W.ULONG), ("control", W.ULONG), ("state", W.ULONG)]


# The kernel's GPU counters, the source of Task Manager's. The layout is that of
# d3dkmthk.h in the Windows driver kit.


class Luid(C.Structure):
    _fields_ = [("low", W.DWORD), ("high", C.c_long)]


class AdapterInfo(C.Structure):
    _fields_ = [("handle", C.c_uint), ("luid", Luid), ("sources", C.c_ulong), ("rotation", W.BOOL)]


class AdapterList(C.Structure):
    _fields_ = [("count", C.c_ulong), ("adapters", C.POINTER(AdapterInfo))]


class Statistics(C.Structure):
    _fields_ = [
        ("kind", C.c_int),
        ("luid", Luid),
        ("process", W.HANDLE),
        ("result", C.c_uint32 * 194),
        ("index", C.c_uint32),
        ("padding", C.c_uint32),
    ]


ADAPTER, PROCESS_NODE = 0, 6
# In a node's result: the running time, then a count of switches, 16 of
# preemption, and pairs of packets sent and done, of which the eighth is the
# software queue's: one a present.
PRESENTS = 3 + 16 + 2 * 7


def gpu_query(kind, luid, process=None, index=0):
    question = Statistics(kind=kind, luid=luid, process=process, index=index)
    return question.result if gdi32.D3DKMTQueryStatistics(C.byref(question)) == 0 else None


def wide(result, at):
    return result[at] | result[at + 1] << 32


class Gpus:
    def __init__(self):
        found = AdapterList(0, None)
        gdi32.D3DKMTEnumAdapters2(C.byref(found))
        adapters = (AdapterInfo * found.count)()
        found.adapters = adapters
        if gdi32.D3DKMTEnumAdapters2(C.byref(found)):
            raise SystemExit("the GPU counters cannot be read")
        self.adapters = []
        for adapter in adapters[: found.count]:
            result = gpu_query(ADAPTER, adapter.luid)
            if result:
                self.adapters.append((adapter.luid, result[1]))

    def read(self, process):
        """Per adapter: the running time in ns and the presents of `process`."""
        used = []
        for luid, nodes in self.adapters:
            time_ns = presents = 0
            for node in range(nodes):
                result = gpu_query(PROCESS_NODE, luid, process, node)
                if result:
                    time_ns += wide(result, 0) * 100
                    presents += result[PRESENTS]
            used.append((time_ns, presents))
        return used


def cycle_ns():
    """How long a cycle of the counters is, from a busy loop. The highest rate is that of a loop that was not interrupted."""
    thread, rate = kernel32.GetCurrentThread(), 0
    before, after = C.c_uint64(), C.c_uint64()
    for _ in range(10):
        began = time.perf_counter()
        kernel32.QueryThreadCycleTime(thread, C.byref(before))
        while time.perf_counter() - began < 0.02:
            pass
        kernel32.QueryThreadCycleTime(thread, C.byref(after))
        rate = max(rate, (after.value - before.value) / (time.perf_counter() - began))
    return 1e9 / rate


def locked():
    """Whether the session is locked, from its WTSINFOEX: the flags follow the level, the id and the state."""
    this_session, info_ex = 0xFFFFFFFF, 25
    info, size = C.POINTER(C.c_int32)(), W.DWORD()
    if not wtsapi32.WTSQuerySessionInformationW(None, this_session, info_ex, C.byref(info), C.byref(size)):
        raise C.WinError()
    flags = info[4]
    wtsapi32.WTSFreeMemory(info)
    return flags == 0


def display_off():
    """The compositor waits for the display at every flush. While the display is off it waits for nothing, or
    makes a few frames a second."""
    began = time.perf_counter()
    for _ in range(8):
        dwmapi.DwmFlush()
    return not 8 * 0.001 < time.perf_counter() - began < 8 * 0.05


class Guard:
    """The build guard of this PC, if it has one: see the top of the file."""

    HOLD = (
        "import ctypes as c, sys; k = c.WinDLL('kernel32'); k.OpenProcess.restype = c.c_void_p;"
        "h = k.OpenProcess(0x100000, 0, int(sys.argv[1])); print('held', flush=True);"
        "k.WaitForSingleObject(c.c_void_p(h), 0xFFFFFFFF)"
    )

    def __init__(self, hold):
        self.games = set()
        root = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
            cwd=pathlib.Path(__file__).parent,
            capture_output=True,
            text=True,
        ).stdout.strip()
        script = pathlib.Path(root).parent / ".claude" / "build-guard" / "build-guard.py"
        if not root or not script.exists():
            return
        for line in ast.parse(script.read_text(encoding="utf-8")).body:
            if isinstance(line, ast.Assign) and getattr(line.targets[0], "id", "") == "GAMES":
                self.games = ast.literal_eval(line.value)
        self.wait()
        if not hold:
            return
        print("waiting for the build guard's slots", flush=True)
        command = [sys.executable, "-I", script, "--alone", script.parent, sys.executable, "-I", "-c", self.HOLD]
        self.holder = subprocess.Popen(
            [*map(str, command), str(os.getpid())], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True
        )
        if not any(line.strip() == "held" for line in self.holder.stdout):
            raise SystemExit("the build guard did not start")

    def playing(self):
        """Whether a game runs, from the names of all processes."""
        if not self.games:
            return False

        class Entry(C.Structure):
            _fields_ = [("size", W.DWORD), ("head", W.DWORD * 2), ("heap", C.c_size_t), ("tail", W.DWORD * 5)]
            _fields_ += [("name", W.WCHAR * 260)]

        kernel32.CreateToolhelp32Snapshot.restype = W.HANDLE
        snapshot = W.HANDLE(kernel32.CreateToolhelp32Snapshot(2, 0))
        entry, names = Entry(size=C.sizeof(Entry)), set()
        more = kernel32.Process32FirstW(snapshot, C.byref(entry))
        while more:
            names.add(entry.name.lower())
            more = kernel32.Process32NextW(snapshot, C.byref(entry))
        kernel32.CloseHandle(snapshot)
        return bool(names & self.games)

    def obstacle(self):
        """What keeps a run from being made now, or None."""
        if self.playing():
            return "a game is open"
        return "the screen is locked" if locked() else None

    def wait(self):
        """Until a run can be made. The display is only looked at here, since that takes a few frames."""
        told = None
        while reason := self.obstacle() or ("the display is off" if display_off() else None):
            if reason != told:
                print(f"{reason}: waiting", flush=True)
                told = reason
            time.sleep(10)


class Interrupted(Exception):
    """A game was opened, or the screen was locked, during a run."""


class Failed(Exception):
    """A run that cannot be used."""


class Run:
    """One process of a program, from its start to its end, behind the other windows."""

    def __init__(self, bench, command):
        self.bench, bench.current = bench, self
        startup = subprocess.STARTUPINFO()
        startup.dwFlags = subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = SW_SHOWNOACTIVATE
        self.samples, self.window, self.took_focus, self.checked = [], None, False, 0
        self.output = None
        self.began = time.perf_counter()
        self.process = subprocess.Popen(
            command,
            startupinfo=startup,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            creationflags=bench.priority,
            env=os.environ | QUOTES,
        )
        self.handle = int(self.process._handle)
        # Windows 11 may slow a process whose window is covered, and ignore its
        # timeBeginPeriod. This tells it to treat all programs as if seen.
        seen = Throttling(version=1, control=EXECUTION_SPEED | IGNORE_TIMER_RESOLUTION, state=0)
        if not kernel32.SetProcessInformation(self.handle, POWER_THROTTLING, C.byref(seen), C.sizeof(seen)):
            raise C.WinError(C.get_last_error())
        atexit.register(self.process.kill)

    def now(self):
        return time.perf_counter() - self.began

    def alive(self):
        return self.process.poll() is None

    def look_for_window(self):
        """The first window of the showcase's size, put in its place at once."""

        def look(window, _):
            pid, size = W.DWORD(), W.RECT()
            thread = user32.GetWindowThreadProcessId(W.HWND(window), C.byref(pid))
            if pid.value == self.process.pid and user32.IsWindowVisible(W.HWND(window)):
                user32.GetClientRect(W.HWND(window), C.byref(size))
                if size.right > 100:
                    self.window = window
                    self.thread = kernel32.OpenThread(0x0800, False, thread)
                    self.shown = self.now()
                    self.place()
                    return False
            return True

        user32.EnumWindows(OnWindow(look), 0)

    def place(self):
        """Puts the window behind the others, with its lowest rows below the screen, unless it is there."""
        frame, size, corner = W.RECT(), W.RECT(), W.POINT()
        user32.GetWindowRect(W.HWND(self.window), C.byref(frame))
        user32.GetClientRect(W.HWND(self.window), C.byref(size))
        user32.ClientToScreen(W.HWND(self.window), C.byref(corner))
        down = user32.GetSystemMetrics(SM_CYSCREEN) + UNCOVERED - corner.y - size.bottom
        if down:
            how = SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS
            user32.SetWindowPos(self.window, HWND_BOTTOM, frame.left, frame.top + down, 0, 0, how)

    def check_window(self):
        """Whether the window is there. It must have its size and not be minimised."""
        self.place()
        size = W.RECT()
        if user32.IsIconic(W.HWND(self.window)):
            raise Failed("the window is minimised")
        if not user32.IsWindowVisible(W.HWND(self.window)):
            return False
        user32.GetClientRect(W.HWND(self.window), C.byref(size))
        scale = user32.GetDpiForWindow(W.HWND(self.window)) / 96
        wanted = tuple(round(side * scale) for side in WINDOW)
        if (size.right, size.bottom) != wanted:
            raise Failed(f"the window is {size.right} x {size.bottom}, not {wanted[0]} x {wanted[1]}")
        self.checked = self.now()
        return True

    def sample(self):
        if self.window is None:
            self.look_for_window()
        front = W.DWORD()
        user32.GetWindowThreadProcessId(user32.GetForegroundWindow(), C.byref(front))
        self.took_focus |= front.value == self.process.pid
        process, thread = C.c_uint64(), C.c_uint64()
        at = self.now()
        kernel32.QueryProcessCycleTime(self.handle, C.byref(process))
        if self.window:
            kernel32.QueryThreadCycleTime(self.thread, C.byref(thread))
        counters = Counters(cb=C.sizeof(Counters))
        psapi.GetProcessMemoryInfo(self.handle, C.byref(counters), counters.cb)
        gpus = self.bench.gpus.read(self.handle)
        if self.alive():
            self.samples.append((at, process.value, thread.value, gpus, counters))

    def first_present(self):
        """The time from the start of the process until its window shows a frame, in ms."""
        look = 1
        while self.alive() and self.now() < self.bench.args.limit:
            if self.now() > look:
                look = self.now() + 1
                self.stop_if_disturbed()
            if self.window is None:
                self.look_for_window()
            elif any(presents for _, presents in self.bench.gpus.read(self.handle)):
                shown = self.now() * 1e3
                self.place()
                return shown
            time.sleep(0.0005)
        raise Failed("no present was counted")

    def stop_if_disturbed(self):
        if self.bench.guard.obstacle():
            self.end()
            raise Interrupted

    def watch(self, seconds, every=0.02):
        """Samples until the end of the process, or for `seconds`."""
        until, look = self.now() + seconds, 0
        while self.alive() and self.now() < until:
            self.sample()
            if self.now() > look:
                look = self.now() + 1
                self.stop_if_disturbed()
            time.sleep(every)

    def end(self):
        """Ends the process, if it runs. What it printed is kept."""
        if self.output is not None:
            return
        if self.alive():
            self.process.terminate()
        self.output = self.process.communicate()[0].decode("utf-8", "replace")
        atexit.unregister(self.process.kill)

    def between(self, first, last):
        """What the process used a second between two of its samples."""
        span = last[0] - first[0]
        gpu = [(b[0] - a[0], b[1] - a[1]) for a, b in zip(first[3], last[3])]
        return {
            "presents": sum(presents for _, presents in gpu) / span,
            "process_ns": (last[1] - first[1]) * self.bench.cycle_ns / span,
            "main_ns": (last[2] - first[2]) * self.bench.cycle_ns / span,
            "gpu_ns": sum(time_ns for time_ns, _ in gpu) / span,
        }


def memory(counters):
    return {"private": counters.private / MB, "ws": counters.ws / MB}


class Bench:
    def __init__(self, args):
        user32.SetProcessDpiAwarenessContext(C.c_void_p(-4))
        # The display must stay on, or the compositor stops asking for frames.
        kernel32.SetThreadExecutionState(0x80000003)
        self.args = args
        self.guard = Guard(not args.no_guard)
        self.priority = 0 if args.no_guard else subprocess.NORMAL_PRIORITY_CLASS
        self.gpus, self.cycle_ns = Gpus(), cycle_ns()
        self.programs, self.rows, self.warned = {}, [], set()
        for given in args.organza:
            name, _, path = given.rpartition("=")
            self.programs[name or "organza"] = (path, ["--auto"], ["--no-activate"])
        rivals = pathlib.Path(args.rivals)
        for name, auto in RIVALS.items():
            if (rivals / f"{name}.exe").exists():
                self.programs[name] = (str(rivals / f"{name}.exe"), auto, [])
            else:
                print(f"no {name}.exe in {rivals}: left out")

    def in_turn(self, round_):
        names = list(self.programs)
        first = round_ % len(names)
        return names[first:] + names[:first]

    def run(self, measure, name, *args):
        """One run, made again after it was disturbed, and once more when it cannot be used."""
        failures = 0
        while True:
            self.guard.wait()
            try:
                return measure(name, *args)
            except Interrupted:
                pass
            except Failed as failure:
                failures += 1
                self.current.end()
                print(f"{name}, {measure.__name__} {args}: {failure}", flush=True)
                if failures == 2:
                    raise SystemExit("failed twice") from failure

    def keep(self, kind, name, run, **values):
        if run.took_focus and name not in self.warned:
            self.warned.add(name)
            print(f"{name} took the focus; its --auto must open a window that does not")
        self.rows.append({"kind": kind, "program": name, **values})

    def start(self, name, round_, rest):
        path, _, showcase = self.programs[name]
        run = Run(self, [path, *showcase])
        first = run.first_present()
        values = {"round": round_, "start_ms": first}
        run.watch(REST if rest else 0.2)
        if rest:
            if not run.check_window():
                raise Failed("the window is hidden")
            settled = [sample for sample in run.samples if sample[0] > run.samples[-1][0] - 2]
            dedicated, shared = gpu_memory(run.process.pid)
            values |= memory(settled[-1][4]) | {"gpu_dedicated": dedicated, "gpu_shared": shared}
            values |= {f"rest_{key}": value for key, value in run.between(settled[0], settled[-1]).items()}
        run.end()
        self.keep("start", name, run, **values)

    def scene(self, name, round_, scene):
        path, auto, _ = self.programs[name]
        run = Run(self, [path, *auto, "--only", scene, "--frames", str(self.args.frames)])
        gpu = (0, 0)
        while run.alive() and run.now() < self.args.limit:
            run.watch(0.25)
            if run.window and run.check_window() and run.alive():
                gpu = gpu_memory(run.process.pid)
        ended = not run.alive()
        run.end()
        # The program closes its window just before it ends.
        if not ended or run.now() - run.checked > 1:
            raise Failed(f"it did not finish, or its window was hidden: {run.output[-300:]}")
        report = re.search(rf"^{scene}\s+\S+\s+(\d+)", run.output, re.M)
        drawn = [sample[0] for sample in run.samples if any(presents for _, presents in sample[3])]
        if not drawn or not report:
            raise Failed(f"no present was counted, or no report: {run.output[-300:]}")
        begin = drawn[0] + SETTLE
        steady = [sample for sample in run.samples if begin <= sample[0] <= begin + READ]
        if drawn[-1] < begin + READ:
            raise Failed(f"the scene lasted {drawn[-1] - drawn[0]:.1f} s, {SETTLE + READ} are needed: raise --frames")
        values = run.between(steady[0], steady[-1]) | memory(steady[-1][4])
        values |= {"gpu_dedicated": gpu[0], "gpu_shared": gpu[1], "fps": float(report[1])}
        self.keep("scene", name, run, round=round_, scene=scene, **values)

    def tour(self, name, round_):
        path, auto, _ = self.programs[name]
        run = Run(self, [path, *auto, "--frames", "120"])
        run.watch(self.args.limit * 2)
        run.end()
        counters = run.samples[-1][4]
        peaks = {"peak_private": counters.peak_commit / MB, "peak_ws": counters.peak_ws / MB}
        self.keep("tour", name, run, round=round_, **peaks)

    def measure(self):
        args = self.args
        for name in self.programs:
            # The first run of a new binary is slower: the driver compiles the
            # shaders and the system checks the file. It is not kept.
            self.run(self.start, name, 0, False)
        self.rows.clear()
        for round_ in range(args.starts):
            for name in self.in_turn(round_):
                self.run(self.start, name, round_, round_ % 2 == 0)
        print("start and rest measured", flush=True)
        for round_ in range(args.rounds):
            for at, scene in enumerate(args.scenes):
                for name in self.in_turn(round_ + at):
                    self.run(self.scene, name, round_, scene)
            if round_ < args.tours:
                for name in self.in_turn(round_):
                    self.run(self.tour, name, round_)
            print(f"round {round_ + 1} of {args.rounds} measured", flush=True)


# The tables. A scene's cost is given per frame drawn, and the frames are the
# presents counted from outside.

SCENE_COSTS = [
    ("process_ns", "CPU time per frame, the whole process", "µs", 1e3, True),
    ("main_ns", "CPU time per frame, the window's thread", "µs", 1e3, True),
    ("gpu_ns", "GPU time per frame, all engines", "µs", 1e3, True),
    ("private", "Private bytes 2.5 s into a scene", "MB", 1, False),
    ("ws", "Working set 2.5 s into a scene", "MB", 1, False),
    ("gpu_dedicated", "Dedicated GPU memory 2.5 s into a scene", "MB", 1, False),
]
PROGRAM_COSTS = [
    ("start", "start_ms", "Start to the first frame shown, ms", 1),
    ("start", "private", "Private bytes at rest, MB", 1),
    ("start", "ws", "Working set at rest, MB", 1),
    ("start", "gpu_dedicated", "Dedicated GPU memory at rest, MB", 1),
    ("start", "gpu_shared", "Shared GPU memory at rest, MB", 1),
    ("start", "rest_process_ns", "CPU time at rest, ms a second", 1e6),
    ("start", "rest_presents", "Frames at rest, a second", 1),
    ("tour", "peak_private", "Peak private bytes over the nine scenes, MB", 1),
    ("tour", "peak_ws", "Peak working set over the nine scenes, MB", 1),
]


def number(value):
    return f"{value:.0f}" if abs(value) >= 100 else f"{value:.1f}" if abs(value) >= 10 else f"{value:.2f}"


def cell(values):
    """The median, and how far the lowest and the highest are apart."""
    if not values:
        return "-"
    middle = statistics.median(values)
    spread = f" ±{50 * (max(values) - min(values)) / middle:.0f} %" if middle and len(values) > 1 else ""
    return number(middle) + spread


class Report:
    def __init__(self, rows, programs, sizes):
        self.rows, self.programs, self.sizes, self.lost = rows, programs, sizes, []

    def values(self, program, kind, key, scene=None):
        found = {}
        for row in self.rows:
            if (row["program"], row["kind"], row.get("scene")) == (program, kind, scene) and key in row:
                found[row["round"]] = row[key]
        return found

    def compare(self, what, scene, ours, other, theirs):
        """How many times ours theirs is: the median of the rounds, and the lowest and the highest."""
        ratios = [theirs[n] / ours[n] for n in ours if n in theirs and ours[n]]
        if not ratios:
            return "-"
        middle, low, high = statistics.median(ratios), min(ratios), max(ratios)
        if middle < 1.1 and other in RIVALS:
            verdict = "worse" if high < 1 else "better, by little" if low > 1 else "equal within the noise"
            self.lost.append((what, other, verdict, middle, low, high, scene))
        return f"{middle:.2f}× ({low:.2f}–{high:.2f})"

    def table(self, title, first, lines):
        ours, *others = self.programs
        heads = [first, *self.programs, *(f"{other} ÷ {ours}" for other in others)]
        return "\n".join([f"\n## {title}\n", "| " + " | ".join(heads) + " |", "|" + " --- |" * len(heads), *lines])

    def line(self, label, what, found, comparable=lambda other: True, scene=""):
        ours, *others = self.programs
        cells = [cell(list(found[name].values())) for name in self.programs]
        for other in others:
            theirs = found[other]
            cells.append(self.compare(what, scene, found[ours], other, theirs) if comparable(other) else "other rate")
        return "| " + " | ".join([label, *cells]) + " |"

    def per_program(self):
        lines = []
        for kind, key, label, scale in PROGRAM_COSTS:
            found = {}
            for name in self.programs:
                found[name] = {n: value / scale for n, value in self.values(name, kind, key).items()}
            if any(found.values()):
                lines.append(self.line(label, label, found, lambda _, key=key: key != "rest_presents"))
        sizes = {name: {0: size / MB} for name, size in self.sizes.items()}
        lines.append(self.line("Program file, MB", "Program file, MB", sizes))
        return self.table("Start, rest, peak and size", "", lines)

    def per_scene(self, scenes):
        rates = {(n, s): self.values(n, "scene", "presents", s) for n in self.programs for s in scenes}
        rate = {at: statistics.median(found.values()) for at, found in rates.items() if found}
        ours = next(iter(self.programs))
        lines = []
        for scene in scenes:
            cells, drawn = [], {}
            for name in self.programs:
                said = statistics.median(self.values(name, "scene", "fps", scene).values())
                cells.append(f"{rate[name, scene]:.0f} ({said:.0f})")
                # GPUI presents the last picture again after input, and does not count it.
                drawn[name] = min(rate[name, scene], said)
            for other in list(self.programs)[1:]:
                cells.append(f"{rate[other, scene] / rate[ours, scene]:.2f}×")
                ratio = drawn[ours] / drawn[other]
                if other in RIVALS and ratio < 1 - SAME_RATE:
                    self.lost.append(("Frames a second", other, "worse", ratio, ratio, ratio, scene))
            lines.append("| " + " | ".join([scene, *cells]) + " |")
        yield self.table("Frames a second: presents counted (frames the program says it drew)", "Scene", lines)
        for key, title, unit, scale, per_frame in SCENE_COSTS:
            lines = []
            for scene in scenes:
                found = {}
                for name in self.programs:
                    values = self.values(name, "scene", key, scene)
                    frames = rates[name, scene] if per_frame else dict.fromkeys(values, 1)
                    found[name] = {n: value / scale / frames[n] for n, value in values.items()}
                same = lambda other: abs(rate[other, scene] / rate[ours, scene] - 1) <= SAME_RATE
                comparable = same if per_frame else lambda _: True
                lines.append(self.line(scene, title, found, comparable, scene))
            if any(re.search(r"[1-9]", line.split("|", 2)[2]) for line in lines):
                yield self.table(f"{title}, {unit}", "Scene", lines)

    def losses(self):
        ours, groups = next(iter(self.programs)), {}
        for what, other, verdict, middle, low, high, scene in sorted(self.lost, key=lambda loss: loss[3]):
            text = f"{scene} {middle:.2f}× ({low:.2f}–{high:.2f})".strip()
            groups.setdefault((what, other, verdict), []).append(text)
        out = [f"\n## Where {ours} is worse or less than 10 % better, the worst first\n"]
        out += [f"- {what}, against {other}, {verdict}: {', '.join(at)}" for (what, other, verdict), at in groups.items()]
        return "\n".join(out if self.lost else [*out, "Nowhere."])

    def text(self, head, scenes):
        body = [self.per_program(), *(self.per_scene(scenes) if scenes else ())]
        return "\n".join([head, *body, self.losses()]) + "\n"


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("organza", nargs="+", metavar="[NAME=]EXE", help="organza-perf; ratios are against the first")
    parser.add_argument("--rivals", default=os.environ.get("ORGANZA_RIVALS", r"\organza-bench\bin"))
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--frames", type=int, default=780, help="display ticks measured in each scene")
    parser.add_argument("--starts", type=int, default=8, help="starts of each program; every other one rests after it")
    parser.add_argument("--tours", type=int, default=2, help="rounds with all scenes in one process, for the peak")
    parser.add_argument("--scenes", type=lambda s: [x for x in SCENES if x in s.split(",")], default=SCENES)
    parser.add_argument("--limit", type=float, default=60, help="seconds after which a start or a scene is given up")
    parser.add_argument("--label", default="", help="what drew it, in words that do not name the hardware")
    parser.add_argument("--no-guard", action="store_true", help="hold no slots and keep the caller's priority")
    parser.add_argument("--out", type=pathlib.Path)
    args = parser.parse_args()
    bench = Bench(args)
    bench.measure()

    sizes = {name: os.path.getsize(path) for name, (path, _, _) in bench.programs.items()}
    now = datetime.datetime.now()
    out = args.out or pathlib.Path(__file__).parent / "results" / f"{now:%Y-%m-%d-%H%M}-windows"
    out.mkdir(parents=True, exist_ok=True)
    head = (
        f"# Windows, from outside the process: {now:%Y-%m-%d}\n\n{args.label or 'hardware: local, not recorded'}; "
        f"{args.rounds} rounds, {args.frames} ticks a scene, {args.starts} starts. A cell is the median of the rounds "
        "and half the distance of the lowest and the highest. A ratio is the median of the rounds' ratios, with the "
        "lowest and the highest."
    )
    text = Report(bench.rows, bench.programs, sizes).text(head, args.scenes if args.rounds else [])
    (out / "summary.md").write_text(text, encoding="utf-8", newline="\n")
    runs = {"label": args.label, "frames": args.frames, "sizes": sizes, "runs": bench.rows}
    (out / "runs.json").write_text(json.dumps(runs, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(text)
    print(f"kept in {out}")


if __name__ == "__main__":
    main()
