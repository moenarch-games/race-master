# Race Master

An arcade time-attack racer for desktop and browser: short stunt tracks of loops, walls, banks and
jumps, one very fast car, and the clock.

**Play it: <https://moenarch-games.github.io/race-master/>**

![The car in a banked bend, with clock, medal times and speed](docs/pictures/banked-bend.jpg)

A try takes about a minute, and one key puts you back on the start line at once. You drive against
ghosts: the next medal's, and your own best. Every checkpoint says how far ahead or behind you are.
The physics is exact: the same driving gives the same time, to the hundredth, on every machine and in
every browser.

There are ten tracks that begin gently and end with everything at once, and any number of others: a
seed becomes a track, and three machine drivers have to drive it to the finish in the real simulation
before you see it. Their runs are the bronze, silver and gold times.

| | |
| --- | --- |
| ![Upside down in a loop over the sea](docs/pictures/loop.jpg) | ![The finish with time, medal and splits](docs/pictures/finish.jpg) |

![A generated track: dirt under a jump that comes back over it](docs/pictures/dirt.jpg)

![A whole track from above](docs/pictures/overview.jpg)

## How to play

| | Keyboard | Gamepad |
| --- | --- | --- |
| Accelerate (the clock starts) | Up, W | RT, A |
| Brake, back up | Down, S, Space | LT, X |
| Steer | Left and Right, A and D | left stick, d-pad |
| Start over | R | B |
| Back to the last checkpoint | Enter, F | Y |
| Other view | C | RB |
| Other ghost | G | LB |
| Next track | N | Back |
| Menu: tracks, seeds, options, keys | Esc | Start |

Keys can be changed in the menu. The run counts when every checkpoint was passed in order. Going back to
a checkpoint puts you there with the speed you had; the clock goes on.

- Full speed up to a loop, and full speed through it: too slow, and the car drops from its top.
- On tarmac the car holds until it is asked too much. On dirt it slides early; brake into the bend and
  let it come round.
- In the air you can still turn the car a little and dip its nose.

The page's address always leads to the track you drive (`?track=3`, `?seed=4711&level=4`).

## Running it

```sh
scripts/fetch-kit.sh                                           # the models, once
cargo run --release -p race-master-client                      # the game
cargo run --release -p race-master-client -- --seed 4711 --level 4
scripts/build-web.sh                                           # the page, in web/dist
```

On Linux the build needs `libasound2-dev`. Without a GPU, set `WGPU_FORCE_FALLBACK_ADAPTER=1`.

## How it is made

`race-master-sim` is the game without pictures: tracks as plain data, the car, the run, the machine
drivers and the generator, on [physics-engine](https://github.com/moritzbrantner/physics-engine).
`race-master-client` shows it with [render-engine](https://github.com/moritzbrantner/render-engine).
The models are made in Blender by scripts, as asset-tooling's
[stunt-track kit](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/stunt-track-kit.md).
[AGENTS.md](AGENTS.md) says where things are and how they are checked,
[docs/handling.md](docs/handling.md) has the car in numbers, and
[docs/decisions/atlas.md](docs/decisions/atlas.md) what is decided and what is open.
