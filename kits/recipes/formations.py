"""Rock that nature shaped, from a seed: sea stacks, arches and islets, hoodoos, fins and boulders.

A formation is a volume, not a skin: a field of distances to its surface, in metres, negative inside.
What makes rock look like rock is put into the field one after the other:

1. columns stand together and grow into one mass (`columns`), an arch is cut through (`hole`);
2. upright joints part it into blocks, and every block ends at its own height (`Joints`);
3. beds lie across it, each as hard as it is: the soft ones stand back (`Beds`), and here and there a
   block has fallen out between two beds;
4. the sea or the wind gnaws at the foot (`notch`), and weather breaks the edges.

Metres, Z up, the ground or the sea at z = 0. The same seed gives the same rock.
"""
import numpy as np


class Dice:
    """Named random numbers: a new one in one place changes none of the others."""

    def __init__(self, seed, name=""):
        words = [seed & 0xFFFFFFFF, *name.encode()]
        self.at = np.random.default_rng(words)

    def between(self, low, high, size=None):
        return self.at.uniform(low, high, size)


def smooth(low, high, x):
    t = np.clip((x - low) / (high - low), 0, 1)
    return t * t * (3 - 2 * t)


def join(a, b, soft):
    """The union of two bodies, their corner filled over `soft` metres."""
    h = np.clip(0.5 + 0.5 * (b - a) / soft, 0, 1)
    return b + (a - b) * h - soft * h * (1 - h)


def lattice(seed, name, x, y, z):
    """Noise between -1 and 1 with one swing a unit."""
    n = 32
    table = Dice(seed, name).between(-1, 1, (n, n, n)).astype("f4")
    out = np.zeros(np.broadcast(x, y, z).shape, "f4")
    cells, parts = [], []
    for c in (x, y, z):
        low = np.floor(c)
        t = (c - low).astype("f4")
        cells.append(low.astype("i4"))
        parts.append(t * t * t * (t * (t * 6 - 15) + 10))
    for i in range(8):
        weight, index = 1.0, []
        for axis in range(3):
            up = i >> axis & 1
            weight = weight * (parts[axis] if up else 1 - parts[axis])
            index.append((cells[axis] + up) % n)
        out += weight * table[tuple(index)]
    return out


def noise(seed, name, x, y, z, metres, octaves=3, rough=0.5):
    out, loud, whole = 0.0, 1.0, 0.0
    for i in range(octaves):
        shift = Dice(seed, f"{name}{i}").between(0, 32, 3)
        out = out + loud * lattice(seed, f"{name}{i}", x / metres + shift[0], y / metres + shift[1], z / metres + shift[2])
        whole += loud
        loud, metres = loud * rough, metres / 2.03
    return out / whole


class Joints:
    """Upright cracks: the borders of cells about scattered points, each cell a block of its own."""

    def __init__(self, seed, reach, wide):
        dice = Dice(seed, "joints")
        n = int(np.ceil(reach / wide)) + 1
        grid = np.stack(np.meshgrid(np.arange(-n, n + 1), np.arange(-n, n + 1)), -1).reshape(-1, 2)
        self.points = (grid + dice.between(-0.42, 0.42, grid.shape)) * wide
        self.wide = wide

    def of(self, x, y):
        """Which block a place belongs to, which one is next to it, and how many metres it is to the crack between."""
        shape = np.broadcast(x, y).shape
        x, y = np.broadcast_to(x, shape), np.broadcast_to(y, shape)
        first = np.full(shape, 1e9, "f4")
        second = first.copy()
        which, other = np.zeros(shape, "i4"), np.zeros(shape, "i4")
        for i, (px, py) in enumerate(self.points):
            away = np.hypot(x - px, y - py).astype("f4")
            nearer = away < first
            next_one = ~nearer & (away < second)
            other = np.where(nearer, which, np.where(next_one, i, other))
            second = np.where(nearer, first, np.where(next_one, away, second))
            which = np.where(nearer, i, which)
            first = np.where(nearer, away, first)
        return which, other, (second - first) / 2


class Beds:
    """Layers across the rock: how far each stands back, and which one a height lies in."""

    def __init__(self, seed, low, high, thin, thick, back):
        dice = Dice(seed, "beds")
        self.edges, self.back = [low - 4.0], []
        while self.edges[-1] < high + 8:
            self.edges.append(self.edges[-1] + thin * (thick / thin) ** dice.between(0, 1) ** 1.6)
            hard = dice.between(0, 1)
            self.back.append(back * (1 - hard) ** 1.7)
        self.edges, self.back = np.array(self.edges), np.array(self.back)

    def of(self, z):
        bed = np.clip(np.searchsorted(self.edges, z) - 1, 0, len(self.back) - 1)
        low, high = self.edges[bed], self.edges[bed + 1]
        # A bed is worn round at its edges, more where it is thin.
        away = np.minimum(z - low, high - z)
        round_off = 0.22 * np.exp(-np.maximum(away, 0) / 0.18)
        return bed, (self.back[bed] + round_off).astype("f4")


# kind: what it is. `columns`: how many masses, how far apart, how thick; `lean`: how much thinner it is
# at the top; `beds`: thinnest and thickest, and how far the softest stands back; `joint`: metres between
# cracks; `fall`: how much lower a block may end; `notch`: how deep and high the foot is gnawed; `gully`: how deep the great cracks are;
# `cut`: how many flat faces split the hard kinds, as granite splits.
KINDS = {
    "stack": dict(columns=(2, 4), beds=(0.5, 3.2, 1.5), joint=4.6, fall=0.30, lean=0.24, notch=(2.2, 1.6), gully=2.4),
    "islet": dict(columns=(4, 7), beds=(0.6, 3.6, 1.7), joint=6.5, fall=0.22, lean=0.16, notch=(2.6, 1.7), gully=3.2),
    "arch": dict(columns=(3, 4), beds=(0.6, 3.0, 1.0), joint=6.0, fall=0.14, lean=0.02, notch=(1.0, 1.4), gully=1.0),
    "hoodoo": dict(columns=(3, 6), beds=(0.4, 2.6, 2.1), joint=3.4, fall=0.45, lean=0.30, notch=(0.5, 1.2), gully=3.0),
    "fin": dict(columns=(4, 6), beds=(0.6, 4.2, 1.6), joint=5.0, fall=0.35, lean=0.10, notch=(0.6, 1.4), gully=3.4),
    "boulder": dict(columns=(1, 2), beds=(0.9, 2.6, 0.30), joint=4.2, fall=0.20, lean=0.25, notch=(0.3, 0.5), gully=0.5, cut=9),
    "crag": dict(columns=(3, 5), beds=(1.4, 5.0, 0.55), joint=5.5, fall=0.30, lean=0.62, notch=(0.4, 1.2), gully=3.0, cut=16),
    "skerry": dict(columns=(4, 6), beds=(0.5, 1.8, 1.1), joint=4.0, fall=0.55, lean=0.40, notch=(1.0, 1.0), gully=2.6, cut=8),
}


def field(kind, seed, size, voxel):
    """Distances on a grid: the array, its first corner, and what the surface needs to know (`beds`)."""
    of = KINDS[kind]
    long, wide, high = size
    margin = 2.5
    under = 3.0
    low = np.array([-long / 2 - margin, -wide / 2 - margin, -under])
    top = np.array([long / 2 + margin, wide / 2 + margin, high + margin])
    cells = np.ceil((top - low) / voxel).astype(int)
    x, y, z = (low[i] + voxel * np.arange(cells[i], dtype="f4") for i in range(3))
    x, y, z = np.meshgrid(x, y, z, indexing="ij", sparse=True)

    # Everything is bent a little, so that no crack and no bed is straight.
    bend = max(long, wide) * 0.42
    wx = x + noise(seed, "bend-x", x, y, z, bend, 2) * bend * 0.16
    wy = y + noise(seed, "bend-y", x, y, z, bend, 2) * bend * 0.16

    dice = Dice(seed, "columns")
    count = int(dice.between(of["columns"][0], of["columns"][1] + 1))
    body = None
    upward = np.clip(z / high, 0, 1.2)
    for i in range(count):
        t = 0.0 if count == 1 else i / (count - 1) * 2 - 1
        share = 1.0 if i == count // 2 else dice.between(0.62, 0.95)
        rx = long / 2 / (1 + 0.62 * (count - 1)) * dice.between(1.0, 1.25)
        rx, ry = min(rx, long / 2), wide / 2 * dice.between(0.72, 1.0) * (1 if count < 3 else 0.88)
        cx = t * (long / 2 - rx) + dice.between(-0.06, 0.06) * long
        cy = dice.between(-1, 1) * (wide / 2 - ry) * 0.9
        thin = 1 - of["lean"] * upward ** 1.5
        flat = np.sqrt(((wx - cx) / rx) ** 2 + ((wy - cy) / ry) ** 2) + 1e-4
        side = (flat - thin) * min(rx, ry)
        ends = z - high * share
        column = np.maximum(side, ends)
        body = column if body is None else join(body, column, 2.2)

    if kind == "arch":
        # Water worked through between the feet: a tall hole, narrower at its top.
        hole_wide, hole_high = long * dice.between(0.19, 0.24), high * dice.between(0.58, 0.66)
        off = long * dice.between(-0.07, 0.07)
        rough = noise(seed, "hole", x, y, z, 6.0, 3) * 1.4
        hole = np.sqrt(((wx - off) / hole_wide) ** 2 + (np.maximum(z, 0) / hole_high) ** 2 + 1e-4)
        body = np.maximum(body, (1 - hole) * min(hole_wide, hole_high) + rough)

    # Hard rock splits along planes, steep ones mostly.
    dice = Dice(seed, "cut")
    for _ in range(of.get("cut", 0)):
        turn, rise = dice.between(0, 2 * np.pi), dice.between(-0.15, 1.0)
        across = np.array([np.cos(turn) * np.cos(rise), np.sin(turn) * np.cos(rise), np.sin(rise)])
        reach = np.sqrt((across[0] * long / 2) ** 2 + (across[1] * wide / 2) ** 2 + (across[2] * high * 0.5) ** 2)
        middle = across[2] * high * 0.5
        body = np.maximum(body, across[0] * wx + across[1] * wy + across[2] * z - middle - reach * dice.between(0.66, 1.0))

    reach = max(long, wide) / 2 + margin
    flat = z[:, :, :1] * 0
    # Great cracks part the mass into buttresses, with gullies between them.
    great = Joints(seed * 7 + 1, reach, of["joint"] * 2.6)
    part, _, gully = great.of(wx[:, :, :1] + flat, wy[:, :, :1] + flat)
    ragged = noise(seed, "gully", x, y, z, 5.0, 2)
    body = body + of["gully"] * (1 - smooth(0, 1.5, gully + ragged * 0.6)) * (0.45 + 0.55 * upward)
    dice = Dice(seed, "parts")
    body = body + (dice.between(-0.4, 1, len(great.points)) * of["joint"] * 0.16)[part].astype("f4")

    # Small ones part those into blocks. Not every crack is open, and none all the way.
    joints = Joints(seed, reach, of["joint"])
    block, beside, crack = joints.of(wx[:, :, :1] + flat, wy[:, :, :1] + flat)
    dice = Dice(seed, "blocks")
    n = len(joints.points)
    lower = dice.between(0, 1, n) ** 2.2 * of["fall"] * high * (0.35 if kind == "arch" else 1)
    body = np.maximum(body, z - (high - lower[block]) + 0.05 * (x + y) * np.sin(block))
    open_ = dice.between(0, 1, (n, n))
    open_ = smooth(0.35, 0.95, (open_ + open_.T) / 2 * 1.15)[block, beside].astype("f4")
    swing = noise(seed, "open", block * 3.7 + beside * 3.7, flat, z, 5.5, 1)
    open_ = open_ * smooth(-0.35, 0.25, swing)
    body = body + 1.15 * open_ * (1 - smooth(0, 0.18 + 0.5 * open_, crack + ragged * 0.12))
    # A crack that is shut still shows as a line.
    body = body + 0.16 * (1 - smooth(0, 0.22, crack))

    beds = Beds(seed, -under, high, *of["beds"])
    tilt = Dice(seed, "tilt").between(-0.10, 0.10, 2)
    level = z + tilt[0] * x + tilt[1] * y + noise(seed, "level", x, y, z, 12, 3) * 1.1
    bed, back = beds.of(level)
    # A bed is not equally hard all along.
    body = body + back * np.clip(0.75 + 0.9 * noise(seed, "hard", x, y, z, 7.0, 2), 0.1, 1.6)
    # A block that fell out between two beds.
    gone = dice.between(0, 1, (n, len(beds.back)))
    depth = np.where(gone > 0.86, (gone - 0.86) * 7 * of["joint"] * 0.30, 0)
    body = body + depth[block, bed].astype("f4")

    deep, tall = of["notch"]
    body = body + deep * np.exp(-(((z - tall * 0.55) / tall) ** 2)) * (0.75 + 0.45 * noise(seed, "notch", x, y, z, 7, 2))
    # Fallen rock lies about the foot.
    if kind != "boulder":
        lumps = noise(seed, "rubble", x, y, z, 3.4, 3)
        rubble = np.maximum(body - 2.6, z - 0.9) + 1.0 - lumps * 2.3
        body = join(body, rubble, 0.5)

    body = body + noise(seed, "worn", x, y, z, 3.4, 4, 0.55) * 0.75
    body = body + np.abs(noise(seed, "chips", x, y, z, 1.2, 2)) * 0.35
    # The bottom is closed.
    body = np.maximum(body, -(z + under - 2 * voxel))
    return body.astype("f4"), low, beds


def grown(body):
    """A body of cells and those beside it."""
    more = body.copy()
    more[1:] |= body[:-1]
    more[:-1] |= body[1:]
    more[:, 1:] |= body[:, :-1]
    more[:, :-1] |= body[:, 1:]
    more[:, :, 1:] |= body[:, :, :-1]
    more[:, :, :-1] |= body[:, :, 1:]
    return more


def standing(body, low, voxel):
    """Leaves out what hangs in the air after all that cutting, or only by a thread: what cannot be
    reached from the ground through rock some thickness deep."""
    step = max(1, round(0.45 / voxel))
    coarse = body[::step, ::step, ::step]
    thick = coarse < -0.55
    level = int(np.ceil((0.5 - low[2]) / voxel / step))
    reached = thick.copy()
    reached[:, :, level:] = False
    while True:
        more = grown(reached) & thick
        if (more == reached).all():
            break
        reached = more
    skin = max(3, round(2.0 / voxel / step))
    for _ in range(skin):
        reached = grown(reached)
    keep = reached.repeat(step, 0).repeat(step, 1).repeat(step, 2)[: body.shape[0], : body.shape[1], : body.shape[2]]
    return np.where(keep, body, np.maximum(body, voxel * 2)).astype("f4")


def filled(body, voxel):
    """Closes the hollows inside, which nobody sees: air that cannot be reached from outside."""
    step = max(1, round(0.4 / voxel))
    air = body[::step, ::step, ::step] > 0
    reached = np.zeros_like(air)
    reached[0], reached[-1], reached[:, 0], reached[:, -1], reached[:, :, -1] = (True,) * 5
    reached &= air
    while True:
        more = grown(reached) & air
        if (more == reached).all():
            break
        reached = more
    open_ = grown(grown(reached)).repeat(step, 0).repeat(step, 1).repeat(step, 2)
    open_ = open_[: body.shape[0], : body.shape[1], : body.shape[2]]
    return np.where(open_, body, np.minimum(body, -voxel * 2)).astype("f4")


def whole(places, quads):
    """The one great surface, without the crumbs about it."""
    name = np.arange(len(places))
    ends = np.concatenate([quads[:, [0, 1]], quads[:, [1, 2]], quads[:, [2, 3]]])
    while len(ends):
        a, b = name[ends[:, 0]], name[ends[:, 1]]
        apart = a != b
        ends, a, b = ends[apart], a[apart], b[apart]
        # Hangs the higher root on the lower one, then lets everybody point at the root.
        name[np.maximum(a, b)] = np.minimum(a, b)
        while (name[name] != name).any():
            name = name[name]
    size = np.bincount(name, minlength=len(places))
    quads = quads[size[name[quads[:, 0]]] > len(places) * 0.02]
    used, index = np.unique(quads, return_inverse=True)
    return places[used], index.reshape(-1, 4)


def surface(kind, seed, size, voxel):
    """The formation's skin: places and quads."""
    import openvdb

    body, low, beds = field(kind, seed, size, voxel)
    if kind != "boulder":
        body = standing(body, low, voxel)
    body = filled(body, voxel)
    # The field is no true distance after all that; near the surface it has to be about one.
    body = np.clip(body, -4 * voxel, 4 * voxel)
    grid = openvdb.FloatGrid(4 * voxel)
    grid.copyFromArray(body.copy())
    grid.transform = openvdb.createLinearTransform(voxelSize=voxel)
    places, quads = grid.convertToQuads(isovalue=0.0)
    places, quads = whole(np.asarray(places) + low, np.asarray(quads))
    return places, quads, beds
