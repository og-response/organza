#!/bin/sh
# Runs every Kani harness of the repo on two lanes, 10 minutes each.
# Needs `cargo kani` (Kani 0.68) and `timeout`. The lanes use two target
# directories, `<target>` and `<target>-2`, because two Kani runs cannot share one.
# Prints one line per harness: result, seconds. On a failure it prints the last
# lines of that harness's output, and the script exits 1.
# Usage: bench/proofs.sh [target-dir]
set -u
cd "$(dirname "$0")/.."
for tool in timeout cargo; do
    command -v "$tool" >/dev/null 2>&1 || { echo "proofs.sh: '$tool' is not installed" >&2; exit 2; }
done
cargo kani --version >/dev/null 2>&1 || { echo "proofs.sh: 'cargo kani' is not installed" >&2; exit 2; }
TARGET=${1:-${CARGO_TARGET_DIR:-target}}
OUT=$(mktemp -d) || exit 2
trap 'rm -rf "$OUT"' EXIT INT TERM
LANE_A="
organza changes_log_stays_ordered
organza shelves_rectangles_are_apart_and_inside
organza sane_extent_is_finite_and_not_negative
organza pack_premul_accepts_every_float
organza rgb_packs_to_its_own_bytes
organza-macos clamp_range_stays_inside_the_layer
"
LANE_B="
organza snap_lands_on_the_nearest_boundary_below
organza pack_premul_channels_never_exceed_alpha
organza changes_since_answers_exactly_from_known_from
organza shelves_never_overflow
organza sane_scale_is_finite_and_positive
"
run() {
    start=$(date +%s)
    timeout 600 cargo kani -p "$2" --target-dir "$1" --harness "$3" >"$OUT/$3.log" 2>&1
    status=$?
    secs=$(( $(date +%s) - start ))
    if [ $status -eq 124 ]; then result="NOT DECIDED (10 min)"
    elif [ $status -eq 0 ] && grep -q "^VERIFICATION:- SUCCESSFUL" "$OUT/$3.log"; then result="proved"
    else result="FAILED"; fi
    printf '%s\n' "$result" >"$OUT/$3.result"
    printf '%-52s %-22s %4ss\n' "$3" "$result" "$secs"
}
lane() {
    dir=$1
    while read -r pkg name; do
        [ -n "$name" ] || continue
        run "$dir" "$pkg" "$name"
    done
}
lane "$TARGET" <<LIST &
$LANE_A
LIST
lane "$TARGET-2" <<LIST &
$LANE_B
LIST
wait
bad=0
for r in "$OUT"/*.result; do
    [ "$(cat "$r")" = proved ] && continue
    name=$(basename "$r" .result)
    bad=$((bad + 1))
    echo "---- $name: $(cat "$r"). Last lines of its output:" >&2
    tail -n 15 "$OUT/$name.log" >&2
done
[ "$bad" -eq 0 ] || { echo "proofs.sh: $bad harness(es) did not pass" >&2; exit 1; }
