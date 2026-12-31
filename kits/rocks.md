# The rocks

Sea stacks, arches, islets and skerries; hoodoos, fins, buttes and boulders of red rock; crags and tors with snow on them. Nobody modelled them one by one: each is grown from a seed.

## How a rock comes about

[`formations.py`](recipes/formations.py) keeps a rock as a volume, a grid of distances to its surface, and does to it what nature does:

1. Columns stand together and grow into one mass. An arch is cut through; hard rock is split along flat faces.
2. Great cracks part it into buttresses with gullies between them, small ones into blocks. Not every crack is open, and none all the way.
3. Beds lie across it, each as hard as it is, so that the soft ones stand back. Here and there a block has fallen out.
4. The sea or the wind gnaws at the foot, rubble lies about it, and weather wears the edges.
5. What cannot be reached from the ground through solid rock is left out, so nothing hangs in the air.

[`formation_skins.py`](recipes/formation_skins.py) colours it: every bed its own colour all the way round, dark cracks, light edges, and what lies on top: turf over the sea, sand in the canyon, snow in the fjord. The sea also darkens the foot and leaves a green line.

[`rocks.py`](recipes/rocks.py) lists the rocks of each land, bakes relief, colour, shade and roughness onto light meshes that share one material, and makes three levels of each. [`rocks.ts`](rocks.ts) packs a land's rocks as a kit.

## A new rock

Add a line to `LANDS` in `rocks.py`: the kind, a seed, length, width and height in metres, and how many triangles. `KINDS` in `formations.py` says what makes a kind; another seed gives another rock of the same kind. The game takes whatever the kit has: `scatter.rs` sorts rocks by their height, from 23 m on as landmarks and from 11 m on as great rocks.

## Frame

Metres, +Y up. The origin is in the middle on the ground or the sea, and a rock goes on about 2 m under it. The rocks take the live light and may be turned and scaled.
