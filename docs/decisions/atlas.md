# Decisions

What the owner decided, and what is still open. An open question names what the game does meanwhile and
what is recommended; nothing below "Open" is decided.

## Decided by the owner

- **There is a racing game.** 2026-12-24: "if we still have capacities, create some kind of racing game".
- **Its direction.** 2026-12-24: "I want it more like Trackmania I think". The "I think" is part of it:
  this is the direction now, not a specification. It replaced a rally game that had been proposed.
- **Its name.** 2026-12-24: "Call it Race Master".
- **Players build tracks.** 2026-12-25: "start the track editor milestone for Race Master". That there is
  an editor is decided; how it works is not, and each choice in it is a question below.
- **Art comes from Blender.** Said for the sister games ("use Blender of course") and taken over here.
- **There are biomes, and they are rendered ahead of time.** 2026-12-28: "In Race Master, we should have
  different biomes. I really want to make use of graphics there, I think we can get a lot out of statically
  rendering stuff". Asked what that means, the owner chose to bake it in Blender: "Everything that never moves
  is rendered ahead of time: light and shadow baked into the scenery, the sky and the far landscape as
  pre-rendered panoramas, distant things as flat pictures. The game then only draws the car and the road
  live, so it can look far richer than it could compute at 300 km/h."
- **A biome is looks and its own surface.** 2026-12-28, asked whether a biome changes the driving: "Each biome
  has its look and leans on one surface the game already has: tarmac over the sea, dirt in a desert or
  canyon, ice in snow. No new physics; stored times stay valid."
- **The three lands stay, and mechanics come before their pictures.** 2026-12-30, shown the three lands that
  were built (a shallow sea among green islands at noon, a red canyon in the evening, a frozen fjord under a
  low winter sun) and asked whether they are the right ones, and whether the weak spots in their pictures
  should be mended next or mechanics go first: "keep the three lands, mechanics first". The weak spots named
  to the owner were: rocks in the fjord almost black away from the sun, far ground in the canyon that
  repeats, dirt close to sand in colour, rocks in the sea still the old ones, and a standstill of up to three
  seconds while a land loads. They wait. Whether a fourth land comes was not asked and is open below.
- **The world beside the road is generated, and much richer.** 2026-12-31: "Okay, we need much better procedurally
  generated assets for race-master". It lifts "mechanics first" for this. What was made of it: rocks grown from
  seeds in all three lands, gorges and landmarks along the way, and stands, flags, boards and balloons beside the
  track. Which things, how many and where are choices of the makers, not the owner's.
- **A game's models live in the game.** 2026-12-30, for all the owner's games (asset-tooling's Decision 9.1.3): "I
  think we shouldn't commit models to asset-tooling anymore, because it will bloat the repo. We should let the
  models be in household or create special kits and push them to moenarch-games, if we are dealing with shared
  assets." Only Race Master uses the stunt-track kit, so its recipes are in `kits/` here and its finished models in
  `assets/kits/` (#24). asset-tooling stays the tool that builds them.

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
- **How much can be steered in the air?** Now: the gas lifts the nose and carries the car on, the brake dips it
  and brings it down soon, steering turns it a little, and it comes level sideways by itself. No rolls, no
  spins. *Recommended:* keep; it is one thing to do in a flight and no tricks.
- **What does a landing cost?** Now: nothing within 4° of the road's angle; beyond, up to all the speed the car
  falls with, about 30 km/h after a far leap on the gas alone. It is said in words what was wrong. Nobody
  falls off by it. *Recommended:* drive "First Flight" ten times; if a clean landing is luck and not skill,
  widen the 4° first, and only then make it cheaper.
- **One car or several?** Now: one, in five paints, so that all times compare. *Recommended:* keep one;
  if others come, each with its own times.

### Tracks

- **Which pieces, on what grid?** Now: 61 pieces on 32 m cells and 4 m levels, the road 14 m wide. 42 are the
  kit's; the other 19, eleven shapes and the mirrored ones, came from measuring what a builder cannot build. Of
  thirty short roads that somebody would expect to build, the kit's pieces made 9 and all together make 25, each
  driven by the three drivers. The gap was not what had been written here, the half loop first: every climb of the
  kit was two levels or a multiple, and no bend changed height at all. So the pieces that close most are plain: one
  level up or down (`rise`, `sink`) and bends that climb or fall by one or two levels. A leap that lands higher, half
  loops up and down, a roll and a way from wall to wall close one or two roads each. *Recommended:* keep these;
  the next to add are named in the question after this one, and only if somebody misses them.
- **What can still not be built?** Now: five of the thirty roads. A leap down four levels in one go (bronze fell
  short of the one that was tried; two drops do it), a wall ride of 160 m, a wall ride that goes on round a
  bend, a pad on a climb, a narrow bend. Pieces for the last two and the long wall were tried, could be driven, and
  were left out: each closes that one road and nothing else, and the palette has 41 tiles already. No piece ends
  leaning, so that every end fits every other. *Recommended:* leave them out until a builder asks; a leaning
  join would double the pieces.
- **How far does a half loop turn over?** Now: by about 125°, eight levels up or down, and it comes back three
  cells to the side. One that comes back right above itself was tried in some twenty shapes: it asks the car to
  steer or twists too fast while it hangs, and at some speeds a driver fell off each of them. *Recommended:* keep.
- **Do generated tracks get the new pieces?** Now: no. A seed gives the same track as before, and so do the track of
  the day and every old link. "Let the machine go on" in the editor does use them, as nothing is stored by its seed.
  Tried on the seeds 301 to 500 of every level: each still gives a track, at about as many tries. Half of the
  tracks have two or more of the new pieces on the first two levels and one or more on the others; at the top 43 %
  have a half loop up and 20 % a roll. Tracks become a little less alike: what a track shares with the one most
  like it falls from 24, 20, 22, 22 and 30 % to 21, 16, 21, 19 and 28 %, level by level. *Recommended:* not for that
  alone, as every seed would become another track and its times would go; switch them on together with the next
  change that makes new tracks anyway.
- **Which surfaces?** Now: tarmac, dirt and ice. Ice has the grip of neither and rolls as freely as tarmac, so
  that one brakes and turns in before it; wherever a piece exists in dirt it exists in ice, and never in loops
  or walls. The generator lays it from the third level on, a piece or two at a time, where one would brake or
  has to turn. *Recommended:* keep
  the three, and drive an ice bend by hand before its grip is called right; no surface that only slows down.
- **What does a pad ask for?** Now: it pushes only a car that has both wheels of an axle on it and goes and
  points along the road to within 8°; any other gets nothing and is told why. It can lie at the left or right
  edge as well as in the middle. *Recommended:* keep all or nothing, it can be learned from one miss; widen
  the angle first if people find it mean.
- **Two roads between two checkpoints?** Now: none. A choice of ways is a choice across the road's width: for
  a pad, or past it. A fork needs a new shape, and a track is one road everywhere in the game. *Recommended:*
  not before somebody who builds asks for it; then a piece that parts and one that joins, together.
- **What does a higher level bring?** Now: something to do, and only a little length. First pads beside the
  way, then dirt, crests and pads before a bend, then jumps, ice, pads on alternating sides and
  leaps that need brakes behind them, then walls and leaps that end in a bend, uphill or downhill, at last
  loops, and what is to be done with the speed they want: a hairpin, a leap or a second loop right behind.
  Every track has at least two of the figures its level brings.
  *Recommended:* keep, and say after driving which level feels like the one before.
- **Generated or made by hand?** Now: both. Ten standing tracks picked from generated ones, any seed, and
  what players build. *Recommended:* once good tracks were sent around for a while, replace some of the ten
  by built ones.

### What to drive next

- **Is anything ever locked?** Now: in the menu, yes. The ten tracks are three tours, and a medal on every track
  of one, bronze is enough, opens the next. An option opens everything from the start, and a link or an address
  opens any track always. Seeds, the track of the day, challenges and building are never locked.
  *Recommended:* keep the tours closed at first: the order is the order in which the tracks teach. If the owner
  dislikes locks, turn the option's default round; nothing else changes.
- **What is a tour's own time?** Now: the sum of the best times on its tracks, driven whenever one likes, against
  the sums of the drivers' times. A strong track makes up for a weak one. *Recommended:* keep; all tracks in
  one go without starting over is a harder thing to ask, for later.
- **What is the track of the day?** Now: a generated track with the date (UTC) as its seed, one level up as the
  week goes on, storms at the weekend. One can go back to a day by its address. Only the days with a medal are
  counted, no unbroken rows of them, so that nobody loses anything by staying away. *Recommended:* keep.
- **What does a challenge ask for?** Now: to be faster than the run it carries, by a hundredth at least, with any
  number of tries. A better time from before counts. It is counted won or not in the player's own browser, and
  the sender only learns of it if a run is sent back. No names go with it. *Recommended:* keep until times
  have a server; then the link is short and the sender sees who came through.

### Building

- **How are pieces placed?** Now: the next piece offers itself at the open end and one key lays it, so a road
  grows without aiming; away from an end the piece follows the pointer over the grid, at a level that is set.
  Changing a piece in the middle takes along what follows. A piece that would go through another is refused;
  one whose steepness does not match is laid and marked. *Recommended:* keep, and watch two people who have
  not seen it build their first loop.
- **What does a track need before it can be sent?** Now: a link needs a whole road from start to finish and
  somebody who came through, a machine driver or the builder. A file needs nothing, so that unfinished
  tracks can be passed on. *Recommended:* keep; it is the least that spares others a track nobody can drive.
- **Where do medal times come from when the machine cannot finish?** Now: from the three drivers if all
  finish. Else the fastest who did, a driver or the builder, sets gold; silver is a tenth more and bronze
  four tenths. A better time of the builder's makes gold harder. *Recommended:* keep, and let builders
  loosen, never tighten, the times later if they ask for it.
- **What does a link carry?** Now: everything, as there is no server: road, scenery, name, and the builder's
  best run as proof and ghost, up to 8,000 characters. A run that does not fit stays out, which is said; if
  only that run shows the way, a file has to do. *Recommended:* keep until tracks have a home on a server;
  then a link is a short number.
- **How large may a track be?** Now: 220 pieces and 40 things around it, within 3.2 km of the middle and 24
  levels (96 m) high. The longest takes a driver over five minutes. *Recommended:* keep; nothing is slow at that size, but
  no try should take that long.
- **What happens to stored tracks and times when the game changes?** Now: tracks open for ever; one that no
  longer fits, because a piece got another shape, opens with its faults marked. Times belong to exact
  physics: a run from another version does not count, and the medals are driven anew. *Recommended:* keep,
  and change the physics seldom and all at once.
- **Can scenery be placed?** Now: yes, twelve things on the water, which no car touches and which change no
  times. *Recommended:* keep it that light; signs beside the road next, if people get lost.
- **Can the machine be asked to go on?** Now: yes, one key lays a stretch of about 260 m at the open end that
  all three drivers came over, in the hardness of the five levels. *Recommended:* keep; later a stretch
  between two ends.
- **Can it be built with a gamepad alone?** Now: laying, choosing, turning, raising, undoing, driving and
  looking around work; choosing pieces that lie already, names and files need mouse and keyboard.
  *Recommended:* leave it until somebody plays on a sofa.
- **Where could sent tracks live later?** Now: nowhere but with those who have the link or file.
  *Recommended:* a small server that keeps tracks by a short number and drives every run again before it
  takes its time, together with the shared times below. It costs running it and looking after what
  strangers upload; not before many links are sent.

### Look

- **Are the models as the owner wants them?** Now: the kit as built, reviewed by its maker only: a
  bodied open-wheeler in five skins, orange and white rails, sandstone rocks
  (its [review views](../../kits/stunt-track-kit.md#review) render them).
  *Recommended:* the owner looks at the car and one bend and says what to change; both are one recipe.
- **A fourth land?** Now: none; the three are decided above. *Recommended:* a fourth (a wood in autumn, a city
  at night) once the owner has driven one track in each and says what is missing. The land of the three is
  real ground (elevation data of the USGS), so that no form in it is made up; a fourth should be too.
- **Which track lies where?** Now: the road decides. With more than a twentieth of ice it lies in the fjord,
  with more than 15 % of dirt in the canyon, else at sea. That holds for every seed, every track of the day
  and every old link, and stays so for ever. Of the ten, First Flight and First Frost are placed by hand;
  five lie at sea, two in the canyon, three in the fjord. *Recommended:* keep; a land then says what the
  road will ask for.
- **Does a builder choose the land?** Now: yes, under "Around" in the palette, at any time. A new track begins
  at sea and does not move by itself. The choice travels in the link, times do not belong to it, and tracks
  of older versions follow the rule above. *Recommended:* keep.
- **How much may a land cost to load?** Now: a land is fetched when a track first lies in it, not before; the
  numbers are in the [README](../../README.md#the-lands). *Recommended:* about 10 MB a land; beyond that
  the pictures get sharper only where nobody looks at 300 km/h.
- **What hour is it?** Now: one hour for each land, because its light is baked. *Recommended:* keep; another
  hour is another bake of the same land, for a tour of its own if one is wanted.
- **Which views?** Now: a chase camera that turns over with the car in loops, and one from the bonnet.
  *Recommended:* add a free camera for watching ghosts together with replays.

### Rules

- **What makes a run count, and what does going back cost?** Now: every checkpoint in order; back at a
  checkpoint the car has the speed it passed it with, and only the lost time counts. In the sea it goes
  back by itself. *Recommended:* keep.
- **What is over gold?** Now: a fourth time, the pilot's, between 2 and 14 % under gold. The pilot is a machine
  driver who knows the track: it has tried every part of it on its own. "Pilot", as the one who brings ships
  through waters they do not know, is a word of this coast; no other game's. It opens nothing and is needed for
  nothing. *Recommended:* keep one time over gold and no more; what a person finds beyond it is what
  challenges are for. If the owner finds the name unclear, change the name only.
- **When does the pilot show?** Now: its time stands in the list from gold on, and its ghost comes next then;
  whoever asks for its ghost has it at any time. *Recommended:* keep; a fourth number is only one more
  worry for somebody who wants bronze.
- **Does the pilot learn every track?** Now: yes but for one's own while they are built, where every edit would
  send it back to school and gold may be the builder's own time. If nothing sure is found under gold, there
  is no fourth time on that track and the list says so. *Recommended:* keep; let it learn own tracks when they
  are sent, as it does for whoever opens the link.
- **Does the game say where time was lost?** Now: yes, at every checkpoint and at the finish, one place for each
  stretch and what was done there, against the first ghost. It says what was, not what to do. *Recommended:*
  keep it to one place; ask two players whether they looked there on the next try, and if it is too much
  beside the road at speed, leave it to the finish.
- **What are the medals?** Now: the times of three machine drivers. Only the gold one leaves its way for pads
  where that pays and flies its car in the air, and no track is given out on which it does not. So bronze is
  careful driving, silver clean driving, and gold takes the braver line too. *Recommended:* watch how often gold is reached and move the
  drivers' daring, never single times.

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
- **Each piece is described once**, in `kits/recipes/track_pieces.py`: the drawn road, the joins and what
  the wheels stand on all come from the same frames, and a test compares the built kit with the
  simulation's `pieces.json`. The kit began in asset-tooling, like the sister games' kits then, and came
  here with the decision above.
- **New pieces are shaped in the game first.** The kit has no model of them; the client lays the kit's own slope
  along their frames, so they have its tarmac, rails and girders. Their shapes are data beside the kit's
  (`own-pieces.json`) and not part of what stored runs name, so no time was lost by them. What the kit should make
  of them later: all eleven shapes with girders and posts of their own, above all the half loops, the roll and the
  wall to wall, which now stand free in the air, and then a pad for slopes. Their numbers stay whoever draws them.
- **Which build of the kit the game draws is pinned**, and Renovate raises the pin when a new one is
  published, as Shade does. A build that changes the shape of a piece fails the test and waits for a person.
- **The lands live in [biome-kit](https://github.com/moritzbrantner/biome-kit)**, a repository of their own like
  the other kits: each is one glTF file with its pictures in it. The game pins a release and its hash. If a
  land does not arrive, the track lies in the old sea, and the game says so.
- **The ground near the track is lit live, all else is baked.** The shadows of the road and the car have to
  fall on it. It takes its colours from the same bake as the land around it, and the land's picture fades
  over it.
- **The rocks beside the road are never turned.** Their light is in their pictures, so a turned one would be lit
  from the wrong side.
- **No game without the kit.** The first version drew stand-ins made in code. They went when the kit
  came: two looks to keep alike are worse than a script that must run once.

## What the engines lack

Worked around here; the workarounds go when the issues are closed.

- A playing sound's pitch cannot follow the engine, which is a row of 14 tones instead
  ([game-audio#28](https://github.com/moritzbrantner/game-audio/issues/28)).
- A kit's parts do not say which node they come from, so the client reads their names itself
  ([render-engine#692](https://github.com/moritzbrantner/render-engine/issues/692)).
