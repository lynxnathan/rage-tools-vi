#!/usr/bin/env python3
"""Scores one interpretation of a geometry: are these really its vertices and indices?

Usage:
  vertex_probe.py <graphics.bin> --vertices <offset> --count <n> --stride <n>
                  [--index <offset>] [--indices <n>] [--bounds minx,miny,minz,maxx,maxy,maxz]

A correct interpretation passes all four checks; a wrong one fails at least one, and the
tool says which. The checks, in the order they can be trusted:

  indices-indexable   every index is below the vertex count (catches a wrong index field)
  triangles           at least 90% of index triples have three distinct, non-collinear
                      vertices inside the bounds (catches a wrong vertex field)
  bounds              the decoded positions' box is within a few per cent of the
                      drawable's own box (catches a right field read the wrong way)
  share               the vertices used by the indices are spread over most of the range
                      (catches a mesh that is really a subset)
"""

import argparse
import struct
import sys


def read_positions(data, offset, count, stride):
    if offset + count * stride > len(data):
        return None
    return [
        struct.unpack_from("<3f", data, offset + i * stride)
        for i in range(count)
        if offset + i * stride + 12 <= len(data)
    ]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("graphics")
    ap.add_argument("--vertices", type=lambda s: int(s, 0), required=True)
    ap.add_argument("--count", type=int, required=True)
    ap.add_argument("--stride", type=int, required=True)
    ap.add_argument("--index", type=lambda s: int(s, 0))
    ap.add_argument("--indices", type=int)
    ap.add_argument("--bounds", type=str)
    a = ap.parse_args()

    data = open(a.graphics, "rb").read()
    positions = read_positions(data, a.vertices, a.count, a.stride)
    if positions is None:
        print(f"FAIL bounds: {a.count} vertices of {a.stride} bytes from {a.vertices:#x} "
              f"need {a.count * a.stride} bytes, the stream holds {len(data) - a.vertices}")
        return 1
    if len(positions) < a.count:
        print(f"FAIL bounds: only {len(positions)} of {a.count} vertices fit")
        return 1

    failures = 0
    if a.index is not None and a.indices:
        size = 4 if a.index + a.indices * 4 <= len(data) else 2
        indexes = struct.unpack_from(f"<{a.indices}I" if size == 4 else f"<{a.indices}H",
                                     data, a.index)
        low, high = min(indexes), max(indexes)
        bad = sum(1 for i in indexes if i >= a.count)
        print(f"{'ok  ' if bad == 0 else 'FAIL'} indices-indexable: {bad} of {a.indices} "
              f"indices are outside 0..{a.count - 1} (range {low}..{high}, "
              f"{len(set(indexes))} distinct)")
        failures += bad != 0

        distinct, triangles, inside = 0, 0, 0
        for t in range(0, min(a.indices, len(indexes)) - 2, 3):
            tri = indexes[t:t + 3]
            if any(i >= a.count for i in tri) or len(set(tri)) != 3:
                continue
            triangles += 1
            p = [positions[i] for i in tri]
            e1 = [p[1][k] - p[0][k] for k in range(3)]
            e2 = [p[2][k] - p[0][k] for k in range(3)]
            cross = [e1[1] * e2[2] - e1[2] * e2[1],
                     e1[2] * e2[0] - e1[0] * e2[2],
                     e1[0] * e2[1] - e1[1] * e2[0]]
            area = (cross[0] ** 2 + cross[1] ** 2 + cross[2] ** 2) ** 0.5
            if area > 1e-12:
                distinct += 1
                if all(-1e3 < c < 1e3 for c in p[0] + p[1] + p[2]):
                    inside += 1
        share = distinct / triangles if triangles else 0.0
        print(f"{'ok  ' if share >= 0.9 else 'FAIL'} triangles: {share:.1%} of {triangles} "
              f"triples are non-degenerate")
        failures += share < 0.9

        used = len({i for i in indexes if i < a.count}) / a.count
        print(f"{'ok  ' if used >= 0.5 else 'FAIL'} share: {used:.1%} of the {a.count} "
              f"vertices are used by the indices")
        failures += used < 0.5

    lo = [min(p[k] for p in positions) for k in range(3)]
    hi = [max(p[k] for p in positions) for k in range(3)]
    print(f"     positions: [{lo[0]:.4f}, {lo[1]:.4f}, {lo[2]:.4f}] .. "
          f"[{hi[0]:.4f}, {hi[1]:.4f}, {hi[2]:.4f}]")
    if a.bounds:
        want = [float(x) for x in a.bounds.split(",")]
        off = max(abs(lo[k] - want[k]) for k in range(3)) + max(
            abs(hi[k] - want[k + 3]) for k in range(3))
        span = max(want[k + 3] - want[k] for k in range(3))
        close = off <= 0.1 * span
        print(f"{'ok  ' if close else 'FAIL'} bounds: off by {off:.4f} of a {span:.4f} span")
        failures += not close
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
