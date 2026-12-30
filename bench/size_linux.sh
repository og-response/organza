#!/usr/bin/env bash
# size_linux.sh OUT: builds organza-perf on Linux with each set of settings, and prints a table of the
# size of the file and of the CPU time of three scenes without a window, in turn, three rounds.
set -euo pipefail
out=$1 && mkdir -p "$out"
cd "$(dirname "$0")/.."

link() { local f="-C force-unwind-tables=no"; for a in "$@"; do f="$f -C link-arg=-Wl,$a"; done; echo "$f"; }
# `sizes ALL CORE`: how all crates are built, and how the two that work in each frame are.
sizes() { for p in "profile.ship.opt-level=$1" "profile.ship.package.organza.opt-level=$2" "profile.ship.package.organza-shell.opt-level=$2"; do echo --config "$p"; done; }
packed=(-z,pack-relative-relocs --icf=all -O2 -z,noseparate-code)
all=$(link "${packed[@]}")
# With `panic = "abort"` nobody unwinds: the tables for it are left out.
echo 'SECTIONS { /DISCARD/ : { *(.eh_frame) *(.gcc_except_table*) } } INSERT AFTER .rodata;' > "$out/no-tables.ld"
bare=$(link "${packed[@]}" "-T,$out/no-tables.ld")

build() { # NAME FLAGS [settings]
  local name=$1 flags=$2; shift 2
  RUSTFLAGS="$flags" cargo build -q --profile ship --locked -p organza-perf --target-dir "$out/t-$name" "$@" 2> "$out/$name.log" || { echo "| $name | not built |"; tail -20 "$out/$name.log" >&2; }
}
build as-now "" --config 'profile.ship.opt-level=3' &
build linker "$all" --config 'profile.ship.opt-level=3' &
build s-3 "$all" $(sizes '"s"' 3) &
wait
build z-2 "$all" $(sizes '"z"' 2) &
build z-2-bare "$bare" $(sizes '"z"' 2) &
CARGO_PROFILE_SHIP_STRIP=false build named "$all" $(sizes '"z"' 2) &
wait

variants=(as-now linker s-3 z-2 z-2-bare)
cpu() { # NAME SCENE: ms of CPU for a drawn frame
  local said
  said=$( { /usr/bin/time -f "%U %S" "$out/t-$1/ship/organza-perf" --headless --scene "$2" --seconds 2 >/dev/null; } 2>&1 | tail -2)
  echo "$said" | awk '/drawn/ { n = $2 } !/drawn/ { t = $1 + $2 } END { printf "%.3f\n", t * 1000 / (n + 60) }'
}
echo "| Settings | File, bytes | ScrollTable, ms | WorkspaceQuotes, ms | Spinner, ms |"
echo "| --- | --- | --- | --- | --- |"
for round in 1 2 3; do
  for v in "${variants[@]}"; do
    for scene in ScrollTable WorkspaceQuotes Spinner; do cpu "$v" "$scene" >> "$out/$v-$scene.txt"; done
  done
done
for v in "${variants[@]}"; do
  row="| $v | $(stat -c%s "$out/t-$v/ship/organza-perf")"
  for scene in ScrollTable WorkspaceQuotes Spinner; do row="$row | $(sort -n "$out/$v-$scene.txt" | sed -n 2p)"; done
  echo "$row |"
done
size -A "$out/t-named/ship/organza-perf" > "$out/sections.txt"
nm -S --size-sort -r "$out/t-named/ship/organza-perf" > "$out/names.txt"
for v in z-2 z-2-bare; do size -A "$out/t-$v/ship/organza-perf" > "$out/sections-$v.txt" || true; readelf -lW "$out/t-$v/ship/organza-perf" > "$out/segments-$v.txt" || true; done
rm -rf "$out"/t-*
