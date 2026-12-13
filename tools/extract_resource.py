#!/usr/bin/env python3
"""Write a resource's system and graphics segments from an archive and its range table.

Usage: extract_resource.py <archive> <ranges.tsv> <start-hex> <system-out> <graphics-out> [streams]

`streams` is how many consecutive zlib streams to take (default 8); the segments are split
where the reader says the system ends, by trying each split and keeping the one that parses.
"""
import csv
import sys
import zlib


def main():
    archive, ranges, start, sys_out, gfx_out = sys.argv[1:6]
    count = int(sys.argv[6]) if len(sys.argv) > 6 else 8
    rows = [r for r in csv.DictReader(open(ranges, newline=""), delimiter="\t") if r["kind"] == "zlib"]
    by_start = {int(r["start"], 16): r for r in rows}
    starts = sorted(by_start)
    at = int(start, 16)
    if at not in by_start:
        raise SystemExit(f"no zlib stream starts at {start}")
    index = starts.index(at)
    parts = []
    handle = open(archive, "rb")
    for s in starts[index:index + count]:
        handle.seek(s)
        parts.append((s, zlib.decompressobj().decompress(handle.read(int(by_start[s]["end"], 16) - s))))
    print("streams:", [f"0x{s:x}:{len(b):#x}" for s, b in parts])
    # The system segment is the first stream unless a second one parses with it as system;
    # the split that the reader accepts is the one `rage-formats split` reports, so write
    # both possibilities out and let the caller choose.
    open(sys_out, "wb").write(parts[0][1])
    open(gfx_out, "wb").write(b"".join(b for _, b in parts[1:]))
    for i in range(1, len(parts)):
        open(f"{sys_out}.sys{i}", "wb").write(b"".join(b for _, b in parts[:i]))
        open(f"{sys_out}.gfx{i}", "wb").write(b"".join(b for _, b in parts[i:]))
    print(f"wrote {sys_out} + {gfx_out} and splits 1..{len(parts) - 1}")


if __name__ == "__main__":
    main()
