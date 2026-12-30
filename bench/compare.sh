#!/usr/bin/env bash
# Runs the showcase benchmark of Organza, GPUI Fast and upstream GPUI in turn,
# ROUNDS times, so that the three share the machine's state, and keeps every
# report in bench/results/<date>/ with a summary of the medians.
#
#   ORGANZA=path/to/organza-perf GPUI_FAST=path/to/gpui_perf GPUI_UPSTREAM=path/to/gpui_perf \
#     ROUNDS=3 bench/compare.sh
#
# Each binary must run where it can open windows: every scenario draws on
# screen, as a user would see it. Works on macOS, Linux (X11 or Wayland) and
# Windows (Git Bash). Build gpui_perf from longbridge/gpui-fast twice:
#   cargo build --release -p gpui_perf                                            # GPUI Fast
#   cargo build --release -p gpui_perf --no-default-features --features upstream  # GPUI
# with different CARGO_TARGET_DIRs. ORGANZA_ARGS is passed to Organza only (say
# "--fps 60" where the display has no vsync, such as Xvfb). GPUI_FRAMES sets
# upstream GPUI's frames alone: on Mesa's software Vulkan it draws about
# 3 frames a second, so 240 frames of nine scenes take over half an hour.
# RUN_TIMEOUT (seconds) stops a run that hangs. ORGANZA_WITH, such as
# "ORGANZA_FRAMES_AHEAD=2", runs Organza once more in each round with these
# variables, and the summary has it as organza-with.
set -euo pipefail

cd "$(dirname "$0")/.."
: "${ORGANZA:?set ORGANZA to the organza-perf binary}"
ROUNDS=${ROUNDS:-3}
FRAMES=${FRAMES:-240}
out="bench/results/$(date +%Y-%m-%d-%H%M)"
mkdir -p "$out"

{
  echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  # The hardware is written only on CI runners. A local run is on someone's own
  # computer, and its details must not end up in the public results.
  if [ -n "${CI:-}" ]; then
    case "$(uname -s)" in
      Darwin)
        echo "model: $(sysctl -n hw.model)"
        echo "cpu: $(sysctl -n machdep.cpu.brand_string)"
        echo "cores: $(sysctl -n hw.perflevel0.physicalcpu 2>/dev/null) performance, $(sysctl -n hw.perflevel1.physicalcpu 2>/dev/null) efficiency"
        echo "memory: $(( $(sysctl -n hw.memsize) / 1073741824 )) GB"
        echo "macos: $(sw_vers -productVersion) ($(sw_vers -buildVersion))"
        echo "power: $(pmset -g batt | head -1 | sed "s/.*'\(.*\)'.*/\1/")"
        echo "displays: $(system_profiler SPDisplaysDataType 2>/dev/null | grep 'UI Looks like' | sed 's/.*: //' | paste -sd ',' -)"
        ;;
      Linux)
        echo "cpu: $(grep -m1 'model name' /proc/cpuinfo | sed 's/.*: //')"
        echo "threads: $(nproc)"
        echo "memory: $(( $(grep MemTotal /proc/meminfo | awk '{print $2}') / 1048576 )) GB"
        echo "linux: $(. /etc/os-release 2>/dev/null; echo "${PRETTY_NAME:-?}"), kernel $(uname -r)"
        echo "session: ${XDG_SESSION_TYPE:-?}, DISPLAY=${DISPLAY:-}, WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-}"
        echo "gpu: $( (vulkaninfo --summary 2>/dev/null | grep -m1 deviceName | sed 's/.*= //') || echo '?')"
        ;;
      MINGW*|MSYS*|CYGWIN*)
        echo "cpu: $(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).Name' | tr -d '\r')"
        echo "threads: $(powershell -NoProfile -Command '(Get-CimInstance Win32_Processor).NumberOfLogicalProcessors' | tr -d '\r')"
        echo "memory: $(powershell -NoProfile -Command '[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)' | tr -d '\r') GB"
        echo "windows: $(powershell -NoProfile -Command '(Get-CimInstance Win32_OperatingSystem).Caption + \" \" + (Get-CimInstance Win32_OperatingSystem).BuildNumber' | tr -d '\r')"
        echo "gpu: $(powershell -NoProfile -Command '(Get-CimInstance Win32_VideoController | ForEach-Object Name) -join \", \"' | tr -d '\r')"
        ;;
    esac
  else
    echo "machine: local, not recorded"
  fi
  echo "rounds: $ROUNDS, frames per scenario: $FRAMES, warm-up: 30"
  echo "organza: $(git rev-parse --short HEAD)$(git diff --quiet || echo '+dirty')"
} > "$out/machine.txt"

run() {
  local name=$1 bin=$2; shift 2
  [ -n "$bin" ] || return 0
  echo "round $r: $name"
  local frames=$FRAMES
  [ "$name" = gpui ] && frames=${GPUI_FRAMES:-$FRAMES}
  local limit=()
  [ -n "${RUN_TIMEOUT:-}" ] && limit=(timeout "$RUN_TIMEOUT")
  ${limit[@]+"${limit[@]}"} "$bin" --auto --frames "$frames" "$@" > "$out/$name-$r.txt" 2>&1 || {
    echo "$name failed (exit $?): the end of $out/$name-$r.txt:"
    tail -n 15 "$out/$name-$r.txt"
  }
  sleep 5
}

# Each round starts with the next framework, so none always runs right after
# the same one.
for r in $(seq 1 "$ROUNDS"); do
  for k in 0 1 2 3; do
    case $(( (r - 1 + k) % 4 )) in
      0) run organza "$ORGANZA" ${ORGANZA_ARGS:-} ;;
      1) run gpui-fast "${GPUI_FAST:-}" --retention on ;;
      2) run gpui "${GPUI_UPSTREAM:-}" ;;
      3) [ -z "${ORGANZA_WITH:-}" ] || (export $ORGANZA_WITH; run organza-with "$ORGANZA" ${ORGANZA_ARGS:-}) ;;
    esac
  done
done

"$(command -v python3 || command -v python)" bench/summarize.py "$out" | tee "$out/summary.md"
