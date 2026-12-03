#!/bin/sh
# Writes the description of a layer build that the launcher shows (foxyhumanoid-layer.txt beside
# foxyhumanoid-layer.exe; see LayerBuild in launcher/Launcher.cs).
#
#   sh scripts/layer-txt.sh <build> "<what it carries, one line>" [out]
#   sh scripts/layer-txt.sh h2 "h1 + VICTORY_ONE_CACHE=1" target/foxyhumanoid-layer.txt
#
# The commit is this checkout's HEAD (with "+" when the tree has changes), the date today's (UTC).
set -e
[ $# -ge 2 ] || { echo "usage: $0 <build> \"<about>\" [out]" >&2; exit 2; }
here=$(cd "$(dirname "$0")/.." && pwd)
out=${3:-$here/target/foxyhumanoid-layer.txt}
commit=$(git -C "$here" rev-parse --short=7 HEAD)
git -C "$here" diff --quiet HEAD -- crates apps 2>/dev/null || commit="$commit+"
mkdir -p "$(dirname "$out")"
printf '# Describes the layer beside this file for the launcher (see LayerBuild in Launcher.cs).\r\nbuild=%s\r\ncommit=%s\r\ndate=%s\r\nabout=%s\r\n' \
  "$1" "$commit" "$(date -u +%Y-%m-%d)" "$2" > "$out"
echo "wrote $out"
