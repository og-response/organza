"""Markdown of `organza-perf --headless --auto --json` reports: the median of each
number over the given runs, one table per OS.

    python3 bench/ci_summary.py run-1.json run-2.json ...
"""

import collections
import json
import statistics
import sys


def median(values):
    values = [v for v in values if v is not None]
    return statistics.median(values) if values else None


def fmt(value, spec, unit=""):
    return "-" if value is None else f"{value:{spec}}{unit}"


def mib(value):
    return None if value is None else value / 1048576


def main(paths):
    by_os = collections.defaultdict(list)
    for path in paths:
        with open(path) as f:
            report = json.load(f)
        by_os[(report["os"], report["arch"])].append(report)

    for (os_name, arch), runs in sorted(by_os.items()):
        print(f"### {os_name} ({arch}), median of {len(runs)} run(s), {runs[0]['frames']} frames per scenario\n")
        start = [r["start"] for r in runs if r.get("start")]
        print(
            f"Start: {fmt(median([s['build_ms'] for s in start]), '.0f', ' ms')} to a GPU device and the built showcase, "
            f"first frame {fmt(median([s['first_frame_ms'] for s in start]), '.1f', ' ms')}. "
            f"Memory after the first frame {fmt(mib(median([s['memory_bytes'] for s in start])), '.1f', ' MiB')}, "
            f"peak {fmt(mib(median([r['peak_memory_bytes'] for r in runs])), '.1f', ' MiB')}.\n"
        )
        print("| Scenario | CPU p50 ms | CPU p95 ms | CPU p99 ms | Process CPU | Memory MiB |")
        print("| --- | --- | --- | --- | --- | --- |")
        names = [s["scenario"] for s in runs[0]["scenarios"]]
        for name in names:
            rows = [s for r in runs for s in r["scenarios"] if s["scenario"] == name]
            col = lambda key: median([s[key] for s in rows])
            print(
                f"| {name} | {fmt(col('cpu_ms_p50'), '.2f')} | {fmt(col('cpu_ms_p95'), '.2f')} | {fmt(col('cpu_ms_p99'), '.2f')} "
                f"| {fmt(col('process_cpu_percent'), '.0f', '%')} | {fmt(col('memory_mib'), '.0f')} |"
            )
        print()


if __name__ == "__main__":
    main(sys.argv[1:])
