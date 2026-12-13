#!/usr/bin/env python3
"""Look a JOAAT hash up in handoff/names.tsv, or hash a name with JOAAT.

Usage: name_lookup.py 0xbcf03fc1 [0xdeadbeef ...]     hash -> name
       name_lookup.py --hash Standard                 name -> hash
"""
import sys
from pathlib import Path

NAMES = Path(__file__).resolve().parent.parent / "handoff" / "names.tsv"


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


def load() -> dict[int, str]:
    table = {}
    if NAMES.exists():
        for line in NAMES.read_text(errors="replace").splitlines():
            parts = line.split("\t")
            if not parts:
                continue
            try:
                table[int(parts[0], 16)] = parts[1] if len(parts) > 1 else ""
            except ValueError:
                continue
    return table


def main():
    args = sys.argv[1:]
    if args and args[0] == "--hash":
        for name in args[1:]:
            print(f"{name}\t{joaat(name):#010x}")
        return
    table = load()
    for value in args:
        key = int(value, 16)
        print(f"{key:#010x}\t{table.get(key, '(not in handoff/names.tsv)')}")


if __name__ == "__main__":
    main()
