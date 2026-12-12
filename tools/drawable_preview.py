#!/usr/bin/env python3
"""Preview high-LOD packed geometry from a two-page drawable dictionary.

python3 tools/drawable_preview.py data.rpf --at 0x9cc010 --out cache/drawable-preview
"""
import argparse
import base64
import csv
import itertools
import json
import math
import struct
from pathlib import Path

from models_census import BASE_GRAPHICS, BASE_SYSTEM, dictionary, inflate, virtual


def u32(data, at):
    return struct.unpack_from("<I", data, at)[0]


def pointer(system, at, base=BASE_SYSTEM):
    raw, = struct.unpack_from("<Q", system, at)
    if raw >> 28 != base >> 28:
        raise ValueError(f"unexpected pointer {raw:#x} at system +{at:#x}")
    return raw - base


def array(system, at):
    items = pointer(system, at)
    count, capacity = struct.unpack_from("<HH", system, at + 8)
    if count > capacity:
        raise ValueError("array count exceeds capacity")
    return [pointer(system, items + 8 * i) for i in range(count)]


def pages(archive, ranges, start):
    with ranges.open() as table, archive.open("rb") as source:
        rows = csv.DictReader(table, delimiter="\t")
        first = next((r for r in rows if int(r["start"], 16) == start and r["kind"] == "zlib"), None)
        if first is None:
            raise ValueError(f"no indexed compressed stream at {start:#x}")
        second = next((r for r in rows if r["kind"] != "zero_run"), None)
        if (second is None or second["kind"] != "zlib" or
                int(second["start"], 16) != ((int(first["end"], 16) + 15) & ~15)):
            raise ValueError("expected an adjacent graphics stream")
        result = []
        for row in (first, second):
            payload = inflate(source, int(row["start"], 16), int(row["end"], 16))
            if payload is None or len(payload) != int(row["decoded_bytes"]):
                raise ValueError("indexed stream length or checksum mismatch")
            result.append(payload)
        return result


def buffer(system, graphics, at):
    count, width = struct.unpack_from("<IH", system, at + 8)
    offset = pointer(system, at + 0x18, BASE_GRAPHICS)
    if width != 4 or offset + count * width > len(graphics):
        raise ValueError("buffer extent outside this graphics page")
    return memoryview(graphics)[offset:offset + count * width]


def triangles(packet, vertex_count):
    tag, ntri, nmap = struct.unpack_from("<3I", packet)
    parts = tag & 0x7fffffff
    if tag >> 31 != 1 or not 0 < parts <= ntri:
        raise ValueError("unsupported triangle packet")
    tri_at = 12 + 16 * parts
    map_at = tri_at + ntri * 4
    if map_at + nmap * 2 > len(packet):
        raise ValueError("truncated triangle packet")
    remap = struct.unpack_from(f"<{nmap}H", packet, map_at)
    result = []
    map_used = 0
    for i in range(parts):
        sizes, offsets = struct.unpack_from("<II", packet, 12 + 16 * i)
        vertices = (sizes & 127) + 1
        faces = ((sizes >> 7) & 255) + 1
        first_tri, first_map = offsets >> 16, offsets & 65535
        if first_tri != len(result) or first_map != map_used:
            raise ValueError("cluster ranges do not tile packet")
        ids = remap[first_map:first_map + vertices]
        if len(ids) != vertices or max(ids) >= vertex_count or first_tri + faces > ntri:
            raise ValueError("cluster references vertices or triangles outside packet")
        for j in range(first_tri, first_tri + faces):
            word = u32(packet, tri_at + j * 4)
            local = [(word >> shift) & 127 for shift in (0, 7, 14)]
            if max(local) >= len(ids):
                raise ValueError("local triangle index out of range")
            result.append([ids[k] for k in local])
        map_used += vertices
    if len(result) != ntri or map_used != nmap:
        raise ValueError("cluster totals disagree")
    return result


def geometry(system, graphics, at, bounds):
    wrapper = pointer(system, at + 8)
    declaration = pointer(system, wrapper + 0x40)
    packet = buffer(system, graphics, wrapper)
    layout = u32(system, declaration + 0x138)
    count = layout >> 10
    start = u32(system, declaration)
    if (not layout & 1 or not count or system[declaration + 0xd0] != 8
            or system[declaration + 0x104] != 16 or start != 128 or start + count * 8 > len(packet)
            or u32(packet, 0) != 0x4042):
        raise ValueError("unsupported position declaration")
    origin = struct.unpack_from("<3f", packet, 0x60)
    scale = struct.unpack_from("<3f", packet, 0x70)
    if not all(math.isfinite(s) and s > 0 for s in scale):
        raise ValueError("unsupported position scales")
    positions = []
    for a, b in struct.iter_unpack("<II", packet[start:start + count * 8]):
        q = (a >> 8, ((b & 65535) << 8) | (a & 255), b >> 16)
        z, x, y = (o + s * v for o, s, v in zip(origin, scale, q))
        positions.append((x, y, z))
    descriptor = pointer(system, at + 0x40)
    index = buffer(system, graphics, pointer(system, descriptor))
    faces = triangles(index, count)
    lo, hi = bounds
    span = max(b - a for a, b in zip(lo, hi))
    delta = max(max(abs(min(col) - a), abs(max(col) - b)) for col, a, b in zip(zip(*positions), lo, hi))
    print(f"geometry +{at:#x}: {count} vertices, {len(faces)} triangles, bounds error {delta:g} / {span:g}")
    if (not all(math.isfinite(v) for p in [*positions, lo, hi] for v in p)
            or any(a > b for a, b in zip(lo, hi)) or not 0 < span or delta > span * 0.001):
        raise ValueError("positions disagree with the model's per-geometry bounds")
    nonflat = 0
    for a, b, c in faces:
        u = [x-y for x, y in zip(positions[b], positions[a])]
        v = [x-y for x, y in zip(positions[c], positions[a])]
        area2 = math.hypot(u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0])
        nonflat += area2 > span * span * 1e-12
    if nonflat < 0.9 * len(faces):
        raise ValueError(f"only {nonflat} of {len(faces)} triangles have measurable area")
    return positions, faces


def read_object(system, graphics, index):
    header = dictionary(system)
    if header is None or not 0 <= index < len(header[0]):
        raise ValueError("drawable dictionary or object unavailable")
    hashes, pointers = header
    draw = virtual(pointers[index], BASE_SYSTEM, len(system), 0x58)
    if draw is None:
        raise ValueError("drawable outside system page")
    meshes = []
    for model in array(system, pointer(system, draw + 0x50)):
        geoms = array(system, model + 8)
        box = pointer(system, model + 0x18)
        for i, geom in enumerate(geoms):
            pos = box + (i + int(len(geoms) > 1)) * 32
            bounds = [struct.unpack_from("<3f", system, pos + offset) for offset in (0, 16)]
            meshes.append(geometry(system, graphics, geom, bounds))
    if not meshes:
        raise ValueError("no high-LOD geometries")
    return hashes[index], meshes


def gltf(meshes, name):
    blob = bytearray()
    views, accessors, primitives = [], [], []

    def append(data, component, count, shape, target):
        blob.extend(bytes(-len(blob) % 4))
        views.append(dict(buffer=0, byteOffset=len(blob), byteLength=len(data), target=target))
        blob.extend(data)
        accessors.append(dict(bufferView=len(views)-1, componentType=component, count=count, type=shape))
        return len(accessors)-1

    for vertices, faces in meshes:
        # glTF is Y-up. Rotate the control's XYZ basis without reflecting the triangles.
        positions = [(x, z, -y) for x, y, z in vertices]
        packed = b"".join(struct.pack("<3f", *p) for p in positions)
        p = append(packed, 5126, len(positions), "VEC3", 34962)
        float_positions = list(struct.iter_unpack("<3f", packed))
        accessors[p].update(min=list(map(min, zip(*float_positions))), max=list(map(max, zip(*float_positions))))
        indices = list(itertools.chain.from_iterable(faces))
        t = append(struct.pack(f"<{len(indices)}I", *indices), 5125, len(indices), "SCALAR", 34963)
        primitives.append(dict(attributes={"POSITION": p}, indices=t, material=0))
    uri = "data:application/octet-stream;base64," + base64.b64encode(blob).decode("ascii")
    return dict(asset={"version": "2.0"}, scene=0, scenes=[{"nodes": [0]}], nodes=[{"mesh": 0}],
                meshes=[dict(name=name, primitives=primitives)], accessors=accessors, bufferViews=views,
                materials=[dict(name="Inspection", doubleSided=True, pbrMetallicRoughness={"metallicFactor": 0})],
                buffers=[dict(byteLength=len(blob), uri=uri)])


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("archive", type=Path)
    ap.add_argument("--ranges", type=Path)
    ap.add_argument("--at", required=True, type=lambda s: int(s, 0))
    ap.add_argument("--object", type=int, default=0)
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args()
    try:
        table = args.ranges or Path("cache/index") / (args.archive.name + ".ranges.tsv")
        system, graphics = pages(args.archive, table, args.at)
        name, meshes = read_object(system, graphics, args.object)
        stem = f"{args.at:08x}-{name:08x}"
        source = f"{args.archive.name} · archive offset {args.at:#x} · object {name:#010x} · high LOD"
        template = Path(__file__).with_suffix(".html").read_text()
        payload = json.dumps(dict(source=source, meshes=meshes), allow_nan=False).replace("<", "\\u003c")
        document = json.dumps(gltf(meshes, f"{name:#010x}"), allow_nan=False)
        args.out.mkdir(parents=True, exist_ok=True)
        (args.out / (stem + ".gltf")).write_text(document)
        preview = args.out / (stem + ".html")
        preview.write_text(template.replace("__MODEL__", payload))
        print(preview)
    except (ValueError, OSError, IndexError, struct.error) as exc:
        ap.exit(1, f"drawable preview: {exc}\n")


if __name__ == "__main__":
    main()
