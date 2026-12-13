#!/usr/bin/env python3
"""Report which drawable dictionaries hold skinned models (characters) and how many bones.

Usage: skinned_scan.py <archive> <ranges.tsv> <resources.log>
"""
import csv, struct, sys, zlib

def main():
    archive, ranges, log = sys.argv[1:4]
    rows = {int(r["start"], 16): r for r in csv.DictReader(open(ranges, newline=""), delimiter="\t") if r["kind"] == "zlib"}
    starts = sorted(rows)
    targets = []
    for line in open(log):
        if not line.startswith("resource"):
            continue
        f = line.split()
        if "DrawableDictionary" in line:
            targets.append(int(f[1], 16))
    handle = open(archive, "rb")
    LO = 0x50000000
    def dec(at):
        r = rows[at]; handle.seek(at)
        return zlib.decompressobj().decompress(handle.read(int(r["end"], 16) - at))
    def off(S, v):
        return v - LO if LO <= v < LO + len(S) else None
    def pgobj(S, header):
        d = off(S, header)
        if d is None or d + 12 > len(S):
            return []
        items = struct.unpack_from("<Q", S, d)[0]; cnt, cap = struct.unpack_from("<HH", S, d + 8)
        di = off(S, items)
        if di is None or not (0 < cnt <= cap) or di + cnt * 8 > len(S):
            return []
        return [struct.unpack_from("<Q", S, di + 8 * i)[0] for i in range(cnt)]
    characters = []
    for at in targets:
        try:
            S = dec(at)
        except zlib.error:
            continue
        if len(S) < 0x40:
            continue
        for o in pgobj(S, LO + 0x30):
            od = off(S, o)
            if od is None or od + 0x60 > len(S):
                continue
            for lod in range(4):
                for m in pgobj(S, struct.unpack_from("<Q", S, od + 0x50 + lod * 8)[0]):
                    md = off(S, m)
                    if md is None or md + 0x34 > len(S):
                        continue
                    n = struct.unpack_from("<H", S, md + 0x10)[0]
                    tags = struct.unpack_from("<H", S, md + 0x30)[0]
                    skinned = S[md + 0x31]
                    if skinned == 1 or tags > 0:
                        characters.append((at, od, lod, n, tags, skinned))
    print(f"dictionaries checked: {len(targets)}; entries with skinned models or bone tags: {len(characters)}")
    for c in characters[:20]:
        print(f"  dict {c[0]:#x} drawable {c[1]:#x} lod {c[2]}: {c[3]} geometries, {c[4]} bone tags, skinned byte {c[5]}")

if __name__ == "__main__":
    main()
