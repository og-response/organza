#!/usr/bin/env python3
"""Organza against BamboUI, on BamboUI's own two benchmark pages, in windows.

    python3 bench/bamboo/pages.py --bamboo path/to/its/build --organza target/ship/bench-bamboo --out DIR

The programs of BamboUI are `examples/random_bench` and `examples/deep_tree_bench` as its authors wrote them, on their
fast path: bindings that change nodes in place. `src/main.rs` has the same pages for Organza. Both change the page 60
times a second and draw it into a window of 1080 x 760. The system counts for both, from outside, the CPU time and the
memory of the whole process. Without a GPU the drawing is work of the processor, so it is in the CPU time. The programs
run in turn, one at a time, and the order turns around with each round.

It needs a display. On Linux that may be Xvfb, with `xwininfo` and, for the pictures, ImageMagick's `import`.
"""

import argparse
import json
import os
import pathlib
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "blood"))
from scenes import usage  # noqa: E402

EXE = ".exe" if os.name == "nt" else ""
PAGES = {"cards": "25 cards and 32 bars", "tree": "A tree of 12 levels"}
PROGRAMS = {"cards": "bamboo_random_bench_example", "tree": "bamboo_deep_tree_bench_example"}
TITLES = {("bamboo", "cards"): "BamboUI Random Benchmark", ("bamboo", "tree"): "BamboUI Deep Tree Benchmark",
          ("organza", "cards"): "Organza cards benchmark", ("organza", "tree"): "Organza tree benchmark"}
WHO = ("bamboo", "organza")
FPS = {"bamboo": re.compile(r"\[fps\] fps=([\d.]+)"), "organza": re.compile(r"BENCH_FPS ([\d.]+)")}


def is_shown(title):
    """Whether a window with this title is on the screen."""
    if os.name == "nt":
        import ctypes

        window = ctypes.windll.user32.FindWindowW(None, title)
        return bool(window) and bool(ctypes.windll.user32.IsWindowVisible(window))
    said = subprocess.run(["xwininfo", "-name", title], capture_output=True, text=True).stdout
    return "IsViewable" in said


def shared(program):
    """The memory in MB, with each page shared with other programs counted in part. Linux only."""
    if platform.system() != "Linux":
        return None
    rollup = pathlib.Path(f"/proc/{program.pid}/smaps_rollup").read_text()
    return int(re.search(r"^Pss:\s+(\d+)", rollup, re.M)[1]) / 1024


def server():
    """CPU time in ms of the display server so far, which shows what both programs draw."""
    if platform.system() != "Linux":
        return 0.0
    found = subprocess.run(["pgrep", "-x", "Xvfb"], capture_output=True, text=True).stdout.split()
    fields = [pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split() for pid in found]
    return sum(int(f[11]) + int(f[12]) for f in fields) * 1000 / os.sysconf("SC_CLK_TCK")


def picture(path):
    if platform.system() == "Linux":
        subprocess.run(["import", "-window", "root", str(path)], check=False)
    elif os.name == "nt":
        script = ("Add-Type -AssemblyName System.Drawing,System.Windows.Forms; $s=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; "
                  "$b=New-Object System.Drawing.Bitmap $s.Width,$s.Height; $g=[System.Drawing.Graphics]::FromImage($b); "
                  f"$g.CopyFromScreen(0,0,0,0,$b.Size); $b.Save('{path}')")
        subprocess.run(["powershell", "-NoProfile", "-Command", script], check=False)


def run(command, who, page, moves, seconds, shot=None):
    """Starts a program, waits for its window and counts for `seconds`, when it is warm or, held still, at rest."""
    env = {**os.environ, "BENCH_ANIM": "1" if moves else "0", "BENCH_FPS": "1", "BAMBOO_FPS_LOG": "1"}
    with tempfile.TemporaryFile("w+", encoding="utf-8", errors="replace") as said:
        began = time.perf_counter()
        program = subprocess.Popen([str(c) for c in command], stdout=said, stderr=subprocess.STDOUT, env=env, cwd=pathlib.Path(command[0]).parent)
        try:
            while not is_shown(TITLES[who, page]):
                if program.poll() is not None or time.perf_counter() - began > 30:
                    raise RuntimeError("it shows no window")
                time.sleep(0.004)
            shown = (time.perf_counter() - began) * 1000
            # Organza gives memory back two seconds after its last frame.
            time.sleep(2 if moves else 4)
            said.flush()
            place = os.fstat(said.fileno()).st_size
            before, display, at = usage(program), server(), time.perf_counter()
            time.sleep(seconds)
            after, display, took = usage(program), server() - display, time.perf_counter() - at
            if program.poll() is not None:
                raise RuntimeError("it ended by itself")
            found = {"window": shown, "started": before["cpu"], "percent": (after["cpu"] - before["cpu"]) / took / 10,
                     "display": display / took / 10, "memory": after["memory"], "shared": shared(program)}
            if shot:
                picture(shot)
            if moves:
                said.seek(place)
                rates = [float(rate) for rate in FPS[who].findall(said.read())]
                if not rates:
                    raise RuntimeError("it says no frames a second")
                found["fps"] = statistics.median(rates)
                found["cpu"] = found["percent"] * 10 / found["fps"]
            return found
        except (OSError, RuntimeError, TypeError, IndexError) as err:
            said.seek(0)
            raise RuntimeError(f"{who}, {page}, {'moving' if moves else 'still'}: {err}: {said.read()[-1500:]}") from err
        finally:
            program.kill()
            program.wait()


def shipped(files, work):
    """The size in MB of the files that an app ships, without the tables for a debugger."""
    total = 0
    for file in files:
        copy = pathlib.Path(shutil.copy(file, work / file.name))
        if os.name != "nt":
            subprocess.run(["strip", "--strip-unneeded", str(copy)], check=True, capture_output=True)
        total += copy.stat().st_size / 1e6
    return total


def needs(files):
    """The libraries of the system that the files name, on Linux."""
    if platform.system() != "Linux":
        return []
    said = "".join(subprocess.run(["readelf", "-d", str(file)], capture_output=True, text=True).stdout for file in files)
    return sorted(set(re.findall(r"NEEDED.*\[(.*?)\]", said)) - {file.name for file in files})


ROWS = [("moves", "fps", "Frames a second, of 60 that are due", 1), ("moves", "cpu", "CPU time for a frame, ms", 2),
        ("moves", "percent", "CPU while it moves, % of a core", 1), ("moves", "display", "CPU of the display server meanwhile, % of a core", 1),
        ("moves", "memory", "Private memory while it moves, MB", 1), ("moves", "shared", "Memory with a part of what is shared (PSS), MB", 1),
        ("still", "percent", "CPU at rest, % of a core", 2), ("still", "memory", "Private memory at rest, MB", 1),
        ("still", "shared", "PSS at rest, MB", 1), ("still", "window", "From the start to the window, ms", 0)]


def report(args, runs, versions, sizes, libraries):
    def cell(page, kind, key, digits, who):
        values = [r[key] for r in runs[page][kind][who] if r.get(key) is not None]
        return f"{statistics.median(values):.{digits}f} ({min(values):.{digits}f}–{max(values):.{digits}f})" if values else "-"

    lines = [f"# Organza and BamboUI: {time.strftime('%Y-%m-%d')}", "", *(f"- {v}" for v in versions),
             f"- the median of {args.rounds} rounds of {args.seconds:g} s, with the smallest and the largest"]
    for page, name in PAGES.items():
        lines += ["", f"## {name}", "", "| | BamboUI | Organza |", "| --- | --- | --- |"]
        lines += [f"| {title} | " + " | ".join(cell(page, kind, key, digits, who) for who in WHO) + " |"
                  for kind, key, title, digits in ROWS if (key != "shared" and key != "display") or platform.system() == "Linux"]
    lines += ["", f"What an app ships, without the tables for a debugger: BamboUI {sizes['bamboo']:.2f} MB, Organza {sizes['organza']:.2f} MB."]
    lines += [f"\n{who} names these libraries of the system: {', '.join(found)}." for who, found in libraries.items() if found]
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bamboo", type=lambda p: pathlib.Path(p).resolve(), required=True, help="the folder of its build")
    parser.add_argument("--organza", type=lambda p: pathlib.Path(p).resolve(), required=True)
    parser.add_argument("--about", action="append", default=[], help="a line for the top of the report")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--seconds", type=float, default=6.0)
    parser.add_argument("--out", type=lambda p: pathlib.Path(p).resolve(), required=True)
    args = parser.parse_args()
    if not args.organza.exists():
        args.organza = args.organza.with_name(args.organza.name + EXE)
    args.out.mkdir(parents=True, exist_ok=True)
    commands = {"bamboo": lambda page: [args.bamboo / (PROGRAMS[page] + EXE)], "organza": lambda page: [args.organza, page]}
    library = args.bamboo / ("bamboo.dll" if os.name == "nt" else "libbamboo.so")
    ships = {"bamboo": [args.bamboo / (PROGRAMS["cards"] + EXE), library], "organza": [args.organza]}
    runs = {page: {kind: {who: [] for who in WHO} for kind in ("moves", "still")} for page in PAGES}
    failures = []
    for round_ in range(args.rounds):
        for page in PAGES:
            for kind in ("moves", "still"):
                for who in sorted(WHO, reverse=bool(round_ % 2)):
                    shot = args.out / f"{who}-{page}.png" if round_ == 0 and kind == "moves" else None
                    try:
                        runs[page][kind][who].append(run(commands[who](page), who, page, kind == "moves", args.seconds, shot))
                    except RuntimeError as err:
                        failures.append(str(err))
                        print(err, file=sys.stderr)
        print(f"round {round_ + 1} of {args.rounds}", file=sys.stderr)
    with tempfile.TemporaryDirectory() as folder:
        sizes = {who: shipped([file.resolve() for file in files], pathlib.Path(folder)) for who, files in ships.items()}
    libraries = {name: needs(ships[who]) for who, name in (("bamboo", "BamboUI"), ("organza", "Organza"))}
    versions = [*args.about, f"{platform.system()}, {platform.machine()}, {os.cpu_count()} threads"]
    (args.out / "summary.md").write_text(report(args, runs, versions, sizes, libraries), encoding="utf-8")
    raw = {"versions": versions, "runs": runs, "sizes, MB": sizes, "libraries": libraries, "failures": failures}
    (args.out / "runs.json").write_text(json.dumps(raw, indent=1), encoding="utf-8")
    if failures:
        sys.exit(f"{len(failures)} runs failed")


if __name__ == "__main__":
    main()
