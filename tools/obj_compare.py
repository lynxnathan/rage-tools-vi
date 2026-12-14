#!/usr/bin/env python3
"""Two OBJ files with the same vertex order, compared vertex by vertex.

Used for a pose against a reference decode of the same drawable. The up axis and handedness of the
two exporters can differ, so the candidate axis permutations are tried and the one with the smallest
median distance is reported with it; the vertices that stay apart after that are the real difference.
"""
import math
import sys

def vertices(path):
    out = []
    with open(path) as handle:
        for line in handle:
            if line.startswith("v "):
                _, x, y, z = line.split()[:4]
                out.append((float(x), float(y), float(z)))
    return out

CANDIDATES = {
    "identity": lambda p: p,
    "y-up (x,z,-y)": lambda p: (p[0], p[2], -p[1]),
    "y-up (x,-z,y)": lambda p: (p[0], -p[2], p[1]),
    "x-up (y,z,x)": lambda p: (p[1], p[2], p[0]),
}

def main():
    left, right = vertices(sys.argv[1]), vertices(sys.argv[2])
    if len(left) != len(right):
        print(f"vertex counts differ: {len(left)} against {len(right)}; comparing the common prefix")
    count = min(len(left), len(right))
    best = None
    for name, transform in CANDIDATES.items():
        distances = []
        for a, b in zip(left[:count], right[:count]):
            distances.append(math.dist(transform(a), b))
        distances.sort()
        median = distances[count // 2]
        if best is None or median < best[0]:
            best = (median, name, distances)
    median, name, distances = best
    print(f"alignment {name}: median {median*1000:.1f} mm, p95 {distances[int(count*0.95)]*1000:.1f} mm, max {distances[-1]*1000:.1f} mm")
    close = sum(1 for d in distances if d < 0.01)
    print(f"within 10 mm: {close} of {count}")
    # Shape, free of any rigid misalignment: the distance between two vertices must be the same in
    # both files. A correct pose with a different root offset agrees here perfectly.
    import random
    random.seed(7)
    pairs = [(random.randrange(count), random.randrange(count)) for _ in range(2000)]
    differences = []
    ratios = []
    for i, j in pairs:
        a = math.dist(left[i], left[j])
        b = math.dist(right[i], right[j])
        if b < 1e-6:
            continue
        differences.append(abs(a - b))
        ratios.append(a / b)
    differences.sort()
    ratios.sort()
    print(
        f"shape: pairwise distances differ by median {differences[len(differences)//2]*1000:.1f} mm, "
        f"p95 {differences[int(len(differences)*0.95)]*1000:.1f} mm, worst {differences[-1]*1000:.1f} mm; "
        f"length ratio median {ratios[len(ratios)//2]:.3f}"
    )

main()
