#!/usr/bin/env python3
"""Give hashes their names back, by joaat.

The game names things by the case-insensitive joaat of a string, so a hash is only "unnamed" until
its string is in the candidate pool. This builds a pool from what the project already has
(`handoff/names.tsv`), the system word list, and the naming conventions the shaders show
(`<stem>tex`, `<stem>sampler`, `<stem>map`), then reports which targets it can name.

Usage: name_recover.py <hash> [hash ...]        (hex, with or without 0x)
       name_recover.py --file hashes.txt
       name_recover.py --add path[,path] <hash ...>   extra name lists, one name per line
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SUFFIXES = ["", "tex", "sampler", "map", "texture", "2", "3", "0", "1"]


def joaat(text: str) -> int:
    h = 0
    for c in text.lower().encode():
        h = (h + c) & 0xFFFFFFFF
        h = (h + (h << 10)) & 0xFFFFFFFF
        h ^= h >> 6
    h = (h + (h << 3)) & 0xFFFFFFFF
    h ^= h >> 11
    h = (h + (h << 15)) & 0xFFFFFFFF
    return h


def pool(extra: list[Path]) -> set[str]:
    stems: set[str] = set()
    names_tsv = ROOT / "handoff" / "names.tsv"
    sources: list[str] = []
    if names_tsv.exists():
        for line in names_tsv.read_text(errors="replace").splitlines():
            parts = line.split("\t")
            if len(parts) > 1 and parts[1]:
                sources.append(parts[1])
    import gzip
    for path in extra:
        if not path.exists():
            continue
        if path.suffix == ".gz":
            with gzip.open(path, "rt", errors="replace") as handle:
                sources.extend(handle.read().splitlines())
        else:
            sources.extend(path.read_text(errors="replace").splitlines())
    for word in ("/usr/share/dict/words",):
        try:
            sources.extend(open(word, errors="replace").read().splitlines())
        except FileNotFoundError:
            pass
    for entry in sources:
        entry = entry.strip()
        if not entry:
            continue
        stems.add(entry)
        for token in re.split(r"[^A-Za-z0-9]+", entry):
            if 3 <= len(token) <= 24:
                stems.add(token.lower())
    return stems


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("hashes", nargs="*")
    ap.add_argument("--file")
    ap.add_argument("--add", default="")
    args = ap.parse_args()

    targets: dict[int, str] = {}
    raw = list(args.hashes)
    if args.file:
        raw.extend(Path(args.file).read_text().split())
    for value in raw:
        value = value.strip().rstrip(",")
        if not value:
            continue
        try:
            targets[int(value, 16)] = value
        except ValueError:
            continue
    if not targets:
        print("no hashes given", file=sys.stderr)
        return 2

    extra = [Path(p) for p in args.add.split(",") if p.strip()]
    stems = pool(extra)
    print(f"pool: {len(stems)} stems, targets: {len(targets)}", file=sys.stderr)
    found: dict[int, str] = {}
    for stem in stems:
        for suffix in SUFFIXES:
            candidate = stem + suffix
            h = joaat(candidate)
            if h in targets and h not in found:
                found[h] = candidate
        if len(found) == len(targets):
            break
    for value, original in sorted(targets.items()):
        name = found.get(value)
        print(f"{value:#010x}\t{name if name else '(not in the pool)'}\t{'' if name else original}")


if __name__ == "__main__":
    sys.exit(main())
