# Decisions

What the owner decided, and what is still open. An open question names what the game does meanwhile and
what is recommended; nothing below "Open" is decided.

## Decided by the owner

- **There is a racing game.** 2026-12-24: "if we still have capacities, create some kind of racing game".
- **Its direction.** 2026-12-24: "I want it more like Trackmania I think". The "I think" is part of it:
  this is the direction now, not a specification. It replaced a rally game that had been proposed.
- **Its name.** 2026-12-24: "Call it Race Master".
- **Art comes from Blender.** Said for the sister games ("use Blender of course") and taken over here.

What follows from the direction (short tracks from pieces, instant restarts, one fast arcade car,
medals, ghosts, exact times) is an interpretation. The parts of it that could well have gone otherwise
are listed as open.

## Open

### Handling

- **How arcade is the car?** Now: it goes to 300 km/h, holds far beyond a real tyre, helps the hands
  keep a slide, and drifts on dirt ([handling.md](../handling.md)). Gravity is 16 m/s², so jumps are
  short and landings quick. Nobody has driven it for long yet.
  *Recommended:* the owner drives five tracks and says "more grip", "more slide" or "heavier"; the table
  and its tests move then.
- **How much can be steered in the air?** Now: turning and dipping the nose, both weak, and the car comes
  level by itself. *Recommended:* keep; full air control makes jumps a trick of their own.
- **One car or several?** Now: one, in five paints, so that all times compare. *Recommended:* keep one;
  if others come, each with its own times.

### Tracks

- **Which pieces, on what grid?** Now: 42 pieces on 32 m cells and 4 m levels, the road 14 m wide.
  *Recommended:* after the editor, by what people miss; half loops and pieces that leave a wall upwards
  first.
- **Which surfaces?** Now: tarmac and dirt. *Recommended:* ice next, it asks for other driving than both;
  no surface that only slows down.
- **Generated or made by hand?** Now: ten standing tracks picked from generated ones, and any seed.
  *Recommended:* build the track editor next; tracks are plain data with one check for both kinds, and the
  short text form is made to be sent.

### Look

- **Are the models as the owner wants them?** Now: the kit as built, reviewed by its maker only: a
  bodied open-wheeler in five skins, orange and white rails, sandstone rocks
  ([review pictures](https://github.com/moritzbrantner/asset-tooling/tree/main/review/stunt-track-kit)).
  *Recommended:* the owner looks at the car and one bend and says what to change; both are one recipe.
- **Where does it take place?** Now: roads on slender pylons over a shallow sea, with sandbanks, rocks,
  boats, a lighthouse, a crane, seats for a crowd and wind turbines. *Recommended:* keep; it is bright, nothing hides the road, and it
  belongs to no other game.
- **Which views?** Now: a chase camera that turns over with the car in loops, and one from the bonnet.
  *Recommended:* add a free camera for watching ghosts together with replays.

### Rules

- **What makes a run count, and what does going back cost?** Now: every checkpoint in order; back at a
  checkpoint the car has the speed it passed it with, and only the lost time counts. In the sea it goes
  back by itself. *Recommended:* keep.
- **What are the medals?** Now: the times of three machine drivers. *Recommended:* watch how often gold is
  reached and move the drivers' daring, never single times.

### Later

- **Where do ghosts and times live?** Now: in the browser or a file, a run as the controls of every tick.
  A run from a build with other physics or pieces is refused, and said to be. *Recommended:* once times are
  shared, a server that drives every run again before it takes it.
- **Several players?** Now: none. *Recommended:* everybody on the same track as ghosts, live, no
  collisions; the exact simulation makes that cheap. Cars that touch would need another game.

## How it was made, and why

Not the owner's decisions; written down so that they can be questioned.

- **Wheels are rays.** Wheel bodies on hinges came apart under load off the world's axes
  ([physics-engine#660](https://github.com/moritzbrantner/physics-engine/issues/660)), and a wheel that
  rolls over triangles feels each edge at 300 km/h. A ray that stands on the road's smooth curve feels
  none. The body still is a rigid body in the engine.
- **The models live in asset-tooling**, like the sister games' kits, as the release `stunt-track-kit`. The
  owner asked for Blender, not for that place. Each piece is described once, there: the drawn road, the
  joins and what the wheels stand on all come from the same frames, and a test compares them with the
  simulation's `pieces.json`.
- **Which build of the kit the game draws is pinned**, and Renovate raises the pin when a new one is
  published, as Shade does. A build that changes the shape of a piece fails the test and waits for a person.
- **No game without the kit.** The first version drew stand-ins made in code. They went when the kit
  came: two looks to keep alike are worse than a script that must run once.

## What the engines lack

Worked around here; the workarounds go when the issues are closed.

- A camera cannot roll, so the world turns about the eye in loops
  ([render-engine#691](https://github.com/moritzbrantner/render-engine/issues/691)).
- The WebGL 2 lane cuts off beyond 2000 m unless the page sets a far plane
  ([render-engine#690](https://github.com/moritzbrantner/render-engine/issues/690)).
- A playing sound's pitch cannot follow the engine, which is a row of 14 tones instead
  ([game-audio#28](https://github.com/moritzbrantner/game-audio/issues/28)).
- A kit's parts do not say which node they come from, so the client reads their names itself
  ([render-engine#692](https://github.com/moritzbrantner/render-engine/issues/692)).
