#!/bin/bash
# go.sh <out> <rounds> <scales> name=bin ... ; "fast" and "gpui" are known names
cd "$(dirname "$0")/.."; G=$PWD/gpubench; out=$1; r=$2; s=$3; shift 3; names=""; ex=""
for a in "$@"; do case $a in *=*) ex="$ex;${a%%=*}=$G/${a#*=}";; esac; names="$names,${a%%=*}"; done
rm -rf "$G/$out"; EXTRA="${ex#;}" python3 gpubench/run.py "${names#,}" "$s" "$r" "gpubench/$out" $ONLY | grep -E "BAD|FEW|TIMEOUT"
python3 gpubench/norm.py "gpubench/$out" "${names#,}"
