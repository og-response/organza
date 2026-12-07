#!/usr/bin/env bash
# Runs the showcase benchmark of Organza, GPUI Fast and upstream GPUI in turn,
# ROUNDS times, so that the three share the machine's state, and keeps every
# report in bench/results/<date>/ with a summary of the medians.
#
#   ORGANZA=path/to/organza-perf GPUI_FAST=path/to/gpui_perf GPUI_UPSTREAM=path/to/gpui_perf \
#     ROUNDS=3 bench/compare.sh
#
# Each binary must run from an app bundle or a terminal that can open
# windows: every scenario draws on screen, as a user would see it.
set -euo pipefail

cd "$(dirname "$0")/.."
: "${ORGANZA:?set ORGANZA to the organza-perf binary}"
ROUNDS=${ROUNDS:-3}
FRAMES=${FRAMES:-240}
out="bench/results/$(date +%Y-%m-%d-%H%M)"
mkdir -p "$out"

{
  echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "model: $(sysctl -n hw.model)"
  echo "cpu: $(sysctl -n machdep.cpu.brand_string)"
  echo "cores: $(sysctl -n hw.perflevel0.physicalcpu 2>/dev/null) performance, $(sysctl -n hw.perflevel1.physicalcpu 2>/dev/null) efficiency"
  echo "memory: $(( $(sysctl -n hw.memsize) / 1073741824 )) GB"
  echo "macos: $(sw_vers -productVersion) ($(sw_vers -buildVersion))"
  echo "power: $(pmset -g batt | head -1 | sed "s/.*'\(.*\)'.*/\1/")"
  echo "displays: $(system_profiler SPDisplaysDataType 2>/dev/null | grep 'UI Looks like' | sed 's/.*: //' | paste -sd ',' -)"
  echo "rounds: $ROUNDS, frames per scenario: $FRAMES, warm-up: 30"
  echo "organza: $(git rev-parse --short HEAD)$(git diff --quiet || echo '+dirty')"
} > "$out/machine.txt"

run() {
  local name=$1 bin=$2; shift 2
  [ -n "$bin" ] || return 0
  echo "round $r: $name"
  "$bin" --auto --frames "$FRAMES" "$@" > "$out/$name-$r.txt" 2>&1 || echo "$name failed: see $out/$name-$r.txt"
  sleep 5
}

# Each round starts with the next framework, so none always runs right after
# the same one.
for r in $(seq 1 "$ROUNDS"); do
  for k in 0 1 2; do
    case $(( (r - 1 + k) % 3 )) in
      0) run organza "$ORGANZA" ;;
      1) run gpui-fast "${GPUI_FAST:-}" --retention on ;;
      2) run gpui "${GPUI_UPSTREAM:-}" ;;
    esac
  done
done

python3 bench/summarize.py "$out" | tee "$out/summary.md"
