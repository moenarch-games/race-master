#!/usr/bin/env bash
# Stage render-engine's published three-lighting build and its peer alongside the wasm.
set -euo pipefail
cd "$(dirname "$0")/.."
cache=target/shared-webgl
dest=web/dist
mkdir -p "$cache" "$dest/three"

fetch_archive() {
  local file=$1 digest=$2 url=$3
  if ! echo "$digest  $file" | sha256sum --check --status 2>/dev/null; then
    curl -fsSL --retry 3 "$url" -o "$file"
    echo "$digest  $file" | sha256sum --check
  fi
}

fetch_archive "$cache/engine.tar.gz" 52602d8d88b1c5f3fab7e7852118307de99401e968ef7d2fb60c14a6e4fb6fc5 \
  https://codeload.github.com/moritzbrantner/render-engine/tar.gz/700b5ce73d99525d0e1b9ad5b38650ff1acf227a
fetch_archive "$cache/three.tar.gz" 6a831e501974e52888e996ef7f02dd6e4d964e469717f3171249a14049d8b8d9 \
  https://registry.npmjs.org/three/-/three-0.188.0.tgz

# WorldMirror and the Rust World exchange revision-specific commands.
source_sha=$(tar -xOzf "$cache/engine.tar.gz" --wildcards '*/SOURCE_SHA')
cargo metadata --format-version 1 --locked --filter-platform wasm32-unknown-unknown |
  node scripts/verify-webgl.mjs "$source_sha"
tar -xzf "$cache/engine.tar.gz" --strip-components=1 -C "$dest" --wildcards '*/packages/*' '*/src/luts/*'
tar -xzf "$cache/three.tar.gz" --strip-components=1 -C "$dest/three" \
  package/LICENSE package/build/three.module.js package/build/three.core.js \
  package/examples/jsm/postprocessing/Pass.js package/examples/jsm/libs/ktx-parse.module.js \
  package/examples/jsm/libs/zstddec.module.js
cp web/webgl.js "$dest/"
(cd "$dest" && node ../../scripts/stage-webgl.mjs)
