"""The memory of a window on Windows, measured from outside the process.

    python bench/windows_memory.py rest  [--runs 6] [--wait 8] EXE [ARG ...]
    python bench/windows_memory.py life  [--wait 8] EXE [ARG ...]
    python bench/windows_memory.py soak  [--minutes 60] EXE [ARG ...]

rest   starts the program anew for each run, waits, and prints one line a run
       and the median. The first run of a new binary is extra, marked cold and
       left out: the driver compiles the shaders then and keeps about 20 MB.
life   one process: at rest, after each 200 resizes, minimised and restored.
soak   one process that draws by itself, such as `organza-perf --demo`,
       sampled every 30 seconds.

private is the commit charge (Private Bytes), ws the working set, gpu_ded and
gpu_shared the dedicated and shared memory of the GPU counters, all in MB of
2^20 bytes. The window goes behind the others and is ended at the end; the
script ends no other process.
"""

import argparse
import ctypes as C
import ctypes.wintypes as W
import statistics
import subprocess
import time

MB = 1 << 20
kernel32 = C.WinDLL("kernel32", use_last_error=True)
psapi = C.WinDLL("psapi")
user32 = C.WinDLL("user32")
pdh = C.WinDLL("pdh")
SW_SHOWNOACTIVATE, SW_SHOWMINNOACTIVE = 4, 7
SWP_NOSIZE, SWP_NOMOVE, SWP_NOZORDER, SWP_NOACTIVATE = 1, 2, 4, 16
HWND_BOTTOM = 1
PDH_LARGE = 0x400


class Counters(C.Structure):
    _fields_ = [("cb", W.DWORD), ("page_faults", W.DWORD)] + [
        (name, C.c_size_t)
        for name in "peak_ws ws peak_paged paged peak_nonpaged nonpaged commit peak_commit private".split()
    ]


psapi.GetProcessMemoryInfo.argtypes = [W.HANDLE, C.POINTER(Counters), W.DWORD]
user32.SetWindowPos.argtypes = [W.HWND, W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.UINT]
user32.ShowWindow.argtypes = [W.HWND, C.c_int]
OnWindow = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)


class Program:
    def __init__(self, command):
        startup = subprocess.STARTUPINFO()
        startup.dwFlags = subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = SW_SHOWNOACTIVATE
        self.process = subprocess.Popen(command, startupinfo=startup, stdout=subprocess.DEVNULL)
        time.sleep(0.7)
        self.go_behind()

    def windows(self):
        found = []

        def look(window, _):
            pid = W.DWORD()
            user32.GetWindowThreadProcessId(W.HWND(window), C.byref(pid))
            if pid.value == self.process.pid and user32.IsWindowVisible(W.HWND(window)):
                found.append(window)
            return True

        user32.EnumWindows(OnWindow(look), 0)
        return found

    def go_behind(self):
        for window in self.windows():
            user32.SetWindowPos(window, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)

    def memory(self):
        if self.process.poll() is not None:
            raise SystemExit(f"the program ended with {self.process.returncode}")
        counters = Counters(cb=C.sizeof(Counters))
        if not psapi.GetProcessMemoryInfo(int(self.process._handle), C.byref(counters), counters.cb):
            raise C.WinError()
        dedicated, shared = gpu_memory(self.process.pid)
        return {
            "private": counters.private / MB,
            "ws": counters.ws / MB,
            "gpu_ded": dedicated,
            "gpu_shared": shared,
            "peak_private": counters.peak_commit / MB,
        }

    def end(self):
        self.process.terminate()
        self.process.wait()


class CounterValue(C.Structure):
    _fields_ = [("status", W.DWORD), ("large", C.c_longlong)]


class CounterItem(C.Structure):
    _fields_ = [("name", W.LPWSTR), ("value", CounterValue)]


def gpu_memory(pid):
    """The dedicated and the shared GPU memory of a process, in MB."""
    query, totals = W.HANDLE(), []
    if pdh.PdhOpenQueryW(None, 0, C.byref(query)):
        raise SystemExit("the performance counters cannot be read")
    counters = [W.HANDLE(), W.HANDLE()]
    for counter, kind in zip(counters, ("Dedicated", "Shared")):
        path = f"\\GPU Process Memory(pid_{pid}_*)\\{kind} Usage"
        pdh.PdhAddEnglishCounterW(query, path, 0, C.byref(counter))
    pdh.PdhCollectQueryData(query)
    for counter in counters:
        size, count = W.DWORD(0), W.DWORD(0)
        read = lambda items: pdh.PdhGetFormattedCounterArrayW(counter, PDH_LARGE, C.byref(size), C.byref(count), items)
        read(None)
        items = C.create_string_buffer(size.value)
        found = size.value and read(items) == 0
        values = C.cast(items, C.POINTER(CounterItem))
        totals.append(sum(values[n].value.large for n in range(count.value)) / MB if found else 0.0)
    pdh.PdhCloseQuery(query)
    return tuple(totals)


def show(label, memory):
    print(f"{label:<24}", " ".join(f"{name}={value:.1f}" for name, value in memory.items()), flush=True)


def rest(args):
    runs = []
    for n in range(args.runs + 1):
        program = Program(args.command)
        time.sleep(args.wait)
        memory = program.memory()
        program.end()
        show(f"run {n}" if n else "cold", memory)
        if n:
            runs.append(memory)
    show("median", {name: statistics.median(run[name] for run in runs) for name in runs[0]})


def life(args):
    program = Program(args.command)
    time.sleep(args.wait)
    show("at rest", program.memory())
    window = program.windows()[0]
    frame = W.RECT()
    user32.GetWindowRect(W.HWND(window), C.byref(frame))
    width, height = frame.right - frame.left, frame.bottom - frame.top
    resize = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
    for n in range(1, 4):
        for step in range(200):
            wider = 0.8 * abs(step % 40 - 20) / 20
            size = int(width * (1 + wider)), int(height * (1 - wider / 2))
            user32.SetWindowPos(window, None, 0, 0, *size, resize)
            time.sleep(1 / 60)
        user32.SetWindowPos(window, None, 0, 0, width, height, resize)
        time.sleep(5)
        show(f"after {200 * n} resizes", program.memory())
    for n in range(1, 5):
        user32.ShowWindow(window, SW_SHOWMINNOACTIVE)
        time.sleep(5)
        show(f"minimised {n}", program.memory())
        user32.ShowWindow(window, SW_SHOWNOACTIVATE)
        program.go_behind()
        time.sleep(5)
        show(f"restored {n}", program.memory())
    program.end()


def soak(args):
    program = Program(args.command)
    began = time.monotonic()
    while (passed := time.monotonic() - began) < args.minutes * 60:
        time.sleep(30)
        show(f"{(passed + 30) / 60:.1f} min", program.memory())
    program.end()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    modes = parser.add_subparsers(required=True)
    for run in (rest, life, soak):
        mode = modes.add_parser(run.__name__)
        mode.add_argument("--wait", type=float, default=8, help="seconds before the first reading")
        if run is rest:
            mode.add_argument("--runs", type=int, default=6)
        if run is soak:
            mode.add_argument("--minutes", type=float, default=60)
        mode.add_argument("command", nargs=argparse.REMAINDER, metavar="EXE [ARG ...]")
        mode.set_defaults(run=run)
    args = parser.parse_args()
    if not args.command:
        parser.error("name the program to start")
    args.run(args)


if __name__ == "__main__":
    main()
