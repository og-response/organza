"""Medians of the `--auto` reports in a results folder, one table per metric."""

import pathlib
import re
import statistics
import sys

FRAMEWORKS = ["organza", "gpui-fast", "gpui", "organza-with"]
METRICS = [("fps", "frames drawn a second"), ("cpu p50", "ms"), ("cpu p95", "ms"), ("instr p50", "M"), ("proc", "%"), ("memory", "MB")]


def parse(path):
    rows = {}
    header = None
    for line in path.read_text().splitlines():
        if line.startswith("scenario"):
            header = re.split(r"\s{2,}", line.strip())
            continue
        if header is None or not line.strip() or line.startswith(("cpu ", "Measured", "Workspace quote")):
            continue
        cells = line.split()
        if len(cells) < 9:
            continue
        values = {}
        for name, unit in METRICS:
            column = {"fps": 2, "cpu p50": 3, "cpu p95": 4, "instr p50": 5, "proc": 6, "memory": 8}[name]
            raw = cells[column].rstrip("ms%MB").rstrip("M")
            try:
                values[name] = float(raw)
            except ValueError:
                pass
        rows[cells[0]] = values
    return rows


def main(folder):
    folder = pathlib.Path(folder)
    runs = {f: [parse(p) for p in sorted(folder.glob(f"{f}-[0-9]*.txt"))] for f in FRAMEWORKS}
    runs = {f: r for f, r in runs.items() if r}
    scenarios = []
    for reports in runs.values():
        for report in reports:
            for s in report:
                if s not in scenarios:
                    scenarios.append(s)
    print(f"# Results: {folder.name}\n")
    print((folder / "machine.txt").read_text())
    for name, unit in METRICS:
        print(f"\n## {name} ({unit}), median of {max(len(r) for r in runs.values())} rounds\n")
        print("| scenario | " + " | ".join(runs) + " | gpui-fast / organza | gpui / organza |")
        print("|---" * (len(runs) + 3) + "|")
        for s in scenarios:
            med = {}
            for f, reports in runs.items():
                vals = [r[s][name] for r in reports if s in r and name in r[s]]
                med[f] = statistics.median(vals) if vals else None
            cells = [f"{med[f]:.2f}" if med[f] is not None else "-" for f in runs]

            def ratio(other):
                a, b = med.get("organza"), med.get(other)
                return f"{b / a:.1f}x" if a and b else "-"

            # fps is not a cost: more is not worse, so it gets no ratio.
            ratios = ["-", "-"] if name == "fps" else [ratio("gpui-fast"), ratio("gpui")]
            print(f"| {s} | " + " | ".join(cells + ratios) + " |")


if __name__ == "__main__":
    main(sys.argv[1])
