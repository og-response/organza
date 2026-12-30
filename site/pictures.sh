#!/bin/sh
# Draws the pictures of the site with Organza, on a Mac, and puts them in site/img,
# and the frames of what reacts in site/loom, site/live and site/cells.
# Run it from the root of the repository.
set -e
out=target/site
cargo run -q --release -p organza-macos --example site -- "$out"
mkdir -p site/img
cargo run -q --release -p organza-macos --example loom -- "$out" target/loom
node site/webp.mjs target/loom site/loom
for tone in light dark; do
  sips -s format jpeg -s formatOptions 72 -Z 2400 "$out/cloth-$tone.png" --out "site/img/cloth-$tone.jpg" >/dev/null
done
for file in "$out"/*.png; do
  case "$file" in */cloth-*) ;; *) cp "$file" site/img/ ;; esac
done
cargo run -q --release -p organza-macos --example live -- site/live site/img
cargo run -q --release -p organza-macos --example cells -- site/cells
