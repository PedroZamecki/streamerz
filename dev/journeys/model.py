"""A top hat as a person downloads one: in units of its own, off to a side, with parts the add-on has no use for."""
import json
import math
import struct


def lathe(profile, around=40):
    points, faces = [], []
    for radius, height in profile:
        for k in range(around):
            angle = 2 * math.pi * k / around
            points.append((radius * math.cos(angle) + 40, height + 7, radius * math.sin(angle) - 25))
    for ring in range(len(profile) - 1):
        for k in range(around):
            a, b = ring * around + k, ring * around + (k + 1) % around
            faces += [a, a + around, b, b, a + around, b + around]
    return points, faces


def write(path):
    felt = lathe([(8.6, .8), (13.6, 1.6), (13.9, 1.2), (13.4, .5), (8.4, .2), (8.3, 1), (8.2, 8), (8.9, 15), (8.7, 15.5), (0.01, 15.6)])
    band = lathe([(8.42, 1), (8.55, 1.2), (8.5, 4), (8.35, 4.2)])
    numbers, views, accessors, parts = b"", [], [], []
    for material, (points, faces) in enumerate((felt, band)):
        for data, kind, count, shape in (
                (b"".join(struct.pack("<3f", *p) for p in points), 5126, len(points), "VEC3"),
                (struct.pack(f"<{len(faces)}H", *faces), 5123, len(faces), "SCALAR")):
            views.append({"buffer": 0, "byteOffset": len(numbers), "byteLength": len(data)})
            accessors.append({"bufferView": len(views) - 1, "componentType": kind, "count": count, "type": shape})
            numbers += data + bytes(-len(data) % 4)
        parts.append({"attributes": {"POSITION": 2 * material}, "indices": 2 * material + 1, "material": material})
    colour = lambda *c, metal=0, rough=.7: {"doubleSided": True, "pbrMetallicRoughness": {  # noqa: E731
        "baseColorFactor": [*c, 1], "metallicFactor": metal, "roughnessFactor": rough}}
    root = {"asset": {"version": "2.0", "generator": "test"}, "scene": 0, "scenes": [{"nodes": [0, 2]}],
            "nodes": [{"children": [1], "scale": [2.5, 2.5, 2.5]}, {"mesh": 0}, {"name": "Lamp", "camera": 0}],
            "cameras": [{"type": "perspective", "perspective": {"yfov": 1, "znear": 1}}],
            "meshes": [{"primitives": parts}], "materials": [colour(.05, .05, .13, rough=.45), colour(.75, .06, .09, rough=.3)],
            "animations": [{"channels": [], "samplers": []}],
            "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(numbers)}]}
    text = json.dumps(root).encode()
    text += b" " * (-len(text) % 4)
    path.write_bytes(struct.pack("<4s2I", b"glTF", 2, 28 + len(text) + len(numbers)) + struct.pack("<I4s", len(text), b"JSON") + text
                     + struct.pack("<I4s", len(numbers), b"BIN\0") + numbers)
    return path
