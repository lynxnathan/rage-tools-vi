#!/usr/bin/env python3
"""Find drawable dictionaries in a huge archive cheaply, then report their geometries.

`rage scan` probes every stream's run, which is right for small archives and hours of work for
a 76 GB one. This decodes each stored stream once (memory one stream at a time), keeps the ones
whose object array at 0x30 resolves, and parses only those.

Usage: dictionary_scan.py <archive> <ranges.tsv> [--skinned] [--limit N]
"""
import argparse
import csv
import struct
import sys
import zlib

LO = 0x50000000


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("archive")
    ap.add_argument("ranges")
    ap.add_argument("--skinned", action="store_true", help="only print geometries with bone slots")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument(
        "--stored-cap",
        type=int,
        default=1 << 14,
        help="skip streams stored larger than this: a dictionary's system page is a few kilobytes, "
        "and levels.rpf holds 175 GB of decoded streams that are not pages at all",
    )
    a = ap.parse_args()

    rows = [
        r
        for r in csv.DictReader(open(a.ranges, newline=""), delimiter="\t")
        if r["kind"] == "zlib" and 512 <= int(r["stored_bytes"]) <= a.stored_cap
    ]
    if a.limit:
        rows = rows[: a.limit]
    print(f"streams to read: {len(rows)}", flush=True)

    handle = open(a.archive, "rb")
    dictionaries = 0
    geometries = 0
    skinned = 0
    for index, row in enumerate(rows):
        start = int(row["start"], 16)
        end = int(row["end"], 16)
        handle.seek(start)
        try:
            blob = zlib.decompressobj().decompress(handle.read(end - start))
        except zlib.error:
            continue
        if len(blob) < 0x60:
            continue
        items = struct.unpack_from("<Q", blob, 0x30)[0]
        count, capacity = struct.unpack_from("<HH", blob, 0x38)
        if not (LO <= items < LO + len(blob)) or not (0 < count <= capacity) or count > 512:
            continue
        items_at = items - LO
        if items_at + count * 8 > len(blob):
            continue
        objects = [struct.unpack_from("<Q", blob, items_at + 8 * i)[0] for i in range(count)]
        dict_geometries, dict_skinned = parse(blob, objects)
        if dict_geometries:
            dictionaries += 1
            geometries += dict_geometries
            skinned += dict_skinned
            if dict_skinned or not a.skinned:
                print(f"dict 0x{start:x}: {count} objects, {dict_geometries} geometries, {dict_skinned} skinned", flush=True)
        if index % 20000 == 0:
            print(f"  {index} streams, {dictionaries} dictionaries, {geometries} geometries, {skinned} skinned", flush=True)
    print(f"done: {dictionaries} dictionaries, {geometries} geometries, {skinned} skinned")


def offset(blob, value):
    return value - LO if LO <= value < LO + len(blob) else None


def pgobj(blob, header):
    at = offset(blob, header)
    if at is None or at + 12 > len(blob):
        return []
    items = struct.unpack_from("<Q", blob, at)[0]
    count, capacity = struct.unpack_from("<HH", blob, at + 8)
    items_at = offset(blob, items)
    if items_at is None or not (0 < count <= capacity) or items_at + count * 8 > len(blob):
        return []
    return [struct.unpack_from("<Q", blob, items_at + 8 * i)[0] for i in range(count)]


def parse(blob, objects):
    geometries = 0
    skinned = 0
    for o in objects[:16]:
        od = offset(blob, o)
        if od is None or od + 0x60 > len(blob):
            continue
        for lod in range(4):
            for m in pgobj(blob, struct.unpack_from("<Q", blob, od + 0x50 + lod * 8)[0]):
                md = offset(blob, m)
                if md is None or md + 0x18 > len(blob):
                    continue
                count = struct.unpack_from("<H", blob, md + 0x10)[0]
                array = offset(blob, struct.unpack_from("<Q", blob, md + 0x08)[0])
                if array is None or not (0 < count <= 64):
                    continue
                for i in range(count):
                    gd = offset(blob, struct.unpack_from("<Q", blob, array + 8 * i)[0])
                    if gd is None or gd + 0x98 > len(blob):
                        continue
                    declaration = offset(blob, struct.unpack_from("<Q", blob, gd + 0x90)[0])
                    if declaration is None or declaration + 0x140 > len(blob):
                        continue
                    formats = [blob[declaration + 0x104 + k] for k in range(52)]
                    slots = {k for k in range(52) if formats[k]}
                    if not slots:
                        continue
                    geometries += 1
                    if {16, 17, 20, 21} & slots:
                        skinned += 1
    return geometries, skinned


if __name__ == "__main__":
    sys.exit(main())
