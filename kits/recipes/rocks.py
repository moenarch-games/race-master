"""The rocks of one land: `formations` shapes them, `formation_skins` colours them, and here both are baked
onto light meshes that share one picture of colour, one of relief and one of shade and roughness.

``arguments``: `schemaVersion`, `land`, `texture` (the picture's width; it is half as high), `voxel` (metres),
`samples`. The run writes each rock at every level as a mesh named ``<rock>/<level>``.
"""
import math

import bpy
import numpy as np

RECIPE = "race-master-rocks-v1"
# What share of the triangles each level has, and of the first one's picture, by length.
LEVELS = ((1.0, 1.0), (0.26, 0.5), (0.07, 0.25))

# name: (kind, seed, (long, wide, high) in metres, triangles)
LANDS = {
    "sea": {
        "stack-1": ("stack", 1, (17, 15, 32), 3600),
        "stack-2": ("stack", 12, (22, 18, 24), 3600),
        "stack-3": ("stack", 24, (15, 13, 37), 3000),
        "arch-1": ("arch", 34, (50, 18, 28), 5200),
        "arch-2": ("arch", 46, (38, 15, 20), 4200),
        "islet-1": ("islet", 4, (46, 36, 19), 5200),
        "islet-2": ("islet", 56, (34, 30, 13), 4200),
        "skerry-1": ("skerry", 67, (24, 15, 5), 2200),
        "skerry-2": ("skerry", 78, (15, 11, 7), 1800),
    },
    "canyon": {
        "hoodoo-1": ("hoodoo", 5, (22, 14, 26), 4000),
        "hoodoo-2": ("hoodoo", 16, (14, 12, 34), 3200),
        "fin-1": ("fin", 6, (50, 14, 24), 5200),
        "fin-2": ("fin", 27, (36, 12, 32), 4600),
        "arch-1": ("arch", 38, (54, 16, 30), 5400),
        "butte": ("islet", 49, (48, 40, 30), 5600),
        "boulder-1": ("boulder", 7, (9, 7, 6), 1200),
        "boulder-2": ("boulder", 18, (6, 5, 4), 900),
        "boulder-3": ("skerry", 29, (18, 12, 5), 1800),
    },
    "snow": {
        "crag-1": ("crag", 8, (44, 24, 27), 5200),
        "crag-2": ("crag", 19, (30, 22, 36), 4600),
        "crag-3": ("crag", 30, (54, 26, 18), 5200),
        "tor-1": ("fin", 41, (30, 13, 15), 4000),
        "ledge-1": ("skerry", 52, (26, 16, 6), 2200),
        "boulder-1": ("boulder", 63, (10, 8, 7), 1300),
        "boulder-2": ("boulder", 74, (7, 6, 4.5), 1000),
        "boulder-3": ("boulder", 85, (5, 4, 3.5), 800),
    },
}


def alone(*things):
    bpy.ops.object.select_all(action="DESELECT")
    for thing in things:
        thing.select_set(True)
    bpy.context.view_layer.objects.active = things[-1]


def copied(thing, name):
    copy = thing.copy()
    copy.data = thing.data.copy()
    copy.name = copy.data.name = name
    bpy.context.collection.objects.link(copy)
    return copy


def fewer(thing, triangles):
    now = sum(len(face.vertices) - 2 for face in thing.data.polygons)
    if now <= triangles:
        return
    less = thing.modifiers.new("fewer", "DECIMATE")
    less.ratio = triangles / now
    alone(thing)
    bpy.ops.object.modifier_apply(modifier="fewer")


def under(thing, low):
    """Leaves out what lies deep under the ground, which nobody sees."""
    places = np.empty(len(thing.data.vertices) * 3, "f4")
    thing.data.vertices.foreach_get("co", places)
    deep = places.reshape(-1, 3)[:, 2] < low
    import bmesh

    mesh = bmesh.new()
    mesh.from_mesh(thing.data)
    mesh.verts.ensure_lookup_table()
    gone = [face for face in mesh.faces if all(deep[corner.index] for corner in face.verts)]
    bmesh.ops.delete(mesh, geom=gone, context="FACES")
    mesh.to_mesh(thing.data)
    mesh.free()


def unwrap(lows):
    """Lays all levels of all rocks on one sheet, each as large as its level says."""
    for low in lows:
        low.data.uv_layers.new(name="UVMap")
    alone(*lows)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(62), island_margin=0.0, area_weight=0.6, scale_to_bounds=False)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode="OBJECT")
    for low in lows:
        size = LEVELS[int(low.name.rsplit("/", 1)[1])][1]
        at = np.empty(len(low.data.loops) * 2, "f4")
        low.data.uv_layers.active.data.foreach_get("uv", at)
        low.data.uv_layers.active.data.foreach_set("uv", at * size)
    alone(*lows)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(margin=0.0016, rotate=True, shape_method="CONCAVE", margin_method="FRACTION")
    bpy.ops.object.mode_set(mode="OBJECT")


def metres(low):
    """How many metres of rock the sheet's width would cover on this one."""
    mesh = low.data
    mesh.calc_loop_triangles()
    places = np.empty(len(mesh.vertices) * 3, "f4")
    mesh.vertices.foreach_get("co", places)
    at = np.empty(len(mesh.loops) * 2, "f4")
    mesh.uv_layers.active.data.foreach_get("uv", at)
    corners, loops = (np.empty(len(mesh.loop_triangles) * 3, "i4") for _ in range(2))
    mesh.loop_triangles.foreach_get("vertices", corners)
    mesh.loop_triangles.foreach_get("loops", loops)
    a, b, c = places.reshape(-1, 3)[corners.reshape(-1, 3)].transpose(1, 0, 2)
    rock = np.linalg.norm(np.cross(b - a, c - a), axis=1).sum()
    a, b, c = at.reshape(-1, 2)[loops.reshape(-1, 3)].transpose(1, 0, 2)
    sheet = np.abs((b - a)[:, 0] * (c - a)[:, 1] - (b - a)[:, 1] * (c - a)[:, 0]).sum()
    return float(np.sqrt(rock / sheet))


def bake(lows, highs, size, samples):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.use_denoising = False
    if scene.world is None:
        scene.world = bpy.data.worlds.new("world")
    scene.world.light_settings.distance = 9.0
    pictures = {}
    materials = [high.data.materials[0] for high in highs]
    for name, how, count in (("color", "DIFFUSE", 4), ("normal", "NORMAL", 4), ("rough", "ROUGHNESS", 2), ("shade", "AO", samples)):
        image = bpy.data.images.new(name, size, size, alpha=False, float_buffer=True)
        image.colorspace_settings.name = "Non-Color"
        image.generated_color = (0.5, 0.5, 1, 1) if name == "normal" else (0.3, 0.3, 0.3, 1)
        scene.cycles.samples = count
        target = bpy.data.materials.new(f"target-{name}")
        target.use_nodes = True
        node = target.node_tree.nodes.new("ShaderNodeTexImage")
        node.image = image
        target.node_tree.nodes.active = node
        for low, high in zip(lows, highs):
            for other in lows + highs:
                other.hide_render = other not in (low, high)
            low.data.materials.clear()
            low.data.materials.append(target)
            for ray in ("visible_diffuse", "visible_shadow", "visible_glossy"):
                setattr(low, ray, False)
            alone(high, low)
            more = {"pass_filter": {"COLOR"}} if how == "DIFFUSE" else {}
            # A coarser level lies farther from the rock it stands for.
            off = (0.9, 1.8, 3.4)[int(low.name.rsplit("/", 1)[1])]
            bpy.ops.object.bake(type=how, use_selected_to_active=True, cage_extrusion=off, max_ray_distance=off * 2.4, margin=6, use_clear=False, **more)
        values = np.empty(size * size * 4, "f4")
        image.pixels.foreach_get(values)
        pictures[name] = np.clip(values.reshape(size, size, 4)[:, :, :3], 0, 1)
        print("baked", name, flush=True)
    assert materials
    return pictures


def picture(name, values, size, colour=False):
    image = bpy.data.images.new(name, size, size, alpha=False)
    if not colour:
        image.colorspace_settings.name = "Non-Color"
    full = values.shape[0]
    if size < full:
        k = full // size
        values = values.reshape(size, k, size, k, 3).mean((1, 3))
    if colour:
        values = np.where(values <= 0.0031308, values * 12.92, 1.055 * np.maximum(values, 1e-6) ** (1 / 2.4) - 0.055)
    image.pixels.foreach_set(np.concatenate([values, np.ones((size, size, 1))], -1).astype("f4").ravel())
    image.pack()
    return image


def coat(land, pictures, size):
    """The one material the game draws. Shade is also laid into the colour, lightly: the game has no light
    that reaches into cracks."""
    shade = pictures["shade"][:, :, :1]
    color = pictures["color"] * (0.45 + 0.55 * np.clip(shade * 1.15, 0, 1))
    packed = np.concatenate([shade, pictures["rough"][:, :, :1], np.zeros_like(shade)], -1)
    normal = pictures["normal"]
    made = bpy.data.materials.new(f"rocks-{land}")
    made.use_nodes = True
    nodes, links = made.node_tree.nodes, made.node_tree.links
    shader = next(node for node in nodes if node.type == "BSDF_PRINCIPLED")

    def shown(image):
        node = nodes.new("ShaderNodeTexImage")
        node.image = image
        return node.outputs["Color"]

    links.new(shown(picture("color", color, size, True)), shader.inputs["Base Color"])
    split = nodes.new("ShaderNodeSeparateColor")
    links.new(shown(picture("orm", packed, size // 4)), split.inputs[0])
    links.new(split.outputs[1], shader.inputs["Roughness"])
    links.new(split.outputs[2], shader.inputs["Metallic"])
    relief = nodes.new("ShaderNodeNormalMap")
    links.new(shown(picture("normal", normal, size)), relief.inputs["Color"])
    links.new(relief.outputs[0], shader.inputs["Normal"])
    return made


def rocks(land, size, voxel, samples, formations, skins, wanted=None):
    """Every rock of the land at every level: {name/level: object}, and what a game needs to know."""
    lows, highs, facts = [], [], {}
    for name, (kind, seed, box, triangles) in LANDS[land].items():
        if wanted and name not in wanted:
            continue
        places, quads, beds = formations["surface"](kind, seed, box, voxel if max(box) > 12 else voxel / 2)
        mesh = bpy.data.meshes.new(f"{name}.high")
        mesh.from_pydata(places.tolist(), [], quads.tolist())
        mesh.materials.append(skins["skin"](land, name, beds, box[2]))
        mesh.shade_smooth()
        high = bpy.data.objects.new(f"{name}.high", mesh)
        bpy.context.collection.objects.link(high)
        # Each level from the rock itself: one that is made from the level before tears.
        for level, (share, _) in enumerate(LEVELS):
            low = copied(high, f"{name}/{level}")
            under(low, -2.0)
            fewer(low, int(triangles * share))
            low.data.shade_smooth()
            lows.append(low)
            highs.append(high)
        seen = places[places[:, 2] > -0.5]
        facts[name] = {
            "radius": round(float(np.hypot(seen[:, 0], seen[:, 1]).max()), 2),
            "high": round(float(places[:, 2].max()), 2),
            "kind": kind,
        }
        print("shaped", name, facts[name], flush=True)
    unwrap(lows)
    sheet = round(metres(lows[0]), 1)
    pictures = bake(lows, highs, size, samples)
    dress = coat(land, pictures, size)
    for high in dict.fromkeys(highs):
        bpy.data.objects.remove(high)
    made = {}
    for low in lows:
        low.hide_render = False
        low.data.materials.clear()
        low.data.materials.append(dress)
        made[low.name] = low
        facts[low.name.rsplit("/", 1)[0]].setdefault("triangles", []).append(sum(len(face.vertices) - 2 for face in low.data.polygons))
    return made, facts, sheet


def generate(output_path, arguments, inputs):
    if set(arguments) != {"schemaVersion", "land", "texture", "voxel", "samples"} or arguments["schemaVersion"] != 1 or arguments["land"] not in LANDS:
        raise ValueError("rocks take {schemaVersion: 1, land, texture, voxel, samples}")
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    made, facts, sheet = rocks(arguments["land"], arguments["texture"], arguments["voxel"], arguments["samples"], inputs.load_source("formations"), inputs.load_source("skins"))
    alone(*made.values())
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=True, export_yup=True, export_texcoords=True, export_normals=True,
        # The game works the tangents out as it loads; tiny triangles would have none here.
        export_tangents=False, export_vertex_color="NONE", export_image_format="AUTO", export_animations=False, export_skins=False,
        export_morph=False, export_cameras=False, export_lights=False, export_extras=False)  # fmt: skip
    return {"recipe": RECIPE, "unit": "meter", "axes": "right-handed-y-up", "sheetMetres": sheet, "rocks": facts}
