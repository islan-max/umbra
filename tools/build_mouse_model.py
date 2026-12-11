"""Builds the 3D model of the Attack Shark V3 Pro (umbra/mouse/web/mouse.glb).

    "C:\\Program Files\\Blender Foundation\\Blender 5.3\\blender.exe" -b -P tools/build_mouse_model.py -- [preview_dir]

Size from the maker's page: 127.4 x 70.2 x 42.5 mm. The top outline was measured
on the top-view picture shipped with the original program.
Units here are millimetres; the exported file is in centimetres.
Front of the mouse points to +Y, thumb side is -X.
"""
import math
import sys
from pathlib import Path

import bpy
from mathutils import Vector

OUT = Path(__file__).resolve().parents[1] / "umbra" / "mouse" / "web" / "mouse.glb"
LENGTH = 127.4
BASE = 2.4  # bottom of the shell above the desk

# (row in the 400 px top view, left edge px, right edge px); centre line is x=120
OUTLINE = [
    (3, 82, 154), (10, 62, 166), (20, 38, 189), (30, 21, 211), (40, 11, 222), (52, 9, 224),
    (70, 14, 221), (90, 19, 219), (115, 22, 219), (150, 22, 220), (180, 25, 223), (210, 24, 227),
    (240, 21, 230), (265, 16, 231), (290, 13, 228), (310, 13, 224), (330, 16, 216),
    (350, 24, 204), (370, 39, 187), (383, 55, 170), (392, 74, 150), (399, 102, 124),
]
# (position from front 0..1, height of the top surface)
HEIGHT = [(0, 16.5), (0.04, 20.5), (0.12, 25), (0.25, 30.5), (0.40, 36), (0.55, 39.8),
          (0.66, 39.8), (0.78, 35.5), (0.88, 27), (0.95, 18), (1.0, 6)]

SPLIT = 0.43           # where the main buttons end
SEAM_U = 0.60          # where the side walls meet the top shell (angle)
SLOT_AT, SLOT_HALF_LEN, SLOT_HALF_W = 0.170, 0.088, 5.4
N_X, N_Z = 2.45, 2.1   # roundness of the cross section


def curve(points, t):
    """Smooth monotone interpolation through (position, value) pairs."""
    xs, ys = [p[0] for p in points], [p[1] for p in points]
    if t <= xs[0]:
        return ys[0]
    if t >= xs[-1]:
        return ys[-1]
    i = max(k for k in range(len(xs) - 1) if xs[k] <= t)

    def slope(k):
        if k == 0:
            return (ys[1] - ys[0]) / (xs[1] - xs[0])
        if k == len(xs) - 1:
            return (ys[k] - ys[k - 1]) / (xs[k] - xs[k - 1])
        a = (ys[k] - ys[k - 1]) / (xs[k] - xs[k - 1])
        b = (ys[k + 1] - ys[k]) / (xs[k + 1] - xs[k])
        return 0 if a * b <= 0 else 2 * a * b / (a + b)

    h = xs[i + 1] - xs[i]
    s = (t - xs[i]) / h
    return (ys[i] * (2 * s**3 - 3 * s**2 + 1) + slope(i) * h * (s**3 - 2 * s**2 + s)
            + ys[i + 1] * (-2 * s**3 + 3 * s**2) + slope(i + 1) * h * (s**3 - s**2))


PX = LENGTH / 400
LEFT = [((row - 3) / 396, (120 - a) * PX) for row, a, _ in OUTLINE]
RIGHT = [((row - 3) / 396, (b - 120) * PX) for row, _, b in OUTLINE]


def bell(x, centre, width):
    return math.exp(-(((x - centre) / width) ** 2))


def surface(t, u):
    """Point of the shell. t: 0 front .. 1 back. u: 0 right edge, pi/2 top, pi left edge."""
    t = min(max(t, 0.0), 1.0)
    left, right, height = curve(LEFT, t), curve(RIGHT, t), curve(HEIGHT, t)
    c, s = math.cos(u), max(0.0, math.sin(u))
    x = (right if c >= 0 else left) * math.copysign(abs(c) ** (2 / N_X), c)
    z = height * s ** (2 / N_Z)
    zr = z / height
    if zr < 0.3:                      # walls tuck in toward the desk
        x *= 1 - 0.07 * (1 - zr / 0.3) ** 2
    if x < 0:                         # thumb scoop
        x *= 1 - 0.15 * bell(t, 0.47, 0.19) * bell(zr, 0.38, 0.24)
    else:                             # ring-finger side sits lower
        z *= 1 - 0.14 * (x / right) ** 2
    z -= 1.0 * bell(t, 0.17, 0.13) * bell(abs(x), 15, 7) * s * s  # finger dishes
    return Vector((x, LENGTH / 2 - t * LENGTH, z + BASE))


def normal(t, u):
    t = min(max(t, 0.002), 0.998)
    u = min(max(u, 0.004), math.pi - 0.004)
    du = surface(t, u + 0.002) - surface(t, u - 0.002)
    dt = surface(t + 0.001, u) - surface(t - 0.001, u)
    return du.cross(dt).normalized()


# ------------------------------------------------------------------ mesh helpers

def material(name, color, rough=0.5, metal=0.0, glow=None):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    if glow:
        b.inputs["Emission Color"].default_value = (*glow, 1)
        b.inputs["Emission Strength"].default_value = 3.0
    return m


def make(name, verts, faces, mat, sharp=42):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([tuple(v * 0.1) for v in verts], [], faces)
    mesh.validate()
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(sharp))
    mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def grid(rows, cols):
    faces = []
    for i in range(rows - 1):
        for j in range(cols - 1):
            a = i * cols + j
            faces.append((a, a + 1, a + cols + 1, a + cols))
    return faces


def eased(a, b, n):
    """n+1 samples between a and b, denser at both ends."""
    return [a + (b - a) * (0.5 - 0.5 * math.cos(math.pi * i / n)) for i in range(n + 1)]


def panel(name, t0, t1, u_from, u_to, mat, depth=0.0, wall=1.1, nt=110, nu=40):
    """A piece of the shell between two u curves, with a thin wall around its edge."""
    ts = eased(t0, t1, nt)
    verts = []
    for t in ts:
        a, b = u_from(t), u_to(t)
        for j in range(nu + 1):
            u = a + (b - a) * j / nu
            verts.append(surface(t, u) - normal(t, u) * depth)
    cols = nu + 1
    piece = make(name, verts, grid(len(ts), cols), mat)
    if wall:
        # The sides of each gap are a separate dark mesh, so the seams stay visible.
        rows = len(ts)
        loop = ([(0, j) for j in range(cols)] + [(i, cols - 1) for i in range(1, rows)]
                + [(rows - 1, j) for j in range(cols - 2, -1, -1)] + [(i, 0) for i in range(rows - 2, 0, -1)])
        edge, deep = [], []
        for i, j in loop:
            t = ts[i]
            u = u_from(t) + (u_to(t) - u_from(t)) * j / nu
            edge.append(verts[i * cols + j] - normal(t, u) * 0.12)
            deep.append(surface(t, u) - normal(t, u) * (depth + wall))
        count = len(loop)
        faces = [(k, k + count, (k + 1) % count + count, (k + 1) % count) for k in range(count)]
        make(name + "_gap", edge + deep, faces, bpy.data.materials["core"])
    return piece


def end_cap(name, t, mat, depth=0.0, flip=False):
    ring = [surface(t, math.pi * j / 64) - normal(t, math.pi * j / 64) * depth for j in range(65)]
    face = tuple(range(len(ring)))
    return make(name, ring, [face[::-1] if flip else face], mat)


def pad(name, tc, half_t, uc, half_u, lift, mat):
    """A rounded button sitting proud of the surface."""
    n, m = 40, 24
    verts = []
    for i in range(n + 1):
        a = -math.cos(math.pi * i / n)
        for j in range(m + 1):
            b = -math.cos(math.pi * j / m)
            squeeze = max(0.0, 1 - abs(b) ** 4) ** 0.25
            t = tc + a * half_t * (0.55 + 0.45 * squeeze)
            u = uc + b * half_u * (0.55 + 0.45 * max(0.0, 1 - abs(a) ** 4) ** 0.25)
            dome = (max(0.0, 1 - abs(a) ** 8) * max(0.0, 1 - abs(b) ** 6)) ** 0.3
            verts.append(surface(t, u) + normal(t, u) * (-0.3 + lift * dome))
    faces = [f[::-1] for f in grid(n + 1, m + 1)] if uc < math.pi / 2 else grid(n + 1, m + 1)
    return make(name, verts, faces, mat, sharp=60)


def rounded_slab(name, centre, sx, sy, sz, mat, power=4, segments=64):
    """Flat pill/squircle prism, axis along Z."""
    cx, cy, cz = centre
    ring = []
    for k in range(segments):
        a = 2 * math.pi * k / segments
        c, s = math.cos(a), math.sin(a)
        ring.append((math.copysign(abs(c) ** (2 / power), c) * sx / 2,
                     math.copysign(abs(s) ** (2 / power), s) * sy / 2))
    verts = [Vector((cx + x, cy + y, cz + sz / 2)) for x, y in ring]
    verts += [Vector((cx + x, cy + y, cz - sz / 2)) for x, y in ring]
    faces = [tuple(range(segments)), tuple(range(2 * segments - 1, segments - 1, -1))]
    for k in range(segments):
        n = (k + 1) % segments
        faces.append((k, k + segments, n + segments, n))
    return make(name, verts, faces, mat, sharp=35)


def wheel(name, centre, radius, width, rubber, metal):
    segments = 120
    profile = [(-width / 2, radius - 3.0), (-width / 2, radius - 0.7), (-width / 2 + 0.7, radius),
               (0, radius + 0.15), (width / 2 - 0.7, radius), (width / 2, radius - 0.7),
               (width / 2, radius - 3.0)]
    verts = []
    for k in range(segments):
        a = 2 * math.pi * k / segments
        tread = 0.45 if k % 4 < 2 else 0.0
        for i, (x, r) in enumerate(profile):
            r2 = r - (tread if 1 < i < 5 else 0)
            verts.append(Vector((centre.x + x, centre.y + r2 * math.cos(a), centre.z + r2 * math.sin(a))))
    n = len(profile)
    faces = []
    for k in range(segments):
        nxt = (k + 1) % segments
        for i in range(n - 1):
            faces.append((k * n + i, k * n + i + 1, nxt * n + i + 1, nxt * n + i))
    tyre = make(name, verts, faces, rubber, sharp=30)
    for side in (-1, 1):
        hub = [Vector((centre.x + side * (width / 2 - 0.2), centre.y + (radius - 2.6) * math.cos(2 * math.pi * k / 64),
                       centre.z + (radius - 2.6) * math.sin(2 * math.pi * k / 64))) for k in range(64)]
        make(name + "_hub%d" % (side > 0), hub, [tuple(range(64))[::side]], metal)
    return tyre


def anchor(index, point):
    e = bpy.data.objects.new("anchor_%d" % index, None)
    e.location = point * 0.1
    bpy.context.collection.objects.link(e)


# ------------------------------------------------------------------ build

def build():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    shell = material("shell", (0.80, 0.80, 0.81), rough=0.36)
    trim = material("trim", (0.012, 0.012, 0.013), rough=0.38)
    core = material("core", (0.006, 0.006, 0.007), rough=0.85)
    rubber = material("rubber", (0.022, 0.022, 0.024), rough=0.62)
    metal = material("metal", (0.30, 0.30, 0.32), rough=0.32, metal=1.0)
    led = material("led", (0.0, 0.55, 0.65), rough=0.3, glow=(0.0, 0.85, 1.0))
    base = material("base", (0.55, 0.55, 0.57), rough=0.5)
    skate = material("skate", (0.9, 0.9, 0.9), rough=0.25)

    pi = math.pi
    gap_u, gap_t = 0.012, 0.0028

    def half_gap(t):
        d = (t - SLOT_AT) / SLOT_HALF_LEN
        slot = SLOT_HALF_W * (1 - d**6) ** 0.5 if abs(d) < 1 else 0.0
        return max(0.32, slot)

    def inner(t, table):
        """Angle at which the surface is half_gap(t) millimetres from the centre line."""
        return math.acos(min(1.0, half_gap(t) / curve(table, t)) ** (N_X / 2))

    panel("button_right", 0, SPLIT - gap_t, lambda t: SEAM_U + gap_u, lambda t: inner(t, RIGHT), shell, nt=150)
    panel("button_left", 0, SPLIT - gap_t, lambda t: pi - inner(t, LEFT), lambda t: pi - SEAM_U - gap_u, shell, nt=150)
    panel("palm", SPLIT + gap_t, 1, lambda t: SEAM_U + gap_u, lambda t: pi - SEAM_U - gap_u, shell, nu=70)
    panel("side_right", 0, 1, lambda t: 0.0, lambda t: SEAM_U - gap_u, shell, nt=150, nu=22)
    panel("side_left", 0, 1, lambda t: pi - SEAM_U + gap_u, lambda t: pi, shell, nt=150, nu=22)
    panel("core", 0.004, 0.996, lambda t: 0.0, lambda t: pi, core, depth=1.25, wall=0, nu=80)
    end_cap("cap_front", 0.0, shell, flip=False)
    end_cap("cap_back", 1.0, shell, flip=True)

    # bottom plate and skates
    ts = eased(0, 1, 120)
    verts = []
    for t in ts:
        verts += [surface(t, 0), surface(t, pi)]
    make("bottom", verts, grid(len(ts), 2), base)
    rounded_slab("skate_front", (0, LENGTH / 2 - 13, BASE - 0.5), 34, 13, 1.0, skate, power=3)
    rounded_slab("skate_back", (0, -LENGTH / 2 + 15, BASE - 0.5), 38, 12, 1.0, skate, power=3)
    rounded_slab("sensor", (0, -2, BASE - 0.15), 13, 18, 0.6, trim, power=2)
    dpi = rounded_slab("button_dpi", (-17, -4, BASE - 0.6), 7, 10, 1.1, trim, power=2.4)

    # scroll wheel
    top = surface(SLOT_AT, pi / 2)
    radius = 11.6
    wheel("wheel", Vector((0, top.y, top.z - radius + 4.6)), radius, 7.4, rubber, metal)

    # indicator light in front of the wheel
    lt = 0.050
    p = surface(lt, pi / 2)
    rounded_slab("light", (0, p.y, p.z + 0.15), 1.5, 4.2, 0.9, led, power=2.2)

    # USB-C port on the nose
    mouth = rounded_slab("port_ring", (0, 0, 0), 11.0, 4.6, 1.0, metal, power=3)
    hole = rounded_slab("port_hole", (0, 0, 0), 9.2, 3.0, 1.0, core, power=3)
    for obj, forward in ((mouth, 0.0), (hole, 0.12)):
        obj.rotation_euler = (math.radians(90), 0, 0)
        obj.location = Vector((0, LENGTH / 2 + forward, BASE + 8.2)) * 0.1

    # thumb buttons (u near pi is the left wall)
    pad("button_side_front", 0.325, 0.060, pi - 0.43, 0.125, 2.4, trim)
    pad("button_side_back", 0.520, 0.080, pi - 0.43, 0.135, 2.4, trim)

    # where the call-out lines point, one per remappable button
    anchor(0, surface(0.16, pi / 2 + 0.55))
    anchor(1, surface(0.16, pi / 2 - 0.55))
    anchor(2, Vector((0, top.y, top.z + 4.4)))
    for index, tc in ((3, 0.325), (4, 0.520)):
        anchor(index, surface(tc, pi - 0.43) + normal(tc, pi - 0.43) * 2.4)
    anchor(5, Vector((-17, -4, BASE - 1.2)))

    OUT.parent.mkdir(exist_ok=True)
    bpy.ops.export_scene.gltf(filepath=str(OUT), export_format="GLB", export_apply=True, export_yup=True)
    top_z = max(surface(i / 200, pi / 2).z for i in range(201))
    print("exported", OUT, OUT.stat().st_size, "bytes; height %.1f mm" % top_z)


def preview(folder):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 40
    scene.render.resolution_x, scene.render.resolution_y = 900, 700
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.05, 0.05, 0.06, 1)
    scene.world = world
    for position, energy, size in (((-12, 8, 18), 2600, 8), ((16, -6, 10), 1200, 6), ((2, -18, 6), 700, 4)):
        light = bpy.data.lights.new("l", "AREA")
        light.energy, light.size = energy, size
        o = bpy.data.objects.new("l", light)
        o.location = position
        o.rotation_euler = (-Vector(position)).to_track_quat("-Z", "Y").to_euler()
        scene.collection.objects.link(o)
    camera = bpy.data.cameras.new("c")
    camera.lens = 85
    cam = bpy.data.objects.new("c", camera)
    scene.collection.objects.link(cam)
    scene.camera = cam
    target = Vector((0, 0, 1.8))
    for name, position in (("front_left", (-25, 25, 20)), ("top", (0, -0.1, 46)), ("left", (-42, 0, 6))):
        cam.location = position
        cam.rotation_euler = (target - cam.location).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = str(Path(folder) / (name + ".png"))
        bpy.ops.render.render(write_still=True)


build()
extra = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
if extra:
    preview(extra[0])
