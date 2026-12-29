#!/usr/bin/env bash
# Fetches the lands the tracks lie in, a release of biome-kit, into target/biomes. assets/biomes.pin.json
# names the release's list of hashes, and the list's own hash.
set -euo pipefail
cd "$(dirname "$0")/.."

pin=assets/biomes.pin.json
dest=target/biomes
field() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$pin" "$1"; }
url="$(field filesUrl)"
digest="$(field filesSha256)"
fetch() { curl -fsSL --retry 3 --max-time 120 --max-filesize 33554432 -o "$2" "$1"; }

mkdir -p "$dest"
if ! echo "$digest  $dest/SHA256SUMS" | sha256sum --check --status 2>/dev/null; then
  fetch "$url" "$dest/SHA256SUMS"
  echo "$digest  $dest/SHA256SUMS" | sha256sum --check --quiet
fi
cd "$dest"
grep '\.glb$' SHA256SUMS > files.txt
while read -r hash name; do
  echo "$hash  $name" | sha256sum --check --status 2>/dev/null && continue
  fetch "${url%/*}/$name" "$name.part"
  echo "$hash  $name.part" | sha256sum --check --quiet
  mv "$name.part" "$name"
  echo "$name is in $dest"
done < files.txt
rm files.txt
