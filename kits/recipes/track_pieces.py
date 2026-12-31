"""The shapes of the stunt-track kit's pieces (kits/stunt-track-kit.md), without Blender: plain Python, so that the
recipe, the tests and a consumer's own tools read one definition.

A piece is a road swept along a path. The path is a row of frames (place, ahead, up, half width) in the piece's own
space: metres, +X right, +Y up, -Z ahead, the origin in the middle of the edge where a car comes in. Everything else
follows from the frames: the drawn mesh, the surface a wheel stands on, the cells a piece fills and where the next one
joins. Pieces stand on a grid of CELL metres and climb in steps of LEVEL.

``python3 track_pieces.py`` prints all of it as JSON.
"""

import json
import math

CELL = 32.0
LEVEL = 4.0
HALF = 7.0  # half the road's width where two pieces join
STEP = 2.0  # metres between frames on anything that bends
FINE = 48  # integration steps between two frames
RAIL = 0.9  # height of a rail over the road
GATE = 6.5  # height of a gate
#: Rise over run of the road at a join, by the name of the join.
JOINS = {"flat": 0.0, "up": 0.25, "down": -0.25}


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


def frames(path, up, half, dense, step=STEP):
    """Frames ``step`` metres apart along ``path(t)``, t from 0 to 1, with ``up(t)`` squared to the way ahead."""
    points = [path(i / dense) for i in range(dense + 1)]
    lengths = [0.0]
    for a, b in zip(points, points[1:]):
        lengths.append(lengths[-1] + math.dist(a, b))
    count = max(1, round(lengths[-1] / step))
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


def line(length, height=lambda t: 0.0, aside=lambda t: 0.0, half=full, step=STEP):
    """Straight on, with a height and a way to the right by the share gone."""
    return frames(lambda t: (aside(t), height(t), -length * t), level_up, half, max(FINE, int(length * 16)), step)


def straight(length, half=full):
    return line(length, half=half, step=length)


def pipe(base, lean, radius, half=full, dense=4096):
    """A road that leans over by ``lean(t)`` (radians, right positive) as if it ran up the side of a pipe: ``base(t)`` gives
    the middle of the flat road and the way to its right. It moves out and up as it leans, so a car drives up it."""

    def place(t):
        (x, y, z), right = base(t)
        a = lean(t)
        r = math.copysign(radius, a)
        return add(add((x, y, z), right, -r * math.sin(abs(a))), (0, 1, 0), radius * (1 - math.cos(a)))

    def up(t):
        _, right = base(t)
        a = lean(t)
        return add((0, math.cos(a), 0), right, math.sin(a))

    return frames(place, up, half, dense)


def arc(radius, angle, side):
    """The flat bend of ``radius`` through ``angle`` to the ``side`` (1 right)."""

    def base(t):
        a = angle * t
        place = (side * radius * (1 - math.cos(a)), 0.0, -radius * math.sin(a))
        return place, (math.cos(a), 0.0, side * math.sin(a))

    return base


def ease(share):
    """0 at both ends and 1 between, over ``share`` of the way each."""
    return lambda t: smooth(t / share) * smooth((1 - t) / share)


def bend(cells, side, lean=0.0, share=0.3, angle=math.pi / 2, radius=8.0):
    middle = (cells - 0.5) * CELL
    if not lean:
        return pipe(arc(middle, angle, side), lambda t: 0.0, 1.0)
    shape = ease(share)
    return pipe(arc(middle, angle, side), lambda t: side * lean * shape(t), radius)


def drift(t, share):
    """From 0 to 1 at an even pace but for the first and last ``share`` of the way."""
    t, pace = min(1.0, max(0.0, t)), 1 / (1 - share)
    if t < share:
        u = t / share
        return pace * share * (u ** 3 - u ** 4 / 2)
    if t > 1 - share:
        return 1 - drift(1 - t, share)
    return pace * (t - share / 2)


def loop(side):
    """Up, over and down again, one cell to the side: the pitch grows with 1 - cos, so the road takes a car in gently."""
    length, dense = 190.0, 6000
    points, y, w = [(0.0, 0.0)], 0.0, 0.0
    for i in range(dense):
        u = (i + 0.5) / dense
        a = math.pi * (1 - math.cos(math.pi * u))
        w += math.cos(a) * length / dense
        y += math.sin(a) * length / dense
        points.append((w, y))
    lead = (3 * CELL - w) / 2

    whole = length + 2 * lead

    def place(t):
        s = t * whole
        x = side * CELL * drift(s / whole, 0.2)
        if s <= lead:
            return (x, 0.0, -s)
        if s >= lead + length:
            return (x, 0.0, -(w + s - length))
        at = (s - lead) / length * dense
        i = min(dense - 1, int(at))
        (w0, y0), (w1, y1) = points[i], points[i + 1]
        return (x, y0 + (y1 - y0) * (at - i), -(lead + w0 + (w1 - w0) * (at - i)))

    def up(t):
        u = min(1.0, max(0.0, (t * whole - lead) / length))
        a = math.pi * (1 - math.cos(math.pi * u))
        return (0.0, math.cos(a), math.sin(a))

    def half(t):
        return HALF - 1.4 * ease(0.2)(t)

    return frames(place, up, half, dense)


def ramp(grade_in, grade_out, cells=2):
    """From one steepness to another: a parabola."""
    length = cells * CELL
    return line(length, lambda t: length * (grade_in * t + (grade_out - grade_in) * t * t / 2))


def jump(gap, kick):
    """A kicker, ``gap`` cells of nothing, and a long landing that falls with the car."""
    cells = 1 + gap + 3
    length = cells * CELL
    lip, touch = CELL / length, (1 + gap) * CELL / length

    def height(t):
        s = t * length
        if s <= CELL:
            return kick * s * s / (2 * CELL)
        if s < touch * length:
            # Nobody drives here; the path runs on from the lip to the landing.
            u = (s - CELL) / (gap * CELL)
            return kick * CELL / 2 + (2.4 - kick * CELL / 2) * smooth(u) + 5 * u * (1 - u)
        u = (s - touch * length) / (3 * CELL)
        return 2.4 * (1 - smooth(min(1.0, u * 1.15)))

    return line(length, height), [[0.0, lip], [touch, 1.0]]


def drop():
    """The road ends and goes on two levels lower."""
    cells = 5
    length = cells * CELL

    def height(t):
        s = t * length
        if s <= CELL:
            return 0.0
        if s < 2 * CELL:
            u = (s - CELL) / CELL
            return -6.2 * u * u
        u = (s - 2 * CELL) / (3 * CELL)
        return -6.2 - 1.8 * math.sin(math.pi / 2 * min(1.0, u * 1.3)) ** 2 if u * 1.3 < 1 else -8.0

    return line(length, height), [[0.0, 1 / cells], [2 / cells, 1.0]]


def narrow(t):
    return HALF - 3.6 * ease(0.3)(t)


def block(x, y, w, sx, sy, sz):
    """A solid box: its middle ``x`` right, ``y`` up and ``w`` ahead, and its size."""
    return {"centre": [x, y, -w], "size": [sx, sy, sz]}


def pieces():
    """Every piece: name, frames, and what is on it. ``turn`` counts right quarter turns from the way in to the way out."""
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

    put("start", straight(2 * CELL), role="start", spawn=40.0)
    put(
        "finish",
        straight(4 * CELL),
        role="finish",
        gate=24.0,
        blocks=[block(0, 1.0, 4 * CELL - 3, 2 * HALF, 2.0, 1.4)],
    )
    put("gate", straight(CELL), role="gate", gate=16.0, dirt=True)
    put("straight", straight(CELL), dirt=True)
    put("straight-2", straight(2 * CELL), dirt=True)
    put("boost", straight(CELL), pads=[{"from": 8.0, "to": 24.0, "half": 2.6}])
    put("narrow", line(3 * CELL, half=narrow), rails=False)
    for name, side in (("l", -1), ("r", 1)):
        blocks = [
            block(side * 3.7, 0.6, 1.1 * CELL, 6.6, 1.2, 1.6),
            block(-side * 3.7, 0.6, 2.9 * CELL, 6.6, 1.2, 1.6),
        ]
        put(f"chicane-{name}", straight(4 * CELL), blocks=blocks, dirt=True)
        for cells in (1, 2, 3, 4):
            put(f"bend-{cells}-{name}", bend(cells, side), turn=side, dirt=True)
        put(f"bank-2-{name}", bend(2, side, 0.46, share=0.48), turn=side, dirt=True)
        put(f"bank-3-{name}", bend(3, side, 0.6, share=0.45), turn=side, dirt=True)
        put(f"wall-bend-{name}", bend(4, side, 1.22, share=0.42, radius=9.5), turn=side)
        put(f"bowl-{name}", bend(2.5, side, 0.8, share=0.36, angle=math.pi, radius=7.0), turn=2, dirt=True)
        lean = ease(0.42)
        put(
            f"wall-{name}",
            pipe(lambda t: ((0.0, 0.0, -5 * CELL * t), (1.0, 0.0, 0.0)), lambda t: -side * 1.31 * lean(t), 9.0),
        )
        put(f"ess-{name}", line(3 * CELL, aside=lambda t: side * CELL * smooth(t)), dirt=True)
        put(f"loop-{name}", loop(side))
    put("climb-in", ramp(0, 0.25), leaves="up", dirt=True)
    put("climb", ramp(0.25, 0.25, 1), enters="up", leaves="up", dirt=True)
    put("climb-out", ramp(0.25, 0), enters="up", dirt=True)
    put("fall-in", ramp(0, -0.25), leaves="down", dirt=True)
    put("fall", ramp(-0.25, -0.25, 1), enters="down", leaves="down", dirt=True)
    put("fall-out", ramp(-0.25, 0), enters="down", dirt=True)
    put("hump", line(3 * CELL, lambda t: 1.8 * (1 - math.cos(2 * math.pi * t))), dirt=True)
    put("dip", line(3 * CELL, lambda t: -1.8 * (1 - math.cos(2 * math.pi * t))), dirt=True)
    for name, gap, kick in (("jump-1", 1, 0.2), ("jump-2", 2, 0.25)):
        path, deck = jump(gap, kick)
        put(name, path, deck=deck, dirt=True, rails=False)
    path, deck = drop()
    put("drop", path, deck=deck, rails=False)
    for piece in made:
        finish(piece)
    return made


def finish(piece):
    """Rounds the frames, puts the last one exactly on the grid and works out what the piece fills."""
    path = piece.pop("path")
    length, place, ahead, _, _ = path[-1]
    turned = [(0, 0, -1), (1, 0, 0), (0, 0, 1), (-1, 0, 0)][piece["turn"]]
    grade = JOINS[piece["leaves"]]
    # Half cells across and ahead, whole levels up.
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
    """What the piece fills, with room to drive: columns of the grid (right, ahead) and the levels from and to. The cell
    before the entry is (0, 0); a road needs 2 m under it and 7 m over it."""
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


def description():
    return {
        "schema": "stunt-track-pieces-v1",
        "cell": CELL,
        "level": LEVEL,
        "half": HALF,
        "rail": RAIL,
        "gate": GATE,
        "joins": JOINS,
        "pieces": pieces(),
    }


if __name__ == "__main__":
    print(json.dumps(description(), separators=(",", ":")))
