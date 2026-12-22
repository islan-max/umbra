"""Builds the 3D model of the Attack Shark V3 Pro (web/mouse/mouse.glb).

    "C:\\Program Files\\Blender Foundation\\Blender 5.3\\blender.exe" -b -P tools/build_mouse_model.py -- [preview_dir]

Every shape comes from mouse_measures.json, measured on photos of a real unit: the camera of
each photo was solved from landmarks on the mouse, then the shell was fitted to the outlines
and the seams, buttons and underside were projected onto it. The logo and the printing are vector
drawings made over the same photos (tools/art/*.svg).
Units here are millimetres; the exported file is in centimetres.
Front of the mouse points to +Y, thumb side is -X, the desk is z = 0.
"""
import json
import math
import re
import sys
from functools import lru_cache
from pathlib import Path
from xml.etree import ElementTree

import bmesh
import bpy
from mathutils import Vector
from mathutils.geometry import interpolate_bezier, tessellate_polygon

OUT = Path(__file__).resolve().parents[1] / "web" / "mouse" / "mouse.glb"
M = json.loads(Path(__file__).with_name("mouse_measures.json").read_text())
LENGTH = 127.4
BASE_TOP = 3.2                  # where the black base ends and the shell starts
WHEEL_Y, WHEEL_Z, WHEEL_R, WHEEL_W = 22.0, 23.2, 10.4, 7.4
SLOT_END, SLOT_HALF = 32.2, 4.45  # opening around the wheel
CORNER_Y = 12.0                 # front corner, where the seam of the button meets its front lip
COLUMN = [(0.0, 8.2), (BASE_TOP, 7.8), (19.2, 5.0)]  # half width of the middle of the front, by height

# (position 0 front .. 1 back, millimetres): half width of each side, top profile,
# sideways position of the highest point, and height of the lower edge of each side
LEFT, RIGHT, HEIGHT, PEAK = M["LEFT"], M["RIGHT"], M["HEIGHT"], M["PEAK"]
UNDER = (M["UNDER_RIGHT"], M["UNDER_LEFT"])
# cross sections from the lower edge up to the top, as (width 0..1, height 0..1) per side
STATIONS = [(0, M["SECTIONS"][0]), *zip(M["STATIONS"], M["SECTIONS"]), (1, M["SECTIONS"][-1])]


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


def smooth(points):
    """Evens out the measuring noise along the body; both ends keep their exact shape."""
    out = []
    for i in range(401):
        t = i / 400
        spread = 0.032 * min(1.0, max(0.0, t - 0.10) / 0.08, max(0.0, 0.93 - t) / 0.12)
        steps = [k / 4 for k in range(-10, 11)] if spread else [0]
        weights = [math.exp(-k * k / 2) for k in steps]
        out.append((t, sum(w * curve(points, t + k * spread) for w, k in zip(weights, steps)) / sum(weights)))
    return [p for p in points if p[0] < 0.10] + [p for p in out if 0.10 <= p[0] <= 0.93] + [p for p in points if p[0] > 0.93]


LEFT, RIGHT, HEIGHT = smooth(LEFT), smooth(RIGHT), smooth(HEIGHT)


@lru_cache(maxsize=None)
def profile(t, side):
    """The cross section at t as two curves (width, height) over its own length."""
    pts = []
    for i in range(len(STATIONS[0][1][0])):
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
    floor = curve(UNDER[side], t)
    z = floor + zf * (curve(HEIGHT, t) - floor)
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
    """Where the shell starts on this side: on top of the base, or at its own lower edge."""
    if curve(UNDER[side], t) >= BASE_TOP - 0.05:
        return 0.0 if side == 0 else 2.0
    return u_at_z(t, min(BASE_TOP, curve(HEIGHT, t) - 0.1), side)


def cross_y(x):
    """The seam behind the main buttons: millimetres from the front at sideways position x."""
    return curve(M["CROSS"], x)


def seam_u(t, side):
    y = t * LENGTH
    edge = 0.0 if side == 0 else 2.0
    if y <= CORNER_Y:  # the button reaches the front lip
        return edge
    line = M["SEAM_RIGHT" if side == 0 else "SEAM_LEFT"]
    (y0, x0), (y1, x1) = line[-2:]
    x = curve(line, y) + max(0.0, y - y1) * (x1 - x0) / (y1 - y0)  # goes on straight past the last point
    corner = 4.0
    end = cross_y((x - corner) * (1 if side == 0 else -1))
    if y > end - corner:  # rounded rear corner of the button
        x -= corner - math.sqrt(max(0.0, corner**2 - (y - (end - corner)) ** 2))
    u = u_at_x(t, x if side == 0 else -x)
    first = line[0][0] + 8
    if y < first:  # from the corner of the lip up to the measured line
        start = first / LENGTH
        high = point(start, u_at_x(start, curve(line, first) * (1 if side == 0 else -1))).z
        low = point(CORNER_Y / LENGTH, edge).z
        u = u_at_z(t, low + (high - low) * (y - CORNER_Y) / (first - CORNER_Y), side)
    return u


def half_gap(t):
    """Half the space between the two buttons: wide around the wheel, a hairline behind it."""
    y = t * LENGTH
    if y < SLOT_END - 2.4:
        return SLOT_HALF
    if y < SLOT_END:
        return 0.2 + (SLOT_HALF - 0.2) * math.sqrt(max(0.0, 1 - ((y - SLOT_END + 2.4) / 2.4) ** 2))
    return 0.2


def on_cross_seam(u_of_t, offset):
    """t where the line u_of_t crosses the seam behind the buttons, shifted by offset mm."""
    t = 55.0 / LENGTH
    for _ in range(5):
        t = (cross_y(point(t, u_of_t(t)).x) + offset) / LENGTH
    return t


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


def button_panel(name, end, u_from, u_to, wall=0.8, nt=100, nu=34):
    """A separate piece of the shell, with a dark wall around its edge so the seam reads.

    end(u_of_t) says where the piece stops along the line u_of_t.
    """
    columns = []
    for j in range(nu + 1):
        def u_of_t(t, f=j / nu):
            return u_from(t) + (u_to(t) - u_from(t)) * f
        columns.append([(t, u_of_t(t)) for t in eased(0, end(u_of_t), nt)])
    uv = [list(row) for row in zip(*columns)]
    rows = [[point(t, u) for t, u in row] for row in uv]
    # evens out the tip of the button, where the measured sections change fast; every second
    # pass pushes back out, so the tip keeps its size
    for strength in [0.6, -0.62] * 30 + [0.6] * 5:
        old = [list(row) for row in rows]
        for i in range(1, nt):
            for j in range(1, nu):
                p = old[i][j]
                far = math.hypot(abs(p.x) - 33, LENGTH / 2 - 11 - p.y) / 11
                if far < 1:
                    around = (old[i - 1][j] + old[i + 1][j] + old[i][j - 1] + old[i][j + 1]) / 4
                    rows[i][j] = p + (around - p) * strength * (1 - far * far) ** 2
    loft(name, rows, "shell")
    last_r, last_c = nt, nu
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


# ------------------------------------------------------------------ parts

def shell():
    gap = 0.15

    def gap_u(t):
        return 0.004 * min(1.0, max(0.0, t * LENGTH - CORNER_Y) / 2)

    def button_end(u_of_t):
        return on_cross_seam(u_of_t, -gap)

    # main buttons
    button_panel("button_right", button_end,
                 lambda t: seam_u(t, 0) + gap_u(t), lambda t: u_at_x(t, half_gap(t)))
    button_panel("button_left", button_end,
                 lambda t: u_at_x(t, -half_gap(t)), lambda t: seam_u(t, 1) - gap_u(t))
    # the strip with the light, in front of the wheel
    button_panel("nose", lambda _: 12.8 / LENGTH,
                 lambda t: u_at_x(t, SLOT_HALF - 0.25), lambda t: u_at_x(t, 0.25 - SLOT_HALF),
                 nt=30, nu=14)

    # one welded piece: both side walls plus the whole back
    side_n, back_n = 22, 60
    verts, faces = [], []

    def add(rows):
        faces.extend(grid(len(rows), len(rows[0]), len(verts)))
        verts.extend(v for row in rows for v in row)

    start_r = on_cross_seam(lambda t: seam_u(t, 0) - gap_u(t), gap)
    start_l = on_cross_seam(lambda t: seam_u(t, 1) + gap_u(t), gap)
    add([[point(t, u) for u in span(low_u(t, 0), seam_u(t, 0) - gap_u(t), side_n)]
         for t in eased(CORNER_Y / LENGTH, start_r, 90)])
    add([[point(t, u) for u in span(seam_u(t, 1) + gap_u(t), low_u(t, 1), side_n)]
         for t in eased(CORNER_Y / LENGTH, start_l, 90)])

    right_cut, left_cut = seam_u(start_r, 0) - gap_u(start_r), 2 - (seam_u(start_l, 1) + gap_u(start_l))
    right_low, left_low = low_u(start_r, 0), 2 - low_u(start_l, 1)

    def edges(t):
        """u of the right edge, right cut, left cut and left edge of the back at t."""
        r0, l0 = low_u(t, 0), 2 - low_u(t, 1)
        r1 = r0 + (right_cut - right_low) / (1 - right_low) * (1 - r0)
        l1 = l0 + (left_cut - left_low) / (1 - left_low) * (1 - l0)
        return r0, r1, 2 - l1, 2 - l0

    # (u as a function of t, t where that column starts), right to left
    columns = [(lambda t, f=j / side_n: edges(t)[0] + (edges(t)[1] - edges(t)[0]) * f, start_r)
               for j in range(side_n + 1)]
    for j in range(1, back_n + 1):
        def across(t, f=j / back_n):
            return edges(t)[1] + (edges(t)[2] - edges(t)[1]) * f
        start = start_l if j == back_n else on_cross_seam(across, gap)
        columns.append((across, start))
    columns += [(lambda t, f=j / side_n: edges(t)[2] + (edges(t)[3] - edges(t)[2]) * f, start_l)
                for j in range(1, side_n + 1)]
    add([[point(t, u_of_t(t)) for u_of_t, t in ((c, s + (1 - s) * e) for c, s in columns)]
         for e in eased(0, 1, 110)])
    make("body", verts, faces, "shell", weld=True)

    # dark inside, visible through the seams and around the wheel
    rows = []
    for t in eased(0.022, 0.995, 130):
        row = []
        for u in span(low_u(t, 0), low_u(t, 1), 90):
            p = point(t, u)
            in_slot = abs(p.x) < 5.0 and 12.0 < t * LENGTH < SLOT_END
            at_tip = max(0.0, 1 - max(0.0, t * LENGTH - 16) / 10) * max(0.0, min(1.0, (abs(p.x) - 14) / 10))
            row.append(p - normal(t, u) * (8.0 if in_slot else 1.4 + 4.6 * at_tip))
        rows.append(row)
    loft("core", rows, "core")

    # closing face at the tail
    edge = [point(1.0, u) for u in span(low_u(1.0, 0), low_u(1.0, 1), 48)]
    make("cap_back", edge, [tuple(range(len(edge)))], "shell")


CORNER_T = 0.158                # where the front face ends on each side


def base_front(x):
    """A point of the front edge of the base, which ends where the side walls start."""
    left, right = point(CORNER_T, low_u(CORNER_T, 1)), point(CORNER_T, low_u(CORNER_T, 0))
    ends = [(p.x, LENGTH / 2 - p.y) for p in (left, right)]
    return Vector((x, LENGTH / 2 - curve([ends[0], *M["BASE_FRONT"], ends[1]], x), BASE_TOP))


def front_face():
    """Under the lip of each button: an open gap, then a plate that ends at the middle column."""
    def inward(p, by):
        """Moves a point into the mouse, level with the desk."""
        return p + Vector((-p.x, LENGTH / 2 - 45 - p.y, 0)).normalized() * by

    for side in (0, 1):
        lip = [point(t, low_u(t, side)) for t in eased(0, CORNER_T, 90)]
        key, sign, last = "pm"[side], (1, -1)[side], abs(lip[-1].x)
        first, inner = abs(lip[0].x), curve(COLUMN, BASE_TOP) + 0.3
        corner = abs(point(CORNER_Y / LENGTH, 0.0 if side == 0 else 2.0).x)
        plate_rows, recess = [], []
        for p in lip:
            x = abs(p.x)
            y = LENGTH / 2 - p.y
            if y < CORNER_Y:
                along = 0.86 * min(1.0, (x - first) / (corner - first))
            else:  # down the corner, where the plate meets the side wall
                along = 0.86 + 0.14 * min(1.0, (y - CORNER_Y) / (CORNER_T * LENGTH - CORNER_Y))
            bottom = base_front(sign * (inner + along * (last - inner)))
            shut = min(1.0, max(0.0, (CORNER_Y - y) / 2.6)) ** 0.5  # the gap curls shut at the corner
            opened = shut * min(3.4, max(1.3, curve(M["LIP"][key], x) - curve(M["GAP"][key], x)))
            height = max(p.z - bottom.z, 0.01)
            top = inward(p, 0.25 * shut).lerp(bottom, min(0.9, opened / height))
            edge = min(0.8, height * 0.3) * shut
            low = [top + (bottom - top) * f for f in span(edge / max((bottom - top).length, 0.01), 1, 10)]
            plate_rows.append([inward(top + (bottom - top).normalized() * 0.5 * shut, 0.75 * shut), inward(top, 0.5 * shut),
                               inward(top.lerp(low[0], 0.35), 0.13 * shut)] + low)
            if shut:
                recess.append([inward(p, 0.1 * shut), inward(p, 2.2 * shut), inward(top, 2.0 * shut),
                               inward(bottom.lerp(top, 0.8), 1.6 * shut)])
        loft("front_plate%d" % side, plate_rows, "shell", sharp=50)
        loft("front_gap%d" % side, recess, "core")
        loft("front_return%d" % side, [[q, q + Vector((0, -2.4, 0))] for q in plate_rows[0][1:]], "shell")


def column():
    """The middle of the front, set back between the plates, and the charging port in it."""
    low, high = base_front(0), Vector((0, LENGTH / 2 - 1.2, 19.2))
    chin = 5.0  # the black base rises around the port

    def front(z, x, by=0.0):
        return Vector((x, low.y + (high.y - low.y) * (z - low.z) / (high.z - low.z) - 0.8 + by, z))

    def panel(name, bottom, top, by, look):
        rows = [[front(z, side * curve(COLUMN, z), by) for side in (-1, 1)] for z in span(bottom, top, 12)]
        shelf = [q + Vector((0, -1.5, 0)) for q in rows[-1]]
        loft(name, rows + [shelf], look, sharp=30)

    panel("column", chin - 0.3, 19.0, 0.0, "shell")
    panel("column_base", 0.5, chin, 0.35, "base")
    # front of the strip with the light
    y = LENGTH / 2 - 0.05
    loft("nose_front", [[Vector((x, y - back, z)) for x in (-4.2, 4.2)]
                        for back, z in ((0, 19.75), (0, 17.6), (2.0, 17.5))], "shell", sharp=30)

    outward = Vector((0, high.z - low.z, high.y - low.y)).normalized()
    outward.z = -abs(outward.z)
    centre = front(5.4, 0)
    for name, w, h, forward, look, keep in (("port_scoop", 11.8, 5.6, 0.10, "shell", 1),
                                            ("port_chin", 11.8, 5.6, 0.55, "base", -1),
                                            ("port_ring", 9.6, 3.7, 0.75, "metal", 0),
                                            ("port_hole", 8.6, 2.7, 0.90, "core", 0),
                                            ("port_tongue", 6.4, 0.7, 0.98, "trim", 0)):
        pts = oval(0, 0, w, h, power=3.2)
        if keep:  # white above the edge of the base, black below it
            pts = [(x, max(y, chin - 5.4) if keep > 0 else min(y, chin - 5.4)) for x, y in pts]
        n = len(pts)
        verts = [Vector((x, y, 0.4)) for x, y in pts] + [Vector((x, y, -1.2)) for x, y in pts]
        faces = [tuple(range(n))] + [(k, k + n, (k + 1) % n + n, (k + 1) % n) for k in range(n)]
        obj = make(name, verts, faces, look, sharp=35)
        obj.rotation_euler = outward.to_track_quat("Z", "Y").to_euler()
        obj.location = (centre + outward * forward) * 0.1


def base():
    """The black bottom: it follows the lower edge of the shell and narrows toward the desk."""
    ts = eased(CORNER_T, 1, 130)
    right = [point(t, low_u(t, 0)) for t in ts]
    left = [point(t, low_u(t, 1)) for t in ts]
    front = [base_front(x) for x in span(left[0].x, right[0].x, 60)]
    loop = right + left[::-1] + front[1:-1]

    def inset(p, by, z):
        from_front = LENGTH / 2 - p.y
        floor = min(curve(UNDER[0], from_front / LENGTH), 1.0)  # the base stays thick at the tail
        rear = max(0.0, (from_front - (LENGTH - 14)) / 14)
        ahead = max(0.0, 1 - max(0.0, from_front - 17) / 4)  # the front is almost upright
        by *= 1 - 0.72 * ahead
        y = p.y - by if from_front < 22 else p.y + by * rear**2
        across = p.x - curve(PEAK, from_front / LENGTH)  # the tail is not centred on x = 0
        return Vector((p.x - math.copysign(min(by, abs(across) * 0.6), across), y,
                       min(max(floor, z), p.z)))

    rings = [loop, [inset(p, 0.25, 2.9) for p in loop], [inset(p, 2.3, 0.75) for p in loop],
             [inset(p, 3.0, 0.5) for p in loop]]
    n = len(loop)
    faces = [(r * n + k, r * n + (k + 1) % n, (r + 1) * n + (k + 1) % n, (r + 1) * n + k)
             for r in range(3) for k in range(n)]
    faces.append(tuple(range(3 * n, 4 * n)))
    make("base", [v for ring_ in rings for v in ring_], faces, "base", sharp=30)


def wheel():
    segments = 240

    def lathe(name, shape, look, groove=0.0, sharp=28):
        """Turns a profile [(sideways, radius)] around the axle; grooves cut its inner points."""
        verts = []
        for k in range(segments):
            a = 2 * math.pi * k / segments
            for i, (x, radius) in enumerate(shape):
                d = radius - (groove if k % 3 == 0 and 1 < i < len(shape) - 2 else 0)
                verts.append(Vector((x, LENGTH / 2 - WHEEL_Y + d * math.cos(a), WHEEL_Z + d * math.sin(a))))
        n = len(shape)
        make(name, verts, [(k * n + i, k * n + i + 1, (k + 1) % segments * n + i + 1, (k + 1) % segments * n + i)
                           for k in range(segments) for i in range(n - 1)], look, sharp=sharp)

    r, half, tread = WHEEL_R, WHEEL_W / 2, WHEEL_W / 2 - 0.85
    lathe("wheel", [(-tread, r - 2), (-tread, r - 0.35), (-tread + 0.4, r), (0, r + 0.1),
                    (tread - 0.4, r), (tread, r - 0.35), (tread, r - 2)], "rubber", groove=0.22)
    for side in (-1, 1):
        lathe("wheel_rim%d" % (side > 0),
              [(side * x, radius) for x, radius in ((tread - 0.1, r - 0.55), (half - 0.25, r - 0.6), (half, r - 0.85),
                                                    (half, r - 2.7), (half - 0.2, r - 2.95), (half - 0.9, r - 3))],
              "shell", sharp=50)
        lathe("wheel_hub%d" % (side > 0), [(side * (half - 0.7), r - 2.9), (side * (half - 0.7), 0.0)], "trim")


def light():
    t = 8.8 / LENGTH
    z = point(t, u_at_x(t, 0)).z
    plate("light", oval(0, 8.8, 3.6, 0.95, power=3), z - 0.2, z + 0.16, "led")
    plate("light_back", oval(0, 8.8, 4.8, 2.0, power=3), z - 0.9, z - 0.25, "core")  # no glow inside


def on_side(y, z, lift):
    """A point of the thumb side wall, `lift` millimetres proud of it."""
    t = y / LENGTH
    u = u_at_z(t, z, 1)
    return point(t, u) + normal(t, u) * lift


def side_button(name, shape, index):
    edge = outline(shape, 4)
    centre = sum(edge, Vector((0, 0))) / len(edge)
    n = len(edge)

    def rings(steps):
        return [on_side(*(centre + (p - centre) * scale), lift) for scale, lift in steps for p in edge]

    def bands(count):
        return [(r * n + k, r * n + (k + 1) % n, (r + 1) * n + (k + 1) % n, (r + 1) * n + k)
                for r in range(count - 1) for k in range(n)]

    steps = [(1.0, -0.2), (0.995, 0.95), (0.975, 1.25), (0.90, 1.55), (0.6, 1.65), (0.3, 1.68)]
    verts = rings(steps) + [on_side(*centre, 1.7)]
    last = (len(steps) - 1) * n
    faces = bands(len(steps)) + [(last + k, last + (k + 1) % n, len(verts) - 1) for k in range(n)]
    make(name, verts, faces, "trim", sharp=60)
    make(name + "_gap", rings([(1.09, 0.1), (0.98, 0.14)]), bands(2), "core")
    anchor(index, on_side(*centre, 2.4))


def inside(p, loop):
    """Even-odd test: is the point inside the closed loop?"""
    hit = False
    for (x0, y0), (x1, y1) in zip(loop, loop[1:] + loop[:1]):
        if (y0 > p[1]) != (y1 > p[1]) and p[0] < x0 + (p[1] - y0) / (y1 - y0) * (x1 - x0):
            hit = not hit
    return hit


def shapes(loops):
    """Groups traced loops into [outline, hole, hole...], one group per solid piece."""
    around = [[j for j, other in enumerate(loops) if j != i and inside(loop[0], other)]
              for i, loop in enumerate(loops)]
    return [[loop] + [loops[j] for j in range(len(loops))
                      if i in around[j] and len(around[j]) == len(around[i]) + 1]
            for i, loop in enumerate(loops) if len(around[i]) % 2 == 0]


def filled(loops, max_edge=None):
    """Triangles filling a set of closed 2D loops (holes included), optionally subdivided."""
    tris = []
    for group in shapes(loops):
        flat = [Vector(p) for loop in group for p in loop]
        tris += [[flat[i] for i in tri] for tri in
                 tessellate_polygon([[Vector((*p, 0)) for p in loop] for loop in group])]
    done = []
    while tris:
        a, b, c = tris.pop()
        sides = [((a - b).length, a, b, c), ((b - c).length, b, c, a), ((c - a).length, c, a, b)]
        length, p, q, r = max(sides, key=lambda side: side[0])
        if max_edge and length > max_edge:
            mid = (p + q) / 2
            tris += [(p, mid, r), (mid, q, r)]
        else:
            done.append((a, b, c))
    verts = [v for tri in done for v in tri]
    return verts, [(i, i + 1, i + 2) for i in range(0, len(verts), 3)]


def art(name):
    """The shapes drawn in tools/art/<name>.svg: (fill override, closed loops in mm)."""
    found = []
    root = ElementTree.parse(Path(__file__).with_name("art") / (name + ".svg")).getroot()
    for node in root.iter("{http://www.w3.org/2000/svg}path"):
        loops = []
        for command, numbers in re.findall(r"([MLC])([^MLCZ]*)", node.get("d")):
            values = [float(n) for n in numbers.split()]
            points = [Vector(values[i:i + 2]) for i in range(0, len(values), 2)]
            if command == "M":
                loops.append(points)
            elif command == "L":
                loops[-1] += points
            else:
                loops[-1] += interpolate_bezier(loops[-1][-1], *points, 9)[1:]
        for loop in loops:  # tessellation fails on repeated points
            loop[:] = [p for p, before in zip(loop, loop[-1:] + loop[:-1]) if (p - before).length > 0.004]
        found.append((node.get("fill"), [loop for loop in loops if len(loop) > 2]))
    return found


def decal(name, drawn, place, material_name, max_edge=None, weld=False):
    """One mesh with every shape laid on the surface; place(u, v, layer) gives the 3D point."""
    verts, faces = [], []
    for i, loops in enumerate(drawn):
        flat, triangles = filled(loops, max_edge)
        faces += [tuple(k + len(verts) for k in triangle) for triangle in triangles]
        verts += [place(u, v, 0.002 * (i % 3)) for u, v in flat]  # overlapping strokes never z-fight
    make(name, verts, faces, material_name, weld=weld)


def logo():
    """The shark fin and lettering on the thumb side."""
    decal("logo", [loops for _, loops in art("logo")],
          lambda y, z, layer: on_side(y, -z, 0.14 + layer), "logo", max_edge=1.0, weld=True)


def underside():
    parts = M["UNDERSIDE"]

    def fit(name, power=2.0, grow=0.0):
        """Oval inscribed in the measured bounding box of a part."""
        xs, ys = zip(*parts[name])
        return oval((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2,
                    max(xs) - min(xs) + grow, max(ys) - min(ys) + grow, power=power)

    def groove(name, points, width=0.35):
        centre = sum((Vector(p) for p in points), Vector((0, 0))) / len(points)
        inner = [tuple(Vector(p) + (centre - Vector(p)).normalized() * width) for p in points]
        ring(name, points, inner, 0.42, 0.55, "core")

    for name in ("skate_front", "skate_back_p", "skate_back_m"):
        edge = outline(parts[name], 3)
        centre = sum(edge, Vector((0, 0))) / len(edge)
        plate(name, [p.lerp(centre, 0.03) for p in edge], 0.25, 0.7, "skate")

    groove("spine", parts["spine"])
    # sensor window with its ring-shaped skate
    ring("skate_sensor", fit("sensor_outer", 2.6), fit("sensor_inner", 2.6), 0.0, 0.5, "skate")
    plate("sensor_seat", fit("sensor_inner", 2.6), 0.2, 0.6, "core")
    plate("sensor", fit("sensor_eye", 4), 0.1, 0.6, "trim")

    # connection switch, DPI button and its light
    plate("switch_seat", fit("switch_seat", 2.6), 0.3, 0.6, "core")
    plate("switch_knob", fit("switch_knob", 3), -0.1, 0.5, "trim")
    plate("dpi_seat", fit("dpi_seat", 2.6), 0.3, 0.6, "core")
    plate("button_dpi", fit("dpi_button", 2.4), -0.25, 0.6, "trim")
    plate("dpi_light", fit("dpi_light"), 0.2, 0.6, "core")
    xs, ys = zip(*parts["dpi_button"])
    anchor(5, under(sum(xs) / len(xs), sum(ys) / len(ys), -0.9))

    # charging contacts for the dock
    for name in ("contact_p", "contact_m"):
        ring(name + "_seat", fit(name, grow=0.8), fit(name, grow=-0.6), 0.2, 0.6, "core")
        plate(name, fit(name, grow=-0.6), 0.15, 0.6, "gold")

    # receiver storage lid
    groove("lid_groove", fit("lid", 8))
    plate("lid_slot", fit("lid_slot", 6), 0.38, 0.55, "core")
    plate("lid_notch", parts["lid_notch"], 0.38, 0.55, "core")
    plate("lid_arrow", parts["lid_arrow"], 0.38, 0.55, "print")
    plate("tab_front", fit("tab_front", 6), 0.2, 0.6, "trim")

    # printing and certification marks (the serial number is left out)
    drawn = art("underside")
    for name, dim in (("print", False), ("print_dim", True)):
        decal(name, [loops for fill, loops in drawn if bool(fill) == dim],
              lambda x, y, layer: under(-x, y, 0.42 + layer), name)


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
    material("print", (0.45, 0.46, 0.47), rough=0.5)
    material("print_dim", (0.10, 0.11, 0.12), rough=0.4)
    material("led", (0.0, 0.55, 0.65), rough=0.3, glow=(0.0, 0.85, 1.0))

    shell()
    front_face()
    column()
    base()
    wheel()
    light()
    side_button("button_side_front", M["SIDE_FRONT"], 3)
    side_button("button_side_back", M["SIDE_BACK"], 4)
    logo()
    underside()
    for index, y, x in ((0, 28, -17), (1, 28, 15)):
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
