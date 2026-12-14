#!/usr/bin/env python3
"""List a character's clothing items, with the tint each one stores, from SixNG's `ped-parts` output.

    sixng ped-parts player_story000_00 --game <install> --work <work> --pretty > parts.json
    sixng materials --game <install> --work <work>          # writes <work>/index/material_presets.json
    tools/character_catalog.py parts.json [--slot body] [--tsv] [--presets material_presets.json]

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
    presets_file = None
    index = 1
    while index < len(argv):
        if argv[index] == "--slot":
            slot_filter = argv[index + 1].lower()
            index += 2
        elif argv[index] == "--tsv":
            tsv = True
            index += 1
        elif argv[index] == "--presets":
            presets_file = argv[index + 1]
            index += 2
        else:
            index += 1
    preset_colours = {}
    if presets_file:
        table = json.load(open(presets_file)).get("presets", {})
        for name, materials in table.items():
            # Eight sub-materials, four colour entries each; entry 0 is the base colour.
            if materials and materials[0] and materials[0][0]:
                preset_colours[name.lower()] = materials[0][0][:6]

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
            rows.append((slot, drawable, "", "", "", "", ""))
        for variant in variants:
            tint = variant.get("tint") or {}
            palette = tint.get("palette_name") or tint.get("palette") or ""
            rows_list = tint.get("rows") or []
            rows_text = ",".join(str(r) for r in rows_list) if rows_list else ""
            tag = variant.get("colour_tag") or ""
            colour = ""
            if not rows_text and variant.get("preset") and presets_file:
                colour = preset_colours.get(str(variant["preset"]).lower(), "")
            rows.append((slot, drawable, str(variant.get("item", "")), palette, rows_text, tag, colour))

    if tsv:
        for row in rows:
            print("\t".join(row))
        return 0
    width = max((len(r[0]) for r in rows), default=8)
    print(f"{'slot'.ljust(width)}  {'drawable':44}  {'item':9}  {'palette':28}  {'rows':12}  {'tag':8}  preset colour")
    for slot, drawable, item, palette, rows_text, tag, colour in rows:
        print(f"{slot.ljust(width)}  {drawable[:44]:44}  {item:9}  {palette[:28]:28}  {rows_text:12}  {tag:8}  {colour}")
    print(f"\n{len(rows)} items over {len({r[1] for r in rows})} drawables")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
