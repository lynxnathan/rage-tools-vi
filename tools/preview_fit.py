#!/usr/bin/env python3
"""Trim the rage-view background margin and centre the figure in a square preview."""
import argparse
from PIL import Image, ImageChops

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--in', dest='src', required=True)
    ap.add_argument('--out', required=True)
    ap.add_argument('--margin', type=float, default=0.11)
    a = ap.parse_args()
    im = Image.open(a.src).convert('RGB')
    bg = Image.new('RGB', im.size, im.getpixel((2, 2)))
    diff = ImageChops.difference(im, bg).convert('L')
    box = diff.point(lambda v: 255 if v > 10 else 0).getbbox()
    if not box:
        im.save(a.out); return
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    side = int(max(w, h) * (1 + 2 * a.margin))
    pad = Image.new('RGB', (side, side), im.getpixel((2, 2)))
    pad.paste(im.crop((x0, y0, x1, y1)), (int(side / 2 - w / 2), int(side / 2 - h / 2)))
    pad = pad.resize((1100, 1100), Image.LANCZOS)
    d2 = ImageChops.difference(pad, Image.new('RGB', pad.size, im.getpixel((2, 2)))).convert('L')
    alpha = d2.point(lambda v: min(255, max(0, (v - 3) * 18)))
    out = pad.convert('RGBA'); out.putalpha(alpha)
    out.save(a.out)
    print(f'fitted {a.src} bbox {box} -> {a.out} ({side}px square)')

if __name__ == '__main__':
    main()
