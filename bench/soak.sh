#!/usr/bin/env bash
# Runs a showcase with --demo for MINUTES and samples its memory footprint and
# CPU time from outside every INTERVAL seconds. The demo switches pages every
# 6 s, building and dropping the table and the list, so a leak shows as growth.
#
#   bench/soak.sh NAME BINARY [MINUTES] [INTERVAL] [OUT]
set -euo pipefail
cd "$(dirname "$0")/.."
name=$1 bin=$2 minutes=${3:-10} interval=${4:-15}
out=${5:-bench/results/soak-$(date +%Y-%m-%d)}
mkdir -p "$out"
csv="$out/$name.csv"

"$bin" --demo > "$out/$name.log" 2>&1 &
pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT
sleep 5

cpu_seconds() {
  ps -o cputime= -p "$pid" | awk -F'[:.]' '{ if (NF == 4) print $1 * 3600 + $2 * 60 + $3 + $4 / 100; else print $1 * 60 + $2 + $3 / 100 }'
}

echo "seconds,footprint_mb,cpu_seconds" > "$csv"
start=$(date +%s)
end=$((start + minutes * 60))
while [ "$(date +%s)" -lt "$end" ]; do
  kill -0 "$pid" 2>/dev/null || { echo "$name exited early: see $out/$name.log"; exit 1; }
  bytes=$(footprint -f bytes -p "$pid" 2>/dev/null | awk '{ for (i = 1; i < NF; i++) if ($i == "Footprint:") { print $(i + 1); exit } }')
  echo "$(( $(date +%s) - start )),$(echo "scale=1; $bytes / 1048576" | bc),$(cpu_seconds)" >> "$csv"
  sleep "$interval"
done

python3 - "$csv" <<'EOF'
import csv, sys
rows = list(csv.DictReader(open(sys.argv[1])))
mb = [float(r["footprint_mb"]) for r in rows]
third = max(len(mb) // 3, 1)
first, last = sum(mb[:third]) / third, sum(mb[-third:]) / third
cpu = float(rows[-1]["cpu_seconds"]) - float(rows[0]["cpu_seconds"])
secs = int(rows[-1]["seconds"]) - int(rows[0]["seconds"])
print(f"{sys.argv[1]}: {len(rows)} samples over {secs} s; footprint min {min(mb):.0f} MB, max {max(mb):.0f} MB, "
      f"first third {first:.0f} MB, last third {last:.0f} MB ({last - first:+.1f} MB); CPU {100 * cpu / max(secs, 1):.1f}% of a core")
EOF
