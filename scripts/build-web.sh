#!/usr/bin/env bash
# Builds the page into web/dist: the client for wasm32, bound by the wasm-bindgen CLI that matches
# Cargo.lock (installed into a cache if the global one is another version), the WebGL 2 fallback
# (scripts/fetch-webgl.sh), the HUD's font, the models (scripts/fetch-kit.sh) and the lands
# (scripts/fetch-biomes.sh).
set -euo pipefail
cd "$(dirname "$0")/.."

# Function names stay in for local profiling and are left out of the public download.
flags=()
if [[ $# == 1 && $1 == --pages ]]; then
  flags+=(--remove-name-section)
elif [[ $# != 0 ]]; then
  echo "usage: scripts/build-web.sh [--pages]" >&2
  exit 2
fi

wanted="$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); print }' Cargo.lock)"
bindgen=wasm-bindgen
have="$("$bindgen" --version 2>/dev/null | awk '{ print $2 }' || true)"
if [[ "$have" != "$wanted" ]]; then
  root="${XDG_CACHE_HOME:-$HOME/.cache}/wasm-bindgen-cli/$wanted"
  bindgen="$root/bin/wasm-bindgen"
  if [[ ! -x "$bindgen" ]]; then
    echo "installing wasm-bindgen CLI $wanted into $root (found '${have:-none}')" >&2
    cargo install wasm-bindgen-cli --version "$wanted" --locked --root "$root"
  fi
fi

scripts/fetch-kit.sh
scripts/fetch-biomes.sh
scripts/pack-kits.sh
cargo build -p race-master-client --lib --target wasm32-unknown-unknown --release --locked
rm -rf web/dist
"$bindgen" "${flags[@]}" --target web --no-typescript --out-dir web/dist \
  target/wasm32-unknown-unknown/release/race_master_client.wasm
cp web/index.html web/exchange.js web/dist/
scripts/fetch-webgl.sh

# The game owns split.ts. The pinned browser client owns pairing, controllers and the split views.
revision=81abe4770c2917001258283803d91ebbdc63fb17
digest=cdc8460a15879b67e17d9f68df0a5876b29f24c73f05b1c807d0c46f5be880b2
archive=target/phone-controller.tar.gz
if ! echo "$digest  $archive" | sha256sum --check --status 2>/dev/null; then
  curl -fsSL --retry 3 --max-time 120 "https://codeload.github.com/moritzbrantner/phone-controller/tar.gz/$revision" -o "$archive"
  echo "$digest  $archive" | sha256sum --check
fi
tar -xzf "$archive" -C target "phone-controller-$revision/web" "phone-controller-$revision/scripts/stage-split.mts"
node "target/phone-controller-$revision/scripts/stage-split.mts" web web/dist

mkdir -p web/dist/fonts
cp crates/race-master-client/assets/fonts/* web/dist/fonts/
# A page is sent such a file as it is: packed, it is less than half as large.
gzip -9 --no-name --stdout target/stunt-track.kit.tar > web/dist/stunt-track.kit.tar.gz
for land in sea canyon snow; do
  gzip -9 --no-name --stdout "target/rocks-$land.kit.tar" > "web/dist/rocks-$land.kit.tar.gz"
done
gzip -9 --no-name --stdout target/trackside.kit.tar > web/dist/trackside.kit.tar.gz
mkdir -p web/dist/biomes
cp target/biomes/*.glb web/dist/biomes/
echo "web/dist is ready: python3 -m http.server -d web/dist"
