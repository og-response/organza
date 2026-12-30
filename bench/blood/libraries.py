#!/usr/bin/env python3
"""Blood's own libraries against the usual crates of Rust: regular expressions, TOML and Markdown.

    python3 bench/blood/libraries.py --blood path/to/blood --source path/to/blood --benchmarks path/to/blood-benchmarks

`--source` is a checkout of https://github.com/anomalyco/blood at the version of the compiler, as the
libraries are packages of it. The programs, their arguments and their inputs are those of
blood-benchmarks, with ten times as many turns for the expressions; only the runs are ours. Beside them
stands Organza's own reader of Markdown, `markdown.rs`. All programs of a table do the same work with
the same input, one at a time and in turn. The crates are built as `cargo build --release` does, at the
versions pinned there.
"""

import argparse
import json
import pathlib
import platform
import re
import shutil
import sys
import tempfile
import time
import urllib.request

from languages import CPU, EXE, HERE, RUST, call, cell, environment, first, mean, middle, run

NAMES = "Sherlock|Holmes|Watson|Irene|Adler|Inspector|Lestrade"
WARM = 1
OURS = "organza-markdown"


def fetch(url, to):
    to.parent.mkdir(parents=True, exist_ok=True)
    if not to.exists():
        with urllib.request.urlopen(url, timeout=60) as page:
            to.write_bytes(page.read())
    return to


def blood_program(args, work, env, folder, name, packages, renamed=()):
    """The Blood program of a suite, in a workspace with the packages it uses. `renamed` has the names
    that a package changed since the program was written."""
    space = work / f"space-{name}"
    for package in packages:
        shutil.copytree(args.source / package, space / package)
    shutil.copytree(folder, space / name)
    main = space / name / "main.blood"
    text = main.read_text(encoding="utf-8")
    for old, new in renamed:
        text = text.replace(old, new)
    main.write_text(text, encoding="utf-8")
    members = ", ".join(f'"{m}"' for m in [*packages, name])
    (space / "workspace.blood").write_text(f"Workspace {{\n    members: [{members}]\n}}\n", encoding="utf-8")
    found = {}
    for variant, more in (("blood", []), ("blood thin", ["--lto=thin"])):
        exe = work / f"{name}-{variant.replace(' ', '-')}{EXE}"
        try:
            call([args.blood, "build", "--release", *more, f"{name}.main", "-o", exe], space, env)
            found[variant] = exe
        except RuntimeError as err:
            print(f"not built: {name}, {variant}: {err}", file=sys.stderr)
    return found


def rust_program(folder, package, work, env):
    stage = work / f"rust-{package}"
    shutil.copytree(folder, stage)
    env = {k: v for k, v in env.items() if k != "CARGO_NET_OFFLINE"} | {"RUSTFLAGS": f"-C target-cpu={CPU}", "CARGO_TARGET_DIR": str(stage / "target")}
    call(["cargo", "build", "-q", "--release", "--locked", "-p", package], stage, env)
    return stage / "target/release" / f"{package}{EXE}"


def regex(args, work, env):
    suite = args.benchmarks / "benches/regex"
    text = (suite / "run.sh").read_text(encoding="utf-8")
    commit = re.search(r'REBAR_COMMIT="(\w+)"', text)[1]
    root = f"https://raw.githubusercontent.com/BurntSushi/rebar/{commit}/benchmarks/haystacks"
    english = fetch(f"{root}/opensubtitles/en-sampled.txt", work / "data/en.txt")
    code = fetch(f"{root}/rust-src-tools-3b0d4813.txt", work / "data/code.txt")
    programs = blood_program(args, work, env, suite / "blood", "regex_bench", ["std", "pkg/regex", "pkg/verify"])
    programs["rust: regex"] = rust_program(suite / "rust", "regex-bench-rust", work, env)
    jobs = [("a word", "Sherlock", english, 10000), ("seven names", NAMES, english, 3000), ("a word in any case", "(?i)sherlock", english, 2000),
            ("words that end in -ing", r"\w+ing\b", english, 400), ("mail addresses in code", r"[\w.+-]+@[\w-]+\.[\w.-]+", code, 100),
            ("dates in code", "[0-9]{4}-[0-9]{2}-[0-9]{2}", code, 250), ("two words close together", "Sherlock.{0,20}Holmes", english, 2500),
            ("short quoted texts in code", '"[^"]{0,30}"', code, 150)]
    return {f"regex: {what}": {v: [p, "find_all", pattern, file, str(n)] for v, p in programs.items()} for what, pattern, file, n in jobs}


def toml(args, work, env):
    suite, data = args.benchmarks / "benches/toml", work / "toml"
    text = (suite / "run.sh").read_text(encoding="utf-8")
    for repo, sha, path, name in re.findall(r'^fetch\s+"([^"]+)"\s+"([^"]+)"\s+"([^"]+)"\s+"([^"]+)"', text, re.M):
        fetch(f"https://raw.githubusercontent.com/{repo}/{sha}/{path}", data / name)
    call([sys.executable, suite / "gen_corpus.py", data], work, env)
    lists = {}
    for kind, end in (("locks", "Cargo.lock"), ("manifests", "Cargo.toml")):
        lists[kind] = data / f"{kind}.list"
        lists[kind].write_text("".join(f"{f.as_posix()}\n" for f in sorted((data / kind).glob(f"*{end}"))), encoding="utf-8")
    programs = blood_program(args, work, env, suite / "blood", "tomlbench", ["pkg/toml"], [("toml.TomlValue", "toml.Value"), ("toml.TomlError", "toml.Error")])
    for name, package in (("rust: toml", "rtoml12"), ("rust: toml, borrowed", "rtoml12-detable"), ("rust: toml_edit", "rtoml-edit")):
        programs[name] = rust_program(suite / "rust", package, work, env)
    jobs = [("a lock file, 10 times", ["parse", data / "locks/zed.Cargo.lock", "10"]), ("ten lock files, 5 times", ["parse-batch", lists["locks"], "5"]),
            ("manifests, 20 times", ["parse-batch", lists["manifests"], "20"]), ("a file of 3 MB with every kind of value", ["parse", data / "rich-config.toml", "1"])]
    return {f"toml: {what}": {v: [p, *arguments] for v, p in programs.items()} for what, arguments in jobs}


def markdown(args, work, env):
    suite, data = args.benchmarks / "benches/markdown", work / "markdown"
    text = (suite / "run.sh").read_text(encoding="utf-8")
    found = {name: fetch(url, data / name) for name, url in re.findall(r'^fetch_checked "([^"]+)" "([^"]+)"', text, re.M)}
    order = re.findall(r'^    "([\w.]+)",$', text, re.M)
    documents = b"\n".join(found[n].read_bytes().rstrip(b"\n") + b"\n" for n in order)
    (data / "documents.md").write_bytes(documents * 4)
    (data / "spec.md").write_bytes(b"\n".join([found["cm_spec_0.31.2.txt"].read_bytes()] * 80))
    programs = blood_program(args, work, env, suite / "blood", "md_bench", ["std", "pkg/ansi", "pkg/html", "pkg/md"],
                             [("md.Out.new(", "Vec.with_capacity<u8>("), ("md.Out", "Vec<u8>")])
    programs["rust: pulldown-cmark"] = rust_program(suite / "rust-pulldown", "md_pulldown", work, env)
    programs["rust: comrak"] = rust_program(suite / "rust-comrak", "md_comrak", work, env)
    # The reader that `organza-markdown` draws from. It reads no pictures, and tables and `~~` in addition.
    programs[OURS] = work / f"organza-markdown{EXE}"
    call([*RUST, HERE / "markdown.rs", "-o", programs[OURS]], work, env)
    jobs = [("fifteen real documents", "documents.md"), ("the text of the specification", "spec.md")]
    return {f"markdown: {what}": {v: [p, "commonmark", data / file] for v, p in programs.items()} for what, file in jobs}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("--blood", "--source", "--benchmarks"):
        parser.add_argument(name, type=lambda p: pathlib.Path(p).resolve(), required=True)
    parser.add_argument("--rounds", type=int, default=10)
    parser.add_argument("--out", type=pathlib.Path, required=True)
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    versions = [first([str(args.blood), "--version"]), first(["rustc", "--version"]), f"{platform.system()}, {platform.machine()}, built for {CPU}"]
    lines = [f"# Libraries of Blood and crates of Rust: {time.strftime('%Y-%m-%d')}", "", *(f"- {v}" for v in versions),
             f"- wall time in ms, the median of {args.rounds} runs, with the shortest and the longest"]
    raw = {}
    with tempfile.TemporaryDirectory() as folder:
        work = pathlib.Path(folder).resolve()
        env = environment(work)
        for suite in (regex, toml, markdown):
            try:
                jobs = suite(args, work, env)
            except (RuntimeError, OSError) as err:
                lines += ["", f"## {suite.__name__}", "", f"Not run: {str(err).splitlines()[-1]}"]
                print(f"{suite.__name__}: {err}", file=sys.stderr)
                continue
            names = list(dict.fromkeys(v for found in jobs.values() for v in found))
            ours = [n for n in names if n.startswith("blood")]
            lines += ["", f"## {suite.__name__}", "", "| Work | " + " | ".join(names) + " | the fastest crate ÷ blood | same answer |", "| --- " * (len(names) + 3) + "|"]
            ratios = []
            for what, found in jobs.items():
                runs = {v: [] for v in found}
                for round_ in range(-WARM, args.rounds):
                    order = list(found.items())
                    for variant, command in order if round_ % 2 == 0 else reversed(order):
                        result = run(command)
                        if round_ >= 0:
                            runs[variant].append(result)
                raw[what] = runs
                answers = {r["answer"] for results in runs.values() for r in results}
                rust = min(middle(runs[v], "wall") for v in names if v not in ours and v != OURS)
                ratio = rust / middle(runs["blood"], "wall") if "blood" in runs else float("nan")
                ratios += [ratio] if "blood" in runs else []
                lines.append(f"| {what.split(': ', 1)[1]} | " + " | ".join(cell(runs[v], "wall") if v in runs else "-" for v in names)
                             + f" | {ratio:.2f} | {'yes' if len(answers) == 1 else 'no'} |")
                print(f"{what}: " + ", ".join(f"{v} {middle(r, 'wall'):.0f} ms, {middle(r, 'peak'):.0f} MB" for v, r in runs.items()), file=sys.stderr)
            lines += ["", f"Geometric mean of the fastest crate ÷ blood: {mean(ratios):.2f}. Above 1 Blood is faster."]
    (args.out / "summary.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    (args.out / "runs.json").write_text(json.dumps({"versions": versions, "runs": raw}, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
