#!/bin/sh
# Copy every fixture into demo/<name> (git-ignored) so Zed sessions can change world.json freely.
# Run again to reset.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
rm -rf "$root/demo"
for f in "$root"/fixtures/*/; do
  name=$(basename "$f")
  mkdir -p "$root/demo/$name"
  cp "$f/world.json" "$root/demo/$name/"
done
echo "demo workspaces in $root/demo"
