#!/usr/bin/env python3
"""Harvest candidate names from a binary or an archive's decompressed streams.

The name pool is what decides whether a hash can be named, so the pools are mined once and kept:
one ASCII identifier per line, deduplicated.

Usage: mine_strings.py <out.txt> <file>...                 (raw bytes: executable, .rpf)
       mine_strings.py <out.txt> --streams <archive> <ranges.tsv> [limit]
"""
import csv
import gzip
import re
import sys
import zlib

WORD = re.compile(rb"[A-Za-z_][A-Za-z0-9_]{2,31}")


def from_bytes(data: bytes) -> set[str]:
    return {m.decode("ascii", "ignore") for m in WORD.findall(data)}


def from_streams(archive: str, ranges: str, limit: int) -> set[str]:
    found: set[str] = set()
    rows = [r for r in csv.DictReader(open(ranges, newline=""), delimiter="\t") if r["kind"] == "zlib"][:limit]
    handle = open(archive, "rb")
    for row in rows:
        start, end = int(row["start"], 16), int(row["end"], 16)
        handle.seek(start)
        try:
            blob = zlib.decompressobj().decompress(handle.read(end - start))
        except zlib.error:
            continue
        found |= from_bytes(blob)
    return found


def main() -> int:
    out = sys.argv[1]
    found: set[str] = set()
    if sys.argv[2] == "--streams":
        found = from_streams(sys.argv[3], sys.argv[4], int(sys.argv[5]) if len(sys.argv) > 5 else 20000)
    else:
        for path in sys.argv[2:]:
            found |= from_bytes(open(path, "rb").read())
    with gzip.open(out, "wt") as handle:
        handle.write("\n".join(sorted(found)))
    print(f"{out}: {len(found)} strings")
    return 0


if __name__ == "__main__":
    sys.exit(main())
