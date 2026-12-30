#!/usr/bin/env bash
# size_linux.sh OUT: builds organza-perf on Linux with each set of settings, and prints a table of the
# size of the file and of the CPU time of three scenes without a window, in turn, three rounds.
set -euo pipefail
out=$1 && mkdir -p "$out"
cd "$(dirname "$0")/.."

link() { local f="-C force-unwind-tables=no"; for a in "$@"; do f="$f -C link-arg=-Wl,$a"; done; echo "$f"; }
small=(--config 'profile.ship.opt-level="s"' --config 'profile.ship.package.organza.opt-level=3' --config 'profile.ship.package.organza-shell.opt-level=3')
tables=$(link -z,pack-relative-relocs)
all=$(link -z,pack-relative-relocs --icf=all -O2 -z,noseparate-code)

build() { # NAME FLAGS [settings]
  local name=$1 flags=$2; shift 2
  RUSTFLAGS="$flags" cargo build -q --profile ship --locked -p organza-perf --target-dir "$out/t-$name" "$@" 2> "$out/$name.log" || { echo "| $name | not built |"; tail -20 "$out/$name.log" >&2; }
}
build as-now "" &
build tables "$tables" &
build linker "$all" &
build mixed "" "${small[@]}" &
wait
build mixed-linker "$all" "${small[@]}" &
build all-s-linker "$all" --config 'profile.ship.opt-level="s"' &
build all-z-linker "$all" --config 'profile.ship.opt-level="z"' &
CARGO_PROFILE_SHIP_STRIP=false build named "$all" "${small[@]}" &
wait

variants=(as-now tables linker mixed mixed-linker all-s-linker all-z-linker)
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
readelf -d "$out/t-mixed-linker/ship/organza-perf" > "$out/dynamic.txt"
rm -rf "$out"/t-*
