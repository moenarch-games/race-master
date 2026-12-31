"""The shared atlas of the stunt-track kit (kits/stunt-track-kit.md): a 2048 px base colour page, the normal map that goes
with it, and roughness and metalness, painted with numpy.

A player sees all of it from a car, a metre above the road at 300 km/h: the road runs under the camera, everything else
goes by. So half of the page is the two road surfaces at 1.4 cm a texel, and what stands beside the road has large,
plain shapes that read at a glance.

``CELLS`` are surfaces that repeat every ``metres``; ``ROADS`` are the full width of the road and repeat along it;
``DECALS`` are pictures; ``PAINTS`` are plain colours. Every cell also has a swatch of its mean colour for coarse levels.
"""

import numpy as np

EDGE = 2048
GUTTER = 16  # on every side of a cell, filled with the cell's own repeat
ROAD_REPEAT = 16.0  # metres of road a road cell shows

# name: x, y, width, height in pixels from the top left, the metres it repeats at, roughness.
CELLS = {
    "concrete": (0, 1024, 512, 512, 8.0, 0.88),
    "rock": (512, 1024, 512, 512, 16.0, 0.95),
    "turf": (1024, 1024, 256, 256, 8.0, 0.97),
    "sand": (1280, 1024, 256, 256, 8.0, 0.95),
    "panel": (1024, 1280, 256, 256, 4.0, 0.5),
    "planks": (1280, 1280, 256, 256, 4.0, 0.85),
    "carbon": (0, 1536, 256, 256, 0.32, 0.38),
}
# The road's surfaces: across, the whole width; along, ROAD_REPEAT.
ROADS = {"tarmac": (0, 0, 1024, 1024, 0.78), "dirt": (1024, 0, 1024, 1024, 0.97)}
# name: x, y, width, height in pixels, roughness.
DECALS = {
    "stripes": (1536, 1024, 512, 128, 0.42),
    "chequer": (1536, 1152, 512, 128, 0.6),
    "chevron": (1536, 1280, 512, 256, 0.5),
    "tread": (256, 1536, 256, 128, 0.85),
    "grille": (256, 1664, 256, 128, 0.6),
    "number-1": (512, 1536, 128, 128, 0.35),
    "number-2": (640, 1536, 128, 128, 0.35),
    "number-3": (768, 1536, 128, 128, 0.35),
    "number-4": (896, 1536, 128, 128, 0.35),
    "number-5": (1024, 1536, 128, 128, 0.35),
    "crowd": (0, 1792, 512, 256, 0.9),
    "windows": (512, 1792, 256, 128, 0.25),
}
SWATCHES = (1536, 1536, 32, 16)  # x, y, patch edge, patches in a row
# name: sRGB, roughness, metalness.
PAINTS = {
    "signal": (0xF06A1E, 0.26, 0.0),
    "tide": (0x1488A6, 0.26, 0.0),
    "gorse": (0xF4BE1E, 0.28, 0.0),
    "kelp": (0x2F7A45, 0.3, 0.0),
    "chalk": (0xDCE0E0, 0.3, 0.0),
    "ink": (0x1B2733, 0.32, 0.0),
    "deep": (0x0E5468, 0.3, 0.0),
    "moss": (0xBFD48A, 0.35, 0.0),
    "plum": (0x5B2A4A, 0.32, 0.0),
    "glass": (0x0C1A22, 0.08, 0.0),
    "rubber": (0x202224, 0.8, 0.0),
    "rubber-light": (0x34373A, 0.75, 0.0),
    "black": (0x17191C, 0.55, 0.0),
    "steel": (0xAEB4B8, 0.32, 0.8),
    "rim": (0xC9CDCF, 0.28, 0.65),
    "disc": (0x6E7275, 0.4, 0.8),
    "titanium": (0x8D7B6C, 0.35, 0.8),
    "trim": (0xF39A1D, 0.45, 0.0),
    "white": (0xE8E9E6, 0.6, 0.0),
    "grey": (0x7E868B, 0.7, 0.0),
    "slate": (0x3A444C, 0.6, 0.0),
    "red": (0xC23A28, 0.5, 0.0),
    "rust": (0x7C4A33, 0.9, 0.0),
    "tidal": (0x4A4B3E, 0.8, 0.0),
    "wood": (0x8E6E4A, 0.8, 0.0),
    "canvas": (0xEDE6D6, 0.85, 0.0),
    "far-stripes": (0xEEB389, 0.5, 0.0),
    "far-rock": (0x7F8B8E, 1.0, 0.0),
    "far-turf": (0x70867B, 1.0, 0.0),
    # Drawn unlit by a consumer: see the descriptor's `light`.
    "light": (0xFFFFFF, 1.0, 0.0),
    "light-warm": (0xFFE2A8, 1.0, 0.0),
    "light-red": (0xFF2A1C, 1.0, 0.0),
    "light-teal": (0x2FE0CC, 1.0, 0.0),
}

C = {}


def use_common(namespace):
    C.update({name: namespace[name] for name in ("periodic_noise", "normal_map")})


def rgb(value):
    return np.array([(value >> shift & 255) / 255 for shift in (16, 8, 0)])


def noise(size, cells, seed, octaves=3, stretch=(1, 1)):
    """Tiling noise, 0 to 1 about a half."""
    total, weight, amp = np.zeros((size, size)), 0.0, 1.0
    for octave in range(octaves):
        c = cells * 2**octave
        total += amp * C["periodic_noise"](size, (max(1, int(c * stretch[0])), max(1, int(c * stretch[1]))), seed + octave)
        weight += amp
        amp *= 0.55
    return total / weight


def grid(size):
    """Pixel centres in [0, 1), x to the right and y down."""
    t = (np.arange(size) + 0.5) / size
    return np.meshgrid(t, t)


def band(x, at, half, soft):
    """1 within ``half`` of ``at``, falling to 0 within ``soft`` beyond."""
    return np.clip(1 - (np.abs(x - at) - half) / soft, 0, 1)


def blend(image, colour, share):
    share = np.clip(share, 0, 1)[..., None]
    return image * (1 - share) + (rgb(colour) if isinstance(colour, int) else colour) * share


def pick(palette, values):
    """A colour between the palette's for every value in [0, 1]."""
    palette = np.array([rgb(value) for value in palette])
    at = np.clip(values, 0, 0.9999) * (len(palette) - 1)
    low = np.floor(at).astype(int)
    share = (at - low)[..., None]
    return palette[low] * (1 - share) + palette[low + 1] * share


def road(name, size):
    """A road's colour and height (texels); x across from left to right, the way ahead up."""
    x, y = grid(size)
    ahead = 1 - y
    if name == "tarmac":
        grain = noise(size, 150, 11, 2)
        fine = np.random.RandomState(12).rand(size, size)
        blotch = noise(size, 5, 14, 4)
        image = pick((0x4A4F57, 0x575C64, 0x656A71), 0.5 + 1.1 * (blotch - 0.5) + 0.5 * (grain - 0.5) + 0.16 * (fine - 0.5))
        # Where cars drive the slabs are darker with rubber, and a little smoother.
        lane = np.maximum(band(x, 0.34, 0.05, 0.09), band(x, 0.66, 0.05, 0.09))
        streak = noise(size, 40, 17, 2, stretch=(1, 0.05))
        image = image * (1 - 0.26 * lane * (0.55 + 0.9 * streak))[..., None]
        part = (ahead * 2) % 1
        # A joint every 8 m, filled with tar: a hand wide with a worn edge. Thinner and blacker it is one dark row of pixels from
        # the chase camera, and looks like a fault of the drawing.
        wide = 0.007 + 0.006 * (noise(size, 40, 15, 2) - 0.5)
        joint = np.maximum(band(part, 0, wide, 0.006), band(part, 1, wide, 0.006))
        image = blend(image, 0x383D44, 0.75 * joint)
        worn = np.clip(0.80 + 1.5 * (noise(size, 34, 19, 3) - 0.36), 0, 1)
        for side in (0, 1):
            edge = np.abs(side - x)
            image = blend(image, 0xF39A1D, band(edge, 0.017, 0.015, 0.0015) * worn)
            image = blend(image, 0x2E3238, band(edge, 0.0355, 0.0015, 0.001))
            image = blend(image, 0xE9EAE6, band(edge, 0.0455, 0.0065, 0.0012) * worn)
        # Two dashes and an arrow head between them, all pointing the way.
        dash = band(x, 0.5, 0.0055, 0.0012) * band((ahead * 2) % 1, 0.5, 0.2, 0.002)
        image = blend(image, 0xE9EAE6, dash * worn)
        height = 1.5 * grain + 1.1 * fine - 0.8 * lane - 1.2 * joint
        return image, height
    bend = 0.02 * (noise(size, 2, 21, 2) - 0.5)
    rut = np.maximum(band(x + bend, 0.33, 0.03, 0.06), band(x + bend, 0.67, 0.03, 0.06))
    clods = noise(size, 34, 23, 4)
    ripple = noise(size, 30, 27, 2, stretch=(0.25, 1.4))
    blotch = noise(size, 4, 25, 3)
    fine = np.random.RandomState(26).rand(size, size)
    image = pick((0x8E6236, 0xA97845, 0xBE8D57, 0xD0A26C), 0.45 + 1.3 * (clods - 0.5) + 0.7 * (blotch - 0.5) - 0.28 * rut + 0.25 * (ripple - 0.5) * rut + 0.12 * (fine - 0.5))
    pebbles = np.clip((noise(size, 128, 29, 1) - 0.8) / 0.1, 0, 1) * (1 - 0.8 * rut)
    image = blend(image, 0xC9BBA2, 0.4 * pebbles)
    height = 7.0 * clods - 3.5 * rut + 2.2 * ripple * rut + 3.0 * pebbles + 0.8 * fine
    for side in (0, 1):
        edge = np.abs(side - x)
        kerb = band(edge, 0.016, 0.016, 0.004)
        dust = np.clip(0.95 - 1.1 * np.clip(noise(size, 12, 31, 4) - 0.42, 0, 1), 0, 1)
        image = blend(image, 0xF39A1D, kerb * dust)
        height = height * (1 - kerb) + 6.0 * kerb
    return image, height


def cell(name, size):
    """A repeating cell's colour and height (texels)."""
    x, y = grid(size)
    if name == "concrete":
        blotch, grain = noise(size, 4, 37, 4), noise(size, 60, 41, 2)
        image = pick((0x8D959A, 0x9FA7AB, 0xB0B7BA), 0.5 + 1.0 * (blotch - 0.5) + 0.35 * (grain - 0.5))
        run = noise(size, 26, 43, 2, stretch=(1, 0.08))
        image = image * (1 - 0.16 * np.clip(run - 0.45, 0, 1) * 2)[..., None]
        joint = np.maximum(band((y * 2) % 1, 0, 0.003, 0.004), band((y * 2) % 1, 1, 0.003, 0.004))
        joint = np.maximum(joint, np.maximum(band((x * 2) % 1, 0, 0.003, 0.004), band((x * 2) % 1, 1, 0.003, 0.004)))
        holes = np.zeros((size, size))
        for hx in (0.125, 0.375, 0.625, 0.875):
            for hy in (0.125, 0.375, 0.625, 0.875):
                holes = np.maximum(holes, np.clip(1 - (np.hypot(x - hx, y - hy) - 0.005) / 0.003, 0, 1))
        image = blend(image, 0x5C6469, 0.6 * np.maximum(joint, holes))
        return image, 1.6 * grain + 1.2 * blotch - 3.0 * joint - 3.0 * holes
    if name == "rock":
        warp = 0.15 * (noise(size, 2, 51, 4) - 0.5) + 0.05 * np.sin(2 * np.pi * (2 * y + 0.2)) + 0.02 * np.sin(2 * np.pi * 5 * y)
        beds = 9
        row = (y + warp) * beds
        index = np.floor(row).astype(int) % beds
        tone = np.random.RandomState(53).rand(beds)[index]
        rough, crack = noise(size, 9, 55, 4), noise(size, 16, 57, 2, stretch=(2.2, 0.35))
        image = pick((0x7E6A55, 0x9A8267, 0xB39A7A, 0xC4AD8C), 0.42 + 0.5 * (tone - 0.5) + 1.1 * (rough - 0.5))
        fy = row % 1
        shadow = np.clip(1 - fy / 0.16, 0, 1) + 0.6 * np.clip(1 - (1 - fy) / 0.10, 0, 1)
        split = np.clip((crack - 0.68) / 0.08, 0, 1)
        image = image * (1 - 0.17 * np.clip(shadow, 0, 1) * np.clip(2.4 * noise(size, 6, 59, 2) - 0.6, 0, 1))[..., None] * (1 - 0.1 * split)[..., None]
        return image, 16.0 * rough + 5.0 * tone - 5.0 * np.clip(shadow, 0, 1) - 4.0 * split
    if name == "turf":
        clumps, dabs = noise(size, 5, 61, 3), noise(size, 40, 63, 2)
        image = pick((0x56702F, 0x6E8A3A, 0x8AA24C, 0xA6B061), 0.5 + 1.2 * (clumps - 0.5) + 0.9 * (dabs - 0.5))
        return image, 4.0 * dabs + 2.0 * clumps
    if name == "sand":
        ripple = 0.5 + 0.5 * np.sin(2 * np.pi * (y * 14 + 1.6 * (noise(size, 3, 71, 3) - 0.5) * 2))
        blotch = noise(size, 4, 73, 3)
        image = pick((0xCDB286, 0xDCC59B, 0xE8D5AF), 0.35 + 0.8 * (blotch - 0.5) + 0.35 * ripple)
        return image, 2.6 * ripple + 2.0 * noise(size, 50, 75, 2)
    if name == "panel":
        fx, fy = (x * 4) % 1, (y * 2) % 1
        joint = np.maximum(np.maximum(band(fx, 0, 0.012, 0.012), band(fx, 1, 0.012, 0.012)), np.maximum(band(fy, 0, 0.006, 0.006), band(fy, 1, 0.006, 0.006)))
        image = pick((0x5A656D, 0x66727A, 0x727D85), noise(size, 3, 81, 4))
        return blend(image, 0x2D353B, 0.8 * joint), -3.0 * joint
    if name == "planks":
        count = 12
        board = np.floor(x * count).astype(int) % count
        tone = np.random.RandomState(91).rand(count)[board]
        image = pick((0x8A6B47, 0x9E7D55, 0xB08F66), 0.3 + 0.4 * tone + 0.6 * (noise(size, 5, 93, 4, stretch=(8, 1)) - 0.5) * 2)
        fx = (x * count) % 1
        line = np.maximum(band(fx, 0, 0.04, 0.05), band(fx, 1, 0.04, 0.05))
        return image * (1 - 0.55 * line)[..., None], -4.0 * line
    if name == "carbon":
        n = 16
        u, w = (x * n) % 1, (y * n) % 1
        over = (np.floor(x * n) + np.floor(y * n)).astype(int) % 2
        sheen = np.where(over, np.sin(np.pi * u), np.sin(np.pi * w))
        return pick((0x15181B, 0x23282C, 0x30363B), 0.15 + 0.6 * sheen), 1.5 * sheen
    raise ValueError(name)


# Five by seven dots, for the numbers.
FIGURES = {
    "1": ("00100", "01100", "10100", "00100", "00100", "00100", "11111"),
    "2": ("01110", "10001", "00001", "00110", "01000", "10000", "11111"),
    "3": ("11110", "00001", "00001", "01110", "00001", "00001", "11110"),
    "4": ("00010", "00110", "01010", "10010", "11111", "00010", "00010"),
    "5": ("11111", "10000", "11110", "00001", "00001", "10001", "01110"),
}


def decal(name, width, height):
    x, y = np.meshgrid((np.arange(width) + 0.5) / width, (np.arange(height) + 0.5) / height)
    if name == "stripes":
        # Seamless along: two bars a repeat, slanting the way of the traffic.
        bar = (x * 4 - y * 0.9) % 1
        image = np.ones((height, width, 3)) * rgb(0xF07A18)
        image = blend(image, 0xEDEEEA, band(bar, 0.5, 0.24, 0.012))
        image = blend(image, 0x3A444C, np.maximum(band(y, 0, 0.05, 0.02), band(y, 1, 0.07, 0.02)))
        return image * (0.9 + 0.12 * np.sin(np.pi * y))[..., None]
    if name == "chequer":
        dark = (np.floor(x * 16) + np.floor(y * 4)).astype(int) % 2 == 0
        return np.where(dark[..., None], rgb(0x16191C), rgb(0xEFF0EC))
    if name == "chevron":
        image = np.ones((height, width, 3)) * rgb(0x1B2733)
        arm = (x * 4 + np.abs(y - 0.5) * 1.7) % 1
        inside = (np.abs(y - 0.5) < 0.42) & (x > 0.02) & (x < 0.98)
        image = blend(image, 0xF4BE1E, band(arm, 0.5, 0.21, 0.02) * inside)
        rim = np.maximum(band(np.minimum(x, 1 - x) * 2, 0, 0.02, 0.01), band(np.minimum(y, 1 - y), 0, 0.02, 0.01))
        return blend(image, 0xEDEEEA, rim)
    if name == "tread":
        image = np.ones((height, width, 3)) * rgb(0x232527)
        slant = (x * 16 + np.abs(y - 0.5) * 3) % 1
        cut = band(slant, 0.5, 0.1, 0.05) * (np.abs(y - 0.5) > 0.1)
        for at in (0.28, 0.72):
            cut = np.maximum(cut, band(y, at, 0.03, 0.02))
        return blend(image, 0x0E0F10, cut)
    if name == "grille":
        image = np.ones((height, width, 3)) * rgb(0x0F1113)
        bars = band((y * 9) % 1, 0.5, 0.16, 0.08)
        return blend(image, 0x34383C, bars)
    if name.startswith("number-"):
        image = np.ones((height, width, 3)) * rgb(0xEFF0EC)
        figure = np.array([[int(c) for c in row] for row in FIGURES[name[-1]]])
        column, row = np.floor((x - 0.22) / 0.56 * 5).astype(int), np.floor((y - 0.12) / 0.76 * 7).astype(int)
        inside = (column >= 0) & (column < 5) & (row >= 0) & (row < 7)
        on = np.zeros((height, width), bool)
        on[inside] = figure[row[inside], column[inside]] == 1
        image[on] = rgb(0x1B2733)
        return image
    if name == "crowd":
        # Rows of people: a head over a coat, a dark row between.
        image = np.ones((height, width, 3)) * rgb(0x3A444C)
        random = np.random.RandomState(101)
        coats = (0xF06A1E, 0x1488A6, 0xF4BE1E, 0xDCE0E0, 0x2F7A45, 0xC23A28, 0x5B2A4A, 0x7E868B)
        skins = (0xE3B18C, 0xC58C64, 0x8E5D3E, 0xF0C8A6)
        rows, columns = 4, 22
        for r in range(rows):
            for c in range(columns):
                if random.rand() < 0.12:
                    continue
                cx, foot = (c + 0.5 + random.uniform(-0.15, 0.15)) / columns, (r + 1) / rows
                tall = random.uniform(0.8, 0.98) / rows
                body = (np.abs(x - cx) < 0.36 / columns) & (y < foot) & (y > foot - 0.62 * tall)
                image[body] = rgb(coats[random.randint(len(coats))]) * random.uniform(0.85, 1.0)
                head = np.hypot((x - cx) * 2, y - (foot - 0.8 * tall)) < 0.17 * tall
                image[head] = rgb(skins[random.randint(len(skins))])
        return image
    if name == "windows":
        image = np.ones((height, width, 3)) * rgb(0xE8E9E6)
        pane = (np.abs((x * 6) % 1 - 0.5) < 0.4) & (np.abs(y - 0.5) < 0.34)
        image[pane] = (rgb(0x274050) + (1 - y)[..., None] * 0.25)[pane]
        return image
    raise ValueError(name)


def swatch(name):
    """The pixel rectangle of a paint, or of a cell's mean colour."""
    index = (list(PAINTS) + list(CELLS)).index(name)
    x, y, edge, columns = SWATCHES
    return x + index % columns * edge, y + index // columns * edge, edge


def halve(page):
    return (page[0::2, 0::2] + page[1::2, 0::2] + page[0::2, 1::2] + page[1::2, 1::2]) / 4


def paint():
    """The base colour page, the normal page and the packed roughness and metalness page, as top-down RGB in [0, 1]."""
    colour = np.ones((EDGE, EDGE, 3)) * 0.4
    normal = np.ones((EDGE, EDGE, 3)) * np.array([0.5, 0.5, 1.0])
    packed = np.ones((EDGE, EDGE, 3)) * np.array([1.0, 0.9, 0.0])
    wrap = ((GUTTER, GUTTER), (GUTTER, GUTTER), (0, 0))
    for name, (x, y, width, height, *_, roughness) in {**ROADS, **CELLS}.items():
        inner, relief = (road if name in ROADS else cell)(name, width - 2 * GUTTER)
        colour[y:y + height, x:x + width] = np.pad(inner, wrap, mode="wrap")
        normal[y:y + height, x:x + width] = np.pad(C["normal_map"](relief, 0.5), wrap, mode="wrap")
        packed[y:y + height, x:x + width, 1] = roughness
        if name in CELLS:
            sx, sy, edge = swatch(name)
            colour[sy:sy + edge, sx:sx + edge] = inner.mean((0, 1))
            packed[sy:sy + edge, sx:sx + edge, 1] = roughness
    for name, (x, y, width, height, roughness) in DECALS.items():
        inner = decal(name, width - 2 * GUTTER, height - 2 * GUTTER)
        around = np.pad(inner, ((0, 0), (GUTTER, GUTTER), (0, 0)), mode="wrap" if name in ("stripes", "tread", "chequer") else "edge")
        colour[y:y + height, x:x + width] = np.pad(around, ((GUTTER, GUTTER), (0, 0), (0, 0)), mode="edge")
        packed[y:y + height, x:x + width, 1] = roughness
    for name, (value, roughness, metal) in PAINTS.items():
        sx, sy, edge = swatch(name)
        colour[sy:sy + edge, sx:sx + edge] = rgb(value)
        packed[sy:sy + edge, sx:sx + edge] = (1.0, roughness, metal)
    # The normal map ships at half the size, which the kits' encoder caps it at; the packed page holds flat areas only.
    return np.clip(colour, 0, 1), halve(normal), packed[2::4, 2::4]
