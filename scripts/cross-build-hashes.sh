#!/usr/bin/env bash
# Checks that native and `wasm32` builds make the same tracks and drive the same runs bit for bit:
# runs race-master-sim's `state_hashes` example natively and as wasm32-wasip1 under Node's WASI
# (scripts/wasi-run.mjs) and fails at the first state that differs.
#
#   scripts/cross-build-hashes.sh
#
# Needs Node 20+ and the wasm32-wasip1 target (added here when rustup is there).
set -euo pipefail
cd "$(dirname "$0")/.."

out="target/cross-build-hashes"
mkdir -p "$out"

if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx wasm32-wasip1; then
  rustup target add wasm32-wasip1
fi

cargo build -p race-master-sim --example state_hashes --locked
cargo build -p race-master-sim --example state_hashes --locked --target wasm32-wasip1

compare() {
  local name="${*// /-}"
  target/debug/examples/state_hashes "$@" >"$out/$name.native.txt"
  node --no-warnings scripts/wasi-run.mjs \
    target/wasm32-wasip1/debug/examples/state_hashes.wasm "$@" >"$out/$name.wasm32.txt"
  if ! cmp -s "$out/$name.native.txt" "$out/$name.wasm32.txt"; then
    echo "$*: native and wasm32 differ, first at:"
    diff "$out/$name.native.txt" "$out/$name.wasm32.txt" | head -4
    return 1
  fi
  echo "$*: native and wasm32 agree on $(wc -l <"$out/$name.native.txt") states"
}

# Whole runs on tracks of three levels, what the pilot finds on one, more tracks with the drivers' times, and one that is built
# piece by piece.
compare built
compare run 1 0 &
one=$!
compare run 2 2 &
two=$!
wait "$one"
wait "$two"
compare pilot 1 0
compare run 3 4 &
one=$!
compare tracks 8 &
two=$!
wait "$one"
wait "$two"
