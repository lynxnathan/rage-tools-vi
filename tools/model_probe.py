#!/usr/bin/env python3
"""Dump one candidate model dictionary: its objects and what their pointers lead to.

The census (`tools/model_census.py`) finds dictionaries whose objects are not textures.
This reads one of them and walks each object's pointer words one level down, so the
question "what is this object" is answered by its own bytes rather than by a name.

    python3 tools/model_probe.py data.rpf --ranges cache/index/data.rpf.ranges.tsv \
        --start 0x9cc010
"""

import argparse
import struct
import zlib
from pathlib import Path

BASE = 0x50000000


def inflate(handle, start, end):
    handle.seek(start)
    decoder = zlib.decompressobj()
    return decoder.decompress(handle.read(end - start))


def at(pointer, size):
    offset = pointer - BASE
    return offset if 0 <= offset < size else None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--ranges", type=Path, required=True)
    parser.add_argument("--start", required=True)
    parser.add_argument("--depth", type=int, default=2)
    args = parser.parse_args()
    start = int(args.start, 0)

    import csv
    rows = list(csv.DictReader(args.ranges.open(newline=""), delimiter="\t"))
    row = next(r for r in rows if int(r["start"], 16) == start)
    end = int(row["end"], 16)
    with args.archive.open("rb") as handle:
        system = inflate(handle, start, end)
    size = len(system)
    print(f"system {start:#x}..{end:#x} decoded={size}")

    hashes, hash_count, hash_capacity = struct.unpack_from("<QHH", system, 0x20)
    pointers, count, capacity = struct.unpack_from("<QHH", system, 0x30)
    print(f"dictionary: objects={count} (cap {capacity}), hashes={hash_count} (cap {hash_capacity})")
    hash_at, pointer_at = at(hashes, size), at(pointers, size)
    print(f"  hash array at {hash_at:#x}, pointer array at {pointer_at:#x}")

    def walk(pointer, depth, indent):
        offset = at(pointer, size)
        if offset is None:
            print(f"{indent}{pointer:#x} outside the stream")
            return
        head = struct.unpack_from("<8I", system, offset)
        print(f"{indent}{pointer:#x} (+{offset:#x}): {['%08x' % w for w in head]}")
        if depth <= 0:
            return
        for index, word in enumerate(head):
            target = at(word, size)
            if target is None or word == 0:
                continue
            print(f"{indent}  +{index * 4:#04x} -> {word:#x}")
            walk(word, depth - 1, indent + "    ")

    for index in range(count):
        hash_value = struct.unpack_from("<I", system, hash_at + 4 * index)[0]
        pointer = struct.unpack_from("<Q", system, pointer_at + 8 * index)[0]
        print(f"\nobject {index}: hash={hash_value:#010x} pointer={pointer:#x}")
        walk(pointer, args.depth, "  ")


if __name__ == "__main__":
    main()
