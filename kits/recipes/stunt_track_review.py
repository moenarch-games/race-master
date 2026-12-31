"""Review images of the stunt-track kit (kits/stunt-track-kit.md#review), straight from its recipes:

    <blender> -b --factory-startup -P kits/recipes/stunt_track_review.py -- <out dir> <view> ...

Views: ``pieces`` (every piece of track, named), ``join-<n>`` (JOINS: chains whose joins matter, from the road), ``car-chase``,
``car-front``, ``skins``, ``levels`` (the car's three levels), ``gates``, ``coast``, ``harbour`` and ``below`` (a road from the
water). Nothing here is part of a release.
"""
import math
import os
import runpy
import sys

import bpy
from mathutils import Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
# kit_common.py is asset-tooling's, whose checkout lies beside this repository (kits/README.md).
SHARED = os.path.join(HERE, "..", "..", "..", "asset-tooling", "adapters", "blender")
AXES = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))
# Pieces in a row with the surface and rails of each: t(armac) or d(irt), r for rails; the camera stands on the first.
JOINS = (
    ("straight tr", "gate dr", "bank-2-r dr", "straight tr"),
    ("straight-2 t", "wall-bend-l tr", "straight tr"),
    ("straight-2 tr", "loop-r tr", "straight t"),
    ("straight t", "climb-in tr", "climb dr", "climb-out dr", "fall-in t", "fall tr", "fall-out t"),
    ("straight tr", "chicane-r t", "boost tr", "bowl-l tr"),
    ("straight-2 t", "jump-2 t", "ess-r dr"),
    ("straight d", "dip dr", "hump tr", "bend-2-l t"),
    ("straight-2 tr", "wall-r tr", "narrow t", "finish tr"),
)
turned = lambda angle: Matrix.Rotation(angle, 4, "Y")
shift = Matrix.Translation
KIT = {}


def load():
    kit, atlas = [runpy.run_path(os.path.join(HERE, name)) for name in ("stunt_track_kit.py", "stunt_track_atlas.py")]
    common = runpy.run_path(os.path.join(SHARED, "kit_common.py"))
    atlas["use_common"](common)
    kit["use_common"](common)
    kit["use_atlas"](atlas)
    kit["use_pieces"](runpy.run_path(os.path.join(HERE, "track_pieces.py")))
    KIT.update(kit=kit, images=kit["pages"](), made={})


def model(family, name, level=0):
    """A hidden original of a part, built when first asked for."""
    if (family, name, level) not in KIT["made"]:
        objects, _ = KIT["kit"]["build"](family, bpy.context.scene.collection, KIT["images"], levels=(level,), wanted=(name,))
        obj = objects[f"{name}/{level}"]
        obj.hide_render = True
        KIT["made"][family, name, level] = obj
        if "light" in name or "lamp" in name or name.startswith("mark."):
            obj.data.materials[0] = shining()
    return KIT["made"][family, name, level]


def shining():
    found = bpy.data.materials.get("shining")
    if found:
        return found
    made = bpy.data.materials.new("shining")
    made.use_nodes = True
    tree = made.node_tree
    page, glow = tree.nodes.new("ShaderNodeTexImage"), tree.nodes.new("ShaderNodeEmission")
    page.image = KIT["images"]["colour"]
    tree.links.new(page.outputs["Color"], glow.inputs["Color"])
    tree.links.new(glow.outputs["Emission"], next(n for n in tree.nodes if n.type == "OUTPUT_MATERIAL").inputs["Surface"])
    return made


def put(family, name, place, level=0):
    obj = model(family, name, level).copy()
    obj.hide_render = False
    bpy.context.scene.collection.objects.link(obj)
    obj.matrix_world = AXES @ place @ AXES.inverted()


def track(piece, place, dirt=False, rails=True):
    info = KIT["kit"]["T"]["all"][piece]
    parts = ["dirt" if dirt else "road", "girder"] + (["rail"] if rails and info["rails"] else []) + (["pad", "pad-light"] if info["pads"] else [])
    for part in parts:
        put(piece, part, place)
    x, y, w = info["exit"]
    return place @ shift((x * 16, y * 4, -w * 16)) @ turned(-math.pi / 2 * info["turn"])


def car(place, skin="signal", level=0):
    put("car", f"car.body-{skin}", place, level)
    put("car", "car.light", place, level)
    for x in (-0.84, 0.84):
        for z in (-1.32, 1.32):
            put("car", "car.wheel", place @ shift((x, 0.34, z)), level)


def stage(width, height, lens=35, sea=True, samples=24):
    scene = bpy.context.scene
    for obj in list(bpy.data.objects):
        bpy.data.objects.remove(obj)
    KIT.get("made", {}).clear()
    scene.render.engine = "CYCLES"
    scene.cycles.samples, scene.cycles.use_denoising, scene.cycles.device = samples, True, "CPU"
    scene.render.resolution_x, scene.render.resolution_y = width, height
    scene.render.image_settings.file_format = "JPEG"
    scene.render.image_settings.quality = 88
    world = bpy.data.worlds.new("sky")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.42, 0.6, 0.85, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.9
    scene.world = world
    light = bpy.data.lights.new("sun", "SUN")
    light.energy, light.angle = 4.2, 0.01
    sun = bpy.data.objects.new("sun", light)
    sun.rotation_euler = (math.radians(48), 0, math.radians(32))
    scene.collection.objects.link(sun)
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.lens, camera.data.clip_end = lens, 9000
    scene.collection.objects.link(camera)
    scene.camera = camera
    bpy.ops.mesh.primitive_plane_add(size=9000)
    floor = bpy.data.materials.new("floor")
    floor.use_nodes = True
    shader = floor.node_tree.nodes["Principled BSDF"]
    shader.inputs["Base Color"].default_value = (0.03, 0.16, 0.19, 1) if sea else (0.22, 0.24, 0.26, 1)
    shader.inputs["Roughness"].default_value = 0.5
    bpy.context.object.data.materials.append(floor)


def look(eye, target):
    camera = bpy.context.scene.camera
    eye, target = [Vector((p[0], -p[2], p[1])) for p in (eye, target)]
    camera.location = eye
    camera.rotation_euler = (target - eye).to_track_quat("-Z", "Y").to_euler()


def label(text, place, size=9.0):
    curve = bpy.data.curves.new("label", "FONT")
    curve.body, curve.size, curve.align_x = text, size, "CENTER"
    obj = bpy.data.objects.new("label", curve)
    paint = bpy.data.materials.get("label") or bpy.data.materials.new("label")
    paint.diffuse_color = (1, 1, 1, 1)
    curve.materials.append(paint)
    bpy.context.scene.collection.objects.link(obj)
    obj.location = (place[0], -place[2], place[1])


def pieces():
    stage(2400, 1300, 46, False, 8)
    x = z = deep = 0.0
    for name, info in KIT["kit"]["T"]["all"].items():
        xs = [f[1] for f in info["frames"]]
        zs = [f[3] for f in info["frames"]]
        wide, long = max(xs) - min(xs) + 34, max(zs) - min(zs) + 50
        if x + wide > 1120:
            x, z, deep = 0.0, z + deep, 0.0
        track(name, shift((x - min(xs) + 17, 14, z - min(zs) + 12)))
        label(name, (x + wide / 2, 14, z + long - 14 + (14 if name in ("jump-1", "jump-2", "drop") else 0)))
        x, deep = x + wide, max(deep, long)
    whole = z + deep
    look((560, 1420, whole / 2 + 330), (560, 0, whole / 2 + 10))


def join(index):
    stage(1280, 720, 26)
    place = shift((0, 24, 0))
    for step in JOINS[index]:
        name, how = step.split()
        place = track(name, place, "d" in how, "r" in how)
    look((-1.6, 27.2, -2), (0.8, 25.4, -40))


def show(view):
    if view == "pieces":
        pieces()
    elif view.startswith("join-"):
        join(int(view[5:]) - 1)
    elif view in ("car-chase", "car-front"):
        stage(1280, 720, 30)
        place = shift((0, 24, 40))
        for name in ("straight-2", "bank-3-r"):
            place = track(name, place)
        car(shift((0, 24, 12)))
        look(*(((0, 26.5, 18.8), (0, 24.9, 5)) if view == "car-chase" else ((-3.4, 25.5, 7.6), (0.4, 24.4, 12))))
    elif view == "skins":
        stage(1600, 620, 40, False)
        for i, skin in enumerate(KIT["kit"]["SKINS"]):
            car(shift((3.0 * (i - 2), 0, 0.8 * abs(i - 2))) @ turned(0.5 if i % 2 else math.pi + 0.5), skin)
        look((0, 6.5, 16.5), (0, 0.2, 0.6))
    elif view == "levels":
        stage(1600, 480, 40, False)
        for i in range(3):
            car(shift((4.0 * (i - 1), 0, 0)) @ turned(0.6), "tide", i)
        look((0, 4.0, 14.0), (0, 0.4, 0))
    elif view in ("gates", "below"):
        stage(1280, 720, 26)
        place = shift((0, 24, 0))
        for i, (name, gate) in enumerate((("start", "start"), ("gate", "check"), ("finish", "finish"))):
            put("gates", f"gate.{gate}", place @ shift((0, 0, -(48, 16, 24)[i])))
            put("gates", f"gate.{gate}-light", place @ shift((0, 0, -(48, 16, 24)[i])))
            for k in range(6):
                put("gates", "pylon.shaft", place @ shift((0, 4 * k - 24, -16)))
            put("gates", "pylon.head", place @ shift((0, 0, -16)))
            put("gates", "pylon.foot", place @ shift((0, -24, -16)))
            place = track(name, place, i == 1)
        put("gates", "sign.left", shift((-11, 24, -90)))
        put("gates", "sign.right", shift((11, 24, -40)))
        look(*(((-2, 28, 0), (0.5, 27, -60)) if view == "gates" else ((34, 7, 34), (0, 23, -52))))
    elif view == "coast":
        stage(1600, 800, 28)
        for i in range(4):
            for level in range(3):
                put("rocks", f"rock.stack-{i + 1}", shift((-90 + i * 42, 0, -70 * level)), level)
        put("rocks", "rock.arch", shift((86, 0, -10)))
        put("rocks", "bank.sand-1", shift((-30, 0, 52)))
        put("rocks", "bank.sand-2", shift((62, 0, 58)))
        put("rocks", "land.head-1", shift((-500, 0, -2100)))
        put("rocks", "land.head-2", shift((800, 0, -1700)))
        look((0, 22, 150), (0, 10, 0))
    elif view == "harbour":
        stage(1600, 800, 26)
        put("harbour", "tower.light", shift((-36, 0, 0)))
        put("harbour", "tower.light-lamp", shift((-36, 0, 0)))
        put("harbour", "tower.crane", turned(1.2))
        put("harbour", "stand.seats", shift((34, 0, 24)) @ turned(-0.4))
        put("harbour", "sea.buoy", shift((14, 0, 46)))
        put("harbour", "sea.boat", shift((-14, 0, 40)) @ turned(1.1))
        put("harbour", "wind.tower", shift((70, 0, -160)))
        put("harbour", "wind.rotor", shift((70, 74, -162.6)))
        look((0, 9, 78), (0, 16, 0))
    elif view == "marks":
        stage(1600, 800, 30)
        end = track("straight-2", shift((0, 16, 0)))
        put("marks", "mark.join", end)
        put("marks", "mark.open", end)
        track("bend-2-r", shift((0, 28, -96)))
        put("marks", "mark.fault", shift((0, 28, -96)))
        for i in range(4):
            put("marks", "mark.plumb", end @ shift((0, 4 * i - 16, 0)))
        put("marks", "mark.foot", shift((0, 0.2, -64)))
        for x in range(-1, 2):
            for z in range(4):
                put("marks", "mark.cell", shift((32 * x, 0.1, -16 - 32 * z)))
        look((62, 62, 34), (4, 12, -56))
    else:
        raise SystemExit(f"no view {view}")


out, *views = sys.argv[sys.argv.index("--") + 1:]
for one in views:
    bpy.ops.wm.read_factory_settings(use_empty=False)
    KIT.clear()
    load()
    show(one)
    bpy.context.scene.render.filepath = os.path.abspath(os.path.join(out, f"{one}.jpg"))
    bpy.ops.render.render(write_still=True)
