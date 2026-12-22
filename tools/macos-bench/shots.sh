#!/bin/zsh
# shots.sh <old binary> <new binary>: every showcase page, light and dark, scales 1, 1.5 and 2, compared byte for byte. Opens no window.
W=${0:a:h:h}; T=$(mktemp -d); same=0; diff=0
pages=$(python3 - "$W/organza/apps/organza-perf/src/showcase.rs" <<'PY'
import re,sys
s=open(sys.argv[1]).read(); n=[]
for b in re.findall(r'const \w+:[^=]*str[^=]*= &?\[(.*?)\n\];',s,re.S): n+=re.findall(r'"([^"]+)"',b)
print("\n".join(dict.fromkeys(n)))
PY
)
while read -r p; do "$1" --shoot $T/p.png --page "$p" --light --scale 1 >/dev/null 2>&1 </dev/null || continue
 for th in light dark; do for sc in 1 1.5 2; do
  "$1" --shoot $T/a.png --page "$p" --$th --scale $sc >/dev/null 2>&1 </dev/null; rm -f $T/b.png; "$2" --shoot $T/b.png --page "$p" --$th --scale $sc >/dev/null 2>&1 </dev/null
  if cmp -s $T/a.png $T/b.png; then same=$((same+1)); else diff=$((diff+1)); echo "DIFF $p $th $sc"; fi
 done; done; done <<< "$pages"
echo "same $same, different $diff"; rm -rf $T
