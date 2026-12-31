#!/usr/bin/env bash
# Packs the game's own models, assets/kits/<name>, into target/<name>.kit.tar, the archives it reads.
set -euo pipefail
cd "$(dirname "$0")/.."

mkdir -p target
for kit in assets/kits/*/; do
  name="$(basename "$kit")"
  tar --format=ustar --sort=name --mtime=@0 --owner=0 --group=0 --transform='s,^\./,,' -C "$kit" -cf "target/$name.kit.tar" .
done
