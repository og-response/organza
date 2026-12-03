#!/bin/sh
# Runs every Kani harness of the repo, two at a time, 10 minutes each.
# Needs `cargo kani` (Kani 0.68). Prints one line per harness: result, seconds.
# Usage: bench/proofs.sh [target-dir]
set -u
cd "$(dirname "$0")/.."
TARGET=${1:-${CARGO_TARGET_DIR:-target}}
HARNESSES="
weft changes_log_stays_ordered
weft changes_since_answers_exactly_from_known_from
weft shelves_never_overflow
weft shelves_rectangles_are_apart_and_inside
weft snap_lands_on_the_nearest_boundary_below
weft sane_extent_is_finite_and_not_negative
weft sane_scale_is_finite_and_positive
weft pack_premul_accepts_every_float
weft pack_premul_channels_never_exceed_alpha
weft rgb_packs_to_its_own_bytes
weft-macos clamp_range_stays_inside_the_layer
"
run() {
    start=$(date +%s)
    out=$(timeout 600 cargo kani -p "$1" --target-dir "$TARGET" --harness "$2" 2>&1)
    status=$?
    secs=$(( $(date +%s) - start ))
    if [ $status -eq 124 ]; then result="NOT DECIDED (10 min)"
    elif echo "$out" | grep -q "^VERIFICATION:- SUCCESSFUL"; then result="proved"
    else result="FAILED"; fi
    printf '%-52s %-22s %4ss\n' "$2" "$result" "$secs"
}
while read -r pkg name; do
    [ -n "$name" ] || continue
    run "$pkg" "$name" &
    while [ "$(jobs -r | wc -l)" -ge 2 ]; do sleep 1; done
done <<LIST
$HARNESSES
LIST
wait
