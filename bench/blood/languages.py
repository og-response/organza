#!/usr/bin/env python3
"""Blood against Rust: the speed of nine small programs, and how long both take to build.

    python3 bench/blood/languages.py --blood path/to/blood --benchmarks path/to/blood-benchmarks

`blood-benchmarks` is a checkout of https://github.com/anomalyco/blood-benchmarks, which has the Blood
programs. Five of them have no Rust version there; `kernels/` has ours, step for step the same. The
other four, and the five programs that are built for the build times, have both versions there.

Every program prints its answer, and a run counts only when both languages print the same. The programs
run in turn, one at a time, and the order turns around with each round. Rust is built twice: as `cargo
build --release` does, and with the overflow checks that Blood always has.
"""

import argparse
import hashlib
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
KERNELS = {"nbody": "20000000", "spectral-norm": "5500", "fannkuch-redux": "11", "mandelbrot": "8000", "binary-trees": "19"}
SMALL = ["sieve", "mandelbrot", "nbody", "heapsort"]
# What a real edit changes in both sources of a small program: a text or a number, a new one each time.
EDITS = {"hello": (r'"hello', lambda n: f'"hello {n}'), "sieve": (r"\b10_?000_?000\b", lambda n: str(9_999_990 - n)),
         "mandelbrot": (r"\b2000\b", lambda n: str(1990 - n)), "nbody": (r"\b5_?000_?000\b", lambda n: str(4_999_990 - n)),
         "heapsort": (r"\b500_?000\b", lambda n: str(499_990 - n))}
WINDOWS = os.name == "nt"
EXE = ".exe" if WINDOWS else ""
X86 = platform.machine().lower() in ("x86_64", "amd64")
CPU = "x86-64-v3" if X86 else "apple-m1"
RUST = ["rustc", "--edition=2024", "-C", "opt-level=3", "-C", f"target-cpu={CPU}"]


def environment(work):
    """The variables of a build: no caches of anyone else, no network, and the same processor for both."""
    env = {k: v for k, v in os.environ.items() if not k.startswith(("BLOOD_", "B2_", "CARGO_")) or k == "CARGO_HOME"}
    for gone in ("RUSTFLAGS", "RUSTC_WRAPPER"):
        env.pop(gone, None)
    return env | {
        "BLOOD_CPU": CPU,
        "BLOOD_OFFLINE": "1",
        "BLOOD_TOOLCHAIN": "local",
        "BLOOD_CACHE_DIR": str(work / "blood-cache"),
        "CARGO_TARGET_DIR": str(work / "target"),
        "CARGO_NET_OFFLINE": "true",
    }


def call(command, cwd, env):
    """Runs a build step and answers how many seconds it took."""
    began = time.perf_counter()
    done = subprocess.run([str(c) for c in command], cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    took = time.perf_counter() - began
    if done.returncode:
        raise RuntimeError(f"{' '.join(map(str, command))}\n{done.stdout.decode(errors='replace')[-3000:]}")
    return took


def run(command):
    """Runs a program: its wall time and CPU time in ms, its peak memory in MB, and a hash of its answer."""
    began = time.perf_counter()
    program = subprocess.Popen([str(c) for c in command], stdout=subprocess.PIPE)
    digest = hashlib.sha256()
    while block := program.stdout.read(1 << 20):
        digest.update(block)
    if WINDOWS:
        program.wait()
        cpu, peak = windows_usage(program)
    else:
        _, status, usage = os.wait4(program.pid, 0)
        program.returncode = os.waitstatus_to_exitcode(status)
        cpu = (usage.ru_utime + usage.ru_stime) * 1000
        peak = usage.ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)
    wall = (time.perf_counter() - began) * 1000
    if program.returncode:
        raise RuntimeError(f"{command} ended with {program.returncode}")
    return {"wall": wall, "cpu": cpu, "peak": peak, "answer": digest.hexdigest()}


def peak_memory(command):
    """The peak memory of one more run, in MB. Linux gives a program that Python starts at least the
    memory of Python, so there GNU time starts it. None where that is missing."""
    if sys.platform != "linux":
        return run(command)["peak"]
    if not os.path.exists("/usr/bin/time"):
        return None
    done = subprocess.run(["/usr/bin/time", "-q", "-f", "%M", *map(str, command)], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    return int(done.stderr.strip().split("\n")[-1]) / 1024


def windows_usage(program):
    import ctypes
    from ctypes import wintypes

    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [(f"n{i}", ctypes.c_size_t) for i in range(8)]

    handle, times = wintypes.HANDLE(int(program._handle)), [ctypes.c_ulonglong() for _ in range(4)]
    ctypes.windll.kernel32.GetProcessTimes(handle, *map(ctypes.byref, times))
    counters = Counters(cb=ctypes.sizeof(Counters))
    ctypes.windll.kernel32.K32GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb)
    return (times[2].value + times[3].value) / 1e4, counters.n0 / (1 << 20)


def build_programs(args, work, env):
    """Every program, built for speed: name -> {variant: command}."""
    out, programs = work / "bin", {}
    out.mkdir()
    clbg, small = args.benchmarks / "benches/clbg-kernels", args.benchmarks / "benches/compile-time/langs"
    sources = [(name, clbg / name, HERE / "kernels" / f"{name}.rs", [n]) for name, n in KERNELS.items()]
    sources += [(f"{name} (small)", small / "blood" / name, small / "rust" / name / "src/main.rs", []) for name in SMALL]
    for name, blood, rust, arguments in sources:
        stem = name.replace(" (small)", "-small")
        stage = work / "stage" / stem
        shutil.copytree(blood, stage)
        entry = blood.name.replace("-", "_") + ".main"
        found = {}
        for variant, more in (("blood", []), ("blood thin", ["--lto=thin"])):
            exe = out / f"{stem}-{variant.replace(' ', '-')}{EXE}"
            try:
                call([args.blood, "build", "--release", *more, entry, "-o", exe], stage, env)
                found[variant] = [exe, *arguments]
            except RuntimeError as err:
                print(f"not built: {name}, {variant}: {err}", file=sys.stderr)
        for variant, more in (("rust", []), ("rust checked", ["-C", "overflow-checks=yes"])):
            exe = out / f"{stem}-{variant.replace(' ', '-')}{EXE}"
            call([*RUST, *more, rust, "-o", exe], work, env)
            found[variant] = [exe, *arguments]
        programs[name] = found
    return programs


def speed(args, programs):
    """The programs in turn, `args.rounds` times. The first run of each is not counted."""
    runs = {name: {variant: [] for variant in found} for name, found in programs.items()}
    for name, found in programs.items():
        answers = {variant: run(command)["answer"] for variant, command in found.items()}
        if len(set(answers.values())) != 1:
            raise RuntimeError(f"{name}: the answers differ: {answers}")
        for round_ in range(args.rounds):
            order = list(found.items())
            for variant, command in order if round_ % 2 == 0 else reversed(order):
                result = run(command)
                if result.pop("answer") != answers[variant]:
                    raise RuntimeError(f"{name}, {variant}: another answer")
                runs[name][variant].append(result)
        for variant, command in found.items():
            runs[name][variant][0]["memory"] = peak_memory(command)
        print(f"{name}: " + ", ".join(f"{v} {middle(r, 'wall'):.0f} ms" for v, r in runs[name].items()), file=sys.stderr)
    return runs


def build_times(args, work, env):
    """How long both take to build one small program: from nothing, after a comment was added, and after
    a number or a text of it changed. A compiler that sees that a comment changes nothing may skip the rest."""
    small, found, edits = args.benchmarks / "benches/compile-time/langs", {}, 0
    for name in ["hello", *SMALL]:
        stage = work / "build" / name
        shutil.copytree(small / "blood" / name, stage / "blood")
        shutil.copytree(small / "rust" / name, stage / "rust")
        steps = {
            "blood": ([args.blood, "check", "."], [args.blood, "build", "--dev", f"{name}.main", "-o", f"dev{EXE}"],
                      [args.blood, "build", "--release", f"{name}.main", "-o", f"release{EXE}"], stage / "blood/main.blood"),
            "rust": (["cargo", "check", "-q"], ["cargo", "build", "-q"], ["cargo", "build", "-q", "--release"], stage / "rust/src/main.rs"),
        }
        for round_ in range(args.builds):
            for language in ("blood", "rust") if round_ % 2 == 0 else ("rust", "blood"):
                check, dev, release, source = steps[language]
                text = source.read_text(encoding="utf-8")
                for what, step in (("check", check), ("dev", dev), ("release", release)):
                    for cache in ("blood-cache", "target"):
                        shutil.rmtree(work / cache, ignore_errors=True)
                    key = (name, language, what)
                    found.setdefault((*key, "new"), []).append(call(step, stage / language, env) * 1000)
                    source.write_text(f"{text}\n// change {round_} {what}\n", encoding="utf-8")
                    found.setdefault((*key, "comment"), []).append(call(step, stage / language, env) * 1000)
                    edits += 1
                    pattern, to = EDITS[name]
                    changed, times = re.subn(pattern, lambda _: to(edits), text, count=1)
                    if not times:
                        raise RuntimeError(f"nothing to change in {source}")
                    source.write_text(changed, encoding="utf-8")
                    found.setdefault((*key, "changed"), []).append(call(step, stage / language, env) * 1000)
                    if name == "hello" and what != "check":
                        built = stage / "blood" / f"{what}{EXE}" if language == "blood" else work / "target" / {"dev": "debug"}.get(what, what) / f"hello{EXE}"
                        if str(edits) not in first([str(built)]):
                            raise RuntimeError(f"{built} was not built again")
                    source.write_text(text, encoding="utf-8")
                for what in ("dev", "release"):
                    file = stage / f"blood/{what}{EXE}" if language == "blood" else None
                    if file and file.exists():
                        found.setdefault((name, language, what, "size"), []).append(file.stat().st_size / 1e6)
                if language == "rust":
                    call(dev, stage / language, env)
                    for what, folder in (("dev", "debug"), ("release", "release")):
                        exe = work / "target" / folder / f"{name}{EXE}"
                        if exe.exists():
                            found.setdefault((name, language, what, "size"), []).append(exe.stat().st_size / 1e6)
        print(f"built {name}", file=sys.stderr)
    return found


def first(command):
    """The first line that a program prints."""
    return subprocess.run(command, capture_output=True, text=True).stdout.strip().split("\n")[0]


def memory_cell(runs):
    memory = runs[0].get("memory") if runs else None
    return f"{memory:.1f}" if memory else "-"


def middle(runs, key):
    return statistics.median(r[key] for r in runs)


def cell(runs, key, digits=0):
    values = [r[key] for r in runs]
    return f"{statistics.median(values):.{digits}f} ({min(values):.{digits}f}–{max(values):.{digits}f})"


def mean(ratios):
    return statistics.geometric_mean(ratios) if ratios else float("nan")


def report(args, runs, builds, versions):
    lines = [f"# Blood and Rust: {time.strftime('%Y-%m-%d')}", "", *(f"- {v}" for v in versions), ""]
    if runs:
        lines += speed_report(args, runs)
    if builds:
        lines += build_report(args, builds)
    return "\n".join(lines)


def speed_report(args, runs):
    variants = ["blood", "blood thin", "rust", "rust checked"]
    lines = [f"## Speed: wall time in ms, the median of {args.rounds} runs, with the shortest and the longest", "",
             "| Program | " + " | ".join(variants) + " | rust ÷ blood | rust checked ÷ blood |", "| --- " * 7 + "|"]
    plain, checked = [], []
    for name, found in runs.items():
        cells = [cell(found[v], "wall") if found.get(v) else "-" for v in variants]
        if found.get("blood"):
            mine = middle(found["blood"], "wall")
            plain.append(middle(found["rust"], "wall") / mine)
            checked.append(middle(found["rust checked"], "wall") / mine)
            cells += [f"{plain[-1]:.2f}", f"{checked[-1]:.2f}"]
        else:
            cells += ["-", "-"]
        lines.append(f"| {name} | " + " | ".join(cells) + " |")
    lines += ["", f"Geometric mean of rust ÷ blood: {mean(plain):.2f}, and {mean(checked):.2f} with overflow checks in Rust. "
              "Above 1 Blood is faster.", "", "## Peak memory, MB", "", "| Program | " + " | ".join(variants) + " |", "| --- " * 5 + "|"]
    for name, found in runs.items():
        lines.append(f"| {name} | " + " | ".join(memory_cell(found.get(v)) for v in variants) + " |")
    return [*lines, ""]


def build_report(args, builds):
    columns = [("new", "from nothing"), ("comment", "a comment added"), ("changed", "a number or text changed"), ("size", "file, MB")]
    lines = [f"## Building a program of one file: ms, the median of {args.builds}", "",
             "| Program | Step | " + " | ".join(f"{who}, {what}" for _, what in columns for who in ("Blood", "Rust")) + " |", "| --- " * 10 + "|"]
    for name in ["hello", *SMALL]:
        for what in ("check", "dev", "release"):
            cells = []
            for how, _ in columns:
                for language in ("blood", "rust"):
                    values = builds.get((name, language, what, how))
                    cells.append(f"{statistics.median(values):.{2 if how == 'size' else 0}f}" if values else "-")
            lines.append(f"| {name} | {what} | " + " | ".join(cells) + " |")
    return [*lines, ""]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--blood", type=lambda p: pathlib.Path(p).resolve(), required=True)
    parser.add_argument("--benchmarks", type=lambda p: pathlib.Path(p).resolve(), required=True)
    parser.add_argument("--rounds", type=int, default=10)
    parser.add_argument("--builds", type=int, default=5)
    parser.add_argument("--only", choices=["speed", "builds"])
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    versions = [first([str(args.blood), "--version"]), first(["rustc", "--version"]), f"{platform.system()}, {platform.machine()}, built for {CPU}"]
    with tempfile.TemporaryDirectory() as folder:
        work = pathlib.Path(folder).resolve()
        env = environment(work)
        runs = speed(args, build_programs(args, work, env)) if args.only != "builds" else {}
        builds = build_times(args, work, env) if args.only != "speed" else {}
    (args.out / "summary.md").write_text(report(args, runs, builds, versions), encoding="utf-8")
    raw = {"versions": versions, "speed": runs, "builds": {" ".join(k): v for k, v in builds.items()}}
    (args.out / "runs.json").write_text(json.dumps(raw, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
