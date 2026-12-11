"""Builds the 3D model of the Attack Shark V3 Pro (umbra/mouse/web/mouse.glb).

    "C:\\Program Files\\Blender Foundation\\Blender 5.3\\blender.exe" -b -P tools/build_mouse_model.py -- [preview_dir]

Shape: top and side outlines as measured by EloShapes (127.4 x 71.1 x 42.5 mm).
Seams, side buttons and the underside were measured on pictures of the mouse.
Units here are millimetres; the exported file is in centimetres.
Front of the mouse points to +Y, thumb side is -X, the desk is z = 0.
"""
import math
import sys
from functools import lru_cache
from pathlib import Path

import bmesh
import bpy
from mathutils import Vector

OUT = Path(__file__).resolve().parents[1] / "umbra" / "mouse" / "web" / "mouse.glb"
LENGTH = 127.4
BASE_TOP = 3.4                  # where the black base ends and the shell starts
CROSS = 56.2                    # seam behind the main buttons, mm from the front
WHEEL_Y, WHEEL_Z, WHEEL_R, WHEEL_W = 26.0, 24.9, 11.5, 7.2

# (position 0 front .. 1 back, millimetres)
LEFT = [(0, 5.5), (.004, 7.9), (.01, 10.9), (.02, 15.5), (.03, 19.7), (.045, 24.9), (.06, 28.5),
        (.08, 32.3), (.1, 34.8), (.115, 35.4), (.15, 34.8), (.2, 32.9), (.28, 31.2), (.36, 30.4),
        (.44, 30.1), (.52, 30.5), (.60, 31.6), (.68, 33.3), (.76, 34.2), (.80, 33.9), (.84, 32.7),
        (.87, 31.1), (.90, 28.8), (.93, 25.5), (.95, 22.4), (.97, 18.3), (.985, 13.8), (.995, 8.9),
        (1, 2.5)]
RIGHT = [(0, 5.5), (.004, 7.4), (.01, 9.8), (.02, 13.3), (.03, 16.4), (.045, 20.8), (.06, 25.3),
         (.08, 30.4), (.1, 33.1), (.115, 33.9), (.15, 33.1), (.2, 32.2), (.28, 32.0), (.36, 32.4),
         (.44, 33.3), (.52, 34.5), (.60, 35.4), (.66, 35.7), (.72, 35.1), (.76, 34.1), (.80, 32.5),
         (.84, 30.2), (.87, 28.0), (.90, 25.0), (.93, 21.3), (.95, 18.0), (.97, 13.7), (.985, 9.2),
         (.995, 4.5), (1, 1.2)]
HEIGHT = [(0, 20.0), (.01, 21.0), (.03, 22.4), (.06, 24.4), (.1, 27.0), (.15, 30.3), (.2, 33.3),
          (.24, 35.4), (.28, 37.1), (.32, 38.8), (.36, 40.2), (.40, 41.4), (.44, 42.1),
          (.48, 42.5), (.52, 42.3), (.56, 41.7), (.60, 40.7), (.64, 39.3), (.68, 37.4),
          (.72, 35.1), (.76, 32.2), (.80, 28.9), (.84, 25.1), (.87, 21.9), (.90, 18.5),
          (.93, 14.7), (.95, 11.9), (.97, 8.9), (.985, 6.4), (.995, 4.6), (1, 3.6)]
# height of the lowest point: the nose and the tail lift off the desk
UNDER = [(0, 19.1), (.004, 17.7), (.01, 15.7), (.02, 12.6), (.03, 10.0), (.045, 6.6), (.06, 3.7),
         (.08, 0.6), (.1, 0), (.97, 0), (.985, 1.1), (.995, 2.4), (1, 3.1)]
# sideways position of the highest point: the hump leans toward the thumb
PEAK = [(0, 0), (.05, -2.0), (.13, -4.5), (.37, -6.5), (.52, -7.5), (.72, -4.5), (.9, -1.5), (1, 0)]

# Cross sections, from the desk up to the highest point: (width 0..1, height 0..1).
FRONT = (
    [(.92, 0), (.925, .12), (.95, .28), (.985, .42), (1, .52), (.98, .61), (.91, .70),
     (.77, .80), (.55, .90), (.30, .972), (0, 1)],
    [(.92, 0), (.925, .13), (.95, .35), (.985, .55), (1, .66), (.985, .74), (.92, .82),
     (.78, .895), (.55, .955), (.30, .99), (0, 1)],
)
WAIST = (
    [(.97, 0), (.985, .12), (1, .25), (.985, .40), (.95, .52), (.88, .65), (.78, .755),
     (.64, .845), (.46, .92), (.25, .977), (0, 1)],
    [(.99, 0), (.955, .16), (.945, .32), (.965, .48), (1, .60), (.975, .70), (.89, .80),
     (.74, .89), (.54, .952), (.29, .99), (0, 1)],
)
HUMP = (
    [(1, 0), (.995, .09), (.965, .235), (.90, .40), (.82, .565), (.70, .735), (.56, .85),
     (.43, .915), (.30, .955), (.15, .987), (0, 1)],
    [(.955, 0), (.975, .12), (.995, .27), (1, .40), (.945, .50), (.87, .57), (.76, .70),
     (.62, .825), (.43, .932), (.21, .991), (0, 1)],
)
REAR = (
    [(.99, 0), (1, .10), (.98, .24), (.93, .39), (.85, .55), (.74, .70), (.62, .81),
     (.49, .89), (.33, .95), (.17, .987), (0, 1)],
    [(.975, 0), (.998, .12), (.99, .27), (.95, .43), (.87, .58), (.76, .72), (.63, .83),
     (.49, .905), (.33, .96), (.17, .99), (0, 1)],
)
STATIONS = [(0, FRONT), (.13, FRONT), (.37, WAIST), (.55, HUMP), (.80, REAR), (1, REAR)]

# outer edge of the main buttons: (mm from the front, distance from the centre line)
SEAM_LEFT = [(0, 37.5), (14.6, 35.6), (21, 33.0), (28, 30.2), (36, 28.2), (44.8, 26.8),
             (52.7, 25.8), (58, 25.2)]
SEAM_RIGHT = [(0, 35.5), (15.4, 32.7), (21, 30.8), (28.9, 29.0), (38.4, 27.5), (48, 26.3),
              (53.5, 25.8), (58, 25.3)]

# thumb buttons seen from the side: (mm from the front, height)
SIDE_FRONT = [(35.6, 23.3), (37.2, 25.4), (41, 27.2), (48.2, 29.5), (54.8, 31.2), (56.5, 30.4),
              (56.7, 26.0), (56.4, 22.3), (54.6, 21.2), (45.0, 18.8), (41.4, 18.7), (37.8, 20.8)]
SIDE_BACK = [(58.7, 30.4), (60.4, 31.8), (67.4, 32.4), (77.8, 31.7), (80.6, 30.6), (79.8, 28.9),
             (74.8, 23.9), (72.4, 22.8), (66.0, 22.5), (60.2, 22.6), (58.7, 23.8), (58.5, 27.0)]


def curve(points, t):
    """Smooth monotone interpolation through (position, value) pairs."""
    if t <= points[0][0]:
        return points[0][1]
    if t >= points[-1][0]:
        return points[-1][1]
    i = 0
    while points[i + 1][0] < t:
        i += 1

    def slope(k):
        if k == 0:
            return (points[1][1] - points[0][1]) / (points[1][0] - points[0][0])
        if k == len(points) - 1:
            return (points[k][1] - points[k - 1][1]) / (points[k][0] - points[k - 1][0])
        a = (points[k][1] - points[k - 1][1]) / (points[k][0] - points[k - 1][0])
        b = (points[k + 1][1] - points[k][1]) / (points[k + 1][0] - points[k][0])
        return 0 if a * b <= 0 else 2 * a * b / (a + b)

    (x0, y0), (x1, y1) = points[i], points[i + 1]
    h = x1 - x0
    s = (t - x0) / h
    return (y0 * (2 * s**3 - 3 * s**2 + 1) + slope(i) * h * (s**3 - 2 * s**2 + s)
            + y1 * (-2 * s**3 + 3 * s**2) + slope(i + 1) * h * (s**3 - s**2))


def bell(x, centre, width):
    return math.exp(-(((x - centre) / width) ** 2))


@lru_cache(maxsize=None)
def profile(t, side):
    """The cross section at t as two curves (width, height) over its own length."""
    pts = []
    for i in range(len(FRONT[0])):
        pts.append(tuple(curve([(at, shape[side][i][k]) for at, shape in STATIONS], t) for k in (0, 1)))
    length = [0.0]
    for (s0, z0), (s1, z1) in zip(pts, pts[1:]):
        length.append(length[-1] + math.hypot(s1 - s0, z1 - z0))
    # one mirrored point past the top, so both halves meet without a crease
    mirrored = length[-1] + (length[-1] - length[-2])
    widths = list(zip(length, (p[0] for p in pts))) + [(mirrored, -pts[-2][0])]
    heights = list(zip(length, (p[1] for p in pts))) + [(mirrored, pts[-2][1])]
    return widths, heights, length[-1]


def point(t, u):
    """Point of the shell. t: 0 front .. 1 back. u: 0 right edge, 1 top, 2 left edge."""
    t = min(max(t, 0.0), 1.0)
    side, a = (0, u) if u <= 1 else (1, 2 - u)
    widths, heights, total = profile(round(t, 5), side)
    a = min(max(a, 0.0), 1.0)
    s, zf = curve(widths, a * total), curve(heights, a * total)
    peak = curve(PEAK, t)
    x = peak + s * (curve(RIGHT, t) - peak) if side == 0 else peak - s * (curve(LEFT, t) + peak)
    floor = curve(UNDER, t)
    z = floor + zf * (curve(HEIGHT, t) - floor)
    z -= 0.9 * bell(t, 0.17, 0.12) * bell(abs(x), 17, 7) * max(0.0, zf) ** 6  # finger dishes
    return Vector((x, LENGTH / 2 - t * LENGTH, z))


def normal(t, u):
    t = min(max(t, 0.002), 0.998)
    u = min(max(u, 0.004), 1.996)
    du = point(t, u + 0.003) - point(t, u - 0.003)
    dt = point(t + 0.001, u) - point(t - 0.001, u)
    return du.cross(dt).normalized()


def bisect(low, high, above):
    for _ in range(24):
        mid = (low + high) / 2
        if above(mid):
            high = mid
        else:
            low = mid
    return (low + high) / 2


@lru_cache(maxsize=None)
def widest(t, side):
    widths, _, total = profile(t, side)
    return max((i / 80 for i in range(24, 81)), key=lambda a: curve(widths, a * total))


def u_at_x(t, x):
    """u of the upper surface at sideways position x, limited to the widest points."""
    t = round(t, 5)
    first, last = widest(t, 0), 2 - widest(t, 1)
    if x >= point(t, first).x:
        return first
    if x <= point(t, last).x:
        return last
    return bisect(first, last, lambda u: point(t, u).x < x)


def u_at_z(t, z, side):
    a = bisect(0.0, 1.0, lambda a: point(t, a if side == 0 else 2 - a).z > z)
    return a if side == 0 else 2 - a


def low_u(t, side):
    """Where the shell starts on this side: on top of the base, or at the very bottom."""
    if curve(UNDER, t) >= BASE_TOP - 0.05:
        return 0.0 if side == 0 else 2.0
    return u_at_z(t, min(BASE_TOP, curve(HEIGHT, t) - 0.1), side)


def seam_u(t, side):
    y = t * LENGTH
    x = curve(SEAM_RIGHT if side == 0 else SEAM_LEFT, y)
    corner = 4.0
    if y > CROSS - corner:  # rounded rear corner of the button
        x -= corner - math.sqrt(max(0.0, corner**2 - (y - (CROSS - corner)) ** 2))
    return u_at_x(t, x if side == 0 else -x)


def half_gap(t):
    """Half the space between the two buttons: wide around the wheel, a hairline behind it."""
    y = t * LENGTH
    if y < 33.6:
        return 4.7
    if y < 36.2:
        return 0.2 + 4.5 * math.sqrt(max(0.0, 1 - ((y - 33.6) / 2.6) ** 2))
    return 0.2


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


def mat(name):
    return bpy.data.materials[name]


def make(name, verts, faces, material_name, sharp=42, weld=False):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([tuple(v * 0.1) for v in verts], [], faces)
    mesh.validate()
    if weld:
        bm = bmesh.new()
        bm.from_mesh(mesh)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=0.0015)
        bm.to_mesh(mesh)
        bm.free()
    for p in mesh.polygons:
        p.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(sharp))
    mesh.materials.append(mat(material_name))
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def grid(rows, cols, start=0):
    return [(a, a + 1, a + cols + 1, a + cols)
            for a in (start + i * cols + j for i in range(rows - 1) for j in range(cols - 1))]


def loft(name, rows, material_name, sharp=42):
    cols = len(rows[0])
    return make(name, [v for row in rows for v in row], grid(len(rows), cols), material_name, sharp)


def eased(a, b, n):
    """n+1 samples between a and b, denser at both ends."""
    return [a + (b - a) * (0.5 - 0.5 * math.cos(math.pi * i / n)) for i in range(n + 1)]


def span(a, b, n):
    return [a + (b - a) * i / n for i in range(n + 1)]


def button_panel(name, t0, t1, u_from, u_to, wall=1.3, nt=100, nu=34):
    """A separate piece of the shell, with a dark wall around its edge so the seam reads."""
    ts = eased(t0, t1, nt)
    uv = [[(t, u) for u in span(u_from(t), u_to(t), nu)] for t in ts]
    rows = [[point(t, u) for t, u in row] for row in uv]
    loft(name, rows, "shell")
    last_r, last_c = len(ts) - 1, nu
    loop = ([(0, j) for j in range(last_c + 1)] + [(i, last_c) for i in range(1, last_r + 1)]
            + [(last_r, j) for j in range(last_c - 1, -1, -1)] + [(i, 0) for i in range(last_r - 1, 0, -1)])
    edge = [rows[i][j] - normal(*uv[i][j]) * 0.1 for i, j in loop]
    deep = [rows[i][j] - normal(*uv[i][j]) * wall for i, j in loop]
    n = len(loop)
    make(name + "_gap", edge + deep, [(k, k + n, (k + 1) % n + n, (k + 1) % n) for k in range(n)], "core")


def outline(points, steps=6):
    """Rounds a closed 2D polygon with a Catmull-Rom spline."""
    out = []
    n = len(points)
    for i in range(n):
        p0, p1, p2, p3 = (Vector(points[(i + k - 1) % n]) for k in range(4))
        for k in range(steps):
            s = k / steps
            out.append(0.5 * (2 * p1 + (p2 - p0) * s + (2 * p0 - 5 * p1 + 4 * p2 - p3) * s * s
                              + (3 * p1 - p0 - 3 * p2 + p3) * s**3))
    return out


def under(x, y, z):
    """A point under the mouse; y is measured from the front."""
    return Vector((x, LENGTH / 2 - y, z))


def plate(name, points, z_bottom, z_top, material_name):
    """A flat piece with the given outline [(x, mm from front)]."""
    n = len(points)
    verts = [under(p[0], p[1], z_top) for p in points] + [under(p[0], p[1], z_bottom) for p in points]
    faces = [tuple(range(n)), tuple(range(2 * n - 1, n - 1, -1))]
    faces += [(k, k + n, (k + 1) % n + n, (k + 1) % n) for k in range(n)]
    return make(name, verts, faces, material_name, sharp=35)


def oval(cx, cy, w, h, power=2.0, segments=56):
    out = []
    for k in range(segments):
        a = 2 * math.pi * k / segments
        c, s = math.cos(a), math.sin(a)
        out.append((cx + math.copysign(abs(c) ** (2 / power), c) * w / 2,
                    cy + math.copysign(abs(s) ** (2 / power), s) * h / 2))
    return out


def ring(name, outer, inner, z_bottom, z_top, material_name):
    n = len(outer)
    verts = [under(*p, z_bottom) for p in outer] + [under(*p, z_bottom) for p in inner]
    verts += [under(*p, z_top) for p in outer] + [under(*p, z_top) for p in inner]
    faces = []
    for k in range(n):
        j = (k + 1) % n
        faces += [(k, j, j + n, k + n), (k + 2 * n, k + 3 * n, j + 3 * n, j + 2 * n),
                  (k, k + 2 * n, j + 2 * n, j), (k + n, j + n, j + 3 * n, k + 3 * n)]
    return make(name, verts, faces, material_name, sharp=35)


def lettering(text, width):
    """Flat text as (vertices, faces), `width` millimetres long, starting at x = 0."""
    font = bpy.data.curves.new("text", "FONT")
    font.body, font.size, font.offset = text, 1.0, 0.016
    obj = bpy.data.objects.new("text", font)
    bpy.context.collection.objects.link(obj)
    mesh = bpy.data.meshes.new_from_object(obj.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    bpy.data.objects.remove(obj)
    xs = [v.co.x for v in mesh.vertices]
    k = width / (max(xs) - min(xs))
    verts = [((v.co.x - min(xs)) * k, v.co.y * k) for v in mesh.vertices]
    return verts, [tuple(p.vertices) for p in mesh.polygons]


# ------------------------------------------------------------------ parts

def shell():
    gap_u, gap_t = 0.010, 0.2 / LENGTH
    split = CROSS / LENGTH

    # main buttons
    button_panel("button_right", 0, split - gap_t,
                 lambda t: seam_u(t, 0) + gap_u, lambda t: u_at_x(t, half_gap(t)))
    button_panel("button_left", 0, split - gap_t,
                 lambda t: u_at_x(t, -half_gap(t)), lambda t: seam_u(t, 1) - gap_u)
    # the strip with the light, in front of the wheel
    button_panel("nose", 0, 11.2 / LENGTH,
                 lambda t: u_at_x(t, 4.35), lambda t: u_at_x(t, -4.35), nt=30, nu=14)

    # one welded piece: both side walls plus the whole back
    start = split + gap_t
    side_n, back_n = 22, 60
    verts, faces = [], []

    def add(rows):
        faces.extend(grid(len(rows), len(rows[0]), len(verts)))
        verts.extend(v for row in rows for v in row)

    front = eased(0, start, 90)
    add([[point(t, u) for u in span(low_u(t, 0), seam_u(t, 0) - gap_u, side_n)] for t in front])
    add([[point(t, u) for u in span(seam_u(t, 1) + gap_u, low_u(t, 1), side_n)] for t in front])
    right_cut, left_cut = seam_u(start, 0) - gap_u, 2 - (seam_u(start, 1) + gap_u)
    right_low, left_low = low_u(start, 0), 2 - low_u(start, 1)
    rows = []
    for t in eased(start, 1, 110):
        r0, l0 = low_u(t, 0), 2 - low_u(t, 1)
        r1 = r0 + (right_cut - right_low) / (1 - right_low) * (1 - r0)
        l1 = l0 + (left_cut - left_low) / (1 - left_low) * (1 - l0)
        rows.append([point(t, u) for u in span(r0, r1, side_n)]
                    + [point(t, u) for u in span(r1, 2 - l1, back_n)][1:]
                    + [point(t, u) for u in span(2 - l1, 2 - l0, side_n)][1:])
    add(rows)
    make("body", verts, faces, "shell", weld=True)

    # dark inside, visible through the seams and around the wheel
    rows = []
    for t in eased(0.022, 0.995, 130):
        row = []
        for u in span(low_u(t, 0), low_u(t, 1), 90):
            p = point(t, u)
            in_slot = abs(p.x) < 5.0 and 11.5 < t * LENGTH < 34.5
            row.append(p - normal(t, u) * (8.0 if in_slot else 1.4))
        rows.append(row)
    loft("core", rows, "core")

    # closing faces at both ends
    for name, t in (("cap_front", 0.0), ("cap_back", 1.0)):
        edge = [point(t, u) for u in span(low_u(t, 0), low_u(t, 1), 48)]
        make(name, edge, [tuple(range(len(edge)))], "shell")


def nose_and_base():
    base_from = bisect(0.03, 0.09, lambda t: curve(UNDER, t) < BASE_TOP - 0.05)

    # slanted front face under the buttons
    rows = []
    for t in eased(0, base_from, 36):
        a, b = point(t, low_u(t, 0)), point(t, low_u(t, 1))
        rows.append([a.lerp(b, k / 20) for k in range(21)])
    loft("front_face", rows, "shell")

    # raised column in the middle of it, from the light down to the port
    column = [(BASE_TOP, 7.4), (9.0, 6.3), (18.4, 4.6)]
    face, edges = [], ([], [])
    for z in span(BASE_TOP, 18.4, 30):
        t = bisect(0.0, base_from + 0.002, lambda t: curve(UNDER, t) < z)
        y, half = LENGTH / 2 - t * LENGTH, curve(column, z)
        face.append([Vector((-half, y - 0.3, z)), Vector((-half + 0.35, y + 0.9, z)),
                     Vector((half - 0.35, y + 0.9, z)), Vector((half, y - 0.3, z))])
        for edge, sign in zip(edges, (-1, 1)):
            edge.append([Vector((sign * half, y + 0.12, z)), Vector((sign * (half + 0.45), y + 0.12, z))])
    loft("column", face, "shell", sharp=30)
    loft("column_edge_a", edges[0], "core")
    loft("column_edge_b", edges[1], "core")

    def inset(p, by, z):
        return Vector((p.x - math.copysign(min(by, abs(p.x) * 0.6), p.x), p.y, z))

    rows = []
    for t in eased(base_from, 1, 120):
        right, left = point(t, low_u(t, 0)), point(t, low_u(t, 1))
        floor = curve(UNDER, t)
        mid, bottom = min(max(floor, 2.1), right.z), min(max(floor, 0.5), right.z)
        rows.append([right, inset(right, 1.1, mid), inset(right, 4.2, bottom),
                     inset(left, 4.2, bottom), inset(left, 1.1, mid), left])
    loft("base", rows, "base", sharp=30)
    make("base_front", rows[0], [tuple(range(6))], "base")

    # USB-C port on the front face
    t = bisect(0.03, 0.06, lambda t: curve(UNDER, t) < 5.6)
    outward = Vector((0, 1.5, -1)).normalized()
    centre = Vector((0, LENGTH / 2 - t * LENGTH, 6.0))
    for name, w, h, forward, look in (("port_frame", 12.0, 6.4, 0.95, "shell"),
                                      ("port_ring", 9.4, 3.8, 1.25, "metal"),
                                      ("port_hole", 8.0, 2.5, 1.42, "core")):
        pts = oval(0, 0, w, h, power=3.2)
        n = len(pts)
        verts = [Vector((x, y, 0.4)) for x, y in pts] + [Vector((x, y, -1.2)) for x, y in pts]
        faces = [tuple(range(n))] + [(k, k + n, (k + 1) % n + n, (k + 1) % n) for k in range(n)]
        obj = make(name, verts, faces, look, sharp=35)
        obj.rotation_euler = outward.to_track_quat("Z", "Y").to_euler()
        obj.location = (centre + outward * forward) * 0.1


def wheel():
    segments = 168
    r, w = WHEEL_R, WHEEL_W
    shape = [(-w / 2, r - 3.2), (-w / 2, r - 0.9), (-w / 2 + 0.7, r - 0.15), (-1.2, r + 0.1),
             (1.2, r + 0.1), (w / 2 - 0.7, r - 0.15), (w / 2, r - 0.9), (w / 2, r - 3.2)]
    verts = []
    for k in range(segments):
        a = 2 * math.pi * k / segments
        groove = 0.32 if k % 3 == 0 else 0.0
        for i, (x, radius) in enumerate(shape):
            d = radius - (groove if 1 < i < 6 else 0)
            verts.append(Vector((x, LENGTH / 2 - WHEEL_Y + d * math.cos(a), WHEEL_Z + d * math.sin(a))))
    n = len(shape)
    faces = [(k * n + i, k * n + i + 1, (k + 1) % segments * n + i + 1, (k + 1) % segments * n + i)
             for k in range(segments) for i in range(n - 1)]
    make("wheel", verts, faces, "rubber", sharp=28)

    def circle(x, radius):
        return [Vector((x, LENGTH / 2 - WHEEL_Y + radius * math.cos(2 * math.pi * k / 64),
                        WHEEL_Z + radius * math.sin(2 * math.pi * k / 64))) for k in range(64)]

    for side in (-1, 1):
        x = side * (w / 2 + 0.06)
        make("wheel_hub%d" % (side > 0), circle(side * (w / 2 - 0.3), r - 3), [tuple(range(64))], "trim")
        make("wheel_rim%d" % (side > 0), circle(x, r - 1.5) + circle(x, r - 2.7),
             [(k, (k + 1) % 64, (k + 1) % 64 + 64, k + 64) for k in range(64)], "metal")


def light():
    t = 8.4 / LENGTH
    z = point(t, u_at_x(t, 0)).z
    plate("light", oval(0, 8.4, 3.8, 1.35, power=3), z - 0.2, z + 0.22, "led")
    plate("light_back", oval(0, 8.4, 5.0, 2.4, power=3), z - 0.9, z - 0.25, "core")  # no glow inside


def on_side(y, z, lift):
    """A point of the thumb side wall, `lift` millimetres proud of it."""
    t = y / LENGTH
    u = u_at_z(t, z, 1)
    return point(t, u) + normal(t, u) * lift


def side_button(name, shape, index):
    edge = outline(shape, 6)
    centre = sum(edge, Vector((0, 0))) / len(edge)
    n = len(edge)

    def rings(steps):
        return [on_side(*(centre + (p - centre) * scale), lift) for scale, lift in steps for p in edge]

    def bands(count):
        return [(r * n + k, r * n + (k + 1) % n, (r + 1) * n + (k + 1) % n, (r + 1) * n + k)
                for r in range(count - 1) for k in range(n)]

    steps = [(1.0, -0.2), (0.985, 1.05), (0.94, 1.65), (0.82, 1.95), (0.6, 2.1), (0.3, 2.18)]
    verts = rings(steps) + [on_side(*centre, 2.2)]
    last = (len(steps) - 1) * n
    faces = bands(len(steps)) + [(last + k, last + (k + 1) % n, len(verts) - 1) for k in range(n)]
    make(name, verts, faces, "trim", sharp=60)
    make(name + "_gap", rings([(1.09, 0.1), (0.98, 0.14)]), bands(2), "core")
    anchor(index, on_side(*centre, 2.4))


def logo():
    def wrap(verts, faces, name):
        make(name, [on_side(y, z, 0.16) for y, z in verts], faces, "logo")

    verts, faces = lettering("ATTACK SHARK", 16.5)
    wrap([(19.5 + x, 11.2 + y + 0.17 * x) for x, y in verts], faces, "logo_text")
    fin = [(14.0, 9.6), (15.9, 12.6), (18.3, 14.4), (17.4, 12.4), (17.9, 10.4), (16.4, 11.3)]
    wrap(fin, [(0, 1, 5), (1, 2, 3), (1, 3, 5), (3, 4, 5)], "logo_fin")


def underside():
    # skates
    front = [(-22, 13.5), (-10, 12.8), (10, 12.8), (22, 13.5), (25, 16), (26.5, 26), (23, 27.6),
             (0, 28), (-23, 27.6), (-26.5, 26), (-25, 16)]
    plate("skate_front", outline(front, 5), 0.0, 0.7, "skate")

    def edge(y, side):
        t = y / LENGTH
        return abs(point(t, low_u(t, side)).x) - 4.2

    for side, sign in ((0, 1), (1, -1)):
        width = [(86, 3.0), (92, 9.0), (100, 11.0), (110, 11.0), (116, 9.5), (120, 5.0)]
        outer = [(sign * (edge(y, side) - 0.9), y) for y in span(86, 120, 20)]
        inner = [(sign * (edge(y, side) - 0.9 - curve(width, y)), y) for y in span(120, 86, 20)]
        plate("skate_back_%d" % side, outer + inner, 0.0, 0.7, "skate")

    # sensor window with its ring-shaped skate
    plate("sensor_seat", oval(0, 55, 14.6, 23, power=4), 0.15, 0.6, "core")
    ring("skate_sensor", oval(0, 55, 12, 16.5), oval(0, 55, 7.4, 12), 0.0, 0.5, "skate")
    plate("sensor", oval(0, 55, 5.0, 7.5), 0.1, 0.6, "trim")

    # connection switch, DPI button and its light
    plate("switch_seat", oval(18.3, 59, 8.6, 8.6), 0.25, 0.6, "core")
    plate("switch_knob", oval(18.3, 59, 6.0, 2.2, power=3), -0.1, 0.5, "trim")
    plate("dpi_seat", oval(-15.2, 54, 8.4, 11.0, power=2.4), 0.3, 0.6, "core")
    plate("button_dpi", oval(-15.2, 54, 6.0, 8.6, power=2.4), -0.25, 0.6, "trim")
    plate("dpi_light", oval(-15.4, 45.5, 1.6, 1.6), 0.2, 0.6, "blue")
    anchor(5, under(-15.2, 54, -0.9))

    # charging contacts for the dock
    for i, x in enumerate((3.8, -3.2)):
        ring("contact_ring%d" % i, oval(x, 81, 4.8, 4.8), oval(x, 81, 2.2, 2.2), 0.15, 0.6, "gold")
        plate("contact_hole%d" % i, oval(x, 81, 2.2, 2.2), 0.3, 0.6, "core")

    # receiver storage lid
    ring("lid_groove", oval(0, 103, 18, 19, power=7), oval(0, 103, 17.2, 18.2, power=7), 0.4, 0.55, "core")
    plate("lid_notch", oval(0, 97.5, 10, 1.0, power=4), 0.38, 0.55, "core")

    # printing, readable from below with the front of the mouse upwards
    # (text, width, centre, baseline in mm from the front); +x is on the left when seen from below
    prints = [("MODEL V3", 21.0, 4.2, 40.0), ("PRO", 6.6, -11.8, 39.7), ("2.4G", 4.4, 10.6, 51.0),
              ("USB", 4.0, 10.6, 56.0), ("BT", 2.5, 10.6, 61.0), ("DPI", 3.3, -9.3, 59.0),
              ("UK  FC  CE", 14.0, 0.0, 70.0), ("ANATEL  RoHS", 15.0, 0.0, 74.5), ("Made in China", 12.5, 0.0, 90.0)]
    for i, (text, width, x_centre, y) in enumerate(prints):
        verts, faces = lettering(text, width)
        make("print%d" % i, [under(x_centre + width / 2 - x, y - h, 0.42) for x, h in verts], faces, "print")
    ring("print_pro_box", oval(-11.8, 38.5, 9.2, 4.4, power=7), oval(-11.8, 38.5, 8.5, 3.7, power=7),
         0.42, 0.55, "print")


def anchor(index, location):
    """Where the call-out line of a remappable button points."""
    e = bpy.data.objects.new("anchor_%d" % index, None)
    e.location = location * 0.1
    bpy.context.collection.objects.link(e)


# ------------------------------------------------------------------ build

def build():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    material("shell", (0.80, 0.80, 0.81), rough=0.42)
    material("base", (0.012, 0.012, 0.013), rough=0.55)
    material("trim", (0.010, 0.010, 0.011), rough=0.22)
    material("core", (0.004, 0.004, 0.005), rough=0.85)
    material("rubber", (0.016, 0.016, 0.018), rough=0.6)
    material("skate", (0.86, 0.86, 0.87), rough=0.28)
    material("metal", (0.45, 0.45, 0.47), rough=0.3, metal=1.0)
    material("gold", (0.75, 0.53, 0.20), rough=0.3, metal=1.0)
    material("logo", (0.09, 0.09, 0.10), rough=0.4)
    material("print", (0.55, 0.55, 0.57), rough=0.5)
    material("led", (0.0, 0.55, 0.65), rough=0.3, glow=(0.0, 0.85, 1.0))
    material("blue", (0.0, 0.2, 0.8), rough=0.3, glow=(0.05, 0.4, 1.0))

    shell()
    nose_and_base()
    wheel()
    light()
    side_button("button_side_front", SIDE_FRONT, 3)
    side_button("button_side_back", SIDE_BACK, 4)
    logo()
    underside()
    for index, y, x in ((0, 24, -17), (1, 24, 15)):
        anchor(index, point(y / LENGTH, u_at_x(y / LENGTH, x)))
    anchor(2, Vector((0, LENGTH / 2 - WHEEL_Y, WHEEL_Z + WHEEL_R)))

    OUT.parent.mkdir(exist_ok=True)
    bpy.ops.export_scene.gltf(filepath=str(OUT), export_format="GLB", export_apply=True, export_yup=True)
    print("exported", OUT, OUT.stat().st_size, "bytes")


def preview(folder):
    """Renders the views used to compare the model with pictures of the mouse."""
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 24
    scene.render.resolution_x, scene.render.resolution_y = 900, 900
    scene.view_settings.view_transform = "Standard"
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.045, 0.045, 0.05, 1)
    scene.world = world
    for position, energy, size in (((-12, 8, 18), 1900, 8), ((16, -6, 10), 800, 6), ((2, 20, 4), 500, 5),
                                   ((-4, -8, -16), 700, 8)):
        lamp = bpy.data.lights.new("l", "AREA")
        lamp.energy, lamp.size = energy, size
        o = bpy.data.objects.new("l", lamp)
        o.location = position
        o.rotation_euler = (-Vector(position)).to_track_quat("-Z", "Y").to_euler()
        scene.collection.objects.link(o)
    camera = bpy.data.cameras.new("c")
    cam = bpy.data.objects.new("c", camera)
    scene.collection.objects.link(cam)
    scene.camera = cam
    target = Vector((0, 0, 1.8))
    flat = {"top": (0, 0, 50), "left": (-50, 0, 1.8), "front": (0, 50, 1.8), "back": (0, -50, 1.8),
            "bottom": (0, 0, -50)}
    angled = {"photo_front": (17, 30, 11), "photo_left": (-26, 22, 17), "photo_rear": (-20, -27, 20)}
    for name, position in {**flat, **angled}.items():
        cam.location = position
        if name in ("top", "bottom"):
            cam.rotation_euler = (0, 0, 0) if name == "top" else (math.pi, 0, math.pi)
        else:
            cam.rotation_euler = (target - cam.location).to_track_quat("-Z", "Y").to_euler()
        camera.type = "ORTHO" if name in flat else "PERSP"
        camera.ortho_scale, camera.lens = 13.6, 105
        scene.render.filepath = str(Path(folder) / (name + ".png"))
        bpy.ops.render.render(write_still=True)


build()
extra = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
if extra:
    preview(extra[0])
