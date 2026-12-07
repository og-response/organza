#!/usr/bin/env bash
# Binary size (as built and stripped), crates linked in, and lines of the
# framework's own code, for Organza and, when given, gpui_perf's two builds.
#
#   ORGANZA=path/to/organza-perf GPUI_FAST=... GPUI_UPSTREAM=... GPUI_SRC=path/to/gpui-fast bench/size.sh
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ORGANZA:?set ORGANZA to the organza-perf binary}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

mb() { printf "%.2f" "$(echo "$1 / 1048576" | bc -l)"; }
size_row() {
  local name=$1 bin=$2
  [ -n "$bin" ] || return 0
  cp "$bin" "$tmp/$name" && strip "$tmp/$name" 2>/dev/null
  echo "| $name | $(mb "$(stat -f%z "$bin")") MB | $(mb "$(stat -f%z "$tmp/$name")") MB |"
}
crates() { sed 's/ (\*)//' | sort -u | grep -c .; }
lines() { find "$@" \( -name '*.rs' -o -name '*.metal' \) -print0 | xargs -0 cat | wc -l | tr -d ' '; }

echo "| binary | as built | stripped |"
echo "| --- | --- | --- |"
size_row organza-perf "$ORGANZA"
size_row gpui_perf-fast "${GPUI_FAST:-}"
size_row gpui_perf-upstream "${GPUI_UPSTREAM:-}"
echo
echo "| | crates linked (macOS) | framework lines |"
echo "| --- | --- | --- |"
target=aarch64-apple-darwin
echo "| organza-perf | $(cargo tree -p organza-perf -e normal --prefix none --target $target | crates) | $(lines crates/organza crates/organza-macos) (organza, organza-macos) |"
if [ -n "${GPUI_SRC:-}" ]; then
  (
    cd "$GPUI_SRC"
    gpui_lines=$(lines crates/gpui crates/gpui_macos crates/gpui_apple crates/gpui_platform crates/gpui_wgpu)
    echo "| gpui_perf (GPUI Fast) | $(cargo tree --offline -p gpui_perf -e normal --prefix none --target $target | crates) | $gpui_lines (gpui, gpui_macos, gpui_apple, gpui_platform, gpui_wgpu) |"
    echo "| gpui_perf (upstream) | $(cargo tree --offline -p gpui_perf --no-default-features --features upstream -e normal --prefix none --target $target | crates) | - |"
  )
fi
