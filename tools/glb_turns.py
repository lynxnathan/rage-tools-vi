#!/usr/bin/env python3
"""Local bone rotations from a reference glTF animation, against a `rage pose` rotation table.

A local rotation is what a clip states for a bone; it does not depend on which skeleton either side
assembled. Every joint present in both is compared by the angle between the two quaternions, and the
ones that disagree are printed with their animation time so a slot or a class can be blamed.
"""
import json
import math
import struct
import sys

COMPONENT = {5120: ("b", 1), 5121: ("B", 1), 5122: ("h", 2), 5123: ("H", 2), 5125: ("I", 4), 5126: ("f", 4)}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}

def joaat(text):
    h = 0
    for c in text.lower().encode():
        h = (h + c) & 0xFFFFFFFF
        h = (h + (h << 10)) & 0xFFFFFFFF
        h ^= h >> 6
    h = (h + (h << 3)) & 0xFFFFFFFF
    h ^= h >> 11
    h = (h + (h << 15)) & 0xFFFFFFFF
    return h

def read_glb(path):
    data = open(path, "rb").read()
    length = struct.unpack_from("<I", data, 8)[0]
    at, gltf, binary = 12, None, None
    while at < length:
        size, kind = struct.unpack_from("<II", data, at)
        chunk = data[at + 8: at + 8 + size]
        if kind == 0x4E4F534A:
            gltf = json.loads(chunk.decode("utf-8"))
        elif kind == 0x004E4942:
            binary = chunk
        at += 8 + size
    return gltf, binary

def accessor(gltf, binary, index):
    a = gltf["accessors"][index]
    fmt, size = COMPONENT[a["componentType"]]
    width = WIDTH[a["type"]]
    view = gltf["bufferViews"][a["bufferView"]]
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    stride = view.get("byteStride") or size * width
    return [struct.unpack_from("<" + fmt * width, binary, start + i * stride) for i in range(a["count"])]

def angle_between(a, b):
    dot = abs(sum(x * y for x, y in zip(a, b)))
    dot /= math.sqrt(sum(x * x for x in a)) * math.sqrt(sum(x * x for x in b))
    return math.degrees(2.0 * math.acos(min(1.0, dot)))

def main():
    glb, turns_path, seconds = sys.argv[1], sys.argv[2], float(sys.argv[3])
    clip_index = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    gltf, binary = read_glb(glb)
    names = {index: node.get("name") for index, node in enumerate(gltf["nodes"])}
    animation = gltf["animations"][clip_index]
    reference = {}
    for channel in animation["channels"]:
        if channel["target"]["path"] != "rotation":
            continue
        sampler = animation["samplers"][channel["sampler"]]
        times = [t[0] for t in accessor(gltf, binary, sampler["input"])]
        values = accessor(gltf, binary, sampler["output"])
        pick = max((i for i, t in enumerate(times) if t <= seconds), default=0)
        name = names[channel["target"]["node"]]
        if name:
            reference[joaat(name)] = (name, values[pick])
    ours = {}
    with open(turns_path) as handle:
        next(handle)
        for line in handle:
            h, x, y, z, w = line.split()
            ours[int(h, 16)] = (float(x), float(y), float(z), float(w))
    # A Z-up rig exported to glTF is turned a quarter about X, and that conjugation reaches every
    # local rotation: (x, y, z, w) -> (x, z, -y, w). Both readings are tried.
    def to_y_up(q):
        return (q[0], q[2], -q[1], q[3])
    converted = {h: to_y_up(q) for h, q in ours.items()}
    best = None
    for label, table in (("as stored", ours), ("y-up converted", converted)):
        rows = []
        for h, (name, quaternion) in reference.items():
            if h in table:
                rows.append((angle_between(quaternion, table[h]), name, quaternion, table[h]))
        if not rows:
            continue
        rows.sort(reverse=True)
        median = rows[len(rows) // 2][0]
        within_5 = sum(1 for difference, *_ in rows if difference < 5.0)
        print(f"{label}: {len(rows)} joints, median {median:.1f} deg, within 5 deg {within_5}")
        if best is None or median < best[0]:
            best = (median, rows)
    rows.sort(reverse=True)
    rows = best[1]
    print("the ten that differ most:")
    for difference, name, reference_quaternion, our_quaternion in rows[:10]:
        print(f"  {name:34s} {difference:7.1f} deg  ref {['%.3f' % v for v in reference_quaternion]} ours {['%.3f' % v for v in our_quaternion]}")
    within = sum(1 for difference, *_ in rows if difference < 5.0)
    print(f"within 5 degrees: {within} of {len(rows)}")

main()
