# Race Master

An arcade time-attack racer for desktop and browser: short stunt tracks of loops, walls, banks and
jumps, one very fast car, and the clock.

**Play it: <https://moenarch-games.github.io/race-master/>**

![The car in a banked bend, with clock, medal times and speed](docs/pictures/banked-bend.jpg)

The fast way is seldom the way the road leads by itself. Glowing pads throw the car forward, but only one
that drives over them straight, with both sides on them and the wheels on the road, and they lie where the
bend does not take you. Ice hardly brakes or turns: what is to be done on it has to be begun before it.
In the air your feet fly the car: the brake dips its nose and brings it down soon, the gas lifts it and
carries it on, and only a nose at the road's own angle lands for nothing.

A try takes about a minute, and one key puts you back on the start line at once. You drive against
ghosts: the next medal's, and your own best. Every checkpoint says how far ahead or behind you are.
The physics is exact: the same driving gives the same time, to the hundredth, on every machine and in
every browser.

**Three lands.** Tarmac runs over a shallow sea among green islands, dirt through a red canyon in the evening, and
ice down a frozen fjord. Land, sky and rocks were rendered ahead of time in Blender, with all their light and
shadow, so the game only has to draw the road and the car.

There are ten tracks that begin gently and end with everything at once, and any number of others: a
seed becomes a track, and three machine drivers have to drive it to the finish in the real simulation
before you see it. Their runs are the bronze, silver and gold times.

**Gold is not the end.** Over it stands the pilot: a fourth driver, who does not drive at sight but knows
the track, and leaves gold behind by a tenth here and half a second there. The game says where: at every
checkpoint and at the finish it names the place that cost you the most against the ghost, and what was
done there.

**There is always a next one:** the ten tracks are three tours, and a medal on every track of one opens the
next. There is a track of the day, the same for everybody. And any run of yours can be sent as a challenge:
a link, and whoever opens it drives against you.

**Build your own:** press B. The next piece offers itself at the end of the road, one key lays it, and one
key puts you on it with the car, finished or not. A link carries the whole track to a friend.

![A track half built, with the palette open and a loop about to be laid](docs/pictures/building.jpg)

| | |
| --- | --- |
| ![Upside down in a loop over the sea](docs/pictures/loop.jpg) | ![The finish with time, medal and splits](docs/pictures/finish.jpg) |

![A generated track in the red canyon, upside down in its loop](docs/pictures/canyon-loop.jpg)

![A whole track from above](docs/pictures/overview.jpg)

## Split screen in the browser

Choose **Split screen** in solo play. Race on the same series track or generated seed. Each player drives their own run and can switch camera, return to a checkpoint or retry. The fastest finished time wins. Cars do not collide and split runs leave solo records alone. Custom editor tracks are outside this mode.

Choose **Players** before the round. Players 1 and 2 can use the keyboard or phones. Players 3 and 4 each need a phone. Choose **Pair phone** above a view and scan its QR code on the same Wi-Fi. **Keys** shows both keyboard layouts.

Choose **Start together** once all views and required phones are ready. If a controller disconnects during play, everyone pauses. Pair a replacement or use the keyboard for the first two seats. Restart to change the player count. Phones stay paired until their seats are removed.

On a phone, hold **Drive** and slide between the steering buttons. On HTTPS, choose **Enable tilt** while holding the phone comfortably. **Recenter** sets a new neutral angle. Manual steering takes priority. If motion is unavailable, the buttons still work.

The web build uses Node 24 and the [pinned browser controller](https://github.com/moritzbrantner/phone-controller/tree/81abe4770c2917001258283803d91ebbdc63fb17). Phone pairing needs signaling and a direct WebRTC connection. Keyboard play works without a signaling service. The computer renders every view. Reduce the player count if the game runs slowly.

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
| Build on this track | B | d-pad down |
| Menu: tracks, seeds, options, keys | Esc | Start |

Keys can be changed in the menu. The run counts when every checkpoint was passed in order. Going back to
a checkpoint puts you there with the speed you had; the clock goes on.

- Full speed up to a loop, and full speed through it: too slow, and the car drops from its top.
- On tarmac the car holds until it is asked too much. On dirt it slides early; brake into the bend and
  let it come round.
- A pad is an offer. Drive straight over it with both sides on it, or it does nothing. Beside the road's
  middle it asks for a way there, before a bend for brakes, and out of one for a late turn.
- Ice rolls as fast as tarmac. Brake before it, turn in early, and wait.
- Gold leaves its way for the pads that pay; there is at least one on every generated track. It also flies:
  silver and bronze keep their foot on the gas in the air.
- In the air the gas lifts the nose and carries the car on, the brake dips it and brings the car down
  soon, and with both feet off it follows its flight. A landing at the road's own angle costs nothing; nose
  first or flat on the tail it costs speed, the more the harder the car comes down. Keeping the foot on the
  gas is safe and slow. Fast is: brake to come down, gas to catch the landing. A road that climbs wants the
  nose high, one that falls away wants it low.

The page's address always leads to the track you drive (`?track=3`, `?seed=4711&level=4`,
`?day=2026-12-27`), whether its tour is open or not.

## Where the time went

At a checkpoint you see how far ahead or behind the ghost you are, and under it the one place since the last
checkpoint that did the most to it: "+0.31  Icy left bank: braked on the ice", "+0.42  Pad on the right:
left aside". The finish shows it for every stretch and for the whole track. A pad that was left, or too
little speed out of a bend, costs time all along the straight behind it; all of that is counted at the pad or
the bend.

Bronze is careful driving, silver clean driving, and gold takes the braver line. They drive at sight: every
bend as well as any other. **The pilot** has tried every part of the track on its own and knows how much each
one bears, which pad is worth a detour, and which is enough to be touched at its corner. Its time shows once
you have gold, and its ghost is the next one then (G has it any time). On the ten tracks it is there from the
start; on a track from a seed it learns while you drive, for the first minute or so, and it learns the same
for everybody. Its run is driven like yours, and it has to come through with an unsteady hand too: a time that is
only luck is not asked for.

## What to drive next

- **Tours.** Shallows (3 tracks), Breakwaters (3) and Open Sea (4). A medal on every track of a tour, bronze is
  enough, opens the next one. Your best times on a tour add up to one time with a medal of its own, so a
  strong track makes up for a weak one. The menu shows for each track your time and the next one to beat,
  and the game begins where you have not got a medal yet. **Options → Tours** opens everything at once.
- **Track of the day.** The date is its seed. The week blows up from a calm Monday to a storm on Saturday and
  Sunday. It changes at midnight UTC; the address with the date still leads to it afterwards.
- **Challenge.** On the finish panel, on any track, your own ones too. The link that is copied carries the
  track and your best run. Whoever opens it has your car beside them and wins with a faster time, and can
  send their own run back the same way. A run too long for a link becomes a file, which is dropped onto the
  game or opened under Build. The game drives the run again before it believes its time.

All of it is kept like the times: in the browser, or in `~/.local/share/race-master` natively. There is no
server, no account and no table of others' times.

## How to build

B on any track lets you change a copy of it; **Build → New track** in the menu begins with a start line.

1. Pick a piece in the palette, or walk through them with Left and Right. It shows at the open end of the
   road; Space or a click lays it, and the next one offers itself.
2. Away from the road the piece follows the pointer over the grid. Its cells are drawn on the water, lines
   show how high it lies, and frames at both ends whether it joins: green if it does, orange if one road
   climbs and the other does not.
3. B drives it at once, however far it is; B again brings you back to where you were. H drives from the
   piece under the pointer.
4. What is wrong is marked in the track: the piece, the place, and the reason in words.
5. Bends and slopes come in small steps: `Rise` and `Sink` lead one level up or down, and `Bend 2` and `Bend 3` are
   there level, climbing and falling. The number on a tile says by how many levels a piece leads up or down. A half
   loop turns the road back over its own head, eight levels higher or lower and three cells to the side; come to one
   that goes up with a pad behind you.
6. With a finish at its end the three machine drivers try it, and their times are the medals. If they fall,
   the place is marked, and your own time sets gold. At a pad beside the way it says whether the gold driver
   goes for it: one that nobody would leave their way for asks for nothing.

| | Keyboard and mouse | Gamepad |
| --- | --- | --- |
| Lay the piece | Space, Enter, click | A |
| Other piece | Left, Right, Up, Down, palette | LB, RB |
| Left or right version, turn; a boost's pad to the left, right, middle | X, Q, E | d-pad left, right |
| Higher, lower (away from the road) | R, F | d-pad up, down |
| Tarmac, dirt or ice; rails | T, G | |
| Undo, do again | Z, Y or Shift+Z | X |
| Take the last piece off | Backspace | B |
| Choose pieces | click, Shift+click for all between | |
| … take out, take out and close the gap | Del, Backspace | |
| … move, copy | M, C | |
| … put the piece in the hand behind it | Space | |
| Let the machine go on for a stretch | N | LS |
| Drive, drive from here | B, H | Y |
| Look around | right drag, wheel, middle drag, W A S D | sticks, triggers |
| From above, from the side, to the open end | O, I, P | Back, RS |
| Next open end | Tab | |

| | |
| --- | --- |
| ![A bend about to be laid high over the water, with its cells and the frames at its ends](docs/pictures/placing.jpg) | ![A kink in the road, marked and explained](docs/pictures/fault.jpg) |
| ![The same track a moment later, from the car](docs/pictures/built-drive.jpg) | ![The list of own tracks](docs/pictures/own-tracks.jpg) |

![A loop, a jump and a finish are laid one after another, and driven](docs/pictures/steps.jpg)

Seven short tracks, each built around some of these pieces, to open and take apart
([the texts and times](crates/race-master-sim/examples/built-tracks.json)):
[Stepping Stones](https://moenarch-games.github.io/race-master/#code=t1g030000600000145gan040rp5c1g4aha341jpaw5aa1h429a0g0xw&name=Stepping%20Stones),
[Spiral Stair](https://moenarch-games.github.io/race-master/#code=t1g0300004000001050gs34chj081ragm408qjy5hb0g0ge&name=Spiral%20Stair),
[Goat Path](https://moenarch-games.github.io/race-master/#code=t1g0300006000001050er060sc0cp846g4641rb0nh08pg80ee&name=Goat%20Path),
[Upper Deck](https://moenarch-games.github.io/race-master/#code=t1g0300006000001050g2380r22t2sn10t7420m0r128&name=Upper%20Deck),
[Barrel Road](https://moenarch-games.github.io/race-master/#code=t1g0300008000001050gv060gpgn5882ht34203wr&name=Barrel%20Road),
[From Wall to Wall](https://moenarch-games.github.io/race-master/#code=t1g0300008000001050gvg60gpgn5862hv2r203cr&name=From%20Wall%20to%20Wall),
[High Shelf](https://moenarch-games.github.io/race-master/#code=t1g0300006000001050jy010r208srb2m41ay0h2ga5c203z8&name=High%20Shelf).

Tracks are kept in the browser, or in `~/.local/share/race-master` natively, as you build them. **Share**
copies a link with the track, its name and your best run; it needs a track that somebody came through, a
driver or you. A run that makes the link longer than 8,000 characters stays out, and you are told. **File**
in the list writes everything to a file at any time; it is read again from the menu or dropped onto the
game. Tracks of older versions keep opening. Times do not outlive a change of the physics.

## The lands

Every track lies in one of three lands, by what its road is made of: ice in the frozen fjord, much dirt in the red
canyon, all others over the shallow sea. Whoever builds a track can choose another (**Around** in the palette). The land
is looks alone: it changes no road, no time and no ghost.

A land is one file of [biome-kit](https://github.com/moritzbrantner/biome-kit), pinned in `assets/biomes.pin.json`. The
page fetches it when a track there is opened, so the first track waits for one land, not for three. If a file does not
come, the game goes on over the plain sea and says so.

| | Tracks of the tours | Its file |
| --- | --- | --- |
| **Shallow sea** | Low Tide, Lighthouse Road, Sandbar, Harbour Wall, Storm Surge | 3.1 MB |
| **Red canyon** | Dune Run, First Flight | 10.4 MB |
| **Frozen fjord** | First Frost, Cold Reach, Riptide | 10.8 MB |

Until the first track can be driven the page takes 12.5 MB, 3.1 MB of it the sea; before there were lands it took
9.1 MB.

| | |
| --- | --- |
| ![Onto the dirt in the red canyon](docs/pictures/canyon.jpg) | ![On an icy bank in the frozen fjord, powder flying from the wheels](docs/pictures/fjord.jpg) |

Skies, surfaces, rocks and plants of the lands are from [Poly Haven](https://polyhaven.com) (CC0 1.0). So is the
sand under the sea; the ice of the road is made from [ambientCG](https://ambientcg.com)'s (CC0 1.0). Their hills were
shaped from elevation data of the U.S. Geological Survey's 3D Elevation Program (public domain).

## Running it

```sh
scripts/fetch-kit.sh && scripts/fetch-biomes.sh && scripts/pack-kits.sh   # the models and the lands, once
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
[stunt-track kit](https://github.com/moritzbrantner/asset-tooling/blob/main/docs/stunt-track-kit.md). The rocks
and what stands beside a track are the game's own, grown from numbers and seeds: [kits](kits/README.md).
The lands are [biome-kit](https://github.com/moritzbrantner/biome-kit)'s, baked in Blender too.
[AGENTS.md](AGENTS.md) says where things are and how they are checked,
[docs/handling.md](docs/handling.md) has the car in numbers, and
[docs/decisions/atlas.md](docs/decisions/atlas.md) what is decided and what is open.
