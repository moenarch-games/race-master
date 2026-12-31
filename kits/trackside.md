# What stands beside a track

Stands with a crowd, floodlights, feather flags, banner boards, tyre walls, marshals' towers, a video wall and hot-air balloons. [`trackside.py`](recipes/trackside.py) builds them all from numbers and seeds: `stand(6, 11, 8, 0.80)` is a stand of six bays with eleven rows, 80 % full, and its seed decides who sits there and what they wear.

There are no pictures. The paint is in the vertices, with the shade that a piece throws on itself already in it, so the whole kit is one material and its download is small. Each piece has three levels; from afar a crowd is rows of colours.

Pieces are in metres, stand on the ground at the origin and look to +Z, where the road is. A board is 8 m long and a tyre wall 6 m, to be set end to end.

## Where it all goes

[`trackside.rs`](../crates/race-master-client/src/trackside.rs) decides, from the track and its seed:

- at the start and the finish a stand on both sides, a video wall and floodlights;
- along the outside of a bend a row of boards or tyres, one kind a bend, and behind it a stand or a marshals' tower;
- on straights flags on both edges, now and then a mast;
- balloons over the land.

Where the road is high, stands and towers stand on legs at its height. Nothing stands in a road or close to another one that crosses; a test looks at all ten tracks. Rocks and plants come afterwards and leave these places free.

## A new piece

Write a function that draws it into a `Shape` and add it to `PIECES` with a seed, then give it a place in `trackside.rs`. Look at `s.level` for what may be left out from afar.
