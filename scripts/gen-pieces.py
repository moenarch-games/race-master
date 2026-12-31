#!/usr/bin/env python3
"""The pieces that the game shapes itself, because the kit has no model of them yet: writes
crates/race-master-sim/src/own-pieces.json. Their numbers follow the kit's in every stored track, so a new one goes to the
end and none is ever taken out.

The rules are those of asset-tooling's adapters/blender/track_pieces.py, whose helpers these are: a road swept along
frames (place, ahead, up, half width) in the piece's own space, metres, +X right, +Y up, -Z ahead, on cells of 32 m and
levels of 4 m. When the kit gets one of them, its recipe goes there and this file shrinks.

    python3 scripts/gen-pieces.py            # writes the file
    python3 scripts/gen-pieces.py --check    # fails if the file is not what this writes
    python3 scripts/gen-pieces.py --press    # how hard each presses a car on at some speeds
"""

import json
import math
import pathlib
import sys

CELL, LEVEL, HALF = 32.0, 4.0, 7.0
STEP = 2.0  # metres between frames: no more, or a wheel loses its place on the piece (Piece::beside)
FINE = 48
JOINS = {"flat": 0.0, "up": 0.25, "down": -0.25}
OUT = pathlib.Path(__file__).parent.parent / "crates/race-master-sim/src/own-pieces.json"


def smooth(t):
    t = min(1.0, max(0.0, t))
    return t * t * t * (t * (6 * t - 15) + 10)


def add(a, b, k=1.0):
    return tuple(x + k * y for x, y in zip(a, b))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def unit(a):
    length = math.sqrt(dot(a, a))
    return tuple(x / length for x in a)


def frames(path, up, half, dense):
    """Frames STEP metres apart along ``path(t)``, t from 0 to 1, with ``up(t)`` squared to the way ahead."""
    points = [path(i / dense) for i in range(dense + 1)]
    lengths = [0.0]
    for a, b in zip(points, points[1:]):
        lengths.append(lengths[-1] + math.dist(a, b))
    count = max(1, round(lengths[-1] / STEP))
    made, i = [], 0
    for n in range(count + 1):
        want = lengths[-1] * n / count
        while i < dense - 1 and lengths[i + 1] < want:
            i += 1
        t = (i + (want - lengths[i]) / max(1e-9, lengths[i + 1] - lengths[i])) / dense
        h = 0.5 / dense
        low, high = max(0.0, t - h), min(1.0, t + h)
        ahead = unit(add(path(high), path(low), -1.0))
        over = up(t)
        over = unit(add(over, ahead, -dot(over, ahead)))
        made.append((want, path(t), ahead, over, half(t)))
    return made


def level_up(_):
    return (0.0, 1.0, 0.0)


def full(_):
    return HALF


def line(length, height, half=full):
    return frames(lambda t: (0.0, height(t), -length * t), level_up, half, max(FINE, int(length * 16)))


def ease(share):
    """0 at both ends and 1 between, over ``share`` of the way each."""
    return lambda t: smooth(t / share) * smooth((1 - t) / share)


def swell(climb, into=0.0, out=0.0):
    """The height by the share gone of a road that climbs ``climb`` metres: as evenly bent as it can be, with the slopes
    ``into`` and ``out`` (metres by the whole way) at its ends."""
    # Two parabolas that meet halfway.
    middle = 2 * climb - (into + out) / 2

    def height(t):
        if t <= 0.5:
            return into * t + (middle - into) * t * t
        u = 1 - t
        return climb - out * u - (middle - out) * u * u

    return height


def pipe(base, lean, radius, half=full, dense=4096):
    """A road that leans over by ``lean(t)`` (radians, right positive) as if it ran up the side of a pipe."""

    def place(t):
        p, right = base(t)
        a = lean(t)
        r = math.copysign(radius, a)
        return add(add(p, right, -r * math.sin(abs(a))), (0, 1, 0), radius * (1 - math.cos(a)))

    def up(t):
        _, right = base(t)
        a = lean(t)
        return add((0, math.cos(a), 0), right, math.sin(a))

    return frames(place, up, half, dense)


def ahead(length):
    return lambda t: ((0.0, 0.0, -length * t), (1.0, 0.0, 0.0))


def bend(cells, side, climb, into=0.0, out=0.0, half=full):
    """A quarter bend of so many cells that climbs."""
    radius = (cells - 0.5) * CELL
    way = radius * math.pi / 2
    height = swell(climb, into * way, out * way)

    def place(t):
        a = math.pi / 2 * t
        return (side * radius * (1 - math.cos(a)), height(t), -radius * math.sin(a))

    return frames(place, level_up, half, 4096)


def leap(kicker, gap, land, height_at, top, settle=2.4):
    """``kicker`` cells up to the edge, as ``height_at(metres)`` says, ``gap`` cells of nothing, and ``land`` cells of road that
    falls with the car by ``settle`` metres to the height ``top``."""
    cells = kicker + gap + land
    length = cells * CELL
    lip, touch = kicker * CELL, (kicker + gap) * CELL

    def height(t):
        s = t * length
        if s <= lip:
            return height_at(s)
        if s < touch:
            # Nobody drives here; the path runs on from the lip to the landing.
            u = (s - lip) / (touch - lip)
            return height_at(lip) + (top + settle - height_at(lip)) * smooth(u) + 5 * u * (1 - u)
        return top + settle * (1 - smooth((s - touch) / (land * CELL) * 1.15))

    return line(length, height), [[0.0, lip / length], [touch / length, 1.0]]


# How the half loops to the left bend, as they are driven upwards: towards the car's head, to its right, and how they roll
# over, in twentieths of a metre by fourteen even bumps along their length. They were fitted, for no simple curve will do:
# over the top the road still has to press on a car that hangs with its head down, so it goes on curving as it turns over.
# Three things hold a car there that a press alone does not tell of. The road asks next to nothing sideways, and it rolls
# slowly, and faster only bit by bit: a body cannot follow a quick twist, and its wheels come off. Nor may the road curve
# hard anywhere: above some 140 m/s² the springs are through, and a car on its belly slides off, as it did behind a boost
# pad. The way down has a shape of its own, as the twist comes first there and at more speed.
HALF_LOOPS = {
    "up": {
        "over": [0.08936, 0.18678, 0.1955, 0.2562, 0.28173, 0.27991, 0.245, 0.23315, 0.24084, 0.2308, 0.23828, 0.19474, -0.06819, 0.03233],
        "aside": [0.09415, 0.0875, 0.02123, -0.03138, -0.00994, -0.06404, -0.128, -0.12328, -0.12279, -0.12407, -0.11852, -0.1348, -0.03694, 0.07399],
        "roll": [-0.07428, -0.53565, -0.49755, -0.39197, 0.13057, 0.60941, 0.44654, -0.08898, -0.15765, 0.00114, -0.01751, 0.3154, 0.61842, -0.00999],
        "length": 301.506,
        "to": (-96.0, 32.0, 0.0),
    },
    "down": {
        "over": [0.0834, 0.1934, 0.1934, 0.1437, 0.1842, 0.2444, 0.3353, 0.37, 0.3856, 0.32, 0.221, 0.1267, -0.0031, 0.0252],
        "aside": [-0.0182, -0.005, 0.002, 0.0021, -0.0185, -0.0244, -0.0179, -0.0321, -0.0205, -0.0071, -0.0125, -0.019, -0.0185, -0.0315],
        "roll": [-0.1609, -0.1863, -0.259, -0.2943, -0.2717, -0.1587, 0.0271, 0.2143, 0.2539, 0.176, 0.1418, 0.212, 0.2967, 0.2984],
        "length": 287.578,
        "to": (-96.0, 32.0, 0.0),
    },
}


def bump(u):
    u = abs(u)
    return 1.5 * (2 / 3 - u * u + u**3 / 2 if u < 1 else (2 - u) ** 3 / 6 if u < 2 else 0.0)


def half_loop(side, down):
    shape = HALF_LOOPS["down" if down else "up"]
    count = len(shape["over"])
    length, dense = shape["length"], 3200

    def rate(name, t):
        return 0.05 * sum(k * bump(t * (count + 3) - (i + 2)) for i, k in enumerate(shape[name]))

    p, r, n, f = (0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, -1.0)
    ds = length / dense
    places, ups = [p], [n]

    def turned(v, w):
        # Small steps, the second order is enough.
        x = cross(w, v)
        return unit(add(add(v, x), cross(w, x), 0.5))

    for i in range(dense):
        t = (i + 0.5) / dense
        w = add(add(tuple(x * rate("over", t) for x in cross(f, n)), cross(f, r), rate("aside", t)), cross(n, r), rate("roll", t))
        w = tuple(x * ds for x in w)
        after = turned(f, w)
        p = add(p, unit(add(f, after)), ds)
        f, n = after, turned(n, w)
        r = cross(f, n)
        places.append(p)
        ups.append(n)
    # What is missing to the grid, some centimetres, goes over the whole way.
    exact = shape["to"]
    off = add(exact, places[-1], -1.0)
    if math.dist(off, (0, 0, 0)) > 0.35:
        raise ValueError(f"the half loop ends {off} beside the grid")
    places = [add(p, off, smooth(i / dense)) for i, p in enumerate(places)]
    if down:
        # The same road, driven from its other end.
        places = [add(p, exact, -1.0) for p in reversed(places)]
        ups = ups[::-1]

    if side > 0:
        places, ups = ([(-x, y, z) for x, y, z in rows] for rows in (places, ups))

    def of(rows):
        def at(t):
            i = min(dense - 1, int(t * dense))
            return add(rows[i], add(rows[i + 1], rows[i], -1.0), t * dense - i)

        return at

    return frames(of(places), of(ups), lambda t: HALF - 1.4 * ease(0.2)(t), dense)


def pieces():
    made = []

    def put(name, path, turn=0, leaves="flat", enters="flat", deck=((0.0, 1.0),), dirt=False, rails=True, **more):
        made.append(
            {
                "id": name,
                "enters": enters,
                "leaves": leaves,
                "turn": turn % 4,
                "deck": [list(part) for part in deck],
                "dirt": dirt,
                "rails": rails,
                "pads": [],
                "gate": None,
                "blocks": [],
                "path": path,
                **more,
            }
        )

    sides = (("l", -1), ("r", 1))
    put("rise", line(2 * CELL, swell(LEVEL)), dirt=True)
    put("sink", line(2 * CELL, swell(-LEVEL)), dirt=True)
    for name, side in sides:
        put(f"bend-up-2-{name}", bend(2, side, LEVEL), turn=side, dirt=True)
        put(f"bend-down-2-{name}", bend(2, side, -LEVEL), turn=side, dirt=True)
        put(f"bend-up-3-{name}", bend(3, side, 2 * LEVEL), turn=side, dirt=True)
        put(f"bend-down-3-{name}", bend(3, side, -2 * LEVEL), turn=side, dirt=True)
    for name, side in sides:
        put(f"half-loop-up-{name}", half_loop(side, False), turn=2)
        put(f"half-loop-down-{name}", half_loop(side, True), turn=2)
        put(f"roll-{name}", pipe(ahead(8 * CELL), lambda t: 2 * math.pi * side * smooth(t), 9.0), turn=0)
        put(
            f"wall-over-{name}",
            pipe(ahead(8 * CELL), lambda t: -side * 1.31 * (smooth(t / 0.3) - 2 * smooth((t - 0.32) / 0.36) + smooth((t - 0.7) / 0.3)), 9.0),
        )
    path, deck = leap(2, 1, 3, lambda s: 0.22 * s * s / (4 * CELL), 2 * LEVEL, 1.6)
    put("jump-up", path, deck=deck, dirt=True, rails=False)
    for piece in made:
        finish(piece)
    return made


def finish(piece):
    """Rounds the frames, puts the last one exactly on the grid and works out what the piece fills."""
    path = piece.pop("path")
    length, place, ahead, _, _ = path[-1]
    turned = [(0, 0, -1), (1, 0, 0), (0, 0, 1), (-1, 0, 0)][piece["turn"]]
    grade = JOINS[piece["leaves"]]
    grid = [round(place[0] / (CELL / 2)), round(place[1] / LEVEL), round(-place[2] / (CELL / 2))]
    exact = (grid[0] * CELL / 2, grid[1] * LEVEL, -grid[2] * CELL / 2)
    if math.dist(exact, place) > 0.02 or dot(unit(ahead), unit(add(turned, (0, grade, 0)))) < 0.99999:
        raise ValueError(f"{piece['id']} ends at {place} towards {ahead}, off the grid")

    def facing(turned, grade):
        ahead = unit(add(turned, (0, grade, 0)))
        return ahead, unit(add((0, 1, 0), ahead, -ahead[1]))

    rows = []
    for i, (s, p, f, u, half) in enumerate(path):
        if i == 0:
            p, (f, u), half = (0, 0, 0), facing((0, 0, -1), JOINS[piece["enters"]]), HALF
        elif i == len(path) - 1:
            p, (f, u), half = exact, facing(turned, grade), HALF
        rows.append([round(value, 5) + 0.0 for value in (s, *p, *f, *u, half)])
    piece["length"] = round(length, 5)
    piece["frames"] = rows
    piece["exit"] = grid
    piece["cells"] = cells(piece)


def cells(piece):
    """What the piece fills, with room to drive: columns of the grid (right, ahead) and the levels from and to."""
    filled = {}
    for row in finer(piece["frames"]):
        p, f, u, half = row[1:4], row[4:7], row[7:10], row[10]
        right = cross(f, u)
        for k in (-1.0, -0.5, 0.0, 0.5, 1.0):
            for over in (-2.0, 0.0, 7.0):
                x, y, z = add(add(p, right, k * half * 0.98), u, over)
                key = (math.floor((x - math.copysign(1e-3, x)) / CELL + 0.5), math.floor(min(max(-z, 1e-3), 1e6) / CELL - 1e-6))
                if over == 0.0 or key in filled:
                    low, high = filled.get(key, (y, y))
                    filled[key] = (min(low, y), max(high, y))
    return [
        [x, w, math.floor((low + 1e-6) / LEVEL), math.ceil((high - 1e-6) / LEVEL)] for (x, w), (low, high) in sorted(filled.items())
    ]


def finer(rows, step=2.0):
    for a, b in zip(rows, rows[1:]):
        count = max(1, math.ceil((b[0] - a[0]) / step))
        for i in range(count):
            t = i / count
            yield [x + (y - x) * t for x, y in zip(a, b)]
    yield rows[-1]


def press(piece):
    """For some speeds at the way in: the least and the most that the road presses a car on with (m/s²), and the greatest
    share of the tyres' grip that it takes to stay on it sideways."""
    rows, told = piece["frames"], []
    for speed in (40, 50, 60, 70, 80):
        low, high, share = 1e9, -1e9, 0.0
        for a, b, c in zip(rows, rows[1:], rows[2:]):
            ds = (c[0] - a[0]) / 2
            if any(end[0] < b[0] / piece["length"] < start[0] + 1e-9 for end, start in [(x[1:], y[:1]) for x, y in zip(piece["deck"], piece["deck"][1:])]):
                continue
            bent = tuple((x - y) / (2 * ds) for x, y in zip(c[4:7], a[4:7]))
            up, right = b[7:10], cross(b[4:7], b[7:10])
            square = max(speed * speed - 32 * b[2], 150)
            on = square * (dot(bent, up) + 0.0033) + 16 * up[1]
            aside = abs(square * dot(bent, right) + 16 * right[1])
            low, high = min(low, on), max(high, on)
            share = max(share, aside / (1.6 * max(on, 0.1)))
        told.append(f"{speed}: {low:6.1f} {high:5.0f} {share:5.2f}")
    return "  ".join(told)


def main():
    made = pieces()
    if "--press" in sys.argv:
        for piece in made:
            top = max(row[2] for row in piece["frames"])
            print(f"{piece['id']:16} {piece['length']:6.1f} m to {piece['exit']}, {top:4.1f} m high  {press(piece)}")
        return
    text = json.dumps({"cell": CELL, "level": LEVEL, "pieces": made}, separators=(",", ":")).replace('{"id"', '\n{"id"') + "\n"
    if "--check" in sys.argv:
        if OUT.read_text() != text:
            sys.exit(f"{OUT} is not what scripts/gen-pieces.py writes")
        return
    OUT.write_text(text)
    print(f"{len(made)} pieces in {OUT}")


if __name__ == "__main__":
    main()
