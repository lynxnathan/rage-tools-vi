#!/usr/bin/env python3
"""List a character's clothing items, with the tint each one stores, from SixNG's `ped-parts` output.

    sixng ped-parts player_story000_00 --game <install> --work <work> --pretty > parts.json
    tools/character_catalog.py parts.json [--slot body] [--tsv]

One row per wardrobe item: the slot it fills, the drawable, the item hash, and the tint palette and
rows it stores (empty when the item stores no colour). `--tsv` prints the columns tab-separated, which
is what a scene file needs; `--slot` filters by a substring of the slot name.
"""
import json
import sys


def walk(node, out):
    if isinstance(node, dict):
        if "slot" in node and ("drawable" in node or "name" in node):
            out.append(node)
        for value in node.values():
            walk(value, out)
    elif isinstance(node, list):
        for value in node:
            walk(value, out)


def main(argv):
    if not argv:
        print(__doc__)
        return 2
    data = json.load(open(argv[0]))
    slot_filter = None
    tsv = False
    index = 1
    while index < len(argv):
        if argv[index] == "--slot":
            slot_filter = argv[index + 1].lower()
            index += 2
        elif argv[index] == "--tsv":
            tsv = True
            index += 1
        else:
            index += 1

    parts = []
    walk(data, parts)
    rows = []
    for part in parts:
        slot = str(part.get("slot", ""))
        if slot_filter and slot_filter not in slot.lower():
            continue
        drawable = part.get("drawable") or part.get("name") or ""
        variants = part.get("variants") or []
        if not variants:
            rows.append((slot, drawable, "", "", "", ""))
        for variant in variants:
            tint = variant.get("tint") or {}
            palette = tint.get("palette_name") or tint.get("palette") or ""
            rows_list = tint.get("rows") or []
            rows_text = ",".join(str(r) for r in rows_list) if rows_list else ""
            tag = variant.get("colour_tag") or ""
            rows.append((slot, drawable, str(variant.get("item", "")), palette, rows_text, tag))

    if tsv:
        for row in rows:
            print("\t".join(row))
        return 0
    width = max((len(r[0]) for r in rows), default=8)
    print(f"{'slot'.ljust(width)}  {'drawable':44}  {'item':9}  {'palette':28}  {'rows':12}  tag")
    for slot, drawable, item, palette, rows_text, tag in rows:
        print(f"{slot.ljust(width)}  {drawable[:44]:44}  {item:9}  {palette[:28]:28}  {rows_text:12}  {tag}")
    print(f"\n{len(rows)} items over {len({r[1] for r in rows})} drawables")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
