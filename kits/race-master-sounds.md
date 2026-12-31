# Race Master's sounds

A recorded racing engine in fourteen looping notes, tyres on tarmac and dirt, steel-drum signals. Cue `engine.A` is the lowest note, `engine.N` the highest.

`kits/race-master-sounds.ts` builds them as a [sound bundle](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/sound-bundles.md) from recordings that are all CC0, into `assets/kits/race-master-sounds`:

```sh
bun kits/race-master-sounds.ts   # needs FFmpeg and an asset-tooling checkout beside this repository, with `bun install` and `git lfs pull` done there
bun test kits/test/race-master-sounds.test.ts
```

- **In the game.** The entry `race-master-sounds.sound-manifest` is what game-audio's `SoundManifest::from_json` reads; the addresses of its clips count from the kit's folder. The game still plays its generated tones: the kit has their voice limits, cooldowns, jitter and attenuation, so that its manifest can take their place. A cue's name needs a dot, so some differ from the game's.
- **Mix.** The gains put each cue's loudest 100 ms about 3 dB under the tone it is for, or at 0 dB where a clip is too quiet for that. They were set by measurement. **Nobody has listened to them in the game yet.**
- **Sources.** Packs and single files from OpenGameArt, previews from Freesound, and Kenney's packs. asset-tooling's `src/sound-library.ts` has their addresses and authors, and the kit's descriptor names them for every clip.

## Clips

| Clip | ms | Gain | Sounds like | Source |
| --- | --- | --- | --- | --- |
| `engine.a.1` to `engine.n.1` | 887 to 183 | -22 | racing engine under load (loop) | racing car engine sound loops (loop_5) (at 0.68× to 3.09×) |
| `car.wind.1` | 6200 | -25 | rush of air (loop) | 30 CC0 SFX loops — noise_01 |
| `car.skid.1` | 2100 | -28 | tyres squealing (loop) | Chrysler LHS tire squeal 04, 10.9–13.5 s |
| `car.gravel.1` | 5000 | -12 | tyres on loose gravel (loop) | auto car driving on gravel, 9–15 s |
| `car.land.1` | 450 | -4 | tyres and springs taking the weight | Impact Sounds — impactSoft_heavy_000 (at 0.6×) + Impact Sounds — impactPlate_medium_000 (at 0.7×) |
| `car.land.2` | 450 | -4 | tyres and springs taking the weight | Impact Sounds — impactSoft_heavy_002 (at 0.6×) + Impact Sounds — impactPlate_medium_000 (at 0.75×) |
| `car.hit.1` | 500 | -5 | bodywork crunching | 100 CC0 metal and wood SFX — metal_slam_01 (at 0.85×) + Impact Sounds — impactPunch_heavy_000 (at 0.7×) |
| `car.hit.2` | 500 | -5 | bodywork crunching | 100 CC0 metal and wood SFX — metal_sheet_06 (at 0.8×) + Impact Sounds — impactPunch_heavy_001 (at 0.7×) |
| `track.pad.1` | 700 | -13 | a thruster's kick | Sci-Fi Sounds — thrusterFire_002, 0.3–1 s + 100 CC0 SFX #2 — sfx100v2_air_02 (at 0.8×) |
| `race.go.1` | 500 | -11 | bright steel chord | 85 Short music jingles — jingles_STEEL08 |
| `race.split.1` | 915 | -8 | two rising steel notes | 85 Short music jingles — jingles_STEEL00 |
| `race.back.1` | 900 | -10 | two falling steel notes | 85 Short music jingles — jingles_STEEL06 |
| `race.miss.1` | 1100 | -14 | steel notes stepping down | 85 Short music jingles — jingles_STEEL07 |
| `race.won.1` | 1369 | -6 | rising steel-drum flourish | 85 Short music jingles — jingles_STEEL02 |
