#!/usr/bin/env python3
"""Find model (drawable) containers: dictionaries whose objects are not textures.

The texture dictionary parser (`native_texture_scan.py`) established the shape of a
RAGE `pgDictionary` in a decoded system stream:

    +0x20  u64 hashes, u16 hash_count, u16 hash_capacity
    +0x30  u64 pointers, u16 count,     u16 capacity
    pointers are virtual addresses based at 0x50000000

A *drawable* dictionary is the same class with different objects, so this walks the
same arrays and classifies each pointed-to object:

    texture   the descriptor `native_texture_scan` accepts (blocks/stride/kind/flags,
              w/h/d, a format byte, a name whose JOAAT matches the hash array)
    other     anything else — the candidate a model lives behind

For `other` objects it records the first 0x60 bytes as evidence, because the next
question is what a drawable's fields are.

    python3 tools/models_census.py data.rpf --ranges output/data.rpf/ranges.tsv \
        --out handoff/models-census.tsv
"""

import argparse
import csv
import re
import struct
import zlib
from hashlib import sha256
from pathlib import Path

BASE_SYSTEM = 0x50000000
BASE_GRAPHICS = 0x60000000
TEXTURE_STRIDES = {0x47: 8, 0x4D: 16, 0x62: 16}


def joaat(text):
    value = 0
    for char in text.lower().encode():
        value = (value + char) & 0xFFFFFFFF
        value = (value + (value << 10)) & 0xFFFFFFFF
        value ^= value >> 6
    value = (value + (value << 3)) & 0xFFFFFFFF
    value ^= value >> 11
    return (value + (value << 15)) & 0xFFFFFFFF


def inflate(handle, start, end):
    handle.seek(start)
    stored = handle.read(end - start)
    decoder = zlib.decompressobj()
    decoded = decoder.decompress(stored)
    if not decoder.eof or decoder.unused_data:
        return None
    return decoded


def virtual(pointer, base, size, length):
    offset = pointer - base
    if not 0 <= offset <= size - length:
        return None
    return offset


def dictionary(system):
    """The `pgDictionary` header, or None."""
    if len(system) < 0x40:
        return None
    hashes, hash_count, hash_capacity = struct.unpack_from("<QHH", system, 0x20)
    pointers, count, capacity = struct.unpack_from("<QHH", system, 0x30)
    if not 0 < count == capacity == hash_count == hash_capacity:
        return None
    if hashes >> 28 != 5 or pointers >> 28 != 5:
        return None
    hash_at = virtual(hashes, BASE_SYSTEM, len(system), count * 4)
    pointer_at = virtual(pointers, BASE_SYSTEM, len(system), count * 8)
    if hash_at is None or pointer_at is None:
        return None
    hashes = [struct.unpack_from("<I", system, hash_at + 4 * i)[0] for i in range(count)]
    pointers = [struct.unpack_from("<Q", system, pointer_at + 8 * i)[0] for i in range(count)]
    return hashes, pointers


def classify(system, hash_value, pointer):
    """`texture`, `other`, or `bad` with a reason; plus the object's first bytes."""
    at = virtual(pointer, BASE_SYSTEM, len(system), 0x40)
    if at is None:
        return "bad", "pointer outside the system stream", b""
    head = bytes(system[at:at + 0x60])
    blocks, stride, kind, flags, address = struct.unpack_from("<IHHQQ", system, at + 8)
    width, height, depth = struct.unpack_from("<HHH", system, at + 0x38)
    format_code = system[at + 0x3F]
    if (
        blocks
        and (kind, flags) == (8, 0x980)
        and stride == TEXTURE_STRIDES.get(format_code)
        and width and height and depth == 1
    ):
        return "texture", f"{width}x{height} fmt={format_code:#x}", head
    return "other", f"words={struct.unpack_from('<8I', system, at)[:8]}", head


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--ranges", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=Path("handoff/models-census.tsv"))
    parser.add_argument("--limit", type=int, default=0)
    args = parser.parse_args()

    rows = list(csv.DictReader(args.ranges.open(newline=""), delimiter="\t"))
    streams = [r for r in rows if r["kind"] == "zlib"]
    if args.limit:
        streams = streams[: args.limit]

    out = []
    tested = 0
    with args.archive.open("rb") as handle:
        for row in streams:
            start, end = int(row["start"], 16), int(row["end"], 16)
            system = inflate(handle, start, end)
            if system is None:
                continue
            tested += 1
            header = dictionary(system)
            if header is None:
                continue
            hashes, pointers = header
            kinds = {"texture": 0, "other": 0, "bad": 0}
            samples = []
            for hash_value, pointer in zip(hashes, pointers):
                kind, detail, head = classify(system, hash_value, pointer)
                kinds[kind] += 1
                if kind == "other" and len(samples) < 3:
                    samples.append((hash_value, detail, head.hex()))
            if kinds["other"] == 0:
                continue
            out.append(
                {
                    "archive": args.archive.name,
                    "start": f"{start:#x}",
                    "end": f"{end:#x}",
                    "decoded": len(system),
                    "objects": len(hashes),
                    "textures": kinds["texture"],
                    "other": kinds["other"],
                    "bad": kinds["bad"],
                    "sha256": sha256(system).hexdigest()[:16],
                    "sample_hash": f"{samples[0][0]:#010x}" if samples else "",
                    "sample_head": samples[0][2] if samples else "",
                    "sample_detail": samples[0][1] if samples else "",
                }
            )

    args.out.parent.mkdir(parents=True, exist_ok=True)
    fields = list(out[0]) if out else [
        "archive", "start", "end", "decoded", "objects", "textures", "other", "bad",
        "sha256", "sample_hash", "sample_head", "sample_detail",
    ]
    with args.out.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields, delimiter="\t")
        writer.writeheader()
        writer.writerows(out)
    print(f"{tested} zlib streams tested, {len(out)} dictionaries with non-texture objects")
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
