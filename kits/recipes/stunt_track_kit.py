"""The stunt-track kit (kits/stunt-track-kit.md): road pieces that tile exactly, a racing car in five skins, gates and the
coast around them, on one shared atlas (stunt_track_atlas.py).

A track piece's shape comes from track_pieces.py alone: the drawn road, the surface a wheel stands on, the piece's joins and
its cells are all worked out from the same frames, and the run hands them on as observations.

Authored in glTF axes: metres, +Y up. A piece's way ahead is -Z and so is the car's front. All variation is a SHA-256 of
fixed keys.

``arguments`` name a ``family``: a track piece's id, or one of FAMILIES. One run builds every piece of its family at every level, each as one mesh object named ``<piece>/<level>``. The family ``atlas`` is a card that holds the
painted pages; every other family takes them back as the inputs ``colour``, ``normal`` and ``packed``.
"""

import math

import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

RECIPE = "stunt-track-kit-v1"
MATERIAL = "stunt-track"
LEVELS = 3
PAGES = ("colour", "normal", "packed")

# The car, as the simulation measures it.
WHEEL, WHEEL_WIDE, AXLE, TRACK = 0.34, 0.30, 1.32, 0.84
HUB = 74.0  # the height of a wind turbine's hub
GIRDER = 8.0  # metres between the ribs under a road
POST = 4.0  # metres between a rail's posts

C, A, T = {}, {}, {}


def use_common(namespace):
    C.update({name: namespace[name] for name in namespace["NAMES"]})


def use_atlas(namespace):
    A.update(namespace)


def use_pieces(namespace):
    T.update(namespace)
    T["all"] = {piece["id"]: piece for piece in namespace["pieces"]()}


def between(low, high, *keys):
    return low + (high - low) * C["rnd"](*keys)


def v(*p):
    return Vector(p[0] if len(p) == 1 else p)


UP = Vector((0, 1, 0))
AHEAD = Vector((0, 0, -1))
WHITE = (1.0, 1.0, 1.0)


class Part:
    """Collects faces: corners with a normal, atlas coordinates and a tint; occlusion is worked out at the end."""

    def __init__(self, level):
        self.level = level
        self.faces = []  # (points, normals, uvs, tints)

    def at(self, *values):
        """The value for this level."""
        return values[min(self.level, len(values) - 1)]

    # -- atlas --------------------------------------------------------------------------------------------------------

    def patch(self, name):
        x, y, edge = A["swatch"](name)
        return ((x + edge / 2) / A["EDGE"], 1 - (y + edge / 2) / A["EDGE"])

    def spot(self, rect, s, t):
        """The atlas coordinates of the share ``s`` across and ``t`` up of a cell, road or decal."""
        x, y, width, height = rect[:4]
        gutter, edge = A["GUTTER"], A["EDGE"]
        return ((x + gutter + s * (width - 2 * gutter)) / edge, 1 - (y + gutter + (1 - t) * (height - 2 * gutter)) / edge)

    def rect(self, name):
        for table in ("ROADS", "CELLS", "DECALS"):
            if name in A[table]:
                return A[table][name]
        return None

    def add(self, points, normals, uvs, tints=None):
        self.faces.append(([v(p) for p in points], [v(n) for n in normals], uvs, tints or [WHITE] * len(points)))

    def face(self, points, name, normals=None, tint=WHITE, turn=False):
        """A flat polygon, counter-clockwise from outside, in a paint or a repeating cell; a cell is cut at its repeats."""
        points = [v(p) for p in points]
        normal = Vector((0, 0, 0))
        for a, b in zip(points, points[1:] + points[:1]):
            normal += a.cross(b)
        if normal.length < 1e-9:
            return
        normal.normalize()
        normals = [v(n).normalized() for n in normals] if normals else [normal] * len(points)
        if name not in A["CELLS"] or self.level > 0:
            self.add(points, normals, [self.patch(name)] * len(points), [tint] * len(points))
            return
        metres = A["CELLS"][name][4]
        above = Vector((0, 0, -1)) if abs(normal.y) > 0.97 else UP
        y_axis = (above - normal * above.dot(normal)).normalized()
        x_axis = y_axis.cross(normal)
        if turn:
            x_axis, y_axis = y_axis, -x_axis
        corners = [(p.dot(x_axis) / metres, p.dot(y_axis) / metres, p, n) for p, n in zip(points, normals)]
        for column in range(math.floor(min(c[0] for c in corners) + 1e-6), math.ceil(max(c[0] for c in corners) - 1e-6)):
            strip = cut(cut(corners, 0, column, 1), 0, column + 1, -1)
            for row in range(math.floor(min(c[1] for c in corners) + 1e-6), math.ceil(max(c[1] for c in corners) - 1e-6)):
                tile = cut(cut(strip, 1, row, 1), 1, row + 1, -1)
                if len(tile) < 3:
                    continue
                uvs = [self.spot(A["CELLS"][name], min(max(s - column, 0), 1), min(max(t - row, 0), 1)) for s, t, _, _ in tile]
                self.add([c[2] for c in tile], [c[3].normalized() for c in tile], uvs, [tint] * len(tile))

    def picture(self, corners, name, span=(0.0, 1.0), tint=WHITE):
        """A decal on the quad ``corners``: bottom left, bottom right, top right, top left from outside."""
        points = [v(p) for p in corners]
        normal = (points[1] - points[0]).cross(points[3] - points[0]).normalized()
        a, b = span
        self.add(points, [normal] * 4, [self.spot(self.rect(name), s, t) for s, t in ((a, 0), (b, 0), (b, 1), (a, 1))], [tint] * 4)

    # -- solids -------------------------------------------------------------------------------------------------------

    def box(self, middle, size, name, turn=None, bevel=0.0, tint=WHITE):
        """A box, with its edges broken by ``bevel``; ``turn`` is a rotation about its middle."""
        middle, half = v(middle), v(size) / 2
        turn = turn or Matrix.Identity(3)
        bevel = 0.0 if self.level > 0 else min(bevel, 0.45 * min(size) * 1.0)
        spin = lambda p: middle + turn @ v(p)
        axes = ((0, 1, 2), (1, 2, 0), (2, 0, 1))
        for a, b, c in axes:
            for side in (-1, 1):
                corner = []
                for s, t in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                    p = [0.0, 0.0, 0.0]
                    p[a], p[b], p[c] = side * half[a], s * (half[b] - bevel), t * (half[c] - bevel)
                    corner.append(spin(p))
                self.face(corner if side > 0 else corner[::-1], name, tint=tint)
        if not bevel:
            return
        for a, b, c in axes:  # the twelve edges along a, then the corners
            for s in (-1, 1):
                for t in (-1, 1):
                    strip = []
                    for along, on_b in ((-1, True), (1, True), (1, False), (-1, False)):
                        p = [0.0, 0.0, 0.0]
                        p[a] = along * (half[a] - bevel)
                        p[b] = s * (half[b] - (0 if on_b else bevel))
                        p[c] = t * (half[c] - (bevel if on_b else 0))
                        strip.append(spin(p))
                    self.outward(strip, middle, name, tint)
        for sx in (-1, 1):
            for sy in (-1, 1):
                for sz in (-1, 1):
                    sign = (sx, sy, sz)
                    three = [spin([sign[k] * (half[k] - (0 if k == on else bevel)) for k in range(3)]) for on in range(3)]
                    self.outward(three, middle, name, tint)

    def outward(self, points, inside, name, tint=WHITE):
        """A flat polygon turned to look away from ``inside``."""
        points = [v(p) for p in points]
        normal = Vector((0, 0, 0))
        for a, b in zip(points, points[1:] + points[:1]):
            normal += a.cross(b)
        self.face(points if normal.dot(sum(points, Vector()) / len(points) - v(inside)) > 0 else points[::-1], name, tint=tint)

    def beam(self, a, b, wide, high, name, up=UP, caps=True, end=None):
        """A square bar from ``a`` to ``b``; ``end`` gives its width and height there."""
        a, b = v(a), v(b)
        along = (b - a).normalized()
        side = along.cross(v(up))
        side = side.normalized() if side.length > 1e-4 else Vector((1, 0, 0))
        above = side.cross(along)

        def ring(wide, high):
            s, t = side * wide / 2, above * high / 2
            return [-s - t, s - t, s + t, -s + t]

        first, last = ring(wide, high), ring(*(end or (wide, high)))
        for i in range(4):
            j = (i + 1) % 4
            self.face([a + first[j], a + first[i], b + last[i], b + last[j]], name)
        if caps:
            self.face([a + r for r in first], name)
            self.face([b + r for r in last][::-1], name)

    def lathe(self, a, b, profile, sides, name, first=False, last=False, up=None, phase=0.0):
        """Rings along ``a`` to ``b``: ``profile`` is (metres along, radius) or (metres along, radius, what it wears up to
        there). A paint or a cell; a cell goes round in whole repeats."""
        a, along = v(a), (v(b) - v(a)).normalized()
        side = along.cross(v(up) if up else (UP if abs(along.y) < 0.9 else Vector((1, 0, 0)))).normalized()
        above = side.cross(along)
        ways = [side * math.cos(phase + 2 * math.pi * i / sides) + above * math.sin(phase + 2 * math.pi * i / sides) for i in range(sides)]
        for ring, after in zip(profile, profile[1:]):
            (t0, r0), (t1, r1) = ring[:2], after[:2]
            slope, use = along * (r0 - r1), after[2] if len(after) > 2 else name
            for i in range(sides):
                j = (i + 1) % sides
                corners, normals = [], []
                for way, t, r in ((ways[i], t1, r1), (ways[j], t1, r1), (ways[j], t0, r0), (ways[i], t0, r0)):
                    corners.append(a + along * t + way * r)
                    normals.append(way * (t1 - t0) + slope)
                if r1 < 1e-6:
                    corners, normals = corners[1:], normals[1:]
                elif r0 < 1e-6:
                    corners, normals = corners[:3], normals[:3]
                self.face(corners, use, normals)
        for wanted, ring, turn in ((first, profile[0], True), (last, profile[-1], False)):
            if wanted and ring[1] > 1e-6:
                circle = [a + along * ring[0] + way * ring[1] for way in ways]
                self.face(circle if turn else circle[::-1], wanted if isinstance(wanted, str) else name)

    def tube(self, a, b, radius, sides, name, caps=False):
        self.lathe(a, b, [(0, radius), ((v(b) - v(a)).length, radius)], sides, name, first=caps, last=caps)

    def skin(self, grid, wear, closed=False, inside=None, tint=None, crease=None):
        """A smooth sheet over rows of points. ``wear(row, column)`` names a face's paint, or gives (cell, faces a repeat
        across, faces a repeat along); None leaves the face out. ``closed`` joins the last column to the first. The sheet
        looks to the side on which its columns run left to right and its rows run up; ``crease`` degrees keep an edge."""
        rows, columns = len(grid), len(grid[0])
        grid = [[v(p) for p in row] for row in grid]
        across = columns if closed else columns - 1
        flat = {}
        for r in range(rows - 1):
            for c in range(across):
                d = (c + 1) % columns
                a, b, e, f = grid[r][c], grid[r][d], grid[r + 1][d], grid[r + 1][c]
                normal = (e - a).cross(f - b)
                flat[r, c] = normal.normalized() if normal.length > 1e-12 else None
        limit = math.cos(math.radians(crease)) if crease else -2.0

        def normal(r, c, own):
            total = Vector((0, 0, 0))
            for dr in (-1, 0):
                for dc in (-1, 0):
                    key = (r + dr, (c + dc) % columns if closed else c + dc)
                    near = flat.get(key)
                    if near is not None and near.dot(own) >= limit:
                        total += near
            return total.normalized() if total.length > 1e-6 else own

        for (r, c), own in flat.items():
            if own is None:
                continue
            worn = wear(r, c) if callable(wear) else wear
            if worn is None:
                continue
            corners = [(r, c), (r, c + 1), (r + 1, c + 1), (r + 1, c)]
            points = [grid[i][j % columns] for i, j in corners]
            normals = [normal(i, j % columns if closed else j, own) for i, j in corners]
            if isinstance(worn, tuple):
                name, wide, long = worn[:3]
                uvs = []
                for i, j in ((0, 0), (0, 1), (1, 1), (1, 0)):
                    uvs.append(self.spot(self.rect(name), (c % wide + j) / wide, (r % long + i) / long))
            else:
                uvs = [self.patch(worn)] * 4
            tints = [tint(i, j % columns) if tint else WHITE for i, j in corners]
            kept = [k for k in range(4) if (points[k] - points[k - 1]).length > 1e-5]
            if len(kept) >= 3:
                self.add([points[k] for k in kept], [normals[k] for k in kept], [uvs[k] for k in kept], [tints[k] for k in kept])

    def loft(self, rings, wear, first=None, last=None, crease=None):
        """A closed body over rings of points, each running round clockwise seen from the first ring; its ends may be
        closed with a paint."""
        self.skin(rings, wear, closed=True, crease=crease)
        if first:
            self.face(rings[0][::-1], first)
        if last:
            self.face(rings[-1], last)

    # -- the mesh -----------------------------------------------------------------------------------------------------

    def occlusion(self, reach, ground):
        """How open each corner is to the sky, from fixed directions against the piece itself and the ground."""
        points, polygons = [], []
        for face, *_ in self.faces:
            polygons.append(tuple(range(len(points), len(points) + len(face))))
            points += face
        if ground is not None:
            first = len(points)
            points += [Vector((-300, ground, -300)), Vector((-300, ground, 300)), Vector((300, ground, 300)), Vector((300, ground, -300))]
            polygons.append((first, first + 1, first + 2, first + 3))
        tree = BVHTree.FromPolygons(points, polygons)
        count, golden = 24, math.pi * (3 - math.sqrt(5))
        known, open_to = {}, []
        for face, normals, *_ in self.faces:
            middle = sum(face, Vector()) / len(face)
            corners = []
            for point, normal in zip(face, normals):
                key = tuple(round(value, 3) for value in (*point, *normal))
                if key not in known:
                    inward = middle - point
                    start = point + normal * 0.012 * reach + inward * min(0.3, 0.04 * reach / max(inward.length, 1e-6))
                    side = normal.orthogonal().normalized()
                    other = normal.cross(side)
                    lit = 0.0
                    for i in range(count):
                        height = math.sqrt((i + 0.5) / count)
                        flat, yaw = math.sqrt(1 - height * height), golden * i
                        way = normal * height + (side * math.cos(yaw) + other * math.sin(yaw)) * flat
                        _, _, _, hit = tree.ray_cast(start, way, reach)
                        lit += 1.0 if hit is None else 0.85 * min(1.0, hit / reach)
                    known[key] = lit / count
                corners.append(known[key])
            open_to.append(corners)
        return open_to

    def mesh(self, name, material, collection, reach=0.0, ground=None):
        """One mesh object; corners that agree in everything share a vertex. ``reach`` 0 leaves occlusion out, which every
        road does: at a join both pieces have to be lit alike."""
        shade = self.occlusion(reach, ground) if reach else [[1.0] * len(face[0]) for face in self.faces]
        known, points, polygons, normals, uvs, colours = {}, [], [], [], [], []
        for (face, around, places, tints), light in zip(self.faces, shade):
            polygon = []
            for point, normal, uv, tint, value in zip(face, around, places, tints, light):
                shaded = tuple(round((0.35 + 0.65 * value) * channel, 3) for channel in tint)
                key = (*(round(x, 4) for x in point), *(round(x, 3) for x in normal), *(round(x, 5) for x in uv), *shaded)
                if key not in known or known[key] in polygon:
                    known[key] = len(points)
                    points.append(C["to_blender"](point))
                polygon.append(known[key])
                normals.append(C["to_blender"](normal))
                uvs.append(uv)
                colours.append((*shaded, 1.0))
            polygons.append(tuple(polygon))
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(points, [], polygons)
        mesh.materials.append(material)
        layer = mesh.uv_layers.new(name="UVMap")
        layer.data.foreach_set("uv", np.array(uvs, np.float32).ravel())
        colour = mesh.color_attributes.new("Color", "BYTE_COLOR", "CORNER")
        colour.data.foreach_set("color", np.array(colours, np.float32).ravel())
        mesh.color_attributes.active_color = colour
        mesh.normals_split_custom_set([tuple(n) for n in normals])
        mesh.validate()
        obj = bpy.data.objects.new(name, mesh)
        collection.objects.link(obj)
        return obj


def cut(corners, axis, at, side):
    """A polygon of (s, t, point, normal) corners, cut where its ``axis`` coordinate passes ``at``; ``side`` 1 keeps what is
    beyond."""
    kept = []
    for i, corner in enumerate(corners):
        last = corners[i - 1]
        here, there = side * (corner[axis] - at), side * (last[axis] - at)
        if (here > 1e-7 and there < -1e-7) or (here < -1e-7 and there > 1e-7):
            t = there / (there - here)
            kept.append(tuple(a + (b - a) * t if k < 2 else a.lerp(b, t) for k, (a, b) in enumerate(zip(last, corner))))
        if here >= -1e-7:
            kept.append(corner)
    return kept


# -- the track ----------------------------------------------------------------------------------------------------------


class Way:
    """A piece's road: its frames and, between them, a road just as wide."""

    def __init__(self, piece):
        self.piece = piece
        self.rows = piece["frames"]
        self.length = self.rows[-1][0]

    def at(self, s):
        """The road ``s`` metres on: its middle, ahead, up, to the right, and half its width."""
        rows = self.rows
        low, high = 0, len(rows) - 1
        while high - low > 1:
            middle = (low + high) // 2
            low, high = (middle, high) if rows[middle][0] <= s else (low, middle)
        a, b = rows[low], rows[high]
        t = min(1.0, max(0.0, (s - a[0]) / (b[0] - a[0])))
        row = [x + (y - x) * t for x, y in zip(a, b)]
        place, ahead, up = v(row[1:4]), v(row[4:7]).normalized(), v(row[7:10])
        up = (up - ahead * up.dot(ahead)).normalized()
        return place, ahead, up, ahead.cross(up), row[10]

    def stations(self, level, cuts):
        """The stretches of road as rows of metres: every frame, every second or every fourth by the level, and ``cuts``."""
        step, made = 2**level, []
        for start, stop in self.piece["deck"]:
            start, stop = start * self.length, stop * self.length
            inner = {round(row[0], 5) for i, row in enumerate(self.rows) if i % step == 0}
            inner |= {round(c, 5) for c in cuts}
            row = [start]
            for s in sorted(inner):
                if start + 0.02 < s < stop - 0.02 and s - row[-1] > 0.02:
                    row.append(s)
            made.append(row + [stop])
        return made

    def corner(self, s, share, aside, above):
        place, _, up, right, half = self.at(s)
        return place + right * (share * half + aside) + up * above


def repeats(length, metres):
    return max(1, round(length / metres))


def strip(p, way, line, a, b, name, metres, span, v_span=None, tint=WHITE):
    """The sheet from corner ``a`` to ``b`` (share of the half width, metres beside that, metres above) along the metres in
    ``line``. It is seen from the side on which a to b runs to the left, looking ahead. ``name`` is a paint, or shows
    ``span`` of itself across and repeats about every ``metres``."""
    rect = p.rect(name)
    count = repeats(way.length, metres) if rect else 1
    for s0, s1 in zip(line, line[1:]):
        points, normals, uvs = [], [], []
        for s, corner in ((s0, a), (s1, a), (s1, b), (s0, b)):
            points.append(way.corner(s, *corner))
            _, ahead, *_ = way.at(s)
            normals.append(ahead.cross(way.corner(s, *b) - way.corner(s, *a)).normalized())
            if rect:
                turn = math.floor((s0 + s1) / 2 / way.length * count)
                along = min(max(s / way.length * count - turn, 0.0), 1.0)
                across = span[0] if corner is a else span[1]
                uvs.append(p.spot(rect, *((across, along) if not v_span else (along, across))))
            else:
                uvs.append(p.patch(name))
        flat = (points[2] - points[0]).cross(points[3] - points[1])
        if flat.dot(normals[0]) < 0:
            raise ValueError(f"{way.piece['id']}: a strip faces the wrong way")
        p.add(points, normals, uvs, [tint] * 4)


def cuts(way, metres):
    count = repeats(way.length, metres)
    return [way.length * i / count for i in range(count + 1)]


def deck(surface):
    def build(p, piece):
        way = Way(piece)
        for line in way.stations(p.level, cuts(way, A["ROAD_REPEAT"])):
            strip(p, way, line, (1, 0, 0), (-1, 0, 0), surface, A["ROAD_REPEAT"], (1.0, 0.0))
    return build


# The girder under a road, from its right edge round to the left: share, beside, above.
HULL = [(1.0, 0.0, 0.0), (1.0, 0.0, -0.42), (0.93, 0.0, -0.50), (0.46, 0.0, -1.22), (0.30, 0.0, -1.34)]
HULL = HULL + [(-share, -beside, above) for share, beside, above in reversed(HULL)]


def girder(p, piece):
    way = Way(piece)
    for line in way.stations(p.level, cuts(way, GIRDER) if p.level < 2 else []):
        if p.level < 2:
            for i, (b, a) in enumerate(zip(HULL, HULL[1:])):
                edge = i in (0, len(HULL) - 2)
                shade = {0: 1.0, 1: 0.8, 2: 0.72, 3: 0.62, 4: 0.55}[min(i, len(HULL) - 2 - i)]
                tint = (shade,) * 3
                if edge:
                    strip(p, way, line, a, b, "grey", 1, (0, 1), tint=tint)
                else:
                    wide = abs(a[0] - b[0]) * way.piece["frames"][0][10] / A["CELLS"]["concrete"][4]
                    strip(p, way, line, a, b, "concrete", GIRDER, (0.5 - wide / 2, 0.5 + wide / 2), tint=tint)
        else:
            low = [(1.0, 0.0, 0.0), (0.93, 0.0, -0.50), (0.38, 0.0, -1.28), (-0.38, 0.0, -1.28), (-0.93, 0.0, -0.50), (-1.0, 0.0, 0.0)]
            for b, a in zip(low, low[1:]):
                strip(p, way, line, a, b, "grey", 1, (0, 1), tint=(0.72,) * 3)
        # Closed at both ends: a piece may be the last before nothing.
        ring = HULL if p.level < 2 else [HULL[i] for i in (0, 2, 4, 5, 7, 9)]
        for s, out in ((line[0], -1), (line[-1], 1)):
            place, ahead, *_ = way.at(s)
            p.outward([way.corner(s, *c) for c in ring], place - ahead * out, "slate")
        if p.level == 0:
            count = repeats(way.length, GIRDER)
            for i in range(count):
                s = way.length * (i + 0.5) / count
                if line[0] + 0.4 < s < line[-1] - 0.4:
                    rib(p, way, s)
    for block in piece["blocks"]:
        barrier(p, block)


def rib(p, way, s):
    """A plate across the girder: it breaks the long underside and shows the speed of what goes by overhead."""
    ring = [(0.985, 0.0, -0.44), (0.50, 0.0, -1.42), (-0.50, 0.0, -1.42), (-0.985, 0.0, -0.44)]
    near, far = [[way.corner(s + side, *c) for c in ring] for side in (-0.16, 0.16)]
    middle = way.corner(s, 0, 0, -0.9)
    for face in (near, far):
        p.outward(face, middle, "grey", (0.8,) * 3)
    for i in range(len(ring) - 1):
        p.outward([near[i], near[i + 1], far[i + 1], far[i]], middle, "grey", (0.7,) * 3)


def barrier(p, block):
    """A solid block on the road, striped to be seen in time."""
    (x, y, z), (wide, high, deep) = block["centre"], block["size"]
    p.box((x, y, z), (wide, high, deep), "slate", bevel=0.08)
    if p.level > 1:
        return
    span = max(1, round(wide / 4))
    for side in (-1, 1):
        for i in range(span):
            a, b = [x + side * (-wide / 2 + 0.14 + (wide - 0.28) * k / span) for k in (i, i + 1)]
            at = z + side * (deep / 2 + 0.012)
            low, top = y - high / 2 + 0.16, y + high / 2 - 0.14
            p.picture([(a, low, at), (b, low, at), (b, top, at), (a, top, at)], "stripes")
        for end in (-1, 1):
            if side > 0:
                at = x + end * (wide / 2 + 0.012)
                a, b = z + end * (deep / 2 - 0.12), z - end * (deep / 2 - 0.12)
                p.picture([(at, y - high / 2 + 0.16, a), (at, y - high / 2 + 0.16, b), (at, y + high / 2 - 0.14, b), (at, y + high / 2 - 0.14, a)], "stripes", span=(0.0, 0.35))


def rail(p, piece):
    """Panels on both edges, on posts outside them. Their inner face is where a car touches them."""
    way, high = Way(piece), T["RAIL"]
    for line in way.stations(p.level, cuts(way, POST) if p.level < 2 else []):
        for side in (1, -1):
            def sheet(a, b, name, span=(0.0, 1.0), tint=WHITE):
                a, b = [(side, side * beside, above) for beside, above in (a, b)]
                if side < 0:
                    a, b, span = b, a, span[::-1]
                strip(p, way, line, a, b, name, POST, span, v_span=True, tint=tint)
            sheet((0.02, high - 0.06), (0.02, 0.0), "stripes" if p.level < 2 else "far-stripes", (1.0, 0.0))
            if p.level < 1:
                sheet((0.14, high), (0.02, high - 0.06), "white")
            sheet((0.14, -0.30), (0.14, high if p.level < 1 else high - 0.06), "slate")
            if p.level == 1:
                sheet((0.14, high - 0.06), (0.02, high - 0.06), "white")
            if p.level == 2:
                continue
            for s, out in ((line[0], -1), (line[-1], 1)):
                ring = [(side, side * beside, above) for beside, above in ((0.02, 0.0), (0.14, -0.30), (0.14, high - 0.03), (0.02, high - 0.06))]
                place, ahead, *_ = way.at(s)
                p.outward([way.corner(s, *c) for c in ring], way.corner(s, side, 0, 0.4) - ahead * out, "slate")
        if p.level == 0:
            count = repeats(way.length, POST)
            for i in range(count):
                s = way.length * (i + 0.5) / count
                if not line[0] + 0.2 < s < line[-1] - 0.2:
                    continue
                for side in (1, -1):
                    post(p, way, s, side, high)


def post(p, way, s, side, high):
    """What is seen of a post: its outer face and its two sides."""
    ring = [(0.14, -0.38), (0.34, -0.34), (0.20, high), (0.14, high)]
    near, far = [[way.corner(s + d, side, side * beside, above) for beside, above in ring] for d in (-0.09, 0.09)]
    middle = way.corner(s, side, side * 0.15, 0.2)
    p.outward(near, middle, "grey")
    p.outward(far, middle, "grey")
    p.outward([near[1], near[2], far[2], far[1]], middle, "grey")


def boost_light(p, piece):
    """Chevrons that shine on a pad, just above its road."""
    way = Way(piece)
    for pad in piece["pads"]:
        start, stop, half = pad["from"], pad["to"], pad["half"]
        count = round((stop - start) / 2.0)
        step = (stop - start) / count
        wide = way.at(0)[4]
        at = lambda s, x: way.corner(s, 0, x, 0.025)
        for i in range(count):
            s = start + step * i
            for side in (-1, 1):
                p.outward([at(s, side * half), at(s + 0.9, side * half), at(s + 1.9, 0), at(s + 1.0, 0)], at(s, 0) - UP, "light-teal")
        for side in (-1, 1):
            p.outward([at(start - 0.4, side * (half + 0.15)), at(stop + 0.4, side * (half + 0.15)), at(stop + 0.4, side * (half + 0.33)), at(start - 0.4, side * (half + 0.33))], at(start, 0) - UP, "light-teal")
        assert half < wide


def boost_plate(p, piece):
    """The dark plate under a pad's chevrons."""
    way = Way(piece)
    for pad in piece["pads"]:
        half = pad["half"] + 0.6
        at = lambda s, x: way.corner(s, 0, x, 0.012)
        p.outward([at(pad["from"] - 0.8, -half), at(pad["from"] - 0.8, half), at(pad["to"] + 0.8, half), at(pad["to"] + 0.8, -half)], at(pad["from"], 0) - UP, "slate")


# -- gates --------------------------------------------------------------------------------------------------------------


def hoop_path(half, top, round_by, steps, foot=-1.1):
    """From the left foot up, across and down to the right one: (place, outward) in the plane of the gate."""
    points = [(Vector((-half, foot, 0)), Vector((-1, 0, 0)))]
    for side in (-1, 1):
        middle = Vector((side * (half - round_by), top - round_by, 0))
        turn = [math.pi - math.pi / 2 * i / steps if side < 0 else math.pi / 2 - math.pi / 2 * i / steps for i in range(steps + 1)]
        points += [(middle + Vector((math.cos(a), math.sin(a), 0)) * round_by, Vector((math.cos(a), math.sin(a), 0))) for a in turn]
    return points + [(Vector((half, foot, 0)), Vector((1, 0, 0)))]


def hoop(p, half, top, thick, deep, name, trim=None):
    """A gate's frame: one band of ``thick`` by ``deep`` bent over the road, wider at its feet, with broken edges."""
    path = hoop_path(half, top, 1.8, p.at(6, 3, 2))
    edge = 0.1
    rings = []
    for i, (place, out) in enumerate(path):
        wide = deep * (1.35 if i in (0, len(path) - 1) else 1.0)
        section = [(0, wide / 2 - edge), (edge, wide / 2), (thick - edge, wide / 2), (thick, wide / 2 - edge),
                   (thick, -wide / 2 + edge), (thick - edge, -wide / 2), (edge, -wide / 2), (0, -wide / 2 + edge)]
        rings.append([place + out * r + Vector((0, 0, z)) for r, z in section])
    wear = lambda r, c: (trim if trim and c in (3,) else name)
    p.loft([ring[::-1] for ring in rings], lambda r, c: name if c != 3 or not trim else trim, name, name, crease=30)
    for side in (-1, 1):  # feet that hold on to the road's edge
        p.box((side * (half + thick / 2), -0.5, 0), (thick + 0.3, 0.7, deep * 1.5), "grey", bevel=0.08)
        if p.level < 1:
            p.beam((side * (half + thick * 0.7), 3.0, deep * 0.3), (side * (half + thick * 0.7), -0.7, deep * 1.9), 0.16, 0.16, "grey")
            p.beam((side * (half + thick * 0.7), 3.0, -deep * 0.3), (side * (half + thick * 0.7), -0.7, -deep * 1.9), 0.16, 0.16, "grey")


def hoop_light(p, half, top, z, wide=0.14, foot=0.5, gap=0.0):
    """A strip along the inside of a gate's band."""
    path = hoop_path(half - 0.02, top - 0.02, 1.8, p.at(6, 3, 2), foot)
    for (a, out_a), (b, out_b) in zip(path, path[1:]):
        if gap and abs(a.x) < gap and abs(b.x) < gap:
            continue
        for at in (z if isinstance(z, tuple) else (z,)):
            side = Vector((0, 0, wide / 2))
            middle = Vector((0, 0, at))
            p.outward([a + middle - side, a + middle + side, b + middle + side, b + middle - side], (a + b) / 2 + (out_a + out_b), "light")


GATE_HALF, GATE_TOP = 7.55, 7.35  # inside, clear of the road's edge and of GATE


def gate_check(p):
    hoop(p, GATE_HALF, GATE_TOP, 0.55, 0.9, "ink", "trim")
    if p.level < 2:
        for face in (-1, 1):
            p.box((0, GATE_TOP + 0.28, face * 0.5), (3.4, 0.36, 0.1), "trim", bevel=0.03)


def gate_check_light(p):
    hoop_light(p, GATE_HALF, GATE_TOP, 0.0, 0.34)
    for face in (-1, 1):  # and a line on both faces, to be seen from afar
        for (a, out_a), (b, out_b) in zip(*(lambda path: (path, path[1:]))(hoop_path(GATE_HALF, GATE_TOP, 1.8, p.at(6, 3, 2), 0.5))):
            z = Vector((0, 0, face * 0.462))
            p.outward([a + out_a * 0.2 + z, a + out_a * 0.34 + z, b + out_b * 0.34 + z, b + out_b * 0.2 + z], (a + b) / 2, "light")


def board(p, low, high, half, z, name, count):
    """A board on both faces of a gate, showing ``name`` ``count`` times across."""
    p.box((0, (low + high) / 2, 0), (2 * half + 0.24, high - low + 0.24, 2 * z), "ink", bevel=0.06)
    for face in (-1, 1):
        for i in range(count):
            a, b = [face * (-half + 2 * half * k / count) for k in (i, i + 1)]
            at = face * (z + 0.015)
            p.picture([(a, low, at), (b, low, at), (b, high, at), (a, high, at)], name)


def gate_finish(p):
    hoop(p, GATE_HALF, GATE_TOP, 0.75, 1.2, "white", "ink")
    board(p, GATE_TOP - 0.35, GATE_TOP + 1.35, 5.6, 0.72, "chequer", p.at(3, 3, 3))
    if p.level < 1:
        for side in (-1, 1):  # flags at the shoulders
            mast = side * (GATE_HALF + 0.4)
            p.tube((mast, GATE_TOP - 0.6, 0), (mast, GATE_TOP + 3.4, 0), 0.05, 6, "steel")
            wave = [[(mast + 0.08 + 1.5 * k / 6, GATE_TOP + 2.3 + h - 0.05 * k, 0.10 * math.sin(k * 1.1)) for k in range(7)] for h in (0.0, 1.0)]
            p.skin(wave, "trim" if side < 0 else "tide")
            p.skin([row[::-1] for row in wave], "trim" if side < 0 else "tide")


def gate_finish_light(p):
    hoop_light(p, GATE_HALF, GATE_TOP, (-0.42, 0.42), 0.12, gap=6.0)


def gate_start(p):
    hoop(p, GATE_HALF, GATE_TOP, 0.75, 1.2, "ink", "white")
    for face in (-1, 1):
        for i in range(3):
            a, b = [face * (-5.4 + 10.8 * k / 3) for k in (i, i + 1)]
            p.picture([(a, GATE_TOP + 0.02, face * 0.63), (b, GATE_TOP + 0.02, face * 0.63), (b, GATE_TOP + 0.7, face * 0.63), (a, GATE_TOP + 0.7, face * 0.63)], "stripes")
    p.box((0, GATE_TOP - 0.42, 0.0), (4.6, 0.7, 0.5), "black", bevel=0.05)
    if p.level < 1:
        for i in range(5):
            x = (i - 2) * 0.86
            p.lathe((x, GATE_TOP - 0.42, 0.24), (x, GATE_TOP - 0.42, 0.5), [(0, 0.33), (0.24, 0.33), (0.24, 0.29), (0.02, 0.27)], 12, "slate")


def gate_start_light(p):
    hoop_light(p, GATE_HALF, GATE_TOP, (-0.42, 0.42), 0.12, gap=3.0)
    for i in range(5):  # the lamps a driver waits for
        x, sides = (i - 2) * 0.86, p.at(12, 8, 6)
        ring = [(x + 0.26 * math.cos(2 * math.pi * k / sides), GATE_TOP - 0.42 + 0.26 * math.sin(2 * math.pi * k / sides), 0.30) for k in range(sides)]
        p.outward(ring, (x, GATE_TOP - 0.42, 0), "light")


# -- what a road stands on ----------------------------------------------------------------------------------------------


def pylon_shaft(p):
    """Four metres of column; it may be stretched along its height, so it has no pattern across."""
    p.lathe((0, 0, 0), (0, 4, 0), [(0, 0.85), (4, 0.85)], p.at(14, 8, 5), "grey")


def pylon_head(p):
    """Two arms from the column to the girder: its top is the road's surface, its foot 4 m below."""
    for side in (-1, 1):
        p.beam((side * 0.1, -4.0, 0), (side * 3.0, -1.30, 0), 1.0, 1.1, "grey", up=(0, 0, 1), end=(0.7, 0.8))
    p.lathe((0, -4.2, 0), (0, -3.2, 0), [(0, 0.85), (0.2, 1.05), (0.8, 1.05), (1.0, 0.7)], p.at(14, 8, 5), "slate", last=True)


def pylon_foot(p):
    """Where a column meets the sea, y = 0: a collar with fenders, stained by the tide."""
    sides = p.at(14, 8, 6)
    p.lathe((0, -3, 0), (0, 2, 0), [(0, 1.9, "tidal"), (3.4, 1.9, "tidal"), (4.2, 1.8, "grey"), (4.6, 1.5, "grey")], sides, "grey", last=True)
    if p.level < 1:
        for i in range(6):
            a = 2 * math.pi * i / 6
            p.lathe((2.02 * math.cos(a), -1.2, 2.02 * math.sin(a)), (2.02 * math.cos(a), 1.3, 2.02 * math.sin(a)), [(0, 0.2), (2.5, 0.2)], 6, "black", last=True)


# -- the car ------------------------------------------------------------------------------------------------------------

# A skin: the body's paint, the second one, the accent, and how the second is laid out.
SKINS = {
    "signal": ("signal", "ink", "white", "spine"),
    "tide": ("tide", "chalk", "trim", "flank"),
    "gorse": ("gorse", "ink", "black", "nose"),
    "kelp": ("kelp", "moss", "white", "spine"),
    "chalk": ("chalk", "plum", "signal", "split"),
}


def section(wide, low, top, crown, count, bulge=0.36):
    """Half a body's outline and its mirror, round from the middle of the top: ``crown`` is the share of the width that the
    top is flat over."""
    half = count // 2
    ring = []
    waist = low + (top - low) * bulge
    for i in range(half + 1):
        t = i / half
        if t < 0.5:  # from the top's middle round to the waist
            a = t / 0.5 * math.pi / 2
            x = wide * (crown * min(1.0, t / 0.25) + (1 - crown) * math.sin(a) ** 1.15)
            y = waist + (top - waist) * math.cos(a) ** 0.72
        else:
            a = (t - 0.5) / 0.5 * math.pi / 2
            x = wide * (0.80 + 0.20 * math.cos(a)) if t < 1 else 0.0
            y = waist - (waist - low) * math.sin(a) ** 0.6
            if t > 0.9:
                x = wide * 0.45 if t < 1 else 0.0
        ring.append((x, y))
    left = [(-x, y) for x, y in ring[1:-1]][::-1]
    return ring + left


def body(p, stations, wear, count, first=None, last=None, shift=0.0, crease=48):
    """A loft over (z, half width, low, top, crown) from the nose to the tail, with stations between them eased in."""
    dense = []
    fine = p.at(3, 1, 1)
    keys = stations if p.level < 2 else stations[::2] + ([stations[-1]] if len(stations) % 2 == 0 else [])
    for i in range(len(keys) - 1):
        before, a, b, after = keys[max(0, i - 1)], keys[i], keys[i + 1], keys[min(len(keys) - 1, i + 2)]
        for k in range(fine):
            t = k / fine
            dense.append([0.5 * (2 * y + (z - x) * t + (2 * x - 5 * y + 4 * z - w) * t * t + (3 * y - x - 3 * z + w) * t**3) for x, y, z, w in zip(before, a, b, after)])
    dense.append(list(keys[-1]))
    rings = [[(shift + x, y, z) for x, y in section(wide, low, top, min(0.95, max(0.0, crown)), count)] for z, wide, low, top, crown in dense]
    p.loft(rings, lambda r, c: wear(dense[r][0], (c + 0.5) / count), first, last, crease=crease)


def fender(p, side, axle, front, paint, second):
    """A blade over a wheel, from low before it to low behind it, thicker outside."""
    steps, sweep = p.at(12, 6, 4), (0.02, 0.92) if front else (0.10, 1.02)
    rings = []
    for i in range(steps + 1):
        t = i / steps
        a = math.pi * (sweep[0] + (sweep[1] - sweep[0]) * t)
        reach = WHEEL + 0.105 + (0.05 if front else 0.075) * math.sin(a) + (0.0 if front else 0.10 * t**3)
        y, z = WHEEL + reach * math.sin(a), axle - reach * 1.04 * math.cos(a)
        out = Vector((0, math.sin(a), -math.cos(a)))
        wide = 0.185 - 0.05 * abs(2 * t - 1) ** 3
        thick = 0.02 + 0.045 * math.sin(math.pi * min(1.0, max(0.0, t))) + 0.01
        middle = Vector((side * (TRACK + 0.005), y, z))
        ring = []
        for x, h in ((-1.0, 0.0), (-0.86, 0.8), (-0.4, 1.12), (0.4, 1.12), (0.86, 0.8), (1.0, 0.0), (1.0, -0.9), (0.9, -1.0), (0.84, -0.1), (-0.9, -0.1)):
            ring.append(middle + Vector((side * x * wide, 0, 0)) + out * h * thick)
        rings.append(ring if side < 0 else ring[::-1])

    def wear(r, c):
        c = c if side < 0 else 8 - c
        return second if c in (5, 6) else "black" if c in (7, 8) else paint

    p.loft(rings, wear, "black", paint, crease=40)


def wing(p, x0, x1, chord, paint, under, steps):
    """A plane across the car: ``chord`` gives its section as (y, z) points round."""
    rows = [[(x0 + (x1 - x0) * i / steps, y, z) for y, z in chord(abs(2 * i / steps - 1))] for i in range(steps + 1)]
    p.loft([row[::-1] for row in rows], lambda r, c: paint if c < len(rows[0]) // 2 else under, paint, paint, crease=50)


def car_body(skin):
    paint, second, accent, layout = SKINS[skin]
    number = list(SKINS).index(skin) + 1

    def tub(z, turn):
        """The paint at a place along the car and a share of the way round from its top's middle."""
        off = min(turn, 1 - turn)
        if off > 0.41:
            return "carbon-flat"
        if layout == "spine" and off < 0.075:
            return second
        if layout == "nose" and z < -1.25 - 0.35 * off:
            return second
        if layout == "flank" and off > 0.20:
            return second
        if layout == "split" and turn < 0.5:
            return second
        return paint

    def worn(function):
        return lambda z, turn: "black" if function(z, turn) == "carbon-flat" else function(z, turn)

    def build(p):
        count = p.at(24, 12, 8)
        body(p, [
            (-2.14, 0.20, 0.235, 0.315, 0.5), (-2.02, 0.29, 0.205, 0.365, 0.5), (-1.70, 0.36, 0.175, 0.45, 0.45), (-1.32, 0.41, 0.165, 0.545, 0.4),
            (-0.95, 0.47, 0.16, 0.625, 0.4), (-0.45, 0.545, 0.16, 0.675, 0.45), (0.10, 0.575, 0.16, 0.69, 0.45), (0.70, 0.54, 0.165, 0.70, 0.35),
            (1.20, 0.45, 0.19, 0.68, 0.3), (1.62, 0.37, 0.24, 0.62, 0.3), (1.95, 0.30, 0.31, 0.555, 0.35),
        ], worn(tub), count, "black", "black")
        # The canopy: glass before, a paint cap behind it that runs into the tail.
        glass = lambda z, turn: None if 0.36 < turn < 0.64 else ("glass" if z < 0.42 else paint if min(turn, 1 - turn) > 0.07 else accent)
        body(p, [(-0.80, 0.17, 0.52, 0.615, 0.2), (-0.62, 0.27, 0.52, 0.70, 0.2), (-0.25, 0.345, 0.54, 0.865, 0.25), (0.10, 0.355, 0.55, 0.945, 0.25), (0.45, 0.32, 0.55, 0.955, 0.2),
                 (0.90, 0.23, 0.55, 0.885, 0.15), (1.40, 0.13, 0.52, 0.775, 0.1), (1.80, 0.055, 0.48, 0.67, 0.1)], glass, p.at(16, 10, 8))
        for side in (-1, 1):
            # A pod with its mouth beside the canopy.
            flank = lambda z, turn: "black" if 0.36 < turn < 0.64 else (second if layout in ("flank", "spine") and z > 0.15 else paint)
            body(p, [(-0.62, 0.17, 0.19, 0.50, 0.6), (-0.50, 0.20, 0.17, 0.545, 0.55), (0.0, 0.235, 0.16, 0.555, 0.5), (0.50, 0.215, 0.165, 0.52, 0.4), (0.92, 0.13, 0.19, 0.40, 0.3)],
                 flank, p.at(16, 10, 6), "black", "black", shift=side * 0.66)
            fender(p, side, -AXLE, True, paint, accent)
            fender(p, side, AXLE, False, paint, accent)
            if p.level < 2:
                # A keel between the axles, and struts that carry the front plate.
                p.box((side * 0.885, 0.165, 0.08), (0.07, 0.05, 1.50), accent, bevel=0.015)
                # The planes' ends.
                fin(p, side * 0.86, [(0.70, 1.72), (0.66, 2.16), (1.13, 2.20), (1.16, 1.90), (1.03, 1.76)], 0.028, second, number if p.level < 1 else None, side)
                fin(p, side * 0.93, [(0.13, -2.20), (0.13, -1.72), (0.21, -1.72), (0.27, -2.02), (0.24, -2.20)], 0.024, accent, None, side)
            if p.level < 1:
                for y, reach in ((0.27, -0.16), (0.27, 0.16), (0.42, -0.13), (0.42, 0.13)):  # wishbones
                    for axle in (-AXLE, AXLE):
                        p.tube((side * 0.36, y, axle + reach), (side * 0.72, y * 0.55 + 0.15, axle), 0.014, 5, "titanium")
                p.tube((side * 0.34, 0.50, 1.10), (side * 0.70, 0.33, AXLE), 0.022, 6, "trim")
                # Mirrors on stalks.
                p.beam((side * 0.38, 0.70, -0.30), (side * 0.56, 0.80, -0.36), 0.02, 0.03, "black")
                p.box((side * 0.62, 0.815, -0.36), (0.15, 0.075, 0.09), paint, bevel=0.02)
                p.picture([(side * 0.62 - 0.065, 0.785, -0.313), (side * 0.62 + 0.065, 0.785, -0.313), (side * 0.62 + 0.065, 0.845, -0.313), (side * 0.62 - 0.065, 0.845, -0.313)], "grille")
                # Swan necks from the tail to the plane.
                neck = [(0.58, 1.50), (0.80, 1.60), (1.04, 1.76), (1.10, 1.90), (1.075, 1.92), (1.00, 1.82), (0.78, 1.72), (0.56, 1.68)]
                fin(p, side * 0.24, neck, 0.026, "black", None, side)
                # Pipes.
                p.lathe((side * 0.11, 0.43, 1.78), (side * 0.11, 0.45, 2.04), [(0, 0.05), (0.26, 0.055), (0.26, 0.042), (0.08, 0.038, "black")], 10, "titanium", last="black")
        # The front plate, the floor and the rear plane.
        if p.level < 2:
            outline = [(0.0, -2.26), (0.45, -2.25), (0.80, -2.18), (0.94, -2.06), (0.94, -1.80), (0.40, -1.72)]
            plate(p, outline, 0.13, 0.155, "carbon", accent)
            plate(p, [(0.0, -1.8), (0.40, -1.72), (0.62, -0.9), (0.90, -0.66), (0.90, 0.80), (0.62, 0.98), (0.60, 1.60), (0.56, 2.02), (0.0, 2.02)], 0.135, 0.165, "carbon", "black")
        chord = lambda t: [(1.030 + 0.02 * t, 1.80), (1.072, 1.88), (1.085, 1.98), (1.092, 2.12), (1.082, 2.125), (1.060, 1.98), (1.040, 1.86), (1.015 + 0.02 * t, 1.80)]
        wing(p, -0.85, 0.85, chord, second if layout != "flank" else accent, "black", p.at(8, 4, 1))
        if p.level < 1:
            wing(p, -0.85, 0.85, lambda t: [(1.108, 2.10), (1.150, 2.17), (1.160, 2.20), (1.140, 2.19), (1.100, 2.12)], accent, "black", 2)
            for x in (-0.42, -0.21, 0.0, 0.21, 0.42):  # the diffuser's fins
                fin(p, x, [(0.15, 1.45), (0.15, 2.02), (0.33, 2.06), (0.25, 1.60)], 0.014, "black", None, 1)
            p.picture([(-0.27, 0.35, 1.965), (0.27, 0.35, 1.965), (0.27, 0.50, 1.965), (-0.27, 0.50, 1.965)], "grille")
        return {"skin": skin, "number": number}
    return build


def plate(p, outline, low, high, name, edge):
    """A flat plate, mirrored: ``outline`` is (x, z) from the middle before round to the middle behind."""
    whole = outline + [(-x, z) for x, z in outline[::-1] if x > 0]
    n = len(outline)
    for a, b in zip(outline, outline[1:]):  # in strips, for they are not convex
        for y, turn in ((high, 1), (low, -1)):
            quad = [(-a[0], y, a[1]), (a[0], y, a[1]), (b[0], y, b[1]), (-b[0], y, b[1])]
            quad = [q for i, q in enumerate(quad) if q != quad[i - 1]]
            p.outward(quad, (0, y - turn, (a[1] + b[1]) / 2), name)
    for i in range(len(whole)):
        (x0, z0), (x1, z1) = whole[i], whole[(i + 1) % len(whole)]
        if abs(x0) + abs(x1) < 1e-6:
            continue
        out = Vector((z1 - z0, 0, x0 - x1))
        middle = Vector(((x0 + x1) / 2, (low + high) / 2, (z0 + z1) / 2))
        sideways = middle - Vector((0, 0, 0.0))
        inside = middle - out if out.dot(Vector((sideways.x, 0, middle.z - sum(z for _, z in whole) / len(whole)))) > 0 else middle + out
        p.outward([(x0, low, z0), (x1, low, z1), (x1, high, z1), (x0, high, z0)], inside, edge)
    assert n > 2


def fin(p, x, outline, thick, name, number, side):
    """An upright plate at ``x``: ``outline`` is (y, z), convex or nearly."""
    middle = Vector((x, sum(y for y, _ in outline) / len(outline), sum(z for _, z in outline) / len(outline)))
    for s in (-1, 1):
        at = x + s * thick / 2
        ring = [(at, y, z) for y, z in outline]
        p.outward(ring, middle, name)
        if number and s == side:
            y, z = 0.90, 1.985
            half = 0.115
            corners = [(at + s * 0.003, y - half, z + s * half), (at + s * 0.003, y - half, z - s * half), (at + s * 0.003, y + half, z - s * half), (at + s * 0.003, y + half, z + s * half)]
            p.picture(corners, f"number-{number}")
    for (y0, z0), (y1, z1) in zip(outline, outline[1:] + outline[:1]):
        p.outward([(x - thick / 2, y0, z0), (x + thick / 2, y0, z0), (x + thick / 2, y1, z1), (x - thick / 2, y1, z1)], middle, name)


def car_light(p):
    """The lamps, apart so that a game can let them shine: two before in the fenders, a bar and two hooks behind."""
    for side in (-1, 1):
        x = side * TRACK
        p.box((x, 0.475, -1.835), (0.23, 0.035, 0.05), "light-warm", bevel=0.01)
        p.box((x + side * 0.10, 0.43, -1.845), (0.03, 0.10, 0.05), "light-warm", bevel=0.01)
        p.box((side * 0.20, 0.535, 1.965), (0.19, 0.035, 0.03), "light-red", bevel=0.008)
        p.box((x, 0.60, 1.885), (0.26, 0.035, 0.05), "light-red", bevel=0.01)
        p.box((x + side * 0.115, 0.535, 1.91), (0.03, 0.13, 0.05), "light-red", bevel=0.01)


def car_wheel(p):
    """A wheel about its hub, the axle along X; both sides are alike, so it stands on either side of the car."""
    r, half, sides = WHEEL, WHEEL_WIDE / 2, p.at(28, 14, 8)
    tyre = [(0.012, r * 0.70), (0.0, r * 0.76), (0.004, r * 0.90), (0.022, r * 0.97), (0.05, r)]
    rows = tyre + [(2 * half - x, y) for x, y in reversed(tyre)]
    if p.level > 0:
        rows = [(0.0, r * 0.72), (0.012, r * 0.95), (0.05, r), (2 * half - 0.05, r), (2 * half - 0.012, r * 0.95), (2 * half, r * 0.72)]
    tread = (len(rows) // 2) - 1
    grid = [[(x - half, radius * math.cos(2 * math.pi * i / sides), radius * math.sin(2 * math.pi * i / sides)) for i in range(sides)] for x, radius in rows]
    around = max(1, sides // 4)
    p.skin(grid, lambda row, c: ("tread", around, 1) if row == tread else ("rubber-light" if row in (1, len(rows) - 3) and p.level < 1 else "rubber"), closed=True, crease=40)
    # The well, a disc between, and the spokes on both faces.
    for s in (-1, 1):
        face = s * (half - 0.012)
        well = [[(x, radius * math.cos(2 * math.pi * i / sides), radius * math.sin(2 * math.pi * i / sides)) for i in range(sides)]
                for x, radius in ((face, r * 0.70), (face - s * 0.006, r * 0.64), (s * 0.03, r * 0.60), (s * 0.02, 0.0))]
        p.skin(well if s < 0 else [row[::-1] for row in well], lambda row, c: "trim" if row == 0 else "rim" if row == 1 else "disc", closed=True, crease=30)
        spokes = p.at(5, 5, 0)
        for i in range(spokes):
            for lean in ((-0.16, 0.16) if p.level < 1 else (0.0,)):
                a, b = 2 * math.pi * i / 5 + lean * 0.35, 2 * math.pi * i / 5 + lean
                inner, outer = [Vector((0, math.cos(k), math.sin(k))) for k in (a, b)]
                p.beam(Vector((face - s * 0.045, 0, 0)) + inner * 0.035, Vector((face - s * 0.012, 0, 0)) + outer * r * 0.66, 0.034 if p.level < 1 else 0.07, 0.022, "rim", up=(1, 0, 0), caps=False)
        if p.level < 2:
            p.lathe((s * 0.03, 0, 0), (face, 0, 0), [(0, 0.055), (abs(face) - 0.06, 0.05), (abs(face) - 0.045, 0.03)], p.at(10, 6), "slate", last="trim")


# -- the coast ----------------------------------------------------------------------------------------------------------


def field(key, wide, high, cells, octaves=3):
    """Noise about 0 on a sheet that joins itself, as a function of shares across and up."""
    seed = int(C["rnd"]("field", key) * 1e6)
    total, amp = np.zeros((128, 128)), 1.0
    for octave in range(octaves):
        total += amp * (C["periodic_noise"](128, (cells[0] * 2**octave, max(1, cells[1] * 2**octave)), seed + octave) - 0.5)
        amp *= 0.5
    return lambda s, t: float(total[int(t * 127) % 128, int(s * 128) % 128])


def rock_stack(key, high, wide, waist, caps=1, sink=3.0):
    """A sea stack: beds of rock on a gnawed foot, turf on top. Each bed juts out or stands back a little."""
    def build(p):
        sides, rows = p.at(32, 16, 8), p.at(26, 13, 7)
        lump, fine = field(key, 1, 1, (4, 2)), field((key, "fine"), 1, 1, (9, 8), 2)
        lean = Vector((between(-0.10, 0.10, key, "x"), 0, between(-0.10, 0.10, key, "z"))) * high
        beds = [between(-0.07, 0.07, key, "bed", i) for i in range(40)]

        def radius(t, s):
            foot = 0.30 * math.exp(-((t - 0.0) / 0.045) ** 2) - 0.17 * math.exp(-((t - 0.13) / 0.07) ** 2)
            body = waist + (1 - waist) * (0.9 * max(0.0, 0.4 - t) + 0.30 * max(0.0, t - 0.55))
            return wide / 2 * (body + foot + beds[int(t * 13 + 0.7 * lump(s, 0.3))] + 0.75 * lump(s, 0.35 * t) + 0.34 * fine(s, t))

        grid, tints = [], []
        for r in range(rows + 1):
            t = r / rows
            y = -sink + (high + sink) * t
            row = []
            for c in range(sides):
                s = c / sides
                a = -2 * math.pi * s
                q = max(0.0, y) / high
                reach = radius(q, s)
                row.append(Vector((math.cos(a) * reach, y + (0.5 * lump(s, 0.7) * high * 0.10 if r == rows else 0), math.sin(a) * reach)) + lean * q)
            grid.append(row)
            wet = min(1.0, max(0.0, (y - 0.3) / 2.2))
            tints.append(tuple(a + (b - a) * wet for a, b in zip((0.30, 0.33, 0.27), (0.92, 0.90, 0.88))))
        across, along = p.at(16, 8, 4), max(1, round(rows * 20 / (high + sink)))
        p.skin(grid, ("rock", across, along), closed=True, tint=lambda r, c: tints[r], crease=p.at(38, 45, 60))
        turf(p, grid[-1], key, wide * 0.02 + 0.5)
        return {"sink": sink}
    return build


def turf(p, rim, key, rise):
    """The grass on a rock: a sod that hangs over its edge and rises to the middle."""
    middle = sum(rim, Vector()) / len(rim)
    n = len(rim)
    over = [q + (q - middle).normalized() * 0.35 + UP * 0.25 for q in rim]
    under = [q + (q - middle).normalized() * 0.15 - UP * 0.5 for q in rim]
    inner = [middle.lerp(q, 0.62) + UP * (rise + between(-0.3, 0.3, key, "sod", i)) for i, q in enumerate(rim)]
    top = [middle.lerp(q, 0.04) + UP * rise * 1.5 for q in rim]
    p.skin([under, over, inner, top], ("turf", max(1, n // 8), 1), closed=True, crease=70)


def rock_arch(p):
    """Two stacks that lean together over open water: a landmark, never on the road."""
    steps, sides = p.at(30, 16, 9), p.at(18, 10, 6)
    lump, fine = field("arch", 1, 1, (3, 6)), field("arch-fine", 1, 1, (6, 14), 2)
    grid, tints = [], []
    for i in range(steps + 1):
        t = i / steps
        a = math.pi * t
        middle = Vector((-math.cos(a) * 21, -4 + 31 * math.sin(a) ** 0.62, 0))
        out = Vector((-math.cos(a), 0.9 * math.sin(a), 0)).normalized()
        thick = 6.2 + 4.5 * abs(math.cos(a)) ** 2 - 1.0 * math.sin(a)
        row = []
        for c in range(sides):
            s = c / sides
            b = 2 * math.pi * s
            reach = thick * (1 + 0.6 * lump(s, t) + 0.25 * fine(s, t))
            row.append(middle + out * math.cos(b) * reach * 0.85 + Vector((0, 0, math.sin(b) * reach)))
        grid.append(row)
        wet = min(1.0, max(0.0, (middle.y - 0.6) / 4.0))
        tints.append(tuple(x + (y - x) * wet for x, y in zip((0.34, 0.36, 0.30), (0.92, 0.90, 0.88))))
    long = p.at(5, 4, 3)
    p.skin(grid, lambda r, c: ("turf", 3, 3) if grid[r][c].y > 25.5 and (grid[r][c] + grid[r + 1][c]).y > 53 else ("rock", sides // 2, long), closed=True, tint=lambda r, c: tints[r], crease=45)


def sandbank(key, long, wide):
    """A bank the tide leaves dry: a low sheet with a wandering edge, just over the water."""
    def build(p):
        sides, rows = p.at(36, 18, 10), p.at(5, 3, 2)
        edge = field(key, 1, 1, (3, 1), 2)
        grid = []
        for r in range(rows + 1):
            t = 1 - r / rows
            row = []
            for c in range(sides):
                s = c / sides
                a = -2 * math.pi * s
                reach = 1 + 0.8 * edge(s, 0.4)
                y = 1.1 * (1 - t * t) - 0.9 * t**6
                row.append((math.cos(a) * long / 2 * t * reach, y, math.sin(a) * wide / 2 * t * reach))
            grid.append(row)
        wet = [0.55, 0.72, 0.95, 1.0, 1.0, 1.0] if p.level < 1 else [0.55, 0.85, 1.0, 1.0]
        p.skin(grid, ("sand", 3, 1), closed=True, tint=lambda r, c: (wet[r],) * 3)
        if p.level < 2:  # a few stones and a drift log
            for i in range(p.at(7, 4)):
                a, far, size = between(0, 6.28, key, "stone", i), between(0.2, 0.6, key, "far", i), between(0.5, 1.6, key, "size", i)
                at = Vector((math.cos(a) * long / 2 * far, 0.7, math.sin(a) * wide / 2 * far))
                stone(p, at, size, (key, i))
    return build


def stone(p, at, size, key):
    sides, rows = p.at(7, 5), p.at(3, 2)
    grid = []
    for r in range(rows + 1):
        pitch = math.pi / 2 * r / rows
        grid.append([at + Vector((math.cos(-2 * math.pi * c / sides) * math.cos(pitch), math.sin(pitch) * 0.7, math.sin(-2 * math.pi * c / sides) * math.cos(pitch))) * size
                     * (between(0.8, 1.15, key, r, c) if r < rows else 1) for c in range(sides)])
    p.skin(grid, ("rock", sides, rows), closed=True, crease=25)


def headland(key, long, high, deep):
    """A stretch of far coast that haze lies over already: cliffs before, downs behind; it looks towards +Z."""
    def build(p):
        columns, rows = p.at(56, 28, 12), 5
        shape, fine = field(key, 1, 1, (3, 1), 3), field((key, "fine"), 1, 1, (14, 3), 2)
        steep = [-0.03, 0.5, 0.74, 0.92, 1.0, 0.86]
        back = [0.0, 0.05, 0.12, 0.3, 0.6, 1.0]
        grid = []
        for r in range(rows + 1):
            row = []
            for c in range(columns + 1):
                x = c / columns
                taper = max(0.0, math.sin(math.pi * x)) ** 0.55
                tall = high * taper * (0.72 + 0.9 * shape(x * 0.98, 0.2) + 0.28 * fine(x * 0.98, r / 6))
                row.append(((x - 0.5) * long, steep[r] * max(0.0, tall) - 1.0, -back[r] * deep + 0.10 * deep * fine(x * 0.98, 0.5) * taper))
            grid.append(row)
        p.skin(grid, lambda r, c: "far-rock" if r < 2 else "far-turf", tint=lambda r, c: (0.86 + 0.5 * fine(c / columns * 0.98, 0.1 + r / 7),) * 3)
    return build


def lighthouse(p):
    """A banded tower on a plinth, 36 m to its vane."""
    sides = p.at(20, 12, 7)
    radius = lambda y: 3.4 - 0.055 * y
    p.lathe((0, -2, 0), (0, 1.2, 0), [(0, 4.8), (2.6, 4.6), (3.2, 4.3)], sides, "grey", last=True)
    for i in range(5):
        low, high = 1.2 + i * 5.7, 1.2 + (i + 1) * 5.7
        p.lathe((0, low, 0), (0, high, 0), [(0, radius(low)), (5.7, radius(high))], sides, "white" if i % 2 == 0 else "red")
    top = 29.7
    p.lathe((0, top, 0), (0, top + 6.5, 0), [(0, 1.8), (0.5, 2.9), (0.8, 2.9), (0.8, 1.5)], sides, "slate")
    p.lathe((0, top + 3.6, 0), (0, top + 6.5, 0), [(0, 1.5), (0.0, 2.05), (0.3, 2.05), (1.5, 0.7), (1.8, 0.14), (2.9, 0.05)], sides, "red")
    if p.level < 2:
        rail_at = [(2.8 * math.cos(2 * math.pi * i / 12), top + 0.8, 2.8 * math.sin(2 * math.pi * i / 12)) for i in range(12)]
        for a, b in zip(rail_at, rail_at[1:] + rail_at[:1]):
            p.beam(v(a) + UP * 1.0, v(b) + UP * 1.0, 0.08, 0.08, "steel", caps=False)
            if p.level < 1:
                p.beam(a, v(a) + UP, 0.07, 0.07, "steel", caps=False)
    if p.level < 1:
        for y, a in ((4.5, 0.4), (12.0, 1.6), (19.5, 2.7), (25.0, 0.9)):
            out = Vector((math.cos(a), 0, math.sin(a)))
            p.box(out * (radius(y) - 0.02) + UP * y, (0.22, 1.5, 0.9), "glass", turn=Matrix.Rotation(-a, 3, "Y"))
        p.box((0, 2.4, radius(2.4)), (1.5, 2.4, 0.3), "ink", bevel=0.05)


def lighthouse_light(p):
    p.lathe((0, 30.5, 0), (0, 33.3, 0), [(0, 1.45), (2.8, 1.45)], p.at(16, 10, 6), "light-warm")


def wind_tower(p):
    sides = p.at(18, 10, 6)
    p.lathe((0, -4, 0), (0, 8, 0), [(0, 2.7), (11, 2.7), (12, 2.4)], sides, "trim", last=True)
    p.lathe((0, 8, 0), (0, HUB - 1, 0), [(0, 2.1), (HUB - 9, 1.25)], sides, "white")
    p.box((0, HUB, 1.6), (3.0, 3.1, 8.2), "white", bevel=0.4)
    if p.level < 1:
        p.lathe((0, 8, 0), (0, 9.2, 0), [(0, 3.4), (0.15, 3.4), (0.15, 2.1)], sides, "slate", first=True)
        p.box((0, HUB + 1.9, 4.4), (0.5, 0.9, 0.5), "red", bevel=0.05)


def wind_rotor(p):
    """Three blades about the hub, turning about Z; it looks to -Z."""
    p.lathe((0, 0, 0.2), (0, 0, -2.6), [(0, 1.55), (1.0, 1.5), (2.0, 1.0), (2.8, 0.05)], p.at(14, 8, 5), "white", first=True)
    steps = p.at(8, 4, 2)
    for i in range(3):
        turn = 2 * math.pi * i / 3
        way, side = Vector((math.sin(turn), math.cos(turn), 0)), Vector((math.cos(turn), -math.sin(turn), 0))
        rings = []
        for k in range(steps + 1):
            t = k / steps
            wide = 1.0 + 2.1 * math.sin(math.pi * min(1.0, t * 1.7 + 0.12)) * (1 - t) + 0.9 * (1 - t) - 0.55
            wide, pitch = max(0.32, wide), 0.55 * (1 - t) ** 2 + 0.06
            chord = side * math.cos(pitch) + Vector((0, 0, 1)) * math.sin(pitch)
            back = chord.cross(way)
            middle = way * (1.0 + 39.0 * t) + Vector((0, 0, -1.0 - 0.8 * t * t))
            thick = 0.42 * (1 - t) + 0.05
            rings.append([middle + chord * wide * a + back * thick * b for a, b in ((-0.45, 0), (-0.1, 0.5), (0.8, 0.05), (0.8, -0.05), (-0.1, -0.5))])
        p.loft(rings, "white", "white", "red", crease=60)


def buoy(p):
    sides = p.at(14, 8, 6)
    p.lathe((0, -0.8, 0), (0, 5.4, 0), [(0, 0.9, "tidal"), (0.9, 1.45, "tidal"), (1.6, 1.45, "red"), (1.9, 1.2, "red")], sides, "red", last="slate")
    for i in range(4):
        a = math.pi / 2 * i + 0.4
        p.beam((1.0 * math.cos(a), 1.0, 1.0 * math.sin(a)), (0.32 * math.cos(a), 4.2, 0.32 * math.sin(a)), 0.1, 0.1, "red", caps=False)
    p.lathe((0, 4.1, 0), (0, 5.1, 0), [(0, 0.45), (0.15, 0.45), (0.2, 0.2), (0.7, 0.18), (1.0, 0.0)], sides, "slate", first=True)
    if p.level < 1:
        for s in (-1, 1):
            corners = [(-s * 0.55, 2.0, s * 0.62), (s * 0.55, 2.0, s * 0.62), (s * 0.42, 3.2, s * 0.42), (-s * 0.42, 3.2, s * 0.42)]
            p.picture(corners, "stripes", span=(0, 0.3))


def boat(p):
    """A sloop with its sails set, the bow to -Z, its waterline at y = 0."""
    count = p.at(12, 8, 6)
    rings = []
    for z, wide, low, top in ((-5.6, 0.05, 0.7, 1.5), (-4.0, 0.95, -0.2, 1.35), (-1.5, 1.6, -0.55, 1.2), (1.5, 1.65, -0.55, 1.15), (4.0, 1.25, -0.2, 1.2), (4.8, 1.05, 0.2, 1.25)):
        ring = [(wide * math.sin(math.pi * k / (count - 1) - math.pi / 2) * (1.0), low + (top - low) * (1 - math.cos(math.pi * k / (count - 1) - math.pi / 2)), z) for k in range(count)]
        rings.append(ring)
    p.skin(rings, lambda r, c: "deep" if min(c, count - 2 - c) < 1 else "white", crease=50)
    p.face([rings[-1][k] for k in range(count)][::-1], "white")
    for a, b in zip(rings, rings[1:]):  # the deck
        p.outward([a[0], a[-1], b[-1], b[0]], (0, -3, 0), "wood")
    p.box((0, 1.45, 0.6), (1.7, 0.55, 3.0), "white", bevel=0.12)
    p.lathe((0, 1.0, -1.0), (0, 13.5, -1.0), [(0, 0.10), (12.5, 0.05)], p.at(6, 4, 3), "steel")
    main = [(1.9, -0.85), (12.9, -0.95), (2.0, 4.3)]
    jib = [(1.6, -5.4), (11.5, -1.15), (1.7, -1.3)]
    for sail, name in ((main, "canvas"), (jib, "trim")):
        steps = p.at(6, 3, 1)
        (y0, z0), (y1, z1), (y2, z2) = sail
        grid = []
        for r in range(steps + 1):
            t = r / steps
            row = []
            for c in range(steps + 1):
                s = c / steps
                z = z0 + (z1 - z0) * t + (z2 + (z1 - z2) * t - z0 - (z1 - z0) * t) * s
                y = y0 + (y1 - y0) * t + (y2 - y0) * s * (1 - t)
                row.append((0.7 * math.sin(math.pi * s) * (1 - t) + 0.25 * s * (1 - t), y, z))
            grid.append(row)
        p.skin(grid, name)
        p.skin([row[::-1] for row in grid], name)


def sign(side):
    """A chevron board that points round a bend: it stands outside the road, its middle foot at the origin, and looks to
    +Z, towards who comes."""
    def build(p):
        p.box((0, 2.5, 0), (5.2, 2.2, 0.16), "slate", bevel=0.04)
        a, b = (0.0, 1.0) if side > 0 else (1.0, 0.0)
        p.picture([(-2.5, 1.5, 0.095), (2.5, 1.5, 0.095), (2.5, 3.5, 0.095), (-2.5, 3.5, 0.095)], "chevron", span=(a, b))
        for x in (-1.9, 1.9):
            p.beam((x, -1.2, -0.12), (x, 3.4, -0.12), 0.16, 0.16, "grey")
            if p.level < 1:
                p.beam((x, 2.6, -0.2), (x, -1.0, -1.5), 0.12, 0.12, "grey")
        p.box((0, -1.0, -0.7), (4.6, 0.5, 1.9), "grey", bevel=0.05)
    return build


def stand(p):
    """Seats on a raft beside the track, 24 m long: people look to +Z."""
    long, rows = 24.0, 6
    p.box((0, 0.1, -3.5), (long + 3, 1.6, 12.0), "rust", bevel=0.2)
    p.box((0, 0.98, -3.5), (long + 2.6, 0.2, 11.6), "planks")
    for r in range(rows):
        y, z = 2.0 + r * 0.75, 1.0 - r * 1.15
        p.box((0, y - 0.45, z - 0.55), (long, 0.75, 1.15), "slate" if r % 2 else "grey")
        if p.level < 2:
            for i in range(4):
                a, b = -long / 2 + long * i / 4 + 0.15, -long / 2 + long * (i + 1) / 4 - 0.15
                low = ((i * 7 + r * 3) % 4) / 4
                rect = p.rect("crowd")
                points = [(a, y - 0.08, z - 0.35), (b, y - 0.08, z - 0.35), (b, y + 1.15, z - 0.55), (a, y + 1.15, z - 0.55)]
                uvs = [p.spot(rect, s, low + t * 0.245) for s, t in ((0, 0), (1, 0), (1, 1), (0, 1))]
                p.add(points, [Vector((0, 0.16, 0.98)).normalized()] * 4, uvs)
    back = 1.0 - rows * 1.15 - 0.2
    p.box((0, 4.2, back), (long, 6.6, 0.25), "white")
    for x in (-long / 2 + 0.2, 0, long / 2 - 0.2):
        p.beam((x, 0.8, back - 0.3), (x, 9.6, back - 0.3), 0.3, 0.3, "ink")
        p.beam((x, 9.5, back - 0.4), (x, 10.4, 3.4), 0.28, 0.4, "ink")
    p.beam((-long / 2 - 0.6, 9.95, -2.0), (long / 2 + 0.6, 9.95, -2.0), 0.25, 0.25, "ink")
    deck = [(-long / 2 - 0.8, 9.75, back - 0.7), (long / 2 + 0.8, 9.75, back - 0.7), (long / 2 + 0.8, 10.75, 3.8), (-long / 2 - 0.8, 10.75, 3.8)]
    p.outward(deck, (0, 0, 0), "trim")
    p.outward([v(q) - UP * 0.14 for q in deck], (0, 40, 0), "canvas")
    if p.level < 1:
        p.beam((-long / 2, 2.9, 1.75), (long / 2, 2.9, 1.75), 0.07, 0.07, "steel")
        for i in range(9):
            x = -long / 2 + long * i / 8
            p.beam((x, 1.0, 1.75), (x, 2.9, 1.75), 0.07, 0.07, "steel", caps=False)


def crane(p):
    """A harbour crane, 38 m high: a gantry on four legs, a house and a boom towards -Z."""
    for x in (-5.0, 5.0):
        for z in (-5.0, 5.0):
            p.beam((x, -3, z), (x * 0.62, 17, z * 0.62), 1.0, 1.0, "tide", caps=False)
        if p.level < 2:
            p.beam((x * 0.88, 3.5, -4.4), (x * 0.70, 13, 3.4), 0.4, 0.4, "tide", caps=False)
            p.beam((x * 0.88, 3.5, 4.4), (x * 0.70, 13, -3.4), 0.4, 0.4, "tide", caps=False)
    for z in (-5.0, 5.0):
        p.beam((-4.4, 3.5, z * 0.88), (4.4, 3.5, z * 0.88), 0.7, 0.9, "tide", caps=False)
    p.box((0, 17.6, 0), (8.0, 1.4, 8.0), "slate", bevel=0.1)
    p.lathe((0, 18.2, 0), (0, 19.4, 0), [(0, 2.4), (1.2, 2.4)], p.at(12, 8, 6), "grey")
    p.box((0, 21.4, 1.8), (4.6, 4.2, 8.0), "white", bevel=0.2)
    p.box((0, 21.2, 6.6), (4.2, 3.0, 2.0), "slate", bevel=0.1)
    if p.level < 2:
        p.picture([(1.7, 21.2, -2.22), (-1.7, 21.2, -2.22), (-1.7, 23.0, -2.22), (1.7, 23.0, -2.22)], "windows", span=(0, 0.5))
    tip, heel = Vector((0, 37.0, -26.0)), Vector((0, 21.0, -2.0))
    for x in (-1.0, 1.0):
        p.beam(heel + Vector((x, 0, 0)), tip + Vector((x * 0.3, 0, 0)), 0.35, 0.35, "trim", caps=False)
        p.beam(heel + Vector((x, 2.0, 0.6)), tip + Vector((x * 0.3, 0.5, 0)), 0.3, 0.3, "trim", caps=False)
    if p.level < 1:
        for i in range(12):
            t, u = i / 12, (i + 1) / 12
            for x in (-1.0, 1.0):
                low = lambda k: heel.lerp(tip, k) + Vector((x * (1 - 0.7 * k), 0, 0))
                top = lambda k: heel.lerp(tip, k) + Vector((x * (1 - 0.7 * k), 2.0 - 1.5 * k, 0.6 * (1 - k)))
                p.beam(low(t), top(u), 0.12, 0.12, "trim", caps=False)
    p.beam((0, 23.4, 4.0), (0, 33.0, 2.0), 0.5, 0.5, "trim")
    p.beam((0, 33.0, 2.0), tip, 0.1, 0.1, "steel", caps=False)
    p.beam(tip, (0, 12.0, -26.0), 0.08, 0.08, "steel", caps=False)
    p.box((0, 11.5, -26.0), (0.7, 1.2, 0.7), "trim", bevel=0.1)


# -- marks for a track editor -----------------------------------------------------------------------------------------------

# What an editor draws over a track that is being built. They are white and drawn unlit, for the editor to tint; the faces
# that look away from the light are a little darker, so that a solid still reads as one.
SHADE = (0.55, 0.55, 0.55)


def mark_cell(p):
    """The edge of a grid cell, 32 m by 32 m about the origin, with heavier corners."""
    half, thin, heavy, long = 16.0, 0.16, 0.5, 5.0
    for turn in range(4):
        spin = lambda x, z: [(x, z), (-z, x), (-x, -z), (z, -x)][turn]
        for a, b, wide in ((-half + long, half - long, thin), (-half, -half + long, heavy), (half - long, half, heavy)):
            slab_top = [spin(a, half - wide), spin(b, half - wide), spin(b, half), spin(a, half)]
            p.outward([(x, 0, z) for x, z in slab_top], (0, -1, 0), "light")
            p.outward([(x, 0, z) for x, z in slab_top], (0, 1, 0), "light", SHADE)


def mark_plumb(p):
    """One storey of a plumb line, 4 m: a rod with a collar at its top, so that storeys can be counted."""
    sides = p.at(8, 6, 4)
    p.lathe((0, 0, 0), (0, 4, 0), [(0, 0.13), (3.72, 0.13)], sides, "light")
    p.lathe((0, 3.7, 0), (0, 4, 0), [(0, 0.5), (0.3, 0.5)], sides, "light", first=True, last=True)


def mark_foot(p):
    """Where a plumb line meets the sea: a ring about the place."""
    sides = p.at(32, 20, 12)
    ring = lambda r: [Vector((r * math.cos(2 * math.pi * i / sides), 0, r * math.sin(2 * math.pi * i / sides))) for i in range(sides + 1)]
    for inner, outer in ((1.0, 1.5), (3.4, 3.8)):
        for (a, b), (c, d) in zip(zip(ring(inner), ring(inner)[1:]), zip(ring(outer), ring(outer)[1:])):
            p.outward([a, b, d, c], (0, -1, 0), "light")


def mark_join(p):
    """A frame about the end of a road, open to look through: the edge two pieces share, 14 m wide, and an arrow on it the way
    a car goes."""
    half, high, thick, deep = 7.7, 3.2, 0.36, 0.5
    p.box((0, -0.55, 0), (2 * half + thick, thick, deep), "light", tint=SHADE)
    p.box((0, high, 0), (2 * half + thick, thick, deep), "light")
    for side in (-1, 1):
        p.box((side * half, (high - 0.55) / 2, 0), (thick, high + 0.55 - thick, deep), "light")
    arrow = [(-1.5, 0.9), (0.0, -1.5), (1.5, 0.9), (0.0, 0.2)]
    solid(p, arrow, high + 0.45, high + 0.95)


def solid(p, outline, low, high):
    """A flat solid over an outline of (x, z); it may be hollow like an arrow head, so its faces are fans from its last corner."""
    corners = [outline[-1]] + outline[:-1]
    middle = lambda y: Vector((0, y, 0))
    for y, away in ((high, low - 1), (low, high + 1)):
        for i in range(1, len(corners) - 1):
            p.outward([(x, y, z) for x, z in (corners[0], corners[i], corners[i + 1])], middle(away), "light", WHITE if y == high else SHADE)
    area = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(corners, corners[1:] + corners[:1]))
    for a, b in zip(corners, corners[1:] + corners[:1]):
        side = [(a[0], low, a[1]), (b[0], low, b[1]), (b[0], high, b[1]), (a[0], high, a[1])]
        p.face(side if area < 0 else side[::-1], "light", tint=SHADE)


def mark_open(p):
    """Three arrow heads over the water ahead of a road that ends: here it goes on."""
    for i, wide in enumerate((5.4, 4.4, 3.4)):
        front, thick = -4.0 - 5.0 * i, 1.7
        arrow = [(wide, front + 2.6), (0.0, front - 1.6), (-wide, front + 2.6), (-wide, front + 2.6 + thick), (0.0, front - 1.6 + thick), (wide, front + 2.6 + thick)]
        for half in (arrow[0:2] + arrow[4:6], arrow[1:5]):
            solid(p, half, 0.35, 0.85)


def mark_fault(p):
    """An exclamation mark, 7 m high, alike from every side; its point is at the origin."""
    sides = p.at(16, 10, 6)
    p.lathe((0, 2.6, 0), (0, 7.4, 0), [(0, 0.42), (4.1, 1.02), (4.55, 0.86), (4.8, 0.0)], sides, "light", first=True)
    ball = [(0, 0.0)] + [(0.95 - 0.95 * math.cos(math.pi * i / 6), 0.95 * math.sin(math.pi * i / 6)) for i in range(1, 6)] + [(1.9, 0.0)]
    p.lathe((0, 0.2, 0), (0, 2.1, 0), ball, sides, "light")


# family: {piece: (its function, how far occlusion looks, the ground under it or None)}.
FAMILIES = {
    "car": {**{f"car.body-{skin}": (car_body(skin), 0.7, 0.0) for skin in SKINS}, "car.light": (car_light, 0, None), "car.wheel": (car_wheel, 0.25, None)},
    "gates": {
        "gate.check": (gate_check, 2.0, None), "gate.check-light": (gate_check_light, 0, None),
        "gate.start": (gate_start, 2.0, None), "gate.start-light": (gate_start_light, 0, None),
        "gate.finish": (gate_finish, 2.0, None), "gate.finish-light": (gate_finish_light, 0, None),
        "pylon.shaft": (pylon_shaft, 0, None), "pylon.head": (pylon_head, 3.0, None), "pylon.foot": (pylon_foot, 2.0, None),
        "sign.left": (sign(-1), 2.0, None), "sign.right": (sign(1), 2.0, None),
    },
    "rocks": {
        "rock.stack-1": (rock_stack("stack-1", 26.0, 17.0, 0.62), 9.0, 0.0), "rock.stack-2": (rock_stack("stack-2", 38.0, 16.0, 0.55), 9.0, 0.0),
        "rock.stack-3": (rock_stack("stack-3", 15.0, 24.0, 0.78), 9.0, 0.0), "rock.stack-4": (rock_stack("stack-4", 21.0, 34.0, 0.80), 9.0, 0.0),
        "rock.arch": (rock_arch, 12.0, 0.0), "bank.sand-1": (sandbank("sand-1", 90.0, 46.0), 0, None), "bank.sand-2": (sandbank("sand-2", 60.0, 48.0), 0, None),
        "land.head-1": (headland("head-1", 2100.0, 190.0, 900.0), 0, None), "land.head-2": (headland("head-2", 1500.0, 130.0, 700.0), 0, None),
    },
    "harbour": {
        "tower.light": (lighthouse, 4.0, None), "tower.light-lamp": (lighthouse_light, 0, None), "wind.tower": (wind_tower, 5.0, None), "wind.rotor": (wind_rotor, 0, None),
        "sea.buoy": (buoy, 1.5, None), "sea.boat": (boat, 3.0, None), "stand.seats": (stand, 4.0, None), "tower.crane": (crane, 5.0, None),
    },
    "marks": {
        "mark.cell": (mark_cell, 0, None), "mark.plumb": (mark_plumb, 0, None), "mark.foot": (mark_foot, 0, None),
        "mark.join": (mark_join, 0, None), "mark.open": (mark_open, 0, None), "mark.fault": (mark_fault, 0, None),
    },
}


def road_family(piece):
    """What there is of one piece of track, in one frame: its road on either surface, the girder under it, its rails, and a pad
    with what shines on it. The build keeps them together as one asset with these parts."""
    made = {"road": (lambda p: deck("tarmac")(p, piece), 0, None)}
    if piece["dirt"]:
        made["dirt"] = (lambda p: deck("dirt")(p, piece), 0, None)
    made["girder"] = (lambda p: girder(p, piece), 0, None)
    if piece["rails"]:
        made["rail"] = (lambda p: rail(p, piece), 0, None)
    if piece["pads"]:
        made["pad"] = (lambda p: boost_plate(p, piece), 0, None)
        made["pad-light"] = (lambda p: boost_light(p, piece), 0, None)
    return made


def family(name):
    return FAMILIES[name] if name in FAMILIES else road_family(T["all"][name])


def material(images):
    """The kit's one material on its three pages."""
    made = bpy.data.materials.get(MATERIAL)
    if made:
        return made
    made = bpy.data.materials.new(MATERIAL)
    made.use_nodes = True
    made.use_backface_culling = True
    nodes, links = made.node_tree.nodes, made.node_tree.links
    shader = next(node for node in nodes if node.type == "BSDF_PRINCIPLED")

    def page(name):
        node = nodes.new("ShaderNodeTexImage")
        node.image = images[name]
        return node

    tint = nodes.new("ShaderNodeVertexColor")
    tint.layer_name = "Color"
    mix = nodes.new("ShaderNodeMix")
    mix.data_type, mix.blend_type = "RGBA", "MULTIPLY"
    mix.inputs[0].default_value = 1.0
    links.new(page("colour").outputs["Color"], mix.inputs[6])
    links.new(tint.outputs["Color"], mix.inputs[7])
    links.new(mix.outputs[2], shader.inputs["Base Color"])
    relief = nodes.new("ShaderNodeNormalMap")
    links.new(page("normal").outputs["Color"], relief.inputs["Color"])
    links.new(relief.outputs["Normal"], shader.inputs["Normal"])
    split = nodes.new("ShaderNodeSeparateColor")
    links.new(page("packed").outputs["Color"], split.inputs["Color"])
    links.new(split.outputs["Green"], shader.inputs["Roughness"])
    links.new(split.outputs["Blue"], shader.inputs["Metallic"])
    return made


def pages():
    """The atlas as packed images."""
    return {name: C["make_image"](f"{MATERIAL}-{name}", page, name == "colour") for name, page in zip(PAGES, A["paint"]())}


def build(name, collection, images, levels=range(LEVELS), wanted=None):
    """Every piece of a family at every level, all at the origin: {"<piece>/<level>": object}, and what a piece says of itself."""
    objects, infos = {}, {}
    for piece, (function, reach, ground) in family(name).items():
        if wanted and piece not in wanted:
            continue
        for level in levels:
            part = Part(level)
            info = function(part)
            key = f"{piece}/{level}"
            objects[key] = part.mesh(key, material(images), collection, reach, ground)
            if level == 0 and info:
                infos[piece] = info
    return objects, infos


def card(collection, images):
    """A square metre that carries the pages out of Blender."""
    part = Part(0)
    part.add([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [(0, 0, 1)] * 4, [(0, 0), (1, 0), (1, 1), (0, 1)])
    return part.mesh("atlas/0", material(images), collection)


def validate(arguments, inputs):
    if not isinstance(arguments, dict) or arguments.get("schemaVersion") != 1 or set(arguments) != {"schemaVersion", "family"}:
        raise ValueError("stunt-track-kit arguments must be {schemaVersion: 1, family}")
    wanted = {"common", "atlas", "pieces"} | (set() if arguments["family"] == "atlas" else set(PAGES))
    if set(inputs) != wanted:
        raise ValueError(f"stunt-track-kit family {arguments['family']} takes the inputs {', '.join(sorted(wanted))}")


def generate(output_path, arguments, inputs):
    validate(arguments, inputs)
    common = inputs.load_source("common")
    use_common(common)
    atlas = inputs.load_source("atlas")
    atlas["use_common"](common)
    use_atlas(atlas)
    use_pieces(inputs.load_source("pieces"))
    name = arguments["family"]
    if name != "atlas" and name not in FAMILIES and name not in T["all"]:
        raise ValueError(f"stunt-track-kit family must be atlas, {', '.join(FAMILIES)} or a track piece")
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    collection, infos, more = bpy.context.scene.collection, {}, {}
    if name == "atlas":
        objects = {"atlas/0": card(collection, pages())}
        more = {"track": {**T["description"](), "pieces": [piece["id"] for piece in T["all"].values()]}}
    else:
        images = {}
        for page in PAGES:
            images[page] = bpy.data.images.load(str(inputs[page]))
            images[page].name = f"{MATERIAL}-{page}"
            if page != "colour":
                images[page].colorspace_settings.name = "Non-Color"
        objects, infos = build(name, collection, images)
        if name in T["all"]:
            more = {"track": T["all"][name]}
    for obj in objects.values():
        obj.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=True, export_yup=True,
        export_texcoords=True, export_normals=True, export_tangents=False, export_vertex_color="MATERIAL", export_image_format="AUTO",
        export_animations=False, export_skins=False, export_morph=False, export_cameras=False, export_lights=False, export_extras=False)
    return {"recipe": RECIPE, "family": name, "unit": "meter", "axes": "right-handed-y-up", "infos": infos, **more}
