#!/usr/bin/env python3
"""Skin a glTF's meshes at one animation time and write OBJ files.

A reference decoder's GLB holds the bind mesh, the joint nodes, the inverse bind matrices and the
clip's per-joint rotations. Applying them here produces the posed vertices themselves, which is what a
pose of the same drawable can be compared against vertex by vertex — the rigs never have to agree.
"""
import json
import math
import os
import struct
import sys

COMPONENT = {5120: ("b", 1), 5121: ("B", 1), 5122: ("h", 2), 5123: ("H", 2), 5125: ("I", 4), 5126: ("f", 4)}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}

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
    out = [struct.unpack_from("<" + fmt * width, binary, start + i * stride) for i in range(a["count"])]
    if a.get("normalized") and fmt in "bB":
        scale = 127.0 if fmt == "b" else 255.0
        out = [tuple(max(-1.0, v / scale) for v in row) for row in out]
    return out

def mul(a, b):
    return [[sum(a[r][k] * b[k][c] for k in range(4)) for c in range(4)] for r in range(4)]

def from_quat(q):
    x, y, z, w = q
    return [
        [1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y), 0.0],
        [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x), 0.0],
        [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]

def local_matrix(node):
    if "matrix" in node:
        m = node["matrix"]
        return [[m[c * 4 + r] for c in range(4)] for r in range(4)]
    t = node.get("translation", [0, 0, 0])
    r = node.get("rotation", [0, 0, 0, 1])
    s = node.get("scale", [1, 1, 1])
    m = from_quat(r)
    for row in range(3):
        for column in range(3):
            m[row][column] *= s[column]
    m[0][3], m[1][3], m[2][3] = t
    return m

def main():
    path, out_prefix, seconds = sys.argv[1], sys.argv[2], float(sys.argv[3])
    clip_index = int(sys.argv[4]) if len(sys.argv) > 4 else 0
    only = sys.argv[5] if len(sys.argv) > 5 else None
    gltf, binary = read_glb(path)
    nodes = gltf["nodes"]
    local = [local_matrix(node) for node in nodes]
    if gltf.get("animations"):
        animation = gltf["animations"][clip_index]
        for channel in animation["channels"]:
            sampler = animation["samplers"][channel["sampler"]]
            times = [t[0] for t in accessor(gltf, binary, sampler["input"])]
            values = accessor(gltf, binary, sampler["output"])
            pick = max((i for i, t in enumerate(times) if t <= seconds), default=0)
            node = channel["target"]["node"]
            if channel["target"]["path"] == "rotation":
                translation = [local[node][0][3], local[node][1][3], local[node][2][3]]
                scale = [1.0, 1.0, 1.0]
                m = from_quat(values[pick])
                m[0][3], m[1][3], m[2][3] = translation
                local[node] = m
            elif channel["target"]["path"] == "translation":
                m = [row[:] for row in local[node]]
                m[0][3], m[1][3], m[2][3] = values[pick]
                local[node] = m
    parent = {}
    for index, node in enumerate(nodes):
        for child in node.get("children", []):
            parent[child] = index
    world = [None] * len(nodes)
    def world_of(index):
        if world[index] is None:
            # glTF composes a node as parent * local (column vectors), and skins as
            # world(joint) * inverseBind. The other order explodes every mesh it touches.
            m = local[index]
            if index in parent:
                m = mul(world_of(parent[index]), m)
            world[index] = m
        return world[index]
    written = 0
    for index, node in enumerate(nodes):
        mesh_index = node.get("mesh")
        if mesh_index is None:
            continue
        name = node.get("name") or f"mesh{mesh_index}"
        if only and only.lower() not in name.lower():
            continue
        mesh = gltf["meshes"][mesh_index]
        skin = gltf["skins"][node["skin"]] if "skin" in node else None
        joints = skin["joints"] if skin else []
        inverse_bind = accessor(gltf, binary, skin["inverseBindMatrices"]) if skin and "inverseBindMatrices" in skin else None
        joint_world = [world_of(j) for j in joints]
        lines = []
        positions_all = []
        triangles_all = []
        for primitive in mesh["primitives"]:
            attributes = primitive["attributes"]
            positions = accessor(gltf, binary, attributes["POSITION"])
            if skin and "JOINTS_0" in attributes:
                joint_index = accessor(gltf, binary, attributes["JOINTS_0"])
                weights = accessor(gltf, binary, attributes["WEIGHTS_0"])
                joint_index2 = accessor(gltf, binary, attributes["JOINTS_1"]) if "JOINTS_1" in attributes else None
                weights2 = accessor(gltf, binary, attributes["WEIGHTS_1"]) if "WEIGHTS_1" in attributes else None
                posed = []
                for v, position in enumerate(positions):
                    point = [0.0, 0.0, 0.0, 0.0]
                    pairs = list(zip(joint_index[v], weights[v]))
                    if joint_index2:
                        pairs += list(zip(joint_index2[v], weights2[v]))
                    for j, weight in pairs:
                        if weight == 0.0:
                            continue
                        bind = inverse_bind[j]
                        bind_matrix = [[bind[c * 4 + r] for c in range(4)] for r in range(4)]
                        m = mul(joint_world[j], bind_matrix)
                        x, y, z = position
                        point[0] += weight * (m[0][0] * x + m[0][1] * y + m[0][2] * z + m[0][3])
                        point[1] += weight * (m[1][0] * x + m[1][1] * y + m[1][2] * z + m[1][3])
                        point[2] += weight * (m[2][0] * x + m[2][1] * y + m[2][2] * z + m[2][3])
                    posed.append((point[0], point[1], point[2]))
            else:
                posed = [tuple(p) for p in positions]
            base = len(positions_all)
            positions_all.extend(posed)
            indices = accessor(gltf, binary, primitive["indices"]) if "indices" in primitive else None
            if indices:
                flat = [row[0] for row in indices]
                for i in range(0, len(flat), 3):
                    triangles_all.append((flat[i] + base, flat[i + 1] + base, flat[i + 2] + base))
            else:
                for i in range(0, len(positions_all), 3):
                    triangles_all.append((i, i + 1, i + 2))
        safe = "".join(c if c.isalnum() or c in "_-" else "_" for c in name)
        target = f"{out_prefix}-{safe}.obj"
        with open(target, "w") as handle:
            for position in positions_all:
                handle.write("v %.6f %.6f %.6f\n" % position)
            for triangle in triangles_all:
                handle.write("f %d %d %d\n" % (triangle[0] + 1, triangle[1] + 1, triangle[2] + 1))
        print(f"{target}: {len(positions_all)} vertices, {len(triangles_all)} triangles")
        written += 1
    if not written:
        print("no mesh matched")

main()
