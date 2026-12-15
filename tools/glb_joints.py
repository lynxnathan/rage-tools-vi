#!/usr/bin/env python3
"""World positions of two skeletons from the same clip, compared bone by bone.

One side is a glTF file (`sixng outfit ... --anim-only`), whose animation the reference decoder
wrote. The other is a `rage pose` joints table. Both are reduced to bone-name hash -> world position
at a clip time, and the distance per bone is printed. A chain that is right agrees to millimetres;
the bones that disagree are the ones whose track or slot is read wrong.
"""
import json
import math
import struct
import sys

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
    magic, version, length = struct.unpack_from("<III", data, 0)
    assert magic == 0x46546C67, "not a glb"
    at = 12
    gltf, binary = None, None
    while at < length:
        size, kind = struct.unpack_from("<II", data, at)
        chunk = data[at + 8: at + 8 + size]
        if kind == 0x4E4F534A:
            gltf = json.loads(chunk.decode("utf-8"))
        elif kind == 0x004E4942:
            binary = chunk
        at += 8 + size
    return gltf, binary

COMPONENT = {5120: ("b", 1), 5121: ("B", 1), 5122: ("h", 2), 5123: ("H", 2), 5125: ("I", 4), 5126: ("f", 4)}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}

def accessor(gltf, binary, index):
    a = gltf["accessors"][index]
    fmt, size = COMPONENT[a["componentType"]]
    width = WIDTH[a["type"]]
    view = gltf["bufferViews"][a["bufferView"]]
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    stride = view.get("byteStride") or size * width
    out = []
    for i in range(a["count"]):
        at = start + i * stride
        out.append(struct.unpack_from("<" + fmt * width, binary, at))
    return out

def mat_mul(a, b):
    out = [[0.0] * 4 for _ in range(4)]
    for r in range(4):
        for c in range(4):
            out[r][c] = sum(a[r][k] * b[k][c] for k in range(4))
    return out

def from_quat(q):
    x, y, z, w = q
    return [
        [1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y), 0.0],
        [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x), 0.0],
        [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]

def compose(translation, rotation, scale=(1.0, 1.0, 1.0)):
    m = from_quat(rotation)
    for r in range(3):
        for c in range(3):
            m[r][c] *= scale[c]
    m[0][3], m[1][3], m[2][3] = translation
    return m

def glb_pose(path, clip_index, seconds):
    gltf, binary = read_glb(path)
    nodes = gltf["nodes"]
    local = []
    for node in nodes:
        local.append(compose(node.get("translation", [0, 0, 0]),
                             node.get("rotation", [0, 0, 0, 1]),
                             node.get("scale", [1, 1, 1])))
    animation = gltf["animations"][clip_index]
    for channel in animation["channels"]:
        sampler = animation["samplers"][channel["sampler"]]
        times = [t[0] for t in accessor(gltf, binary, sampler["input"])]
        values = accessor(gltf, binary, sampler["output"])
        # nearest sample at or before `seconds`
        pick = 0
        for i, t in enumerate(times):
            if t <= seconds:
                pick = i
        target = channel["target"]
        node = target["node"]
        if target["path"] == "rotation":
            local[node] = compose([local[node][0][3], local[node][1][3], local[node][2][3]], values[pick])
        elif target["path"] == "translation":
            rotation = [0.0, 0.0, 0.0, 1.0]
            local[node] = compose(values[pick], rotation)
    world = [None] * len(nodes)
    parent = {}
    for index, node in enumerate(nodes):
        for child in node.get("children", []):
            parent[child] = index
    def world_of(index):
        if world[index] is not None:
            return world[index]
        m = local[index]
        if index in parent:
            m = mat_mul(world_of(parent[index]), m)
        world[index] = m
        return m
    out = {}
    for index, node in enumerate(nodes):
        name = node.get("name")
        if not name:
            continue
        m = world_of(index)
        out[joaat(name)] = (name, m[0][3], m[1][3], m[2][3])
    return out

def read_joints(path):
    out = {}
    with open(path) as handle:
        next(handle)
        for line in handle:
            fields = line.split()
            h, x, y, z = fields[:4]
            out[int(h, 16)] = (float(x), float(y), float(z))
    return out

def main():
    glb, joints_path, seconds = sys.argv[1], sys.argv[2], float(sys.argv[3])
    clip_index = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    reference = glb_pose(glb, clip_index, seconds)
    ours = read_joints(joints_path)
    shared = sorted(set(reference) & set(ours))
    if not shared:
        print("no joint hash is in both tables")
        return
    # Remove the root's own displacement so a mover on either side does not mask the chain.
    def offset(table, key, order):
        return table[key]
    # The mover's own displacement sits on the root: align on one bone so the chain is compared
    # rather than the clip's travel.
    anchor = int(sys.argv[5], 16) if len(sys.argv) > 5 else joaat("SKEL_ROOT")
    shift = (0.0, 0.0, 0.0)
    if anchor in ours and anchor in reference:
        _, ax, ay, az = reference[anchor]
        bx, by, bz = ours[anchor]
        shift = (ax - bx, ay - by, az - bz)
        print(f"aligned on 0x{anchor:08x}: reference sits {shift[0]:+.3f} {shift[1]:+.3f} {shift[2]:+.3f} m from ours")
    rows = []
    for h in shared:
        name, rx, ry, rz = reference[h]
        ox, oy, oz = ours[h]
        ox, oy, oz = ox + shift[0], oy + shift[1], oz + shift[2]
        rows.append((math.dist((rx, ry, rz), (ox, oy, oz)), h, name))
    rows.sort()
    common = len(rows)
    med = rows[common // 2][0]
    print(f"joints in both: {common} of {len(reference)} reference, {len(ours)} ours; median {med*1000:.1f} mm, worst {rows[-1][0]*1000:.1f} mm")
    print("worst 10:")
    for distance, h, name in rows[-10:]:
        print(f"  {name:34s} 0x{h:08x} {distance*1000:9.1f} mm")
    print("best 5:")
    for distance, h, name in rows[:5]:
        print(f"  {name:34s} 0x{h:08x} {distance*1000:9.1f} mm")

main()
