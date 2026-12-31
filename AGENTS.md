# Race Master

An arcade time-attack racer for desktop and browser. The README has how to play and the commands.

## Boundaries

- `race-master-sim` owns the game: the pieces (`piece`, from `pieces.json` and `own-pieces.json`), tracks as data with their check and text form (`track`), what wheels and body feel of them (`ground`), the car (`car`, `tyre`, `surface`), a run with its checkpoints and clock (`run`), stored runs (`replay`), the machine driver (`driver`), where a track lies (`biome`), tracks from seeds (`generate`) and the ten that come with the game, in tours and with their medal times (`series`); the pilot, who knows the track and sets the time over gold (`pilot`), and what one run lost to another, where and by what (`account`); and building: edits that can be taken back (`edit`) and the medal times of any track (`medals`). It draws nothing and reads no input.
- `race-master-client` shows it, natively and as the page: `game` turns input into `Controls` and ticks into pictures, `prepare` gets a track ready in slices, `stage` draws the track, the coast and the cars with the models of `kit`, `land` the baked lands, `scatter` where their rocks and plants stand, `trackside` what people put up beside the road, `rocks` how the kits of both come into the world piece by piece, `sea` the water and its bed, `marks` what tyres leave on the road, `effects` what flies off it, as emitters of the engine that spawn by bursts, `camera` has the views, `hud` everything written, `telling` the words for where the time went, `records` the best runs, `tours` what leads to the next track (how far the player is on the tours, the track of a day, what came of challenges), `build` what somebody does in the editor (`palette` sorts the pieces by their own data, `pictures` draws them from the kit's meshes, `hud/build` writes and `game/own` ties it to the game), `shelf` keeps the player's tracks, `share` makes and reads links and files, `exchange` is the clipboard and the files, `gpu` is render-engine on a window, a canvas or offscreen. It never changes the simulation except through `Controls`.
- The game's name is `NAME` in the client's `lib.rs`; the page, the crates and the storage keys carry it too, nothing else.
- `web/` is the page and `web/webgl.js` the WebGL 2 fallback on render-engine's mirror. Its JavaScript archive is pinned in `scripts/fetch-webgl.sh` and has to match the render-engine commit in `Cargo.toml`.
- Reusable physics, rendering, audio, input and settings belong in their own repositories, pinned by commit in `Cargo.toml`. Report what they lack there; keep a workaround here small and name its issue.
- `docs/decisions/atlas.md` separates the owner's decisions from open questions. Do not record your own choice as decided.
- The track, the cars and the gates are the game's own kit `stunt-track-kit`: `kits/stunt-track-kit.ts` builds it from the recipes in `kits/recipes/` into `assets/kits/stunt-track-kit`, which is committed ([kits/stunt-track-kit.md](kits/stunt-track-kit.md)). The shape of a piece is made there (`python3 kits/recipes/track_pieces.py` prints `pieces.json`), so a changed piece comes with the rebuilt kit and the new `pieces.json` in one pull request; a test compares them. CI does not build kits.
- Rocks and what stands beside a track are the game's own kits too: recipes in `kits/`, the finished models in
  `assets/kits/` ([kits/README.md](kits/README.md)); `scripts/pack-kits.sh` packs all of them for the game. Rocks grow from
  seeds: shape a new one by numbers in `kits/recipes/rocks.py`, never by hand. Neither touches a car or changes a time.
- Pieces the kit has no model of are shaped here: `scripts/gen-pieces.py` writes `own-pieces.json` by the kit's rules,
  and the client lays the kit's `climb` along their frames (`bent`). They have the numbers behind the kit's
  (`KIT_PIECES`), so a piece that the kit gains later cannot simply go to its end: the numbers here stay. Their
  shapes are not in `piece::fingerprint`, which every stored run names, but in the fingerprint of the tracks that
  have one: a new piece costs nobody a time, a changed one only the times on its own tracks.

- The sea is render-engine's water over a bed that `sea` shapes: how deep it is makes the shallows, the foam and
  the deep, so whatever sand gathers about needs a `Shore`. `scripts/gen-surfaces.py` makes the pictures of the
  bed and of the road of ice, and the cloud that dust and smoke are made of.
- The lands are [biome-kit](https://github.com/moritzbrantner/biome-kit)'s release that `assets/kits/biome-kit.pin.json` names;
  `scripts/fetch-kits.sh` gets them into `target/kits/biome-kit` (the script is asset-tooling's `consumers/fetch-kits.sh`,
  copied as it is: change it there). Renovate raises the pin (`renovate.json`) and CI judges it. A land is one glTF: `land::Way` reads it, a picture a frame. Its light is
  in its pictures (unlit), its sun and environment light everything live, and its plants are never turned. The rocks it brings are
  left out: the game has its own. A
  changed look is baked and released there first. `scripts/lands/*.png` are what CI's page check compares each
  land with; after a wanted change take the new ones from its artifact.

## Tracks

- A `Track` is a list of `Placed` pieces: which, where on the grid, its surface, rails or none, and where across the road its pad lies. Order does not matter: `Track::check` finds the way from the start and names every fault. Generated and handmade tracks pass the same check; there is no second rule book, in the editor either. What stands around it (`Prop`) and the land it lies in (`Biome`) are data too, but not part of the fingerprint that times belong to. `Biome::of` places tracks that name no land: its rule never changes.
- `edit::Draft` is a track being built. The road has one operation, some pieces go and others come (`Edit::Road`), and each is undone exactly. `Track::stretch` and `Run::from` drive a piece of an unfinished one, `generate::Stretch` lays figures on at its open end, `NEW_FIGURES` too, which no seed's track gets: they came after `GENERATOR` 3, and a seed's track never changes.
- `Stage::build` takes the whole track every time and exchanges only what differs, so building and driving share it. The editor has no rules: it shows `Track::check` and `Draft::faults` in words (`Builder::explain`).
- A stored track opens for ever: the numbers of pieces and props, the grid and the text's sections (`t1` road, `s1` scenery, `b1` land) never change. New sections get new names, new pieces and props go to the end, and `tests/series.rs` keeps texts of every version. A piece that changes its shape leaves old tracks with faults that the check names, not unreadable.
- A piece is a road swept along `frames` in its own space: way ahead, up, half width. The drawn mesh, the wheels' ground, the body's collision, the cells it fills and its joins all come from them. Pieces join when their `Join`s agree; at a join the road is always level across and `HALF` wide.
- Wheels are rays, not bodies. The ray finds the piece with physics-engine, then stands on the smooth curve through the frames, not on the triangle: that is why no seam and no facet is felt at 300 km/h. The body's corners feel the same curve; solid blocks and cars' boxes are the engine's.
- `Generator` lays figures, then three `Attempt`s drive the track. Where one falls, the track is cut back and grows on in another way, and after 40 cuts it begins anew: every seed gives a track. No track reaches a player that they did not finish, and none on which the gold driver wins nothing by its bravery: it is driven once more without (`Cut::Tame`).
- In the air the feet fly the car (`docs/handling.md`), and `Line::fly` follows it there. The gold driver comes
  down as soon as the road allows and brings the nose to its angle (`Driver::flight`); the others keep
  their foot on the gas, and are only as fast over a jump as that lands them on good road.
- The three `SKILLS` drive at sight, everywhere alike. The pilot is the same `Driver` with a `Plan`: how much
  grip and width, which side, and how short a landing for every part, and a pad met, clipped or passed.
  `pilot::Search` finds it by a fixed list of tries, so everybody finds the same one, and proves it with a
  trembling hand: a way that only one exact run comes through is no time to ask for. On the series the plan
  is in `series.json`; on other tracks the search runs beside the player, and it is no part of the generator.
- `account::compare` keeps the difference in speed between two runs as a debt with owners, so a missed pad
  pays for the whole straight behind it. All it says adds up to the time between the runs; a new way to be
  slow is a new `Cause`, and `telling` needs words for it.
- A driver plans a `Line` and decides about every pad (`Aim`). What a player should be able to win time with, the gold driver has to know, or the medals stop telling good driving from careful.

## Determinism

- 100 ticks a second, two physics steps each; no clock, no ambient randomness, `libm` for transcendental functions (`crates/race-master-sim/clippy.toml` refuses the standard library's). `scripts/cross-build-hashes.sh` checks that native and `wasm32` agree bit for bit.
- A stored run is the controls of every tick. Raise `replay::RULES` with every change to how the car drives or a run is judged, and `generate::GENERATOR` with every change that makes another track of the same seed. `tests/replays.rs` fails when that was forgotten and prints what to write down.

## Checks

Before a push, run here:

- `cargo fmt --all -- --check`
- `cargo clippy` and `cargo test --locked` for what changed: `-p race-master-sim` or `-p race-master-client`, and a test's name where one covers it

CI (`Validate`) runs these on every pull request. Run one here only to reproduce a failure, with `heavy` in front:

- `rust`: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --all-features --locked`, and `scripts/cross-build-hashes.sh`, the same runs on native and wasm32
- `wasm`: `cargo check --workspace --lib --target wasm32-unknown-unknown --locked`
- `browser`: `scripts/build-web.sh`, then `node scripts/check-web.mjs OUT` (needs Playwright): it starts a track, drives, restarts, lets the machine driver finish, builds a track, drives it and opens it again from its link and from the list, in headless Chromium on the WebGL 2 path. Its pictures are the run's artifact `web-check`: `gh run download RUN -n web-check`. Look at them after a change to the page

Tools for looking at a result, started with `heavy` here:

- `cargo run --release -p race-master-sim --example handling` after a change to the car: the table of `docs/handling.md`. `-- joins` drives every pair of pieces that can adjoin and lists what goes wrong.
- `cargo run --release -p race-master-sim --example tracks -- sweep 100` after a change to pieces, car, driver or generator: how many seeds come out, why tracks were cut, times and pieces. `-- show SEED LEVEL` prints one track, `-- series` the ten that come with the game (what `series.json` holds; after a change of the physics, the driver or the pilot its `times` and `pilot` have to be written anew, and `tests/series.rs` says so), `-- drive SEED LEVEL SKILL` one run second by second.
- `cargo run --release -p race-master-sim --example jumps` after a change to flight or landing: every jump at
  six speeds with gas, hands off, brake and the best of one after the other, and what it costs by 300 m on.
- `cargo run --release -p race-master-sim --example audit` after a change to what a track asks: where the ten tracks' time is won between the drivers, how far a searching driver gets under gold and by what, what going back costs. `-- above 0` does the same for the pilot on the ten tracks, by cause and place, and `-- above 8 101 3` on eight seeds from 101 of level 3. `-- levels 24` says what each level asks for. The first takes minutes; `-- 1 5` drives only some.
- `cargo run --release -p race-master-sim --example roads -- list` after a change to the pieces: thirty roads a
  builder expects, and with which pieces each can be built and driven. `-- ends` says how many of the ways on from
  the ends of real tracks have a piece, `-- choose` which piece closes most, `-- over PIECE` at which speeds each
  driver comes over one, `-- drive SKILL PIECE…` how. A piece is ready when `over` shows no `-` where the kit's own
  shows none.
- `cargo run --release -p race-master-sim --example built` builds the tracks of `examples/built-tracks.json` by the
  editor's edits and prints that file; `tests/own_pieces.rs` drives it.
- `cargo run --release -p race-master-sim --example editing`: how long an edit, its check and the switch to driving take on the longest track.
- `cargo run --release -p race-master-client -- --track 3 --drive gold --frames 900 --screenshot out.png` after a visual change, and look at the picture. A frame is a tick; `--every N` writes more of them, `--view over` shows the whole track. `--build new --do 'key:Space;press:Tile(30);wait:60;shot:loop'` plays the editor for pictures; the steps are at `perform` in `offscreen.rs`. Without a GPU set `WGPU_FORCE_FALLBACK_ADAPTER=1` (lavapipe).
