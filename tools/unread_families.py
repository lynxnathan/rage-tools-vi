#!/usr/bin/env python3
"""Cluster the resource-like streams no reader understands yet.

For each offset the coverage scan called "unread", decode the stream and take cheap features:
the first four words, whether a `pgObjectArray` header at 0x30 resolves, its count, and whether
the pointer words sit at the low segments. Families are counted by feature signature, so the
biggest unknown shape is named by how many resources wear it.

Usage: unread_families.py <archive> <ranges.tsv> <unread.txt> [limit]
"""
import collections
import csv
import struct
import sys
import zlib


def main():
    archive, ranges, unread = sys.argv[1], sys.argv[2], sys.argv[3]
    limit = int(sys.argv[4]) if len(sys.argv) > 4 else 10**9
    rows = {int(r["start"], 16): r for r in csv.DictReader(open(ranges, newline=""), delimiter="\t")}
    offsets = [int(line.split()[1], 16) for line in open(unread) if line.startswith("unread")]
    handle = open(archive, "rb")
    families = collections.Counter()
    samples = {}
    for at in offsets[:limit]:
        row = rows.get(at)
        if not row or row["kind"] != "zlib":
            continue
        handle.seek(at)
        try:
            blob = zlib.decompressobj().decompress(handle.read(int(row["end"], 16) - at))
        except zlib.error:
            continue
        if len(blob) < 0x60:
            continue
        words = struct.unpack_from("<8I", blob, 0)
        items = struct.unpack_from("<Q", blob, 0x30)[0]
        count, capacity = struct.unpack_from("<HH", blob, 0x38)
        array = (
            "array"
            if 0x50000000 <= items < 0x50000000 + len(blob) and 0 < count <= capacity
            else "-"
        )
        first_pointer = next(
            (i for i in range(0, 0x40, 4) if 0x50000000 <= struct.unpack_from("<I", blob, i)[0] < 0x51000000),
            None,
        )
        # a signature that says "same shape" without saying "same values"
        signature = (
            tuple(word == 0 for word in words[:6]),
            array,
            "count" if array == "array" else "-",
            f"ptr@{first_pointer}" if first_pointer is not None else "noptr",
            len(blob).bit_length(),
        )
        families[signature] += 1
        samples.setdefault(signature, (at, len(blob)))
    print(f"unread resources: {len(offsets)}  families: {len(families)}")
    for signature, count in families.most_common(15):
        at, size = samples[signature]
        print(f"{count:6d}  {signature}  sample 0x{at:x} decoded {size}")


if __name__ == "__main__":
    main()
