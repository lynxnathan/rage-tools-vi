#!/usr/bin/env python3
"""Join decoded zlib streams consecutively from one start offset in an archive range table.

    python3 tools/join_zlib_streams.py <archive> <ranges.tsv> <start-hex> <count> <out.bin>
"""
import argparse, csv, zlib

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('archive'); ap.add_argument('ranges'); ap.add_argument('start')
    ap.add_argument('count', type=int); ap.add_argument('out')
    a = ap.parse_args()
    start = int(a.start, 16)
    rows = []
    with open(a.ranges, newline='') as f:
        for r in csv.DictReader(f, delimiter='\t'):
            if r['kind'] == 'zlib' and int(r['start'], 16) >= start:
                rows.append(r)
    rows.sort(key=lambda r: int(r['start'], 16))
    rows = rows[:a.count]
    out = bytearray()
    with open(a.archive, 'rb') as f:
        for r in rows:
            s = int(r['start'], 16); e = int(r['end'], 16)
            f.seek(s); d = zlib.decompress(f.read(e - s))
            assert len(d) == int(r['decoded_bytes'] or len(d)), (r, len(d))
            out += d
    open(a.out, 'wb').write(out)
    print(f'joined {len(rows)} streams from 0x{start:x} -> {a.out} ({len(out)} bytes)')

if __name__ == '__main__':
    main()
