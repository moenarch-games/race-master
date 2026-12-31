"""What the rock of `formations` is made of, land by land, as Blender materials to be baked.

Colours are linear light. A skin knows the beds of its rock, so that a hard bed that juts out also has
its own colour all the way round.
"""
import bpy
import numpy as np

# rock: the colours of the beds, light and dark; crack: what lies in the cracks; top: what lies on what
# looks up (`from_`, `to`: how level it has to be; `least`: from which height); wet: how high the sea
# darkens the foot, and the green line at its edge.
SKINS = {
    "sea": dict(
        rock=[(0.50, 0.40, 0.27), (0.33, 0.245, 0.155), (0.60, 0.51, 0.37), (0.41, 0.29, 0.17), (0.27, 0.215, 0.155)],
        crack=(0.10, 0.075, 0.05), top=dict(color=[(0.075, 0.135, 0.022), (0.17, 0.20, 0.045), (0.05, 0.095, 0.02)], from_=0.62, to=0.86, least=5.0),
        wet=dict(high=1.5, color=(0.045, 0.043, 0.034), line=(0.085, 0.10, 0.028)), lichen=(0.52, 0.42, 0.13),
    ),
    "canyon": dict(
        rock=[(0.33, 0.105, 0.045), (0.24, 0.068, 0.030), (0.40, 0.165, 0.080), (0.29, 0.083, 0.036), (0.42, 0.235, 0.140)],
        crack=(0.085, 0.025, 0.013), top=dict(color=[(0.40, 0.185, 0.085), (0.46, 0.23, 0.115), (0.33, 0.14, 0.063)], from_=0.74, to=0.97, least=-9.0),
        varnish=(0.095, 0.045, 0.03),
    ),
    "snow": dict(
        rock=[(0.17, 0.165, 0.165), (0.11, 0.108, 0.112), (0.24, 0.23, 0.22), (0.14, 0.13, 0.125), (0.20, 0.185, 0.17)],
        crack=(0.035, 0.035, 0.04), top=dict(color=[(0.80, 0.84, 0.90), (0.87, 0.89, 0.92), (0.74, 0.80, 0.88)], from_=0.40, to=0.60, least=-9.0),
    ),
}


class Nodes:
    """Shader nodes by arithmetic."""

    def __init__(self, name):
        self.mat = bpy.data.materials.new(name)
        self.mat.use_nodes = True
        self.tree = self.mat.node_tree
        self.out = next(n for n in self.tree.nodes if n.type == "BSDF_PRINCIPLED")
        self.at = self.tree.nodes.new("ShaderNodeNewGeometry")
        self.x, self.y, self.z = self.apart(self.at.outputs["Position"])
        self.up = self.apart(self.at.outputs["Normal"])[2]

    def put(self, into, value):
        if isinstance(value, bpy.types.NodeSocket):
            self.tree.links.new(value, into)
        elif isinstance(value, tuple) and len(value) == 3 and len(into.default_value) == 4:
            into.default_value = (*value, 1)
        else:
            into.default_value = value

    def apart(self, vector):
        n = self.tree.nodes.new("ShaderNodeSeparateXYZ")
        self.put(n.inputs[0], vector)
        return n.outputs

    def math(self, how, a, b=0.0, clamp=False):
        n = self.tree.nodes.new("ShaderNodeMath")
        n.operation, n.use_clamp = how, clamp
        self.put(n.inputs[0], a)
        self.put(n.inputs[1], b)
        return n.outputs[0]

    def noise(self, metres, detail=4.0, squeeze=(1, 1, 1), rough=0.55):
        n = self.tree.nodes.new("ShaderNodeTexNoise")
        m = self.tree.nodes.new("ShaderNodeVectorMath")
        m.operation = "MULTIPLY"
        self.put(m.inputs[0], self.at.outputs["Position"])
        m.inputs[1].default_value = tuple(s / metres for s in squeeze)
        self.put(n.inputs["Vector"], m.outputs[0])
        n.inputs["Scale"].default_value = 1.0
        n.inputs["Detail"].default_value = detail
        n.inputs["Roughness"].default_value = rough
        return n.outputs[0]

    def step(self, value, low, high):
        n = self.tree.nodes.new("ShaderNodeMapRange")
        n.interpolation_type = "SMOOTHSTEP"
        for i, x in enumerate((value, low, high, 0.0, 1.0)):
            self.put(n.inputs[i], x)
        return n.outputs[0]

    def mix(self, share, a, b, how="MIX"):
        n = self.tree.nodes.new("ShaderNodeMix")
        n.data_type, n.blend_type = "RGBA", how
        self.put(n.inputs[0], share)
        self.put(n.inputs[6], a)
        self.put(n.inputs[7], b)
        return n.outputs[2]

    def ramp(self, value, colors, steps=None):
        n = self.tree.nodes.new("ShaderNodeValToRGB")
        e = n.color_ramp.elements
        steps = np.linspace(0, 1, len(colors)) if steps is None else steps
        while len(e) < len(colors):
            e.new(0.5)
        for one, at, color in zip(e, steps, colors):
            one.position, one.color = float(at), (*color, 1)
        self.put(n.inputs[0], value)
        return n.outputs[0]


def skin(land, name, beds, high):
    """The rock's material. `beds` are its `formations.Beds`."""
    of = SKINS[land]
    n = Nodes(name)
    # Which bed: the height, bent as the rock bends it, through a ramp with a step a bed.
    wave = n.math("MULTIPLY", n.math("SUBTRACT", n.noise(12.0, 3), 0.5), 2.2)
    level = n.math("ADD", n.z, wave)
    inside = [i for i in range(len(beds.back)) if -4 < beds.edges[i] < high]
    inside = inside[:: max(1, len(inside) // 30 + 1)]
    order = np.random.default_rng(len(inside) * 97 + int(high * 10)).integers(0, len(of["rock"]), len(inside))
    share = n.math("DIVIDE", n.math("ADD", level, 4.0), high + 4.0)
    color = n.ramp(share, [of["rock"][k] for k in order], [(beds.edges[i] + 4) / (high + 4) for i in inside])
    # Thin lines within the beds, and patches where the weather came from.
    lines = n.noise(1.5, 5, (0.10, 0.10, 2.6))
    color = n.mix(0.55, color, n.ramp(lines, [(0.55, 0.52, 0.50), (1.0, 1.0, 1.0), (1.22, 1.20, 1.16)], [0.30, 0.52, 0.72]), "MULTIPLY")
    patch = n.noise(7.0, 6)
    color = n.mix(0.6, color, n.ramp(patch, [(0.62, 0.60, 0.60), (1.0, 1.0, 1.0), (1.28, 1.24, 1.18)], [0.32, 0.5, 0.70]), "MULTIPLY")
    grain = n.noise(0.45, 4, rough=0.7)
    color = n.mix(0.5, color, n.ramp(grain, [(0.60, 0.60, 0.60), (1.25, 1.25, 1.25)], [0.30, 0.70]), "MULTIPLY")
    if "varnish" in of:
        # Dark streaks that water drew down the walls.
        streak = n.noise(1.9, 4, (1, 1, 0.07))
        streak = n.math("MULTIPLY", n.step(streak, 0.55, 0.72), n.step(n.up, 0.5, 0.1))
        color = n.mix(n.math("MULTIPLY", streak, 0.62), color, of["varnish"])
    if "lichen" in of:
        spots = n.math("MULTIPLY", n.step(n.noise(1.3, 6, rough=0.7), 0.60, 0.68), n.step(n.z, 3.0, 9.0))
        color = n.mix(n.math("MULTIPLY", spots, 0.45), color, of["lichen"])
    # What lies deep is dark, edges are worn light.
    bent = n.at.outputs["Pointiness"]
    color = n.mix(n.math("MULTIPLY", n.step(bent, 0.49, 0.42), 0.8), color, of["crack"])
    color = n.mix(n.math("MULTIPLY", n.step(bent, 0.52, 0.60), 0.45), color, (1.35, 1.30, 1.24), "MULTIPLY")

    top = of["top"]
    ragged = n.math("MULTIPLY", n.math("SUBTRACT", n.noise(2.2, 5), 0.5), 0.9)
    lies = n.step(n.math("ADD", n.up, ragged), top["from_"], top["to"])
    lies = n.math("MULTIPLY", lies, n.step(n.math("ADD", n.z, n.math("MULTIPLY", ragged, 6.0)), top["least"], top["least"] + 1.5))
    cover = n.ramp(n.noise(2.6, 6, rough=0.65), top["color"], [0.30, 0.52, 0.72])
    color = n.mix(lies, color, cover)
    rough = n.math("SUBTRACT", 0.92, n.math("MULTIPLY", lies, 0.0))
    if "wet" in of:
        wet = of["wet"]
        edge = n.math("ADD", n.z, n.math("MULTIPLY", n.math("SUBTRACT", n.noise(3.0, 4), 0.5), 1.4))
        color = n.mix(n.math("MULTIPLY", n.step(edge, wet["high"] + 1.0, wet["high"]), 0.75), color, wet["line"])
        soaked = n.step(edge, wet["high"] + 0.3, wet["high"] - 0.5)
        color = n.mix(n.math("MULTIPLY", soaked, 0.86), color, wet["color"])
        rough = n.math("SUBTRACT", rough, n.math("MULTIPLY", soaked, 0.45))
    n.put(n.out.inputs["Base Color"], color)
    n.put(n.out.inputs["Roughness"], rough)
    # Grain that the volume is too coarse for.
    bump = n.tree.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.55
    bump.inputs["Distance"].default_value = 0.16
    n.put(bump.inputs["Height"], n.math("ADD", n.math("MULTIPLY", n.noise(0.9, 8, rough=0.68), 1.0), n.math("MULTIPLY", lines, 0.8)))
    n.put(n.out.inputs["Normal"], bump.outputs[0])
    return n.mat
