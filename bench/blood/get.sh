#!/usr/bin/env bash
# get.sh VERSION FILE FOLDER: unpacks a release of Blood into FOLDER, after checking it against the
# project's sums, and writes the path of the compiler to FOLDER/path. It installs nothing.
set -euo pipefail
version=$1 file=blood-$1-$2 folder=$3
mkdir -p "$folder" && cd "$folder"
for name in "$file" SHA256SUMS.txt; do
  curl -fsSL --retry 3 -o "$name" "https://github.com/anomalyco/blood/releases/download/v$version/$name"
done
wanted=$(awk -v f="$file" '{ sub(/^\*/, "", $2) } $2 == f { print $1 }' SHA256SUMS.txt)
got=$( (sha256sum "$file" 2>/dev/null || shasum -a 256 "$file") | cut -d' ' -f1)
[ -n "$wanted" ] && [ "$wanted" = "$got" ] || { echo "the sum of $file is $got, not $wanted" >&2; exit 1; }
# Windows has a tar that also reads zip files; the one of Git's shell does not.
case $file in *.zip) "$SYSTEMROOT/System32/tar.exe" -xf "$file" ;; *) tar -xzf "$file" ;; esac
rm "$file"
compiler=$(find "$PWD" -type f \( -name blood -o -name blood.exe \) | head -1)
[ -n "$compiler" ] || { echo "no compiler in $file" >&2; exit 1; }
if command -v cygpath >/dev/null; then cygpath -m "$compiler"; else echo "$compiler"; fi > path
"$compiler" --version
