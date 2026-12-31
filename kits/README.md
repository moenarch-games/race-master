# Race Master's own models

What only this game uses is made here, from recipes, with [asset-tooling](https://github.com/moritzbrantner/asset-tooling) (its `docs/kits-in-games.md` says how). The finished models are committed in `assets/kits/<name>`; `scripts/pack-kits.sh` packs them for the game.

| Kit | What it is |
| --- | --- |
| [`rocks-sea`, `rocks-canyon`, `rocks-snow`](rocks.md) | the rocks beside the road, one set for each land |
| [`trackside`](trackside.md) | stands, flags, boards, floodlights and balloons |
| [`race-master-sounds`](race-master-sounds.md) | recorded engine, tyres and signals; the game does not play them yet |

The track, the cars and the gates are still asset-tooling's release `stunt-track-kit`, and the lands themselves are [biome-kit](https://github.com/moritzbrantner/biome-kit)'s.

To build, check asset-tooling out beside this repository, run `bun install` there, and have Blender and KTX-Software's `ktx`:

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/rocks.ts sea                  # shapes, bakes, writes assets/kits/rocks-sea
ASSET_TOOLING_BLENDER=<blender> bun kits/rocks.ts sea --textures half  # a quick look, stays in target/kits
ASSET_TOOLING_BLENDER=<blender> bun kits/trackside.ts
```

On WebGL 2 every new kind of surface is a shader program more, which takes seconds to build where there is no graphics card. The kits therefore share the kind that the track has: closed, with three pictures and colours at the corners (`crates/race-master-client/src/rocks.rs`). What a change costs there says `coding-tooling performance page web/dist --against <main's web/dist>`.
