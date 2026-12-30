#!/usr/bin/env python3
"""Organza against `ui`, the framework of Blood: the nine scenes of organza-perf, without a window.

    python3 bench/blood/scenes.py --blood path/to/blood --source path/to/blood --organza target/release/organza-perf

`scenes/` has the scenes written for `ui`: the same texts, data, sizes, colours and timers. Both programs
get a turn 120 times a second and draw a page of 1280 x 820 into a texture when something changed. The
system counts for both, from outside, the CPU time and the memory of the whole process; on macOS also the
instructions and the GPU time. Where the drawing is done by the processor (a system without a GPU), its
work is in the CPU time. The two run in turn, and the order turns around with each round.
"""

import argparse
import ctypes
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

from languages import EXE, call, environment, first

SCENES = {"Spinner": "Spinner", "ScrollSidebar": "Scroll the sidebar", "ScrollPage": "Scroll a page", "ScrollTable": "Scroll a table",
          "RefreshTable": "Refresh a table", "ScrollList": "Scroll a list", "WorkspaceQuotes": "Trading: quotes",
          "WorkspaceScroll": "Trading: scroll", "WorkspaceHover": "Trading: hover"}
# The packages of `ui`. Its tests use the last one, and a check asks for that too.
PACKAGES = ["pkg/abi", "pkg/color", "pkg/gpu", "pkg/motion", "pkg/ui", "pkg/verify"]
HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
BUILDS = 3
# A text that stands once in the sources of both, and that an edit makes longer.
EDITED = '"Looks good to me."'


def usage(program):
    """CPU time in ms, memory in MB and instructions in millions of a running program, so far."""
    if sys.platform == "darwin":
        numbers = (ctypes.c_uint64 * 64)()
        if ctypes.CDLL(None).proc_pid_rusage(program.pid, 4, ctypes.byref(numbers)):
            raise RuntimeError("the program is gone")
        base = (ctypes.c_uint32 * 2)()
        ctypes.CDLL(None).mach_timebase_info(ctypes.byref(base))
        return {"cpu": (numbers[2] + numbers[3]) * base[0] / base[1] / 1e6, "memory": numbers[9] / (1 << 20), "instructions": numbers[31] / 1e6}
    if os.name == "nt":
        from ctypes import wintypes

        class Counters(ctypes.Structure):
            _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [(f"n{i}", ctypes.c_size_t) for i in range(9)]

        handle, times = wintypes.HANDLE(int(program._handle)), [ctypes.c_ulonglong() for _ in range(4)]
        ctypes.windll.kernel32.GetProcessTimes(handle, *map(ctypes.byref, times))
        counters = Counters(cb=ctypes.sizeof(Counters))
        ctypes.windll.kernel32.K32GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb)
        return {"cpu": (times[2].value + times[3].value) / 1e4, "memory": counters.n8 / (1 << 20)}
    fields = pathlib.Path(f"/proc/{program.pid}/stat").read_text().rsplit(")", 1)[1].split()
    status = pathlib.Path(f"/proc/{program.pid}/status").read_text()
    return {"cpu": (int(fields[11]) + int(fields[12])) * 1000 / os.sysconf("SC_CLK_TCK"), "memory": int(re.search(r"RssAnon:\s+(\d+)", status)[1]) / 1024}


def measure(command, seconds):
    """Holds a scene and counts for `seconds` of it, after a second and a half to start."""
    began = time.perf_counter()
    program = subprocess.Popen([str(c) for c in command], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    time.sleep(1.5)
    try:
        before, at = usage(program), time.perf_counter()
        time.sleep(seconds)
        after, took = usage(program), time.perf_counter() - at
        said = program.communicate(timeout=30)[1].strip().split("\n")[-1]
    except (OSError, RuntimeError, IndexError, TypeError, subprocess.TimeoutExpired) as err:
        program.kill()
        raise RuntimeError(f"{command}: {err}: {program.communicate()[1][-800:]}") from err
    drawn = re.search(r"fps ([\d.]+)", said)
    if not drawn or program.returncode:
        raise RuntimeError(f"{command} said: {said}, after {time.perf_counter() - began:.1f} s")
    fps = float(drawn[1])
    found = {"fps": fps, "cpu": (after["cpu"] - before["cpu"]) / took / fps, "percent": (after["cpu"] - before["cpu"]) / took / 10, "memory": after["memory"]}
    if "instructions" in after:
        found["instructions"] = (after["instructions"] - before["instructions"]) / took / fps
    return found


def build(args, work):
    """The Blood program, next to the sources of `ui`, with the seconds it took from nothing and after a change."""
    env = environment(work)
    if "BLOOD_CC" in os.environ:
        env["BLOOD_CC"] = os.environ["BLOOD_CC"]
    space = work / "space"
    for package in PACKAGES:
        shutil.copytree(args.source / package, space / package)
    (space / "perf").mkdir()
    for file in (HERE / "scenes").glob("*.blood"):
        shutil.copy(file, space / ("" if file.name == "workspace.blood" else "perf") / file.name)
    exe = space / f"scenes{EXE}"
    command = [args.blood, "build", "--release", "perf.main", "-o", exe]
    times = {"release, from nothing": call(command, space, env)}
    source = space / "perf/show.blood"
    text = source.read_text(encoding="utf-8")
    source.write_text(text + "\n// changed\n", encoding="utf-8")
    times["release, one line changed"] = call(command, space, env)
    source.write_text(text, encoding="utf-8")
    print(f"built {exe.stat().st_size / 1e6:.2f} MB: {times}", file=sys.stderr)
    return exe, times


def edits(args, work):
    """What an author waits for: this program, with its library, checked and built for development. From nothing, after a
    comment was added, and after a text changed, in ms, as `BUILDS` medians. The same place is changed in both."""
    env = environment(work / "edits")
    if "BLOOD_CC" in os.environ:
        env["BLOOD_CC"] = os.environ["BLOOD_CC"]
    cargo = ["cargo", "-q"]
    steps = {
        "blood": (work / "space", work / "space/perf/show.blood", "blood-cache",
                  {"check": [args.blood, "check", "perf"], "dev": [args.blood, "build", "--dev", "perf.main", "-o", f"dev{EXE}"]}),
        "organza": (REPO, REPO / "apps/organza-perf/src/showcase.rs", "target",
                    {"check": [*cargo, "check", "-p", "organza-perf"], "dev": [*cargo, "build", "-p", "organza-perf"]}),
    }
    found, n = {}, 0
    for round_ in range(BUILDS):
        for who in sorted(steps, reverse=bool(round_ % 2)):
            folder, source, cache, commands = steps[who]
            text = source.read_text(encoding="utf-8")
            try:
                for what, command in commands.items():
                    shutil.rmtree(work / "edits" / cache, ignore_errors=True)
                    key = f"{who}, {what}"
                    found.setdefault(f"{key}, new", []).append(call(command, folder, env) * 1000)
                    for _ in range(3):
                        n += 1
                        source.write_text(f"{text}\n// change {n}\n", encoding="utf-8")
                        found.setdefault(f"{key}, comment", []).append(call(command, folder, env) * 1000)
                        if text.count(EDITED) != 1:
                            raise RuntimeError(f"{source} has not one {EDITED}")
                        source.write_text(text.replace(EDITED, f"{EDITED[:-1]} {n}{EDITED[-1]}"), encoding="utf-8")
                        found.setdefault(f"{key}, changed", []).append(call(command, folder, env) * 1000)
            finally:
                source.write_text(text, encoding="utf-8")
    return {key: statistics.median(times) for key, times in found.items()}


def brought(program):
    """The libraries that a program on Linux needs and no distribution has, each with its size in MB."""
    if platform.system() != "Linux":
        return {}
    said = subprocess.run(["ldd", str(program)], check=True, capture_output=True, text=True).stdout
    paths = [pathlib.Path(line.split("=>")[1].split()[0]) for line in said.splitlines() if "=> /usr/local/" in line]
    return {path.name: path.resolve().stat().st_size / 1e6 for path in paths}


def shipped(program, work):
    """The size in MB of a program as an app ships it: without the tables for a debugger, which `blood build` keeps.
    Organza's is built with the profile `ship`, whose settings its guide gives for an app."""
    if os.name != "nt":
        program = pathlib.Path(shutil.copy(program, work / "stripped"))
        subprocess.run(["strip", str(program)], check=True, capture_output=True)
    return program.stat().st_size / 1e6


def report(args, runs, versions, times, sizes, needs, waits):
    middle = lambda scene, who, key: statistics.median(r[key] for r in runs[scene][who])

    def cell(scene, key, digits):
        blood, organza = ([r[key] for r in runs[scene][who]] for who in ("blood", "organza"))
        star = "\\*" if max(organza) >= min(blood) and max(blood) >= min(organza) else ""
        return f"{statistics.median(blood):.{digits}f} / {statistics.median(organza):.{digits}f}{star}"

    columns = [("fps", "Frames a second", 0), ("cpu", "CPU time for a frame, ms", 2), ("percent", "CPU, % of a core", 0), ("memory", "Memory, MB", 0)]
    # A virtual Mac counts no instructions: it says 0.
    if any(r.get("instructions") for found in runs.values() for r in found["organza"]):
        columns.insert(2, ("instructions", "Instructions for a frame, millions", 2))
    lines = [f"# Organza and Blood's ui: {time.strftime('%Y-%m-%d')}", "", *(f"- {v}" for v in versions),
             f"- the median of {args.rounds} rounds of {args.seconds:g} s; Blood / Organza; an asterisk where the ranges overlap", "",
             "| Scene | " + " | ".join(c[1] for c in columns) + " | CPU time, Blood ÷ Organza |", "| --- " * (len(columns) + 2) + "|"]
    ratios = []
    for scene, found in runs.items():
        if not (found["blood"] and found["organza"]):
            lines.append(f"| {SCENES[scene]} |" + " - |" * (len(columns) + 1))
            continue
        ratios.append(middle(scene, "blood", "cpu") / max(middle(scene, "organza", "cpu"), 1e-9))
        lines.append(f"| {SCENES[scene]} | " + " | ".join(cell(scene, key, digits) for key, _, digits in columns) + f" | {ratios[-1]:.2f} |")
    lines += ["", f"Geometric mean of the CPU time, Blood ÷ Organza: {statistics.geometric_mean(ratios) if ratios else float('nan'):.2f}. Above 1 Organza needs less.", "",
              f"The program without its tables for a debugger: Blood {sizes[0]:.2f} MB, Organza {sizes[1]:.2f} MB. " + "Blood built it in " + ", ".join(f"{v:.1f} s ({k})" for k, v in times.items()) + ".",
              "", "The same program checked and built for development, with its library, in ms, Blood / Organza:", "",
              "| | From nothing | A comment added | A text changed |", "| --- | --- | --- | --- |",
              *(f"| {name} | " + " | ".join(f"{waits[f'blood, {what}, {how}']:.0f} / {waits[f'organza, {what}, {how}']:.0f}" for how in ("new", "comment", "changed")) + " |"
                for what, name in (("check", "Check"), ("dev", "Development build")) if waits),
              *(f"\n{who} needs {name} beside it, {size:.2f} MB." for who, found in needs.items() for name, size in found.items())]
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("--blood", "--source", "--organza"):
        parser.add_argument(name, type=lambda p: pathlib.Path(p).resolve(), required=True)
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--seconds", type=float, default=2.0)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    # Git's shell on Windows finds a program without its `.exe`; the size of the file needs the whole name.
    if not args.organza.exists():
        args.organza = args.organza.with_name(args.organza.name + EXE)
    args.out.mkdir(parents=True, exist_ok=True)
    versions = [first([str(args.blood), "--version"]), first(["rustc", "--version"]), f"{platform.system()}, {platform.machine()}, {os.cpu_count()} threads"]
    hold = ["--seconds", str(int(args.seconds) + 3)]
    runs, failures = {scene: {"blood": [], "organza": []} for scene in SCENES}, []
    with tempfile.TemporaryDirectory() as folder:
        blood, times = build(args, pathlib.Path(folder).resolve())
        for round_ in range(args.rounds):
            for scene in SCENES:
                commands = {"blood": [blood, scene, *hold], "organza": [args.organza, "--headless", "--scene", scene, *hold]}
                for who in sorted(commands, reverse=bool(round_ % 2)):
                    try:
                        runs[scene][who].append(measure(commands[who], args.seconds))
                    except RuntimeError as err:
                        failures.append(str(err))
                        print(f"{scene}, {who}: {err}", file=sys.stderr)
            print(f"round {round_ + 1} of {args.rounds}", file=sys.stderr)
        sizes = [shipped(p, pathlib.Path(folder)) for p in (blood, args.organza)]
        try:
            waits = edits(args, pathlib.Path(folder).resolve())
        except RuntimeError as err:
            waits = {}
            failures.append(str(err))
            print(f"edits: {err}", file=sys.stderr)
        needs = {who: brought(p) for who, p in (("Blood's program", blood), ("Organza's program", args.organza))}
    (args.out / "summary.md").write_text(report(args, runs, versions, times, sizes, needs, waits), encoding="utf-8")
    raw = {"versions": versions, "runs": runs, "build seconds": times, "check and build, ms": waits, "libraries beside it, MB": needs, "failures": failures}
    (args.out / "runs.json").write_text(json.dumps(raw, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
