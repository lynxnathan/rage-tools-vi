#!/usr/bin/env python3
"""Per-archive extraction coverage: bytes covered, entry counts, and reason for every gap.

    python3 tools/coverage_report.py [--tsv handoff/coverage-report.tsv]

Reads the handoff artefacts (`index-coverage.tsv`, `corpus-pass.tsv`,
`archive-inventory-summary.tsv`, `unclassified-summary.tsv`) and prints one row per archive with
file bytes, union covered bytes, gap bytes (with reason), entry model counts and unclassified bytes.
"""
import argparse, csv
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

def rows(path):
    return list(csv.DictReader(open(path, newline="", encoding="utf-8"), delimiter="\t"))

def stem(name):
    return name[:-4] if name.endswith(".rpf") else name

def reason_for(archive, gap, sides, unclassified):
    if gap:
        return "not-covered"
    if sides and sides != "-":
        return sides
    if unclassified:
        return "covered-opaque-media" if archive in ("audio", "movies", "story000", "story000_restofworld", "core_restofworld") else "covered-opaque"
    return "fully-decoded-or-modelled"

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--coverage", default=ROOT / "handoff/index-coverage.tsv", type=Path)
    ap.add_argument("--corpus", default=ROOT / "handoff/corpus-pass.tsv", type=Path)
    ap.add_argument("--unclassified", default=ROOT / "handoff/unclassified-summary.tsv", type=Path)
    ap.add_argument("--tsv", default=ROOT / "handoff/coverage-report.tsv", type=Path)
    a = ap.parse_args()
    cov = rows(a.coverage)
    corpus = {stem(r["archive"]): r for r in rows(a.corpus) if r.get("archive")}
    unclass = {stem(r["archive"]): r for r in rows(a.unclassified) if r.get("archive")}
    out = []
    total_size = total_cover = total_gap = 0
    for r in cov:
        name = r["archive"]
        size = int(r["size"]); cover = int(r["union_covered"])
        gap = size - cover
        cp = corpus.get(name, {})
        uc = unclass.get(name, {})
        unclassified = int(uc.get("bytes", 0) or 0)
        out.append({
            "archive": name, "bytes": size, "covered_bytes": cover,
            "coverage": f"{cover / size:.6f}" if size else "1.000000",
            "gap_bytes": gap, "reason": reason_for(name, gap, r.get("sides", "-"), unclassified),
            "ranges": cp.get("ranges", ""), "zlib": cp.get("zlib", ""),
            "packs": cp.get("packs", ""), "exact_packs": cp.get("exact_packs", ""),
            "entries": cp.get("entries", ""),
            "unclassified_bytes": unclassified,
            "unclassified_largest": uc.get("largest_span", ""),
            "unclassified_start": uc.get("largest_start", ""),
        })
        total_size += size; total_cover += cover; total_gap += gap
    cols = list(out[0].keys()) if out else []
    a.tsv.parent.mkdir(parents=True, exist_ok=True)
    with a.tsv.open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=cols, delimiter="\t", lineterminator="\n")
        w.writeheader(); w.writerows(out)
    open_gaps = [x for x in out if x["gap_bytes"] != 0]
    print(f"archives={len(out)} bytes={total_size} covered={total_cover} "
          f"coverage={total_cover/total_size if total_size else 1:.6f} gaps={len(open_gaps)} wrote={a.tsv}")
    for x in open_gaps:
        print(f"  GAP {x['archive']} {x['gap_bytes']} bytes ({x['reason']})")

if __name__ == "__main__":
    main()
