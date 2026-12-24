#!/usr/bin/env bash
# Fetches the models, asset-tooling's stunt-track kit, into target/stunt-track.kit.tar.
# assets/stunt-track-kit.pin.json names one build of it, which never changes, and its hash.
set -euo pipefail
cd "$(dirname "$0")/.."

pin=assets/stunt-track-kit.pin.json
kit=target/stunt-track.kit.tar
field() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$pin" "$1"; }
digest="$(field tarSha256)"
matches() { echo "$digest  $1" | sha256sum --check --status >/dev/null 2>&1; }

matches "$kit" && exit 0
mkdir -p target
work="$(mktemp target/stunt-track.XXXXXX)"
trap 'rm -f "$work"' EXIT
curl -fsSL --retry 3 --max-time 120 --max-filesize 25165824 -o "$work" "$(field tarUrl)"
if ! matches "$work"; then
  echo "$(field tarUrl) is not what $pin says: $(sha256sum "$work" | cut -d' ' -f1)" >&2
  exit 1
fi
mv "$work" "$kit"
echo "$(field release) is in $kit"
