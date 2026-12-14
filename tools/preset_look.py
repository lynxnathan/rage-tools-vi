#!/usr/bin/env python3
"""Turn SixNG's `materials --preset <hash>` dump into the flat look the viewer bakes.

    sixng materials --game <install> --work <work> --preset 50b0ef8e > preset-50b0ef8e.json
    tools/preset_look.py preset-50b0ef8e.json 50b0ef8e

Prints one line for the base colour and one per tint-mask layer:

    base <rrggbb>
    layer <mask_texture_key_hex> <scale_u> <scale_v> <rotation_rad> <opacity> <rrggbb>

The nine sub-materials share one preset; this uses the first sub-material's colour entry 0 and its
tint-mask layers (SixNG's `fabric` applies the layered tiles and wear maps on top and is not part of
this preview).
"""
import json
import sys


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    data = json.load(open(argv[0]))
    shown = data.get("shown", {})
    preset = shown.get(argv[1].lower())
    if not preset:
        preset = next(iter(shown.values()), None)
    if not preset:
        print(f"preset_look: no preset in {argv[0]}", file=sys.stderr)
        return 1
    base = preset["colours"][0]["srgb"]
    print(f"base {base}")
    layers = preset.get("tint_mask_layers") or []
    chosen = layers[0] if layers and isinstance(layers[0], list) else []
    for layer in chosen:
        key = layer.get("mask_map") or ""
        if not key:
            continue
        scale = layer.get("scale") or [1.0, 1.0]
        rot = layer.get("rotation") or 0.0
        opacity = float(layer.get("opacity") or 0.0)
        tint = layer.get("tint") or [0, 0, 0, 255]
        colour = "%02x%02x%02x" % (tint[0], tint[1], tint[2])
        print(f"layer {key} {scale[0]} {scale[1]} {rot} {opacity} {colour}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
