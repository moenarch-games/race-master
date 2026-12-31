# Stunt-track kit

Road pieces that tile exactly, a racing car in five skins, gates and a tidal coast, built to asset-tooling's [kit standard](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/kit-standard.md): 42 pieces of track and 41 other pieces on one opaque material. The recipes are [`track_pieces.py`](recipes/track_pieces.py) (the shape of every piece of track, plain Python), [`stunt_track_kit.py`](recipes/stunt_track_kit.py) (what is drawn) and [`stunt_track_atlas.py`](recipes/stunt_track_atlas.py) (the atlas, painted with numpy). Nothing in it comes from a third party. The finished models are committed in [`../assets/kits/stunt-track-kit`](../assets/kits/stunt-track-kit); `scripts/pack-kits.sh` packs them into the archive the game reads.

The kit was made in asset-tooling ([#1420](https://github.com/moritzbrantner/asset-tooling/issues/1420)) and published there as the release `stunt-track-kit` up to its second build, which is the one committed here.

## Build

[asset-tooling](https://github.com/moritzbrantner/asset-tooling) is the tool: a checkout beside this repository, with `bun install` done, Blender (`mise run setup:blender` there) and KTX-Software's `ktx`. It needs no network and no GPU.

```sh
ASSET_TOOLING_BLENDER=<blender> bun kits/stunt-track-kit.ts                  # builds in target/kits, writes assets/kits/stunt-track-kit
ASSET_TOOLING_BLENDER=<blender> bun kits/stunt-track-kit.ts --textures half  # a quick look, stays in target/kits
```

[`stunt-track-kit.ts`](stunt-track-kit.ts) paints the atlas in one run. Then every piece of track and every group of other pieces is one run that builds all its levels, which the script splits into assets. That takes about a minute. `kit_common.py` is asset-tooling's own and is read from there.

A changed piece of track changes what a car drives on: `python3 kits/recipes/track_pieces.py` prints `crates/race-master-sim/src/pieces.json`, and a test of the client compares the built kit with it. [`test/stunt-track-kit.test.ts`](test/stunt-track-kit.test.ts) builds the kit and measures every join (`ASSET_TOOLING_BLENDER=<blender> bun test kits/test/stunt-track-kit.test.ts`); CI does not run it.

## One shape for the eye and the wheel

A piece of track is a road swept along a row of **frames** (place, way ahead, way up, half width). `track_pieces.py` makes the frames, and everything else follows from them: the drawn road, girder and rails, the surface a wheel stands on, the joins, and the cells the piece fills. The descriptor's `track` hands them on:

| Field | What it is |
| --- | --- |
| `cell`, `level`, `half` | the grid: 32 m by 32 m, in storeys of 4 m; half the road's width at every join, 7 m |
| `rail`, `gate` | a rail's height over the road, 0.9 m, and the clear height under a gate, 6.5 m |
| `joins` | rise over run of the road at a join: `flat`, `up`, `down` |
| `pieces[].frames` | `[metres along, x, y, z, ahead x, y, z, up x, y, z, half width]`; the road is straight across |
| `pieces[].enters`, `.leaves` | the joins at both ends |
| `pieces[].exit`, `.turn` | where the next piece begins: half cells right, storeys up, half cells ahead, and right quarter turns |
| `pieces[].deck` | the shares of the length that have a road; a jump has two |
| `pieces[].cells` | what the piece fills: `[right, ahead, lowest storey, highest storey]` |
| `pieces[].pads`, `.blocks`, `.gate`, `.spawn` | boost pads, solid blocks, where a gate and the start line stand |
| `pieces[].collisionMesh` | the road's surface as triangles, for a consumer that does not read the frames |

At a join every road is level across and 14 m wide, so any two pieces whose joins have the same name meet edge to edge, on either surface. The test measures that on the built meshes, for every piece and level.

## Pieces

Keys are `stunt.<piece>`.

- **`track.<id>`**: a piece of track. Its nodes are its parts, all in one frame: `road` (tarmac), `dirt` where a piece also comes in dirt, `girder` (with the solid blocks of a chicane or the finish), `rail` where a piece has rails, `pad` and `pad-light`. Draw one road, the girder, and the rest as the track asks. The ids: `start`, `finish`, `gate`, `straight`, `straight-2`, `boost`, `narrow`, `climb-in`, `climb`, `climb-out`, `fall-in`, `fall`, `fall-out`, `hump`, `dip`, `jump-1`, `jump-2`, `drop`, and to the left and right (`-l`, `-r`) `bend-1` to `bend-4`, `bank-2`, `bank-3`, `wall-bend`, `bowl`, `wall`, `ess`, `loop`, `chicane`.
- **`car.body-<skin>`** (`signal`, `tide`, `gorse`, `kelp`, `chalk`), **`car.wheel`** about its hub with the axle along X, alike from both sides, and **`car.light`**. The descriptor's `car` has the hubs.
- **`gate.start`**, **`gate.check`**, **`gate.finish`**, each with a `-light`; **`pylon.shaft`** (4 m, may be stretched along Y), **`pylon.head`** (hangs under the road's middle), **`pylon.foot`** (at sea level); **`sign.left`**, **`sign.right`**.
- **`rock.stack-1`** to **`-4`**, **`rock.arch`**, **`bank.sand-1`**, **`-2`**, **`land.head-1`**, **`-2`** (far coast, already hazy), **`tower.light`** with **`tower.light-lamp`**, **`tower.crane`**, **`wind.tower`** with **`wind.rotor`** (turns about Z at the descriptor's `wind.hub`), **`stand.seats`**, **`sea.buoy`**, **`sea.boat`**. All have y = 0 at sea level and reach below it.
- **`mark.cell`** (the edge of a grid cell), **`mark.plumb`** (one level of a plumb line) with **`mark.foot`** (where it meets the sea), **`mark.join`** (a frame about the end of a road), **`mark.open`** (arrows ahead of an open end) and **`mark.fault`** (an exclamation mark that points at its origin): what a track editor draws over a track. White, to be tinted.

An asset with `light: true`, and the part `pad-light`, holds only what shines. Draw it unlit; a game can tint it, for example to show that a gate was passed.

## Frame

Metres, +Y up, right-handed. **−Z** is the way along a piece of track, through a gate, and the car's front. A sign and the stand look to +Z. A piece of track has its origin in the middle of the edge where a car comes in.

## Style

A player sees everything from a car, a metre over the road and at up to 300 km/h. So half of the atlas is the two road surfaces at 1.4 cm a texel, and what stands beside the road has large plain shapes and strong colours. The road's joints, dashes and the ribs under a girder come at even distances, because they show speed.

Pieces are modelled directly and not baked [high to low](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/high-to-low.md): the road is a flat sheet of a tiling cell, and nothing else is seen from closer than a few metres, or for longer than a moment, except the car, whose panels are smooth. The tiling cells carry a tangent-space normal map. The meshes have no `TANGENT`, because a consumer can make MikkTSpace tangents while loading and shipping them would add half to the geometry. Occlusion of a piece against itself is in `COLOR_0`; roads have none, so that both sides of a join are lit alike.

Levels follow the descriptor's `lodSelection` and per-piece `lods`. A level that would not halve the triangles of the one before is not in the kit.

**Cost:** one opaque material; a piece of track is up to five draw calls, or one if its parts are merged; 7.3 MB of texture memory (a 2048 px colour page, a 1024 px normal page, a 512 px roughness and metalness page); a 12 MB download, 5 MB if it is sent compressed.

## Review

```sh
<blender> -b --factory-startup -P kits/recipes/stunt_track_review.py -- <directory> pieces car-chase skins ...
```

[`recipes/stunt_track_review.py`](recipes/stunt_track_review.py) renders the recipes with Cycles, a view a picture: `pieces` (every piece of track), `join-<n>` (eight chains of pieces, from tarmac to dirt, with and without rails, into banks, walls, loops, climbs and jumps), `car-chase` (from the game's camera), `car-front`, `skins`, `levels`, `gates`, `below` (pylons and the girder), `coast`, `harbour` and `marks` (the marks for a track editor). It reads `kit_common.py` from the asset-tooling checkout beside this repository. The pictures go into the pull request, not into Git. The game shows a whole track in its [own pictures](../docs/pictures).
