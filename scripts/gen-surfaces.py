#!/usr/bin/env python3
"""Makes the pictures of the sand under the sea and of the road of ice from their sources, which it
downloads, and from noise the cloud that dust and smoke are made of and the relief of stone.

    python3 scripts/gen-surfaces.py

It needs Pillow and NumPy and writes crates/race-master-client/assets/surfaces. The sources are CC0
1.0: Poly Haven's `aerial_beach_01` and ambientCG's `Ice003` and `Snow010A`.
"""

import io
import json
import pathlib
import urllib.request
import zipfile

import numpy as np
from PIL import Image, ImageFilter, ImageOps

OUT = pathlib.Path(__file__).parent.parent / "crates/race-master-client/assets/surfaces"

def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "race-master-surfaces/1.0"})
    with urllib.request.urlopen(request, timeout=120) as answer:
        return answer.read()

def polyhaven(name):
    files = json.loads(get(f"https://api.polyhaven.com/files/{name}"))
    return Image.open(io.BytesIO(get(files["Diffuse"]["1k"]["jpg"]["url"])))

def ambientcg(name, *maps):
    archive = zipfile.ZipFile(io.BytesIO(get(f"https://ambientcg.com/get?file={name}_1K-JPG.zip")))
    return [Image.open(io.BytesIO(archive.read(f"{name}_1K-JPG_{m}.jpg"))) for m in maps]

def sand():
    picture = ImageOps.grayscale(polyhaven("aerial_beach_01")).resize((512, 512), Image.LANCZOS)
    # The relief alone, the game colours it. Bright and soft: it lies under water and is seen from
    # afar.
    picture = ImageOps.autocontrast(picture, cutoff=0.5).point(lambda value: 128 + value * 0.45)
    picture.save(OUT / "sand.jpg", quality=80)

def smooth(low, high, value):
    share = np.clip((value - low) / (high - low), 0, 1)
    return share * share * (3 - 2 * share)

def wavy(side, seed, waves):
    """Noise about -1..1 that repeats: the same along a road without end."""
    dice = np.random.default_rng(seed)
    y, x = np.mgrid[0:side, 0:side] / side * 2 * np.pi
    total = np.zeros((side, side))
    for _ in range(40):
        i, j = dice.integers(-waves, waves + 1, 2)
        total += np.sin(i * x + j * y + dice.uniform(0, 2 * np.pi))
    return total / np.abs(total).max()

def ice():
    """14 m of road across and 16 m along, which repeat: worn ice between blown snow and the kerbs."""
    side = 1024
    (color,) = ambientcg("Ice003", "Color")
    (snow,) = ambientcg("Snow010A", "Color")
    cracks = np.asarray(ImageOps.grayscale(color).resize((side, side)), dtype=float) / 255
    cracks = np.clip(cracks / np.percentile(cracks, 99), 0, 1) ** 0.8
    snow = np.asarray(snow.convert("RGB").resize((side, side)), dtype=float) / 255
    across = np.abs((np.arange(side) + 0.5) / side - 0.5)[None, :] * 14
    drift = wavy(side, 3, 9)
    # Deep blue plates, their cracks pale, and paler still where nobody drives.
    deep, pale = np.array([0.30, 0.50, 0.60]), np.array([0.80, 0.92, 0.97])
    worn = 1 - smooth(0.6, 1.4, np.abs(across - 2.1))
    share = np.clip(0.18 + 0.95 * cracks + 0.13 * drift - 0.14 * worn, 0, 1)[..., None]
    picture = deep + (pale - deep) * share
    # Snow lies along the edges and in thin veils over the middle.
    lying = smooth(4.6, 6.1, across + 0.8 * drift + 0.35 * wavy(side, 8, 30))
    veil = 0.35 * smooth(0.25, 0.8, wavy(side, 5, 5) + 0.4 * wavy(side, 6, 24))
    lying = np.maximum(lying, veil * (1 - worn))[..., None]
    picture += (snow - picture) * lying
    # The kit's kerb: 0.7 m of yellow with some snow on it.
    kerb = (across > 6.28)[..., None] * (1 - 0.75 * smooth(0.0, 0.5, wavy(side, 9, 14))[..., None])
    kerb = np.broadcast_to(kerb, (side, side, 1))
    picture += (np.array([0.93, 0.60, 0.13]) - picture) * kerb
    image = Image.fromarray((np.clip(picture, 0, 1) * 255).astype("uint8"))
    image.filter(ImageFilter.UnsharpMask(1.2, 60)).save(OUT / "ice.jpg", quality=82)

    half = side // 2
    small = lambda values: np.asarray(
        Image.fromarray((np.clip(values, 0, 1) * 255).astype("uint8")).resize((half, half)), float
    ) / 255
    lies = small(np.maximum(lying, kerb)[..., 0])
    # Green is roughness and blue is metal, as glTF has them.
    rough = 0.24 + 0.30 * small(share[..., 0]) + 0.5 * lies
    packed = np.stack([np.ones_like(rough), np.clip(rough, 0, 1), np.zeros_like(rough)], axis=-1)
    image = Image.fromarray((packed * 255).astype("uint8"))
    image.save(OUT / "ice-rough.jpg", quality=80, subsampling=0)

def cloud():
    """Sixteen frames of a cloud that turns over and thins out, bright where it is solid."""
    side, frames = 256, 4
    y, x = (np.mgrid[0:side, 0:side] + 0.5) / side * 2 - 1
    far = np.hypot(x, y)
    # Noise of ever smaller waves, folded so that it is round above and creased below. It goes over
    # into another while the cloud grows out of its middle.
    billows = [
        sum(np.abs(wavy(side, 20 + 10 * i + k, 2 ** (k + 1))) * 0.55**k for k in range(4))
        for i in range(3)
    ]
    billows = [noise / np.percentile(noise, 98) for noise in billows]
    sheet = np.zeros((frames * side, frames * side))
    for i in range(frames**2):
        age = i / (frames**2 - 1)
        first = min(int(age * 2), 1)
        noise = billows[first] + (billows[first + 1] - billows[first]) * smooth(0, 1, age * 2 - first)
        out = far + 0.34 * (0.6 - noise) + 0.08 * wavy(side, 90, 2)
        solid = (1 - smooth(0.10, 0.86, out)) * (0.6 + 0.4 * smooth(0.1, 0.9, noise))
        # The thin parts go first.
        solid = smooth(0.25 * age, 0.25 * age + 0.8, solid) * (1 - smooth(0.78, 0.97, far))
        sheet[i // frames * side :, i % frames * side :][:side, :side] = solid
    image = Image.fromarray((np.clip(sheet, 0, 1) * 255).astype("uint8"))
    image.filter(ImageFilter.GaussianBlur(2.5)).save(OUT / "cloud.jpg", quality=85)

def stone():
    """The relief of split stone, 3.5 m of it: chips and grit, as a normal map (green up)."""
    side = 512
    rng = np.random.default_rng(11)
    # Cells about points, tiled: the edges where chips broke off.
    height = np.zeros((side, side), "f4")
    grid = np.stack(np.meshgrid(np.arange(side), np.arange(side)), -1).astype("f4") / side
    for count, loud in ((22, 1.0), (90, 0.55), (420, 0.28)):
        points, tilt = rng.random((count, 2)), rng.uniform(-1, 1, (count, 2))
        rise = rng.uniform(-0.5, 0.5, count)
        first = np.full((side, side), 9.0, "f4")
        plane = np.zeros((side, side), "f4")
        for point, lean, up in zip(points, tilt, rise):
            off = (grid - point + 0.5) % 1.0 - 0.5
            away = np.hypot(off[..., 0], off[..., 1])
            nearer = away < first
            plane = np.where(nearer, up * 0.5 + (off * lean).sum(-1) * np.sqrt(count) * 0.7, plane)
            first = np.minimum(first, away)
        height += plane * loud / np.sqrt(count) * 5
    height += wavy(side, 7, 34) * 0.10

    def blurred(of):
        return sum(np.roll(of, (y, x), (0, 1)) for y in (-1, 0, 1) for x in (-1, 0, 1)) / 9

    height = blurred(height) * 26
    across = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / 2
    down = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / 2
    normal = np.stack([-across, down, np.ones_like(height)], -1)
    normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
    picture = Image.fromarray(((normal * 0.5 + 0.5) * 255).round().astype("u1"), "RGB")
    picture.save(OUT / "stone.jpg", quality=90, subsampling=0)

OUT.mkdir(parents=True, exist_ok=True)
sand()
ice()
cloud()
stone()
