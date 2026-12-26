#!/usr/bin/env python3
"""rbxref — a reference implementation of RustBlox's place-file pipeline, in Python.

Why this exists
---------------
The Rust crates in this repository were written in an environment without a Rust
toolchain, so the algorithms (place parsing, box scene building, camera framing,
near-plane clipping, z-buffered rasterising, the stored-DEFLATE PNG writer) are
mirrored here in ~300 readable lines of Python. Two things follow:

* `tools/rbxref.py check` prints the numbers the Rust test suite asserts, so the
  expectations in the tests were computed by an independent implementation;
* `tools/rbxref.py render` writes docs/screenshots/baseplate.png, so you can see
  what the Rust renderer is aiming at before `cargo run` is available.

The Python code is a *reference*, not a second product: it reads `.rbxlx` only and
it deliberately follows the same code structure as the Rust modules.

Usage
-----
    python3 tools/rbxref.py check  examples/baseplate.rbxlx
    python3 tools/rbxref.py render examples/baseplate.rbxlx -o docs/screenshots/baseplate.png
    python3 tools/rbxref.py tree   examples/baseplate.rbxlx --depth 2
"""

from __future__ import annotations

import argparse
import math
import pathlib
import sys
import xml.etree.ElementTree as ET
import zlib

# --------------------------------------------------------------------------------------
# rustblox-core equivalents
# --------------------------------------------------------------------------------------


def v_add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def v_sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def v_mul(a, s):
    return (a[0] * s, a[1] * s, a[2] * s)


def v_dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def v_cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def v_len(a):
    return math.sqrt(v_dot(a, a))


def v_unit(a):
    length = v_len(a)
    return (0.0, 0.0, 0.0) if length <= 1e-20 else v_mul(a, 1.0 / length)


def cframe_from_rows(rows):
    """12 numbers: position, then the rotation rows R00..R22 (row-major)."""
    position = (rows[0], rows[1], rows[2])
    rotation = [rows[3:6], rows[6:9], rows[9:12]]

    def transform_point(p):
        return (
            rotation[0][0] * p[0] + rotation[0][1] * p[1] + rotation[0][2] * p[2] + position[0],
            rotation[1][0] * p[0] + rotation[1][1] * p[1] + rotation[1][2] * p[2] + position[1],
            rotation[2][0] * p[0] + rotation[2][1] * p[1] + rotation[2][2] * p[2] + position[2],
        )

    return position, transform_point


BRICK_COLORS = {194: (163, 162, 165), 21: (196, 40, 28), 1: (242, 243, 243), 26: (27, 42, 53)}


def colour_from_uint32(packed):
    return (((packed >> 16) & 0xFF) / 255.0, ((packed >> 8) & 0xFF) / 255.0, (packed & 0xFF) / 255.0)


# --------------------------------------------------------------------------------------
# rustblox-rbx::place_xml equivalent
# --------------------------------------------------------------------------------------

BASE_PART_CLASSES = {
    "Part",
    "WedgePart",
    "CornerWedgePart",
    "TrussPart",
    "MeshPart",
    "SpawnLocation",
    "Seat",
    "VehicleSeat",
    "UnionOperation",
    "NegateOperation",
}
CFRAME_KEYS = ["X", "Y", "Z", "R00", "R01", "R02", "R10", "R11", "R12", "R20", "R21", "R22"]
# Enum.PartType, as stored in the `shape` property.
PART_TYPES = {0: "Ball", 1: "Block", 2: "Cylinder", 3: "Wedge", 4: "CornerWedge"}
CYLINDER_SEGMENTS = 16
BALL_SEGMENTS = 16
BALL_RINGS = 8


class Instance:
    def __init__(self, class_name, name):
        self.class_name = class_name
        self.name = name
        self.properties = {}
        self.children = []

    def walk(self, depth=0):
        yield self, depth
        for child in self.children:
            yield from child.walk(depth + 1)

    def find(self, path):
        current = self
        for segment in [part for part in path.split("/") if part]:
            if segment in (current.name, current.class_name):
                continue
            matches = [c for c in current.children if segment in (c.name, c.class_name)]
            if not matches:
                return None
            current = matches[0]
        return current

    def size(self):
        return self.properties.get("size") or self.properties.get("Size")

    def cframe(self):
        return self.properties.get("CFrame")

    def colour(self):
        direct = self.properties.get("Color3uint8") or self.properties.get("Color")
        if direct is not None:
            return direct
        brick = self.properties.get("BrickColor")
        if brick is not None:
            rgb = BRICK_COLORS.get(int(brick), (163, 162, 165))
            return tuple(channel / 255.0 for channel in rgb)
        return None

    def transparency(self):
        return float(self.properties.get("Transparency", 0.0))

    def is_base_part(self):
        return self.class_name in BASE_PART_CLASSES

    def part_type(self):
        if self.class_name == "WedgePart":
            return "Wedge"
        if self.class_name == "CornerWedgePart":
            return "CornerWedge"
        shape = self.properties.get("shape") or self.properties.get("Shape")
        if shape is None:
            return "Block"
        text = str(shape).strip()
        if text.isdigit():
            return PART_TYPES.get(int(text), "Block")
        for name in PART_TYPES.values():
            if name.lower() == text.rsplit(".", 1)[-1].lower():
                return name
        return "Block"""



def parse_property(element):
    tag = element.tag
    name = element.get("name")
    text = (element.text or "").strip()

    def child_float(key):
        child = element.find(key)
        return float(child.text) if child is not None and child.text else None

    if tag in ("string", "ProtectedString", "Content", "token", "Ref"):
        return name, text
    if tag == "bool":
        return name, text.lower() == "true"
    if tag in ("int", "int64"):
        return name, int(text or 0)
    if tag in ("float", "double"):
        return name, float(text or 0.0)
    if tag == "Vector3":
        return name, (child_float("X") or 0.0, child_float("Y") or 0.0, child_float("Z") or 0.0)
    if tag == "Vector2":
        return name, (child_float("X") or 0.0, child_float("Y") or 0.0)
    if tag == "CoordinateFrame":
        default = {"R00": 1.0, "R11": 1.0, "R22": 1.0}
        rows = [child_float(key) if child_float(key) is not None else default.get(key, 0.0) for key in CFRAME_KEYS]
        return name, cframe_from_rows(rows)
    if tag == "Color3":
        return name, (child_float("R") or 0.0, child_float("G") or 0.0, child_float("B") or 0.0)
    if tag == "Color3uint8":
        return name, colour_from_uint32(int(text))
    return name, text


def parse_place(path):
    root_element = ET.parse(path).getroot()
    if root_element.tag != "roblox":
        raise SystemExit(f"{path}: not a <roblox> document")

    def build(item):
        instance = Instance(item.get("class"), item.get("class"))
        for child in item:
            if child.tag == "Properties":
                for prop in child:
                    key, value = parse_property(prop)
                    if key == "Name":
                        instance.name = value
                    else:
                        instance.properties[key] = value
            elif child.tag == "Item":
                instance.children.append(build(child))
        return instance

    data_model = Instance("DataModel", "DataModel")
    for item in root_element.findall("Item"):
        data_model.children.append(build(item))
    return data_model


# --------------------------------------------------------------------------------------
# rustblox-render::scene equivalent
# --------------------------------------------------------------------------------------

SIDES = [((0, 2, 3, 1)), ((4, 5, 7, 6)), ((0, 4, 6, 2)), ((1, 3, 7, 5)), ((0, 1, 5, 4)), ((2, 6, 7, 3))]


def box_faces(transform, size, colour):
    half = (size[0] / 2.0, size[1] / 2.0, size[2] / 2.0)
    local = [
        (-half[0], -half[1], -half[2]),
        (half[0], -half[1], -half[2]),
        (-half[0], half[1], -half[2]),
        (half[0], half[1], -half[2]),
        (-half[0], -half[1], half[2]),
        (half[0], -half[1], half[2]),
        (-half[0], half[1], half[2]),
        (half[0], half[1], half[2]),
    ]
    world = [transform(point) for point in local]
    faces = []
    for side in SIDES:
        faces.append((world[side[0]], world[side[1]], world[side[2]], colour))
        faces.append((world[side[0]], world[side[2]], world[side[3]], colour))
    return faces


def wedge_faces(transform, size, colour):
    hx, hy, hz = size[0] / 2.0, size[1] / 2.0, size[2] / 2.0
    bbl = (-hx, -hy, -hz)
    bbr = (hx, -hy, -hz)
    btl = (-hx, hy, -hz)
    btr = (hx, hy, -hz)
    fbl = (-hx, -hy, hz)
    fbr = (hx, -hy, hz)
    quads = [
        (bbl, bbr, fbr, fbl),      # bottom
        (bbl, bbr, btr, btl),      # vertical back
        (fbl, fbr, btr, btl),      # slope
    ]
    triangles = [
        (bbl, btl, fbl),           # left side
        (bbr, fbr, btr),           # right side
    ]
    world = lambda point: transform(point)
    faces = []
    for a, b, c, d in quads:
        faces.append((world(a), world(b), world(c), colour))
        faces.append((world(a), world(c), world(d), colour))
    for a, b, c in triangles:
        faces.append((world(a), world(b), world(c), colour))
    return faces


def corner_wedge_faces(transform, size, colour):
    hx, hy, hz = size[0] / 2.0, size[1] / 2.0, size[2] / 2.0
    apex = (hx, hy, -hz)
    bbl = (-hx, -hy, -hz)
    bbr = (hx, -hy, -hz)
    fbr = (hx, -hy, hz)
    fbl = (-hx, -hy, hz)
    faces = []
    for a, b, c, d in [(bbl, bbr, fbr, fbl)]:
        faces.append((transform(a), transform(b), transform(c), colour))
        faces.append((transform(a), transform(c), transform(d), colour))
    for a, b, c in [
        (bbl, bbr, apex),
        (bbr, fbr, apex),
        (fbr, fbl, apex),
        (fbl, bbl, apex),
    ]:
        faces.append((transform(a), transform(b), transform(c), colour))
    return faces


def cylinder_faces(transform, size, colour):
    hx, hy, hz = size[0] / 2.0, size[1] / 2.0, size[2] / 2.0
    ring = lambda angle, y: (hx * math.cos(angle), y, hz * math.sin(angle))
    top_centre = (0.0, hy, 0.0)
    bottom_centre = (0.0, -hy, 0.0)
    faces = []
    for segment in range(CYLINDER_SEGMENTS):
        start = segment / CYLINDER_SEGMENTS * math.tau
        end = (segment + 1) / CYLINDER_SEGMENTS * math.tau
        bs, be = ring(start, -hy), ring(end, -hy)
        ts, te = ring(start, hy), ring(end, hy)
        faces.append((transform(bs), transform(be), transform(te), colour))
        faces.append((transform(bs), transform(te), transform(ts), colour))
        faces.append((transform(top_centre), transform(ts), transform(te), colour))
        faces.append((transform(bottom_centre), transform(be), transform(bs), colour))
    return faces


def ball_faces(transform, size, colour):
    hx, hy, hz = size[0] / 2.0, size[1] / 2.0, size[2] / 2.0

    def point(ring_index, segment):
        latitude = math.pi * ring_index / BALL_RINGS
        longitude = math.tau * segment / BALL_SEGMENTS
        return (
            hx * math.sin(latitude) * math.cos(longitude),
            hy * math.cos(latitude),
            hz * math.sin(latitude) * math.sin(longitude),
        )

    faces = []
    for ring_index in range(BALL_RINGS):
        for segment in range(BALL_SEGMENTS):
            next_segment = (segment + 1) % BALL_SEGMENTS
            top_a = point(ring_index, segment)
            top_b = point(ring_index, next_segment)
            bottom_a = point(ring_index + 1, next_segment)
            bottom_b = point(ring_index + 1, segment)
            if ring_index == 0:
                faces.append((transform(top_a), transform(bottom_b), transform(bottom_a), colour))
            elif ring_index + 1 == BALL_RINGS:
                faces.append((transform(top_a), transform(top_b), transform(bottom_b), colour))
            else:
                faces.append((transform(top_a), transform(top_b), transform(bottom_a), colour))
                faces.append((transform(top_a), transform(bottom_a), transform(bottom_b), colour))
    return faces


def part_faces(part_type, transform, size, colour):
    if part_type == "Wedge":
        return wedge_faces(transform, size, colour)
    if part_type == "CornerWedge":
        return corner_wedge_faces(transform, size, colour)
    if part_type == "Cylinder":
        return cylinder_faces(transform, size, colour)
    if part_type == "Ball":
        return ball_faces(transform, size, colour)
    return box_faces(transform, size, colour)


def build_scene(tree):
    faces = []
    stats = {"parts": 0, "hidden": 0, "skipped": 0}
    bounds_min = [math.inf] * 3
    bounds_max = [-math.inf] * 3
    for instance, _depth in tree.walk():
        if not instance.is_base_part():
            continue
        if instance.transparency() >= 1.0:
            stats["hidden"] += 1
            continue
        cframe = instance.cframe()
        size = instance.size()
        if cframe is None or size is None or min(size) <= 0:
            stats["skipped"] += 1
            continue
        colour = instance.colour() or tuple(channel / 255.0 for channel in (163, 162, 165))
        stats["parts"] += 1
        position, transform = cframe
        for face in part_faces(instance.part_type(), transform, size, colour):
            for vertex in face[:3]:
                for axis in range(3):
                    bounds_min[axis] = min(bounds_min[axis], vertex[axis])
                    bounds_max[axis] = max(bounds_max[axis], vertex[axis])
            faces.append(face)
    return faces, stats, tuple(bounds_min), tuple(bounds_max)


# --------------------------------------------------------------------------------------
# rustblox-core::camera + rustblox-render::raster equivalents
# --------------------------------------------------------------------------------------


def camera_framing_orbit(bounds_min, bounds_max, yaw_deg, pitch_deg, aspect, fov_y_deg):
    target = tuple((bounds_min[axis] + bounds_max[axis]) / 2.0 for axis in range(3))
    radius = max(v_len(v_sub(bounds_max, bounds_min)) / 2.0, 1.0)
    half_y = math.radians(fov_y_deg) / 2.0
    half_x = math.atan(math.tan(half_y) * aspect)
    distance = max(radius / math.sin(half_y), radius / math.sin(half_x)) * 1.05
    yaw = math.radians(yaw_deg)
    pitch = math.radians(max(-89.0, min(89.0, pitch_deg)))
    direction = (math.cos(pitch) * math.sin(yaw), math.sin(pitch), math.cos(pitch) * math.cos(yaw))
    position = v_add(target, v_mul(direction, distance))
    return position, target, fov_y_deg


def camera_basis(position, target, up=(0.0, 1.0, 0.0)):
    forward = v_unit(v_sub(target, position))
    right = v_unit(v_cross(forward, up))
    up_vector = v_cross(right, forward)
    return right, up_vector, forward


def render(faces, position, target, width, height, fov_y_deg, sky_top=(32, 52, 78), sky_bottom=(176, 200, 214), ambient=0.32):
    right, up, forward = camera_basis(position, target)
    focal = (height * 0.5) / math.tan(math.radians(fov_y_deg) / 2.0)
    half_width, half_height = width / 2.0, height / 2.0
    pixels = bytearray(width * height * 4)

    for y in range(height):
        blend = y / max(height - 1, 1)
        colour = [sky_top[i] + (sky_bottom[i] - sky_top[i]) * blend for i in range(3)]
        for x in range(width):
            offset = (y * width + x) * 4
            pixels[offset : offset + 3] = bytes(int(round(channel)) for channel in colour)
            pixels[offset + 3] = 255

    depth = [math.inf] * (width * height)
    light = v_unit((-0.45, -1.0, -0.35))

    for a, b, c, colour in faces:
        normal = v_unit(v_cross(v_sub(b, a), v_sub(c, a)))
        lambert = abs(v_dot(normal, light))
        shade = ambient + (1.0 - ambient) * lambert
        shaded = tuple(min(1.0, max(0.0, channel * shade)) for channel in colour)

        view = []
        for point in (a, b, c):
            relative = v_sub(point, position)
            view.append((v_dot(relative, right), v_dot(relative, up), v_dot(relative, forward)))

        for triangle in clip_near(view, 0.1):
            screen = []
            for vx, vy, vz in triangle:
                screen.append((vx * focal / vz + half_width, half_height - vy * focal / vz, vz))
            rasterize(pixels, depth, width, height, screen, shaded)

    return bytes(pixels)


def clip_near(view, z_near):
    polygon = []
    for index in range(3):
        current = view[index]
        following = view[(index + 1) % 3]
        current_inside = current[2] >= z_near
        following_inside = following[2] >= z_near
        if current_inside:
            polygon.append(current)
        if current_inside != following_inside:
            denominator = following[2] - current[2]
            if abs(denominator) > 1e-9:
                t = (z_near - current[2]) / denominator
                t = max(0.0, min(1.0, t))
                polygon.append(tuple(current[i] + (following[i] - current[i]) * t for i in range(3)))
    triangles = []
    if len(polygon) >= 3:
        for index in range(1, len(polygon) - 1):
            triangles.append((polygon[0], polygon[index], polygon[index + 1]))
    return triangles


def rasterize(pixels, depth, width, height, screen, colour):
    (x0, y0, d0), (x1, y1, d1), (x2, y2, d2) = screen
    area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0)
    if not math.isfinite(area) or abs(area) < 1e-6:
        return
    min_x = max(0, int(math.floor(min(x0, x1, x2))))
    max_x = min(width - 1, int(math.ceil(max(x0, x1, x2))))
    min_y = max(0, int(math.floor(min(y0, y1, y2))))
    max_y = min(height - 1, int(math.ceil(max(y0, y1, y2))))
    if min_x > max_x or min_y > max_y:
        return
    red, green, blue = (int(round(min(1.0, max(0.0, channel)) * 255)) for channel in colour)
    for y in range(min_y, max_y + 1):
        for x in range(min_x, max_x + 1):
            px, py = x + 0.5, y + 0.5
            w0 = ((x1 - px) * (y2 - py) - (y1 - py) * (x2 - px)) / area
            w1 = ((x2 - px) * (y0 - py) - (y2 - py) * (x0 - px)) / area
            w2 = 1.0 - w0 - w1
            if w0 < 0.0 or w1 < 0.0 or w2 < 0.0:
                continue
            sample = w0 * d0 + w1 * d1 + w2 * d2
            index = y * width + x
            if sample <= 0.0 or sample >= depth[index]:
                continue
            depth[index] = sample
            offset = index * 4
            pixels[offset] = red
            pixels[offset + 1] = green
            pixels[offset + 2] = blue
            pixels[offset + 3] = 255


# --------------------------------------------------------------------------------------
# rustblox-codec::png equivalent (stored DEFLATE, filter 0)
# --------------------------------------------------------------------------------------


def stored_deflate(data):
    output = bytearray()
    if not data:
        output += bytes([0x01, 0x00, 0x00, 0xFF, 0xFF])
        return bytes(output)
    offset = 0
    while offset < len(data):
        length = min(len(data) - offset, 65535)
        final = 1 if offset + length >= len(data) else 0
        output.append(final)
        output += bytes(
            [length & 0xFF, (length >> 8) & 0xFF, (~length) & 0xFF, ((~length) >> 8) & 0xFF]
        )
        output += data[offset : offset + length]
        offset += length
    return bytes(output)


def png_chunk(kind, data):
    crc = zlib.crc32(kind + data) & 0xFFFFFFFF
    return len(data).to_bytes(4, "big") + kind + data + crc.to_bytes(4, "big")


def encode_png(width, height, rgba, compress=False):
    raw = bytearray()
    stride = width * 4
    for row in range(height):
        raw.append(0)
        raw += rgba[row * stride : (row + 1) * stride]
    if compress:
        body = zlib.compress(bytes(raw), 9)
    else:
        body = (
            bytes([0x78, 0x01])
            + stored_deflate(bytes(raw))
            + (zlib.adler32(bytes(raw)) & 0xFFFFFFFF).to_bytes(4, "big")
        )
    out = b"\x89PNG\r\n\x1a\n"
    out += png_chunk(b"IHDR", width.to_bytes(4, "big") + height.to_bytes(4, "big") + bytes([8, 6, 0, 0, 0]))
    out += png_chunk(b"IDAT", body)
    out += png_chunk(b"IEND", b"")
    return out


# --------------------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------------------


def format_vec(vector):
    return "(" + ", ".join(f"{value:g}" for value in vector) + ")"


def command_check(path):
    tree = parse_place(path)
    faces, stats, bounds_min, bounds_max = build_scene(tree)
    instances = sum(1 for _ in tree.walk())
    depth = max(d for _instance, d in tree.walk())
    classes = {}
    for instance, _depth in tree.walk():
        classes[instance.class_name] = classes.get(instance.class_name, 0) + 1
    print(f"instances      {instances}")
    print(f"depth          {depth}")
    print(f"parts drawn    {stats['parts']}")
    print(f"parts hidden   {stats['hidden']}")
    print(f"parts skipped  {stats['skipped']}")
    print(f"triangles      {len(faces)}")
    print(f"bounds min     {format_vec(bounds_min)}")
    print(f"bounds max     {format_vec(bounds_max)}")
    print("classes        " + ", ".join(f"{name} x {count}" for name, count in sorted(classes.items())))
    for path in ("Workspace/Baseplate", "Workspace/TowerTop", "Workspace/TiltedSlab"):
        instance = tree.find(path)
        if instance is None:
            print(f"{path}: missing")
            continue
        position, _transform = instance.cframe()
        print(
            f"{path:<24} class={instance.class_name:<14} size={format_vec(instance.size())} "
            f"position={format_vec(position)} colour={format_vec(instance.colour())}"
        )
    return 0


def command_tree(path, depth_limit):
    tree = parse_place(path)
    for instance, depth in tree.walk():
        if depth > depth_limit:
            continue
        print("  " * depth + f"- {instance.name} [{instance.class_name}]")
    return 0


def parse_vector(text):
    return tuple(float(piece) for piece in text.replace("(", "").replace(")", "").split(","))


def command_render(path, output, width, height, fov, yaw, pitch, distance=None, camera=None, look=None, compress=False):
    tree = parse_place(path)
    faces, stats, bounds_min, bounds_max = build_scene(tree)
    if camera and look:
        position, target = parse_vector(camera), parse_vector(look)
    elif distance is not None:
        centre = tuple((bounds_min[axis] + bounds_max[axis]) / 2.0 for axis in range(3))
        yaw_r, pitch_r = math.radians(yaw), math.radians(max(-89.0, min(89.0, pitch)))
        direction = (math.cos(pitch_r) * math.sin(yaw_r), math.sin(pitch_r), math.cos(pitch_r) * math.cos(yaw_r))
        position, target = v_add(centre, v_mul(direction, distance)), centre
    else:
        position, target, fov = camera_framing_orbit(bounds_min, bounds_max, yaw, pitch, width / height, fov)
    pixels = render(faces, position, target, width, height, fov)
    data = encode_png(width, height, pixels, compress)
    output_path = pathlib.Path(output)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_bytes(data)
    print(
        f"wrote {output_path} ({width}x{height}, {len(faces)} triangles, "
        f"{stats['parts']} parts, camera at {format_vec(position)}) — {len(data)} bytes"
    )
    return 0


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    subparsers = parser.add_subparsers(dest="command", required=True)

    check = subparsers.add_parser("check", help="print the numbers the Rust tests assert")
    check.add_argument("place")

    tree_command = subparsers.add_parser("tree", help="print the instance tree")
    tree_command.add_argument("place")
    tree_command.add_argument("--depth", type=int, default=99)

    render_command = subparsers.add_parser("render", help="render a .rbxlx place to a PNG")
    render_command.add_argument("place")
    render_command.add_argument("-o", "--out", default="docs/screenshots/baseplate.png")
    render_command.add_argument("--width", type=int, default=1280)
    render_command.add_argument("--height", type=int, default=720)
    render_command.add_argument("--fov", type=float, default=70.0)
    render_command.add_argument("--yaw", type=float, default=45.0)
    render_command.add_argument("--pitch", type=float, default=30.0)
    render_command.add_argument("--distance", type=float, default=None)
    render_command.add_argument("--camera", default=None, help="x,y,z")
    render_command.add_argument("--look", default=None, help="x,y,z")
    render_command.add_argument("--compress", action="store_true", help="zlib-compress the PNG (smaller files)")

    arguments = parser.parse_args(argv)
    if arguments.command == "check":
        return command_check(arguments.place)
    if arguments.command == "tree":
        return command_tree(arguments.place, arguments.depth)
    return command_render(
        arguments.place,
        arguments.out,
        arguments.width,
        arguments.height,
        arguments.fov,
        arguments.yaw,
        arguments.pitch,
        arguments.distance,
        arguments.camera,
        arguments.look,
        arguments.compress,
    )


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
