"""Puts the crates of the workspace on crates.io, each after those it needs.

    python3 .github/publish.py VERSION           publishes them, with the token in CARGO_REGISTRY_TOKEN
    python3 .github/publish.py VERSION --check   says what it would publish
    python3 .github/publish.py VERSION --notes   prints what CHANGELOG.md says of the version, for its page on GitHub

A version on crates.io stays there for good. So one that is there already is left alone, and a run that stopped halfway
can be started again. crates.io takes only a few new names at a time: when it asks to wait, this waits.
"""

import json
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

WAIT = 5 * 60
# New names may come as slowly as one in ten minutes, and there are 14.
PATIENCE = 40


def crates(version):
    """The crates to publish, each after its dependencies, those of its tests too: crates.io wants to know them all."""
    asked = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"], check=True, stdout=subprocess.PIPE
    )
    # `publish = false` is an empty list here, and nothing said is null.
    ours = {p["name"]: p for p in json.loads(asked.stdout)["packages"] if p["publish"] != []}
    for name, package in ours.items():
        if package["version"] != version:
            sys.exit(f"{name} has the version {package['version']}, and not {version}")
    needs = {name: {d["name"] for d in p["dependencies"]} & ours.keys() for name, p in ours.items()}
    order = []
    while needs:
        ready = sorted(name for name, of in needs.items() if of <= set(order))
        if not ready:
            sys.exit(f"these need each other: {', '.join(sorted(needs))}")
        order += ready
        for name in ready:
            del needs[name]
    return order


def is_there(name, version):
    """Whether crates.io has this version of the crate."""
    url = f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}"
    try:
        with urllib.request.urlopen(url, timeout=60) as answer:
            return any(json.loads(line)["vers"] == version for line in answer.read().splitlines())
    except urllib.error.HTTPError as err:
        if err.code in (404, 410):
            return False
        raise


def publish(name):
    for _ in range(PATIENCE):
        # Every crate was built from its package just before, by the rehearsal.
        run = subprocess.run(
            ["cargo", "publish", "-p", name, "--locked", "--no-verify"], stderr=subprocess.PIPE, text=True
        )
        sys.stderr.write(run.stderr)
        if run.returncode == 0:
            return
        if "status 429" not in run.stderr:
            sys.exit(f"{name} was not published")
        print(f"crates.io asks to wait before {name}", flush=True)
        time.sleep(WAIT)
    sys.exit(f"crates.io did not take {name} for hours. Start this again later")


def notes(version):
    """The section of the version in CHANGELOG.md up to its first `###`, and where to read all of it."""
    with open("CHANGELOG.md", encoding="utf-8") as file:
        parts = re.split(r"^## (.*)\n", file.read(), flags=re.MULTILINE)
    for title, text in zip(parts[1::2], parts[2::2]):
        if title.split()[0].strip("[],") == version and text.strip():
            whole = f"https://github.com/og-response/organza/blob/v{version}/CHANGELOG.md"
            return f"{text.split(chr(10) + '### ')[0].strip()}\n\nEvery change is in [the changelog]({whole})."
    sys.exit(f"CHANGELOG.md has no section for {version}")


def main():
    version, *how = sys.argv[1:]
    if how == ["--notes"]:
        print(notes(version))
        return
    for name in crates(version):
        if is_there(name, version):
            print(f"{name} {version} is on crates.io already", flush=True)
        elif how == ["--check"]:
            print(f"{name} {version} is new", flush=True)
        else:
            publish(name)


if __name__ == "__main__":
    main()
