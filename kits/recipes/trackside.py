"""What people put up beside a race track: stands with a crowd, floodlights, flags, boards, tyre walls,
marshals' towers, a video wall and balloons over it all.

Everything is built from numbers and a seed: another number of sections or another seed is another stand
with other people in it. One material without pictures: the paint is in the vertices, with the shade that a
piece throws on itself already in it.

Metres, Blender's Z up. A thing looks to −Y (the game's +Z), which is the road, and stands at z = 0.
``arguments``: `schemaVersion`. Each piece comes at every level as a mesh named ``<piece>/<level>``.
"""
import math

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

RECIPE = "race-master-trackside-v1"

# Linear light: the track's own colours, and what people wear.
PAINT = {
    "white": (0.80, 0.80, 0.78), "orange": (0.86, 0.20, 0.012), "teal": (0.010, 0.17, 0.19), "ink": (0.018, 0.024, 0.032),
    "steel": (0.30, 0.33, 0.36), "dark": (0.055, 0.062, 0.070), "yellow": (0.85, 0.50, 0.02), "red": (0.55, 0.030, 0.022),
    "rubber": (0.016, 0.016, 0.018), "concrete": (0.36, 0.35, 0.33), "wood": (0.30, 0.17, 0.08), "lamp": (1.0, 0.97, 0.88),
    "blue": (0.03, 0.12, 0.42), "cream": (0.72, 0.62, 0.42), "green": (0.05, 0.22, 0.07), "pink": (0.62, 0.12, 0.22),
}  # fmt: skip
SKIN = [(0.56, 0.33, 0.22), (0.36, 0.19, 0.11), (0.16, 0.075, 0.042), (0.64, 0.42, 0.31)]
CLOTHES = ["white", "orange", "teal", "yellow", "red", "blue", "cream", "green", "pink", "dark", "steel"]
HAIR = [(0.03, 0.02, 0.015), (0.12, 0.06, 0.025), (0.35, 0.22, 0.09), (0.30, 0.29, 0.28)]


class Shape:
    """Painted boxes, tubes and sheets of one piece."""

    def __init__(self, seed=0, level=0):
        self.places, self.faces, self.paints = [], [], []
        self.dice = np.random.default_rng(seed)
        self.level = level

    def face(self, corners, paint):
        paint = PAINT[paint] if isinstance(paint, str) else paint
        at = len(self.places)
        self.places += [tuple(corner) for corner in corners]
        self.faces.append(tuple(range(at, at + len(corners))))
        self.paints.append(paint)

    def box(self, low, high, paint, turn=None, skip=""):
        """`skip` names sides that nobody sees: x X y Y z Z, the lower and the higher one."""
        (x, y, z), (a, b, c) = low, high
        sides = {
            "x": [(x, b, z), (x, y, z), (x, y, c), (x, b, c)], "X": [(a, y, z), (a, b, z), (a, b, c), (a, y, c)],
            "y": [(x, y, z), (a, y, z), (a, y, c), (x, y, c)], "Y": [(a, b, z), (x, b, z), (x, b, c), (a, b, c)],
            "z": [(x, b, z), (a, b, z), (a, y, z), (x, y, z)], "Z": [(x, y, c), (a, y, c), (a, b, c), (x, b, c)],
        }  # fmt: skip
        for name, corners in sides.items():
            if name not in skip:
                self.face([turn @ Vector(c) for c in corners] if turn else corners, paint)

    def beam(self, a, b, thick, paint, sides=4):
        """A bar from a to b."""
        a, b = Vector(a), Vector(b)
        way = (b - a).normalized()
        one = way.orthogonal().normalized()
        two = way.cross(one)
        ring = [(one * math.cos(t) + two * math.sin(t)) * thick / 2 for t in (2 * math.pi * (i + 0.5) / sides for i in range(sides))]
        for i in range(sides):
            p, q = ring[i], ring[(i + 1) % sides]
            self.face([a + p, a + q, b + q, b + p], paint)

    def turned(self, profile, middle, axis, sides, paint):
        """`profile`: (radius, along) pairs, swept about `axis` through `middle`; `paint` may be a function of (ring, side)."""
        axis = Vector(axis).normalized()
        one = axis.orthogonal().normalized()
        two = axis.cross(one)
        middle = Vector(middle)
        ring = lambda r, h: [middle + axis * h + (one * math.cos(t) + two * math.sin(t)) * r for t in (2 * math.pi * i / sides for i in range(sides))]  # noqa: E731
        rings = [ring(r, h) for r, h in profile]
        for k in range(len(rings) - 1):
            for i in range(sides):
                j = (i + 1) % sides
                corners = [rings[k][i], rings[k][j], rings[k + 1][j], rings[k + 1][i]]
                if profile[k][0] < 1e-4:
                    corners = corners[1:]
                elif profile[k + 1][0] < 1e-4:
                    corners = corners[:3]
                self.face(corners, paint(k, i) if callable(paint) else paint)

    def person(self, at, facing=0.0, sits=True):
        """Someone who looks to −Y turned by `facing`. From near a body, arms and a head; from afar a dab of colour."""
        d = self.dice
        coat = CLOTHES[d.integers(len(CLOTHES))]
        skin, hair = SKIN[d.integers(len(SKIN))], HAIR[d.integers(len(HAIR))]
        size = d.uniform(0.92, 1.08)
        if self.level == 1:
            # A coat and a head, without the sides that nobody sees from the road.
            turn = Matrix.Translation(at) @ Matrix.Scale(size, 4)
            low = 0.0 if sits else 0.82
            self.box((-0.21, -0.13, low if sits else 0.0), (0.21, 0.13, low + 0.58), coat, turn, "zY")
            self.box((-0.11, -0.12, low + 0.58), (0.11, 0.10, low + 0.86), skin, turn, "zYZ")
            self.face([turn @ Vector(c) for c in ((-0.115, -0.13, low + 0.76), (0.115, -0.13, low + 0.76), (0.115, 0.10, low + 0.88), (-0.115, 0.10, low + 0.88))], hair)
            return
        turn = Matrix.Translation(at) @ Matrix.Rotation(facing + d.uniform(-0.35, 0.35), 4, "Z") @ Matrix.Scale(size, 4)
        low = 0.0 if sits else 0.82
        if not sits:
            self.box((-0.17, -0.10, 0), (0.17, 0.10, 0.84), "dark" if d.random() < 0.6 else "blue", turn, "zZ")
        self.box((-0.21, -0.13, low), (0.21, 0.13, low + 0.56), coat, turn, "z")
        self.box((-0.10, -0.12, low + 0.60), (0.10, 0.10, low + 0.80), skin, turn, "zZ")
        self.box((-0.115, -0.09, low + 0.72), (0.115, 0.125, low + 0.86), hair if d.random() < 0.7 else CLOTHES[d.integers(len(CLOTHES))], turn, "z")
        if self.level == 0:
            if sits:
                self.box((-0.18, -0.52, low), (0.18, -0.12, low + 0.15), "dark" if d.random() < 0.6 else "blue", turn, "zY")
            # Some have their arms in the air.
            up = d.random()
            for side in (-1, 1):
                if up < 0.09 or (up < 0.18 and side == 1):
                    self.box((side * 0.27 - 0.05, -0.12, low + 0.44), (side * 0.27 + 0.05, -0.02, low + 1.08), skin, turn, "z")
                else:
                    self.box((side * 0.25 - 0.05, -0.34, low + 0.14), (side * 0.25 + 0.05, 0.05, low + 0.48), coat, turn, "z")


def stand(sections, rows, seed, full):
    """A stand of `sections` bays of 5 m with `rows` of seats under a roof that hangs from its back."""

    def build(s):
        bay, tread, rise = 5.0, 0.82, 0.44
        wide = sections * bay
        x0 = -wide / 2
        deep, first = rows * tread, 1.5
        back, top = deep + 0.4, first + rows * rise
        # The steps, closed at both ends and at the front.
        for r in range(rows):
            y, z = r * tread, first + r * rise
            s.box((x0, y, z - rise), (-x0, y + tread, z), "concrete", skip="zYxX")
        s.box((x0, -0.12, 0), (-x0, 0, first + 0.75), "teal", skip="z")
        s.box((x0, -0.16, first + 0.62), (-x0, 0.04, first + 0.80), "white", skip="z")
        for side in (x0, -x0):
            outline = [(side, 0, 0), (side, back, 0), (side, back, top), (side, deep, top)]
            outline += [(side, r * tread, first + (r - 1) * rise) for r in range(rows, 0, -1)] + [(side, 0, first)]
            s.face(outline if side > 0 else outline[::-1], "steel")
        s.box((x0, back, 0), (-x0, back + 0.15, top + 1.2), "ink", skip="z")
        # The roof: ribs that lean forward over the seats, a sheet on them, a bright edge.
        high, out = top + 4.4, 1.6
        for i in range(sections + 1):
            x = x0 + i * bay
            s.beam((x, back + 0.5, 0), (x, back + 0.2, high), 0.34, "white")
            s.beam((x, back + 0.2, high), (x, -out, high + 1.0), 0.26, "white")
            if s.level < 2:
                s.beam((x, back + 0.3, high - 2.6), (x, deep * 0.35, high + 0.62), 0.14, "white")
        for i in range(sections):
            x = x0 + i * bay
            paint = "orange" if i % 2 else "white"
            behind, before = (back + 0.6, high + 0.14), (-out, high + 1.14)
            for thick, flip, tint in ((0.10, 1, paint), (0.0, -1, "white")):
                s.face([(x, before[0], before[1] + thick), (x + bay, before[0], before[1] + thick), (x + bay, behind[0], behind[1] + thick), (x, behind[0], behind[1] + thick)][::flip], tint)
            s.face([(x, before[0], before[1] - 0.35), (x + bay, before[0], before[1] - 0.35), (x + bay, before[0], before[1] + 0.1), (x, before[0], before[1] + 0.1)], paint)
        # Seats and people. From afar a row is one bench in the crowd's colours.
        for r in range(rows):
            y, z = r * tread + 0.50, first + r * rise
            if s.level == 2:
                for i in range(sections * 3):
                    a = x0 + 0.3 + i * (wide - 0.6) / (sections * 3)
                    s.box((a, y, z), (a + (wide - 0.6) / (sections * 3), y + 0.3, z + 0.95), CLOTHES[s.dice.integers(len(CLOTHES))], skip="zYxX")
                continue
            for i in range(sections):
                for seat in range(7):
                    x = x0 + i * bay + 0.75 + seat * 0.58
                    if s.level == 0:
                        s.box((x - 0.22, y + 0.15, z), (x + 0.22, y + 0.21, z + 0.72), "orange" if i % 2 else "teal", skip="zY")
                    if s.dice.random() < full:
                        s.person((x, y, z + 0.40), 0.0)
        # Flags along the roof's edge.
        for i in range(sections + 1):
            if s.level < 2:
                pennant(s, (x0 + i * bay, -out, high + 1.05), 2.2, CLOTHES[(i * 3 + seed) % 7])

    return build


def pennant(s, foot, high, paint):
    x, y, z = foot
    s.beam(foot, (x, y, z + high), 0.06, "white", 3)
    steps = 1 if s.level else 4
    wave = lambda t: 0.16 * math.sin(t * 5.0) * t  # noqa: E731
    for i in range(steps):
        a, b = i / steps, (i + 1) / steps
        for flip in (1, -1):
            corners = [(x + 1.5 * a, y + wave(a), z + high - 0.9 + 0.25 * a), (x + 1.5 * b, y + wave(b), z + high - 0.9 + 0.25 * b), (x + 1.5 * b, y + wave(b), z + high - 0.25 * b), (x + 1.5 * a, y + wave(a), z + high - 0.25 * a)]
            s.face(corners[::flip], paint)


def flag(paint, second):
    """A feather of cloth on a bent pole, 5.4 m high, for the road's edge."""

    def build(s):
        steps = (12, 6, 3)[s.level]
        pole = lambda t: Vector((0.75 * max(0, t - 0.55) ** 2 * 4.0, 0, 5.4 * t - 0.5 * max(0, t - 0.7) ** 2 * 5))  # noqa: E731
        for i in range(steps):
            a, b = i / steps, (i + 1) / steps
            s.beam(pole(a), pole(b), 0.07 * (1.2 - a), "white", 3)
        for i in range(steps):
            a, b = 0.16 + 0.84 * i / steps, 0.16 + 0.84 * (i + 1) / steps
            wide = lambda t: 1.05 * math.sqrt(max(0.0, 1 - ((t - 0.5) / 0.52) ** 4)) + 0.02  # noqa: E731
            wave = lambda t: 0.10 * math.sin(t * 9)  # noqa: E731
            p, q = pole(a), pole(b)
            colour = second if 0.42 < (a + b) / 2 < 0.60 else paint
            corners = [p, p + Vector((wide(a), wave(a), 0)), q + Vector((wide(b), wave(b), 0)), q]
            s.face(corners, colour)
            s.face(corners[::-1], colour)

    return build


def board(kind):
    """A banner of 8 m on a frame, as it stands on the outside of a bend, to be set end to end."""

    def build(s):
        ground, mark = {"arrows": ("ink", "yellow"), "stripes": ("white", "orange"), "waves": ("teal", "white"), "checks": ("white", "ink")}[kind]
        s.box((-4, 0, 0.35), (4, 0.10, 2.0), ground, skip="")
        if s.level < 2:
            for x in (-3.4, 0, 3.4):
                s.beam((x, 0.12, 0), (x, 0.12, 2.0), 0.12, "steel")
                s.beam((x, 0.12, 1.6), (x, 1.0, 0), 0.08, "steel")
        z0, z1, y = 0.50, 1.85, -0.012
        if kind == "arrows":
            for i in range(4):
                x = -3.3 + i * 1.8
                s.face([(x, y, z0), (x + 0.55, y, z0), (x + 1.15, y, (z0 + z1) / 2), (x + 0.6, y, (z0 + z1) / 2)], mark)
                s.face([(x + 0.6, y, (z0 + z1) / 2), (x + 1.15, y, (z0 + z1) / 2), (x + 0.55, y, z1), (x, y, z1)], mark)
        elif kind == "stripes":
            for i in range(8):
                x = -4 + i
                s.face([(x, y, 0.36), (x + 0.5, y, 0.36), (min(4, x + 1.0), y, 1.99), (x + 0.5, y, 1.99)], mark)
        elif kind == "waves":
            n = 32 >> s.level
            line = lambda x, k: 0.75 + 0.42 * k + 0.16 * math.sin(x * 1.57 + k)  # noqa: E731
            for k in range(3):
                for i in range(n):
                    a, b = -4 + 8 * i / n, -4 + 8 * (i + 1) / n
                    s.face([(a, y, line(a, k)), (b, y, line(b, k)), (b, y, line(b, k) + 0.17), (a, y, line(a, k) + 0.17)], mark if k != 1 else "orange")
        else:
            for i in range(20):
                for k in range(4):
                    if (i + k) % 2:
                        s.face([(-4 + i * 0.4, y, 0.37 + k * 0.405), (-3.6 + i * 0.4, y, 0.37 + k * 0.405), (-3.6 + i * 0.4, y, 0.775 + k * 0.405), (-4 + i * 0.4, y, 0.775 + k * 0.405)], mark)

    return build


def tyres(s):
    """A wall of tyres, 6 m, strapped together, every other stack painted."""
    sides = (10, 7, 6)[s.level]
    for i in range(8):
        x = -2.63 + i * 0.75
        for row in range(2):
            y = row * 0.66 + (0.0 if i % 2 else 0.08)
            for k in range(4 if s.level < 2 else 1):
                high = 0.27 if s.level < 2 else 1.08
                paint = ("white" if i % 4 == 0 else "orange") if i % 2 == 0 and k in (1, 3) else "rubber"
                z = k * 0.275
                profile = [(0.33, 0.0), (0.365, high * 0.3), (0.365, high * 0.7), (0.32, high), (0.19, high - 0.03)]
                s.turned(profile if s.level == 0 else [(0.34, 0), (0.365, high / 2), (0.34, high), (0.0, high)], (x, y, z), (0, 0, 1), sides, paint)
    if s.level == 0:
        s.box((-3.0, -0.40, 0.42), (3.0, -0.385, 0.62), "yellow")


def mast(s):
    """Floodlights 22 m up on a lattice."""
    legs = lambda t: 0.75 * (1 - t) + 0.28 * t  # noqa: E731
    high, steps = 21.0, (9, 5, 1)[s.level]
    s.box((-1.2, -1.2, 0), (1.2, 1.2, 0.5), "concrete", skip="z")
    if s.level == 2:
        s.beam((0, 0, 0), (0, 0, high), 0.8, "steel")
    else:
        for a in ((1, 1), (-1, 1), (-1, -1), (1, -1)):
            s.beam((a[0] * legs(0), a[1] * legs(0), 0), (a[0] * legs(1), a[1] * legs(1), high), 0.13, "white")
        for i in range(steps):
            t, u = i / steps, (i + 1) / steps
            ring = [(1, 1), (-1, 1), (-1, -1), (1, -1)]
            for k in range(4):
                (a, b), (c, d) = ring[k], ring[(k + 1) % 4]
                s.beam((a * legs(t), b * legs(t), high * t), (c * legs(u), d * legs(u), high * u), 0.07, "white", 3)
    lean = Matrix.Translation((0, -0.35, high + 0.9)) @ Matrix.Rotation(math.radians(-24), 4, "X")
    s.box((-2.3, -0.12, -1.3), (2.3, 0.14, 1.3), "ink", lean)
    for i in range(4):
        for k in range(2):
            x, z = -1.70 + i * 1.13, -0.62 + k * 1.24
            if s.level < 2:
                s.box((x - 0.46, -0.30, z - 0.46), (x + 0.46, -0.12, z + 0.46), "steel", lean, "yY")
            s.face([lean @ Vector(c) for c in ((x - 0.42, -0.26, z - 0.42), (x + 0.42, -0.26, z - 0.42), (x + 0.42, -0.26, z + 0.42), (x - 0.42, -0.26, z + 0.42))], "lamp")


def tower(s):
    """A marshals' tower: a deck under a roof, two people with flags."""
    high = 5.2
    for x in (-1.5, 1.5):
        for y in (-1.3, 1.3):
            s.beam((x * 1.18, y * 1.18, 0), (x, y, high + 2.7), 0.18, "white")
    if s.level < 2:
        for y in (-1.4, 1.4):
            s.beam((-1.7, y, 0.3), (1.55, y, high - 0.3), 0.09, "steel")
            s.beam((1.7, y, 0.3), (-1.55, y, high - 0.3), 0.09, "steel")
        for i in range(12):
            s.beam((1.95, -0.35, 0.35 + i * 0.42), (1.95, 0.35, 0.35 + i * 0.42), 0.05, "steel", 3)
        for y in (-0.38, 0.38):
            s.beam((1.95, y, 0), (1.95, y, high + 1.1), 0.07, "steel")
    s.box((-1.9, -1.7, high), (1.9, 1.7, high + 0.18), "wood")
    for low, up in ((0.30, 0.95),):
        s.box((-1.9, -1.72, high + low), (1.9, -1.64, high + up), "orange")
        s.box((-1.92, -1.7, high + low), (-1.84, 1.7, high + up), "white")
        s.box((1.84, -1.7, high + low), (1.92, -0.5, high + up), "white")
    roof = high + 2.7
    for corners in (((-2.3, -2.1), (2.3, -2.1)), ((2.3, -2.1), (2.3, 2.1)), ((2.3, 2.1), (-2.3, 2.1)), ((-2.3, 2.1), (-2.3, -2.1))):
        (a, b), (c, d) = corners
        s.face([(a, b, roof), (c, d, roof), (0, 0, roof + 1.0)], "teal")
        s.face([(c, d, roof), (a, b, roof), (0, 0, roof + 0.95)], "ink")
    s.person((-0.8, -1.0, high + 0.18), 0.0, False)
    s.person((0.7, -0.9, high + 0.18), 0.2, False)
    pennant(s, (0, 0, roof + 1.0), 2.4, "yellow")


def screen(s):
    """A video wall on a scaffold: the race as it is shown to the stands."""
    for x in (-4.6, 4.6):
        for y in (0.5, 2.3):
            s.beam((x, y, 0), (x, y, 9.4 if y < 1 else 6), 0.22, "steel")
        if s.level < 2:
            for z in (0.4, 3.2, 6.0):
                s.beam((x, 0.5, z), (x, 2.3, max(0.2, z - 2.2)), 0.10, "steel")
    s.box((-5.4, 0, 3.6), (5.4, 0.55, 9.6), "ink")
    # What it shows: sky, hills, a road that runs away, a car.
    y = -0.02
    s.face([(-5.1, y, 7.0), (5.1, y, 7.0), (5.1, y, 9.3), (-5.1, y, 9.3)], (0.16, 0.42, 0.80))
    s.face([(-5.1, y, 3.9), (5.1, y, 3.9), (5.1, y, 7.0), (-5.1, y, 7.0)], (0.55, 0.36, 0.14))
    s.face([(-5.1, y - 0.01, 7.0), (-1.6, y - 0.01, 7.0), (-3.0, y - 0.01, 8.1), (-4.4, y - 0.01, 7.9)], (0.38, 0.13, 0.06))
    s.face([(1.2, y - 0.01, 7.0), (4.6, y - 0.01, 7.0), (4.0, y - 0.01, 8.5), (2.4, y - 0.01, 8.4)], (0.42, 0.15, 0.07))
    s.face([(-3.2, y - 0.01, 3.9), (2.6, y - 0.01, 3.9), (0.55, y - 0.01, 7.0), (0.15, y - 0.01, 7.0)], (0.10, 0.10, 0.11))
    s.box((-1.5, y - 0.06, 4.5), (0.7, y - 0.02, 5.3), "orange", skip="Y")
    s.box((-1.8, y - 0.08, 4.3), (-1.3, y - 0.02, 5.0), "rubber", skip="Y")
    s.box((0.5, y - 0.08, 4.3), (1.0, y - 0.02, 5.0), "rubber", skip="Y")


def balloon(paints, seed):
    """A hot-air balloon, 17 m wide; its basket's floor is at the origin."""

    def build(s):
        gores = (24, 16, 10)[s.level]
        rows = (12, 8, 5)[s.level]
        profile = []
        for i in range(rows + 1):
            t = i / rows
            angle = math.pi * (0.06 + 0.94 * t)
            wide = 8.6 * math.sin(angle) ** 0.92 if t < 1 else 0.0
            up = 8.6 * (1 - math.cos(angle))
            if t < 0.45:
                wide = min(wide, 1.1 + 8.6 * (t / 0.45) ** 0.85)
            profile.append((wide, 4.2 + up))
        paint = lambda k, i: paints[(i * len(paints) * 3 // gores + (k // 3 if seed % 2 else 0)) % len(paints)]  # noqa: E731
        s.turned(profile, (0, 0, 0), (0, 0, 1), gores, paint)
        for x, y in ((-0.6, -0.6), (0.6, -0.6), (0.6, 0.6), (-0.6, 0.6)):
            s.beam((x, y, 1.1), (x * 1.5, y * 1.5, 4.4), 0.05, "ink", 3)
        s.box((-0.75, -0.75, 0), (0.75, 0.75, 1.1), "wood")
        if s.level == 0:
            s.person((-0.2, 0, 0.3), 0.3, False)

    return build


PIECES = {
    "stand-1": (stand(4, 8, 3, 0.86), 3), "stand-2": (stand(6, 11, 8, 0.80), 5), "stand-3": (stand(3, 6, 13, 0.72), 7),
    "flag-1": (flag("orange", "white"), 0), "flag-2": (flag("teal", "yellow"), 0), "flag-3": (flag("white", "red"), 0),
    "board-1": (board("stripes"), 0), "board-2": (board("waves"), 0), "board-3": (board("checks"), 0), "board-arrows": (board("arrows"), 0),
    "tyres": (tyres, 0), "mast": (mast, 0), "tower": (tower, 11), "screen": (screen, 0),
    "balloon-1": (balloon(["orange", "white", "teal"], 0), 21), "balloon-2": (balloon(["red", "yellow", "blue"], 1), 22), "balloon-3": (balloon(["white", "blue"], 2), 23),
}  # fmt: skip


def shade(places, faces, rays=24, reach=5.0):
    """How open each corner of each face is to the sky, from 0.35 to 1."""
    tree = BVHTree.FromPolygons(places, faces)
    dice = np.random.default_rng(1)
    ways = dice.normal(size=(rays, 3))
    ways[:, 2] = np.abs(ways[:, 2]) * 0.9 - 0.15
    ways = [Vector(way).normalized() for way in ways]
    seen = {}
    out = []
    for face in faces:
        corners = [Vector(places[i]) for i in face]
        up = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalized()
        middle = sum(corners, Vector()) / len(corners)
        for corner in corners:
            key = (*(round(c, 2) for c in corner), *(round(c, 1) for c in up))
            if key not in seen:
                at = corner.lerp(middle, 0.06) + up * 0.02
                look = [way for way in ways if way.dot(up) > 0.05]
                hits = sum(tree.ray_cast(at, way, reach)[0] is not None for way in look)
                seen[key] = 1 - 0.65 * hits / max(1, len(look))
            out.append(seen[key])
    return out


def generate(output_path, arguments, inputs):
    if arguments != {"schemaVersion": 1}:
        raise ValueError("trackside takes {schemaVersion: 1}")
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    coat = bpy.data.materials.new("trackside")
    coat.use_nodes = True
    shader = next(node for node in coat.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
    shader.inputs["Roughness"].default_value = 0.62
    paint = coat.node_tree.nodes.new("ShaderNodeVertexColor")
    paint.layer_name = "Color"
    coat.node_tree.links.new(paint.outputs["Color"], shader.inputs["Base Color"])
    made, facts = [], {}
    for name, (build, seed) in PIECES.items():
        for level in range(3):
            s = Shape(seed, level)
            build(s)
            light = shade(s.places, s.faces) if level < 2 else [0.85] * sum(map(len, s.faces))
            mesh = bpy.data.meshes.new(f"{name}/{level}")
            mesh.from_pydata([tuple(place) for place in s.places], [], s.faces)
            colour = mesh.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
            values, k = [], 0
            for face, tint in zip(s.faces, s.paints):
                for _ in face:
                    glows = tint == PAINT["lamp"]
                    values += [*(c * (1 if glows else light[k]) for c in tint), 1.0]
                    k += 1
            colour.data.foreach_set("color", values)
            mesh.color_attributes.active_color = colour
            mesh.materials.append(coat)
            # Round things are smooth, boxes keep their edges.
            bm = bmesh.new()
            bm.from_mesh(mesh)
            bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.0008)
            bmesh.ops.triangulate(bm, faces=bm.faces)
            bm.to_mesh(mesh)
            bm.free()
            mesh.shade_smooth()
            mesh.set_sharp_from_angle(angle=math.radians(38))
            thing = bpy.data.objects.new(f"{name}/{level}", mesh)
            bpy.context.collection.objects.link(thing)
            made.append(thing)
            if level == 0:
                at = np.array([tuple(p) for p in s.places])
                facts[name] = {"radius": round(float(np.hypot(at[:, 0], at[:, 1]).max()), 2), "high": round(float(at[:, 2].max()), 2), "kind": name.split("-")[0], "triangles": []}
            facts[name]["triangles"].append(len(mesh.polygons))
    bpy.ops.object.select_all(action="DESELECT")
    for thing in made:
        thing.select_set(True)
    bpy.context.view_layer.objects.active = made[0]
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=True, export_yup=True, export_texcoords=False, export_normals=True, export_tangents=False,
        export_vertex_color="MATERIAL", export_animations=False, export_skins=False, export_morph=False, export_cameras=False, export_lights=False, export_extras=False)  # fmt: skip
    return {"recipe": RECIPE, "unit": "meter", "axes": "right-handed-y-up", "pieces": facts}
